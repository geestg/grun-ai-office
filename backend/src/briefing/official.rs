//! Kantor yang mengikuti briefing resmi milik kantor lain. Berkas resmi hanya dibaca. Setiap pembacaan
//! menyamakan salinan di sini lebih dulu, jadi nomor versi hanya berasal dari satu tempat.

use super::{Briefings, KEEP_DAYS, Stored, list, parse_id};
use crate::{sales_production::WITA, snapshots::write_bytes};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Days, FixedOffset, NaiveDate, Utc};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::Mutex,
    time::SystemTime,
};

/// Versi yang pernah terbit di kantor ini sendiri. Disimpan, tetapi tidak ditampilkan sebagai briefing resmi.
const LOCAL: &str = "briefings-lokal";

pub(super) struct Official {
    directory: PathBuf,
    /// Waktu ubah dan ukuran berkas resmi yang terakhir disalin, supaya berkas yang sama tidak dibaca lagi.
    copied: Mutex<HashMap<(NaiveDate, u32), (SystemTime, u64)>>,
    /// Awal gangguan yang masih berlangsung.
    lost_since: Mutex<Option<DateTime<FixedOffset>>>,
}

impl Briefings {
    /// `tasks` adalah penyimpanan tugas kantor yang menerbitkan briefing. `None` berarti kantor ini menerbitkannya.
    pub fn following(mut self, tasks: Option<PathBuf>) -> Self {
        self.official = tasks.map(|tasks| Official {
            directory: tasks.join("briefings"),
            copied: Mutex::default(),
            lost_since: Mutex::default(),
        });
        self
    }

    pub fn follows(&self) -> bool {
        self.official.is_some()
    }

    /// Briefing resmi terbaru dan keadaan salinannya. Waktu sinkronisasi sengaja tidak disertakan,
    /// supaya halaman tidak digambar ulang selama isinya sama.
    pub fn followed(&self, now: DateTime<Utc>) -> Result<Option<(Stored, Value)>> {
        let latest = self.recent()?.into_iter().next();
        let lost = self.official.as_ref().and_then(|official| *official.lost_since.lock().expect("mutex briefing resmi"));
        let today = now.with_timezone(&WITA).date_naive();
        Ok(latest.map(|stored| {
            let waiting = (stored.briefing.date < today).then_some(today);
            (stored, json!({"waiting_for": waiting, "lost_since": lost}))
        }))
    }

    /// Kegagalan tidak menghentikan pembacaan: salinan terakhir tetap dipakai dan gangguannya dicatat sekali.
    pub(super) fn sync(&self) {
        let Some(official) = &self.official else { return };
        let result = self.copy(official);
        let mut lost = official.lost_since.lock().expect("mutex briefing resmi");
        match (result, lost.is_some()) {
            (Ok(()), true) => {
                eprintln!("Sinkronisasi briefing resmi pulih.");
                *lost = None;
            }
            (Err(error), false) => {
                eprintln!("Sinkronisasi briefing resmi gagal, salinan terakhir dipakai: {error:#}");
                *lost = Some(Utc::now().with_timezone(&WITA));
            }
            _ => {}
        }
    }

    fn copy(&self, official: &Official) -> Result<()> {
        let _lock = self.lock()?;
        let published = list(&official.directory).context("Penyimpanan briefing resmi tidak terbaca.")?;
        // Penyimpanan resmi yang kosong lebih mungkin salah alamat daripada benar-benar tanpa versi.
        let newest = published.last().context("Penyimpanan briefing resmi kosong.")?.0;
        let mut broken = None;
        for version in &published {
            if let Err(error) = self.adopt(official, *version) {
                broken.get_or_insert(error.context(format!("Versi resmi {}.{}", version.0, version.1)));
            }
        }
        for version in self.versions()? {
            if published.contains(&version) {
                continue;
            }
            if version.0 + Days::new(KEEP_DAYS) < newest {
                // Masa simpan yang sama dengan penyimpanan resmi.
                fs::remove_file(self.directory.join(format!("{}.{}.json", version.0, version.1)))?;
            } else {
                self.set_aside(version)?;
            }
        }
        broken.map_or(Ok(()), Err)
    }

