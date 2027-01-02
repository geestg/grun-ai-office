//! Snapshot laporan VHP di penyimpanan aplikasi: satu berkas per jenis laporan, properti, dan tanggal
//! bisnis WITA. Isinya agregat sumber, jadi panel, chat, dan briefing menghitung ulang dari angka yang
//! sama. Versi naik hanya bila angkanya berubah; pemuatan ulang tanpa koreksi cukup dicatat waktunya.

use crate::{
    sales_blocks::{self, SalesReport},
    sales_production::WITA,
    sales_scope::{DateRange, Property},
    supabase_sales::{Produced, SalesSource},
};
use anyhow::{Context, Result};
use chrono::{DateTime, FixedOffset, NaiveDate};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write as _,
    path::{Path, PathBuf},
};

/// Satu-satunya laporan yang punya view berizin. Room Production dan On the books belum punya sumber,
/// jadi tidak pernah disimpan dari angka Pick Up.
const PICK_UP: &str = "pick-up";
/// Jeda terpanjang antarpemuatan yang teramati adalah 13 jam, dari 18:57 sampai 07:57 WITA.
pub(crate) const LATE_HOURS: i64 = 14;
const LOADS_KEPT: usize = 60;

#[derive(Clone, Deserialize, PartialEq, Serialize)]
struct Load {
    loaded_at: DateTime<FixedOffset>,
    version: u32,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Snapshot {
    report: String,
    property: String,
    pub(crate) business_date: NaiveDate,
    pub(crate) version: u32,
    /// Pemuatan terakhir yang menghasilkan angka ini.
    pub(crate) loaded_at: DateTime<FixedOffset>,
    checked_at: DateTime<FixedOffset>,
    /// Terisi selama pembacaan terakhir tidak berhasil.
    failed_at: Option<DateTime<FixedOffset>>,
    synthetic: bool,
    days: BTreeMap<NaiveDate, Produced>,
    /// Pemuatan yang pernah terlihat, sebagai dasar jadwal.
    loads: Vec<Load>,
}

/// Hasil satu pembacaan, dengan snapshot terakhir sebagai pengganti bila sumbernya gagal.
pub(crate) struct Reading {
    pub(crate) report: SalesReport,
    pub(crate) snapshot: Option<Snapshot>,
    pub(crate) failed: bool,
}

pub struct Snapshots {
    directory: PathBuf,
}

/// Menulis berkas utuh atau tidak sama sekali.
pub(crate) fn write_json(directory: &Path, name: &str, value: &impl Serialize) -> Result<()> {
    write_bytes(directory, name, &serde_json::to_vec(value)?)
}

pub(crate) fn write_bytes(directory: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    temporary.persist(directory.join(name))?;
    Ok(())
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    serde_json::from_reader(std::io::BufReader::new(File::open(path)?)).context("Snapshot tersimpan tidak valid.")
}

impl Snapshot {
    /// Pemuatan berikutnya belum terlihat padahal jedanya sudah lewat, dihitung saat pemeriksaan.
    pub(crate) fn late(&self) -> bool {
        (self.checked_at - self.loaded_at).num_hours() >= LATE_HOURS
    }

    fn same_figures(&self, days: &BTreeMap<NaiveDate, Produced>) -> bool {
        self.days.len() == days.len()
            && self.days.iter().zip(days).all(|((date, old), (other, new))| {
                date == other && old.metrics == new.metrics && old.complete == new.complete
                    // Kanal kosong berarti kedua view sedang berbeda pemuatan. Rincian lama masih cocok
                    // dengan total yang sama.
                    && (new.channels.is_none() || old.channels == new.channels)
            })
    }
}

impl Snapshots {
    pub fn new(tasks: &Path) -> Self {
        Self { directory: tasks.join("snapshots") }
    }

    fn folder(&self, property: Property) -> PathBuf {
        let name = property.label().trim_start_matches("GRÜN ").to_lowercase();
        self.directory.join(PICK_UP).join(name)
    }

    /// Snapshot tanggal ini, atau tanggal sebelumnya yang terdekat.
    fn latest(&self, property: Property, date: NaiveDate) -> Option<Snapshot> {
        let folder = self.folder(property);
        let day = fs::read_dir(&folder)
            .ok()?
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.strip_suffix(".json")?.parse::<NaiveDate>().ok())
            .filter(|day| *day <= date)
            .max()?;
        read_json(&folder.join(format!("{day}.json")))
            .inspect_err(|error| eprintln!("Snapshot {PICK_UP} {day}: {error:#}"))
            .ok()
    }