    /// Menyalin satu versi resmi. Versi lain yang memakai nomor sama dipindahkan lebih dulu.
    fn adopt(&self, official: &Official, version: (NaiveDate, u32)) -> Result<()> {
        let name = format!("{}.{}.json", version.0, version.1);
        let (source, target) = (official.directory.join(&name), self.directory.join(&name));
        // Dibaca sebelum isinya, supaya perubahan di tengah pembacaan disalin pada putaran berikutnya.
        let state = fs::metadata(&source)?;
        let mark = (state.modified()?, state.len());
        let mut copied = official.copied.lock().expect("mutex briefing resmi");
        if copied.get(&version) == Some(&mark) && target.exists() {
            return Ok(());
        }
        let bytes = fs::read(&source)?;
        let theirs: Stored = serde_json::from_slice(&bytes).context("Isinya tidak valid.")?;
        ensure!(parse_id(&theirs.briefing.id) == Some(version), "ID di dalam berkas berbeda dari namanya.");
        let mine = match fs::read(&target) {
            Ok(mine) => Some(mine),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        if mine.as_ref() != Some(&bytes) {
            // Waktu terbit menandai versinya. Bila sama, yang berubah hanya hasil pemeriksaan terakhir.
            let same = |mine: &Vec<u8>| {
                serde_json::from_slice::<Stored>(mine).is_ok_and(|mine| mine.briefing.created_at == theirs.briefing.created_at)
            };
            if mine.is_some_and(|mine| !same(&mine)) {
                self.set_aside(version)?;
            }
            write_bytes(&self.directory, &name, &bytes)?;
        }
        copied.insert(version, mark);
        Ok(())
    }

    fn set_aside(&self, version: (NaiveDate, u32)) -> Result<()> {
        let id = format!("{}.{}", version.0, version.1);
        let folder = self.directory.with_file_name(LOCAL);
        fs::create_dir_all(&folder)?;
        let free = (1..)
            .map(|copy| folder.join(if copy == 1 { format!("{id}.json") } else { format!("{id}--{copy}.json") }))
            .find(|path| !path.exists())
            .expect("nama kosong selalu ada");
        fs::rename(self.directory.join(format!("{id}.json")), &free)?;
        eprintln!("Versi lokal {id} bukan briefing resmi. Disimpan di {LOCAL}.");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::found;
    use super::*;
    use std::path::Path;

    fn at(text: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(text).unwrap()
    }

    fn follower(own: &Path, official: &Path) -> Briefings {
        Briefings::new(own).following(Some(official.into()))
    }

    fn ids(briefings: &Briefings) -> Vec<String> {
        briefings.recent().unwrap().into_iter().map(|stored| stored.briefing.id).collect()
    }

    #[test]
    fn a_follower_copies_versions_and_never_publishes_one() {
        let (own, official) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let publisher = Briefings::new(official.path());
        let first = publisher.refresh(at("2026-12-31T00:05:00Z"), |_| found("34")).unwrap();
        let office = follower(own.path(), official.path());
        assert_eq!(ids(&office), ["2026-12-31.1"]);
        for refused in [
            office.open(at("2027-01-01T00:00:00Z"), |_| panic!("sumber tidak dibaca")),
            office.refresh(at("2027-01-01T00:00:00Z"), |_| panic!("sumber tidak dibaca")),
        ] {
            assert!(refused.err().unwrap().to_string().contains("mengikuti briefing resmi"));
        }
        // Pemeriksaan tanpa perubahan isi: versinya sama, waktu pemeriksaannya ikut.
        let checked = publisher.refresh(at("2026-12-31T05:05:00Z"), |_| found("34")).unwrap();
        let same = office.recent().unwrap().remove(0);
        assert_eq!((same.briefing.created_at, same.checked_at), (first.briefing.created_at, checked.checked_at));
        publisher.refresh(at("2026-12-31T11:05:00Z"), |_| found("35")).unwrap();
        assert_eq!(ids(&office), ["2026-12-31.2", "2026-12-31.1"]);
        assert!(!own.path().join(LOCAL).exists());

        // Hari berganti: briefing kemarin tetap tampil dengan keterangan, sampai versi resminya terbit.
        let state = |now: &str| office.followed(at(now).to_utc()).unwrap().map(|(stored, state)| (stored.briefing.id, state["waiting_for"].clone())).unwrap();
        assert_eq!(state("2026-12-31T15:59:00Z"), ("2026-12-31.2".into(), Value::Null));
        assert_eq!(state("2026-12-31T16:00:00Z"), ("2026-12-31.2".into(), json!("2027-01-01")));
        publisher.refresh(at("2027-01-01T00:05:00Z"), |_| found("36")).unwrap();
        assert_eq!(state("2027-01-01T00:06:00Z"), ("2027-01-01.1".into(), Value::Null));
    }

    #[test]
    fn local_versions_are_set_aside_instead_of_overwritten() {
        let (own, official) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let before = Briefings::new(own.path());
        before.open(at("2026-12-30T16:30:00Z"), |_| found("40")).unwrap();
        before.refresh(at("2026-12-30T16:40:00Z"), |_| found("41")).unwrap();
        let publisher = Briefings::new(official.path());
        publisher.refresh(at("2026-12-31T00:05:00Z"), |_| found("34")).unwrap();
        // Dijalankan ulang beberapa kali: hasilnya sama dan tidak ada salinan ganda.
        for _ in 0..3 {
            let office = follower(own.path(), official.path());
            assert_eq!(ids(&office), ["2026-12-31.1"]);
            assert!(office.recent().unwrap()[0].briefing.text.contains("34 room nights"));
        }
        let kept = own.path().join(LOCAL);
        for (id, nights) in [("2026-12-31.1", "40 room nights"), ("2026-12-31.2", "41 room nights")] {
            assert!(fs::read_to_string(kept.join(format!("{id}.json"))).unwrap().contains(nights));
        }
        assert_eq!(fs::read_dir(&kept).unwrap().count(), 2);
        // Bentrokan berikutnya pada nomor yang sama mendapat nama sendiri.
        fs::copy(kept.join("2026-12-31.2.json"), own.path().join("briefings/2026-12-31.1.json")).unwrap();
        assert_eq!(ids(&follower(own.path(), official.path())), ["2026-12-31.1"]);
        assert!(kept.join("2026-12-31.1--2.json").exists());
        assert_eq!(fs::read_dir(official.path().join("briefings")).unwrap().count(), 2, "penyimpanan resmi hanya dibaca");
    }

    #[test]
    fn a_lost_source_keeps_the_last_copy_until_it_returns() {
        let (own, official) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let publisher = Briefings::new(official.path());
        publisher.refresh(at("2026-12-31T00:05:00Z"), |_| found("34")).unwrap();
        let office = follower(own.path(), official.path());
        let lost = || office.followed(Utc::now()).unwrap().map(|(stored, state)| (stored.briefing.id, state["lost_since"].is_string())).unwrap();
        assert_eq!(lost(), ("2026-12-31.1".into(), false));
        let (folder, away) = (official.path().join("briefings"), official.path().join("pindah"));
        fs::rename(&folder, &away).unwrap();
        assert_eq!(lost(), ("2026-12-31.1".into(), true));
        fs::create_dir(&folder).unwrap();
        assert_eq!(lost(), ("2026-12-31.1".into(), true), "folder kosong tidak menghapus salinan");
        fs::remove_dir(&folder).unwrap();
        fs::rename(&away, &folder).unwrap();
        assert_eq!(lost(), ("2026-12-31.1".into(), false));
        // Satu berkas resmi yang rusak tidak menahan versi lain dan tidak mengganti salinannya.
        publisher.refresh(at("2026-12-31T05:05:00Z"), |_| found("35")).unwrap();
        fs::write(folder.join("2026-12-31.1.json"), "{").unwrap();
        assert_eq!(lost(), ("2026-12-31.2".into(), true));
        assert!(office.get("2026-12-31.1").unwrap().unwrap().briefing.text.contains("34 room nights"));
        let empty = tempfile::tempdir().unwrap();
        assert!(follower(empty.path(), &official.path().join("tidak-ada")).followed(Utc::now()).unwrap().is_none());
    }
}