    /// Produksi satu tanggal dari snapshot tersimpan dan apakah sumbernya sintetis, untuk rekonsiliasi.
    pub(crate) fn stored_day(&self, property: Property, date: NaiveDate) -> Option<(Produced, bool)> {
        let mut snapshot = self.latest(property, date)?;
        Some((snapshot.days.remove(&date)?, snapshot.synthetic))
    }

    fn save(&self, property: Property, snapshot: &Snapshot) -> Result<()> {
        let folder = self.folder(property);
        fs::create_dir_all(&folder)?;
        write_json(&folder, &format!("{}.json", snapshot.business_date), snapshot)
    }

    /// Membaca Pick Up satu tanggal booking dan menyimpannya. Panggil dengan kunci briefing terpasang.
    pub(crate) fn pick_up(
        &self,
        source: &SalesSource,
        property: Property,
        date: NaiveDate,
        now: DateTime<FixedOffset>,
    ) -> Result<Reading> {
        let range = DateRange::day(date);
        let fetched = sales_blocks::fetch(source, property, range, now)
            .inspect_err(|error| eprintln!("{error}"));
        self.record(property, date, now, source.synthetic(), fetched)
    }

    fn record(
        &self,
        property: Property,
        date: NaiveDate,
        now: DateTime<FixedOffset>,
        synthetic: bool,
        fetched: Result<Option<BTreeMap<NaiveDate, Produced>>>,
    ) -> Result<Reading> {
        let render = |date, days, failed| sales_blocks::rebuild(property, DateRange::day(date), days, now, synthetic, failed);
        // Angka contoh tidak pernah menggantikan sumber live, dan sebaliknya.
        let last = self.latest(property, date).filter(|last| last.synthetic == synthetic);
        let (days, broken) = match fetched {
            // Di luar cakupan: sumber tidak dipanggil dan snapshot tidak dipakai.
            Ok(None) => return Ok(Reading { report: render(date, None, false), snapshot: None, failed: false }),
            Ok(Some(days)) => (days, false),
            Err(_) => (BTreeMap::new(), true),
        };
        let row = days.get(&date);
        let Some(loaded_at) = row.filter(|row| !row.channels_failed).map(|row| row.loaded.with_timezone(&WITA)) else {
            let Some(mut last) = last else {
                let failed = broken || row.is_some();
                let days = (!broken).then_some(days);
                return Ok(Reading { report: render(date, days, broken), snapshot: None, failed });
            };
            (last.checked_at, last.failed_at) = (now, Some(now));
            self.save(property, &last)?;
            let report = render(last.business_date, Some(last.days.clone()), false).with_snapshot(last.version);
            return Ok(Reading { report, snapshot: Some(last), failed: true });
        };
        let mut snapshot = last.filter(|last| last.business_date == date).unwrap_or_else(|| Snapshot {
            report: PICK_UP.into(),
            property: property.label().into(),
            business_date: date,
            version: 0,
            loaded_at,
            checked_at: now,
            failed_at: None,
            synthetic,
            days: BTreeMap::new(),
            loads: Vec::new(),
        });
        if snapshot.same_figures(&days) {
            for (date, day) in &days {
                snapshot.days.get_mut(date).expect("tanggalnya sama").loaded = day.loaded;
            }
        } else {
            snapshot.version += 1;
            snapshot.days = days;
        }
        (snapshot.loaded_at, snapshot.checked_at, snapshot.failed_at) = (loaded_at, now, None);
        let load = Load { loaded_at, version: snapshot.version };
        if snapshot.loads.last() != Some(&load) {
            snapshot.loads.push(load);
            let extra = snapshot.loads.len().saturating_sub(LOADS_KEPT);
            snapshot.loads.drain(..extra);
        }
        self.save(property, &snapshot)?;
        let report = render(date, Some(snapshot.days.clone()), false).with_snapshot(snapshot.version);
        Ok(Reading { report, snapshot: Some(snapshot), failed: false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&WITA)
    }

    fn read(loaded: &str, metrics: [u64; 3], channels: bool) -> Result<Option<BTreeMap<NaiveDate, Produced>>> {
        let loaded = at(loaded);
        let day = Produced {
            metrics,
            loaded,
            complete: false,
            channels: channels.then(|| vec![(Some("OTA".into()), metrics)]),
            channels_failed: false,
        };
        Ok(Some(BTreeMap::from([("2026-12-22".parse().unwrap(), day)])))
    }

    fn nights(reading: &Reading) -> u64 {
        reading.report.figures().unwrap().1
    }

    #[test]
    fn one_file_per_date_and_a_new_version_only_for_corrected_figures() {
        let directory = tempfile::tempdir().unwrap();
        let store = Snapshots::new(directory.path());
        let date = "2026-12-22".parse().unwrap();
        let record = |now: &str, fetched| store.record(Property::Uluwatu, date, at(now), false, fetched).unwrap();
        let version = |reading: &Reading| reading.snapshot.as_ref().unwrap().version;

        let first = "2026-12-30T07:57:00+08:00";
        for now in ["2026-12-30T08:05:00+08:00", "2026-12-30T08:06:00+08:00"] {
            assert_eq!(version(&record(now, read(first, [12, 31, 900], true))), 1);
        }
        // Pemuatan baru tanpa koreksi, termasuk saat view kanal belum menyusul.
        let second = "2026-12-30T12:57:00+08:00";
        let same = record("2026-12-30T13:05:00+08:00", read(second, [12, 31, 900], false));
        assert_eq!((version(&same), same.report.channel_rows().count()), (1, 1));
        assert_eq!(same.snapshot.as_ref().unwrap().loaded_at, at(second));
        assert!(!same.snapshot.unwrap().late());

        let third = "2026-12-30T18:57:00+08:00";
        let corrected = record("2026-12-30T19:05:00+08:00", read(third, [11, 29, 850], true));
        assert_eq!((version(&corrected), nights(&corrected)), (2, 29));
        let file = directory.path().join("snapshots/pick-up/uluwatu/2026-12-22.json");
        let saved: Snapshot = read_json(&file).unwrap();
        assert_eq!(saved.loads.iter().map(|load| load.version).collect::<Vec<_>>(), [1, 1, 2]);
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
        let text = fs::read_to_string(&file).unwrap();
        for personal in ["guest", "name", "email", "phone", "reservation_number"] {
            assert!(!text.contains(personal), "{personal}");
        }

        // Gagal, atau baris hilang: angka dan tanggal terakhir tetap ada, statusnya tercatat.
        for broken in [Err(anyhow::anyhow!("putus")), Ok(Some(BTreeMap::new()))] {
            let kept = record("2026-12-31T09:30:00+08:00", broken);
            assert_eq!((kept.failed, version(&kept), nights(&kept)), (true, 2, 29));
            let snapshot = kept.snapshot.unwrap();
            assert!(snapshot.late() && snapshot.failed_at.is_some() && snapshot.loaded_at == at(third));
        }
        assert!(record("2026-12-31T09:31:00+08:00", Ok(None)).snapshot.is_none(), "di luar cakupan tidak memakai snapshot");
    }

    #[test]
    fn a_failure_on_a_new_date_falls_back_without_mixing_sources() {
        let directory = tempfile::tempdir().unwrap();
        let store = Snapshots::new(directory.path());
        let now = at("2026-12-23T08:05:00+08:00");
        let failed = || Err(anyhow::anyhow!("putus"));
        let next = "2026-12-23".parse().unwrap();
        let empty = store.record(Property::Uluwatu, next, now, false, failed()).unwrap();
        assert!(empty.failed && empty.snapshot.is_none() && empty.report.figures().is_none());
        store.record(Property::Uluwatu, "2026-12-22".parse().unwrap(), now, false, read("2026-12-23T07:57:00+08:00", [12, 31, 900], true)).unwrap();
        let kept = store.record(Property::Uluwatu, next, now, false, failed()).unwrap();
        assert_eq!((kept.report.business_date().to_string().as_str(), nights(&kept)), ("2026-12-22", 31));
        for (property, synthetic) in [(Property::Canggu, false), (Property::Uluwatu, true)] {
            assert!(store.record(property, next, now, synthetic, failed()).unwrap().snapshot.is_none());
        }
    }
}
