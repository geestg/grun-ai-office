//! Penarikan terjadwal. Request hanya dikirim bila dua keputusan tercatat: G2 (biaya dan batas request) dan G3
//! (penerimaan rekonsiliasi). Sebelum itu setiap putaran hanya menghitung rencananya: tanpa login dan tanpa request.
//! Setelah keduanya ada, cakupannya naik per tahap, dan setiap putaran diakhiri perbandingan dengan Supabase.

use super::{Account, Endpoint, Login, Settings, client::{self, DAILY_LIMIT}, profile, pull, reconcile, session::Sessions};
use crate::snapshots::write_json;
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, Days, FixedOffset, NaiveDate};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fmt::Write, fs, path::Path};

const PERMITS: &str = "vhp-izin.json";
const ATTEMPTS: usize = 3;
/// Tanggal yang dibandingkan dengan Supabase setelah satu putaran.
const COMPARED_DAYS: u64 = 14;

/// Keputusan yang dicatat manager lewat scripts/vhp.py --izinkan, beserta rujukannya.
#[derive(Deserialize)]
struct Grant {
    tanggal: NaiveDate,
    rujukan: String,
    request_per_hari: Option<u32>,
}

#[derive(Default, Deserialize)]
struct Permits {
    #[serde(rename = "G2")]
    cost: Option<Grant>,
    #[serde(rename = "G3")]
    accepted: Option<Grant>,
    #[serde(default)]
    tahap: u8,
}

/// Apa yang boleh ditarik dalam satu putaran.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Scope {
    stage: u8,
    pub(super) limit: u32,
}

impl Scope {
    /// Perintah manual `--vhp-sync`.
    pub(super) const ALL: Self = Self { stage: 3, limit: DAILY_LIMIT };

    pub(super) fn covers(self, account: Account, endpoint: Endpoint) -> bool {
        stage(account, endpoint) <= self.stage
    }
}

/// Mulai dari satu akun dan satu laporan, lalu akun kedua, lalu laporan kamar.
fn stage(account: Account, endpoint: Endpoint) -> u8 {
    match (endpoint, account) {
        (Endpoint::Reservations, Account::Uluwatu) => 1,
        (Endpoint::Reservations, Account::Collective) => 2,
        _ => 3,
    }
}

impl Permits {
    /// Berkas yang tidak terbaca bukan izin, dan bukan pula alasan untuk menganggapnya kosong.
    fn read(folder: &Path) -> Result<Self> {
        match fs::read(folder.join(PERMITS)) {
            Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("{PERMITS} rusak. Tidak ada request yang dikirim.")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error).with_context(|| format!("{PERMITS} tidak dapat dibuka. Tidak ada request yang dikirim.")),
        }
    }

    /// Cakupan yang berlaku, atau keputusan yang masih ditunggu.
    fn scope(&self, today: NaiveDate) -> Result<Scope, Vec<&'static str>> {
        let valid = |grant: &Option<Grant>| grant.as_ref().is_some_and(|grant| grant.tanggal <= today && !grant.rujukan.trim().is_empty());
        let limit = self.cost.as_ref().and_then(|grant| grant.request_per_hari).filter(|limit| *limit > 0);
        let waiting: Vec<_> = [
            (valid(&self.cost) && limit.is_some(), "G2: biaya dan batas request"),
            (valid(&self.accepted), "G3: penerimaan rekonsiliasi"),
        ].into_iter().filter_map(|(done, name)| (!done).then_some(name)).collect();
        match limit {
            Some(limit) if waiting.is_empty() => Ok(Scope { stage: self.tahap.clamp(1, 3), limit: limit.min(DAILY_LIMIT) }),
            _ => Err(waiting),
        }
    }
}

/// Keadaan izin untuk status.
pub(super) fn describe(folder: &Path, today: NaiveDate) -> String {
    match Permits::read(folder).map(|permits| permits.scope(today)) {
        Ok(Ok(scope)) => format!("Penarikan terjadwal: aktif, tahap {} dari 3, paling banyak {} request per akun per hari.\n", scope.stage, scope.limit),
        Ok(Err(waiting)) => format!("Penarikan terjadwal: dry-run. Menunggu {}.\n", waiting.join(" dan ")),
        Err(error) => format!("Penarikan terjadwal: berhenti. {error:#}\n"),
    }
}

/// Satu putaran penjadwal. `dry` memaksa rencana saja, walaupun izinnya lengkap.
pub(super) fn run(settings: &Settings, dry: bool, now: DateTime<FixedOffset>) -> Result<String> {
    let folder = settings.file.parent().expect("jalur absolut");
    let today = now.date_naive();
    let gate = Permits::read(folder)?.scope(today);
    let active = !dry && gate.is_ok();
    let waiting = gate.as_ref().err().cloned().unwrap_or_default();
    fs::create_dir_all(&settings.data)?;
    let (mut out, accounts) = plan(settings, gate.as_ref().copied().unwrap_or(Scope::ALL), now)?;
    let mode = if active { "aktif" } else { "dry-run" };
    write_json(&settings.data, "rencana.json", &json!({"waktu": now, "mode": mode, "menunggu": waiting, "akun": accounts}))?;
    client::audit(&settings.data, json!({"waktu": now, "peristiwa": "putaran", "mode": mode, "menunggu": waiting}));
    if !active {
        let reason = if waiting.is_empty() { String::new() } else { format!(" Menunggu {}.", waiting.join(" dan ")) };
        return Ok(format!("Rencana VHP {}. Dry-run: tidak ada login atau request.{reason}\n{out}", now.format("%d-%m-%Y %H:%M WITA")));
    }
    out = pull::sync(settings, gate.expect("aktif berarti izinnya lengkap"), now)?;
    out += &compare(settings, today, now);
    Ok(out)
}

/// Tanggal yang punya kedua sumber. Selisih dicatat, bukan ditutup.
fn compare(settings: &Settings, today: NaiveDate, now: DateTime<FixedOffset>) -> String {
    let (mut same, mut different, mut alone) = (0, Vec::new(), 0);
    for date in (1..=COMPARED_DAYS).filter_map(|back| today.checked_sub_days(Days::new(back))) {
        match reconcile::check(&settings.data, date, now) {
            Ok((true, _)) => same += 1,
            Ok((false, _)) => different.push(date.to_string()),
            Err(_) => alone += 1,
        }
    }
    client::audit(&settings.data, json!({"waktu": now, "peristiwa": "rekonsiliasi", "cocok": same, "berbeda": different, "tanpa_pembanding": alone}));
    let detail = if different.is_empty() { String::new() } else { format!(" ({})", different.join(", ")) };
    format!("Rekonsiliasi Uluwatu {COMPARED_DAYS} hari: {same} cocok, {} berbeda{detail}, {alone} belum punya pembanding. Sumber resmi tetap Supabase.\n", different.len())
}

/// Rencana, perkiraan request, dan kesegaran tiap akun, dihitung dari simpanan saja.
fn plan(settings: &Settings, scope: Scope, now: DateTime<FixedOffset>) -> Result<(String, Value)> {
    let values = profile(&settings.file)?;
    let folder = settings.file.parent().expect("jalur absolut");
    let today = now.date_naive();
    let (mut out, mut accounts) = (String::new(), json!({}));
    for account in Account::ALL {
        let login = match Login::load(account, &values) {
            Ok(Some(login)) => login,
            _ => {
                writeln!(out, "{}: kredensial belum lengkap, dilewati.", account.id()).unwrap();
                continue;
            }
        };
        let due = pull::due(&settings.data, account, scope, now);
        let login_needed = !due.is_empty() && !Sessions::new(folder.to_owned(), account).ready(&login, now.to_utc());
        let least = due.len() + usize::from(login_needed);
        // Setiap request dan satu login ulang dapat dicoba sampai tiga kali.
        let most = if due.is_empty() { 0 } else { (due.len() + 1) * ATTEMPTS };
        let used = client::used(&settings.data, account, today);
        let month = client::used_since(&settings.data, account, today.with_day(1).expect("setiap bulan punya tanggal 1"));
        writeln!(out, "{}: {least} request, paling banyak {most} bila server terganggu. Terpakai hari ini {used} dari {}, bulan ini {month}.", account.id(), scope.limit).unwrap();
        for (endpoint, start, end) in &due {
            writeln!(out, "  {} {start} sampai {end}, tahap {}", endpoint.id(), stage(account, *endpoint)).unwrap();
        }
        accounts[account.id()] = json!({
            "rencana": due.iter().map(|(endpoint, start, end)| json!({"endpoint": endpoint.id(), "mulai": start, "akhir": end, "tahap": stage(account, *endpoint)})).collect::<Vec<_>>(),
            "perkiraan_request": [least, most], "batas_harian": scope.limit, "terpakai_hari_ini": used, "terpakai_bulan_ini": month,
            "kesegaran": pull::freshness(&settings.data, account, now),
        });
    }
    ensure!(accounts.as_object().is_some_and(|found| !found.is_empty()), "Belum ada akun VHP yang kredensialnya lengkap.");
    Ok((out, accounts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_need_both_recorded_decisions() {
        let today: NaiveDate = "2027-01-05".parse().unwrap();
        let scope = |value: Value| serde_json::from_value::<Permits>(value).unwrap().scope(today);
        let g2 = json!({"tanggal": "2027-01-04", "rujukan": "Balasan penyedia", "request_per_hari": 12});
        let g3 = json!({"tanggal": "2027-01-05", "rujukan": "Balasan Revenue"});
        assert_eq!(scope(json!({"G2": g2, "G3": g3})), Ok(Scope { stage: 1, limit: 12 }));
        assert_eq!(scope(json!({"G2": g2, "G3": g3, "tahap": 9})).unwrap().stage, 3);
        assert_eq!(scope(json!({})).unwrap_err().len(), 2);
        for (name, value) in [
            ("tanpa batas", json!({"G2": {"tanggal": "2027-01-04", "rujukan": "x"}, "G3": g3})),
            ("batas nol", json!({"G2": {"tanggal": "2027-01-04", "rujukan": "x", "request_per_hari": 0}, "G3": g3})),
            ("tanpa rujukan", json!({"G2": g2, "G3": {"tanggal": "2027-01-05", "rujukan": " "}})),
            ("tanggal besok", json!({"G2": g2, "G3": {"tanggal": "2027-01-06", "rujukan": "x"}})),
            ("G3 kosong", json!({"G2": g2, "tahap": 3})),
        ] {
            assert_eq!(scope(value).unwrap_err().len(), 1, "{name}");
        }
        // Batas yang lebih longgar dari penyedia tidak melonggarkan batas aplikasi.
        let loose = json!({"tanggal": "2027-01-04", "rujukan": "x", "request_per_hari": 5000});
        assert_eq!(scope(json!({"G2": loose, "G3": g3})).unwrap().limit, DAILY_LIMIT);
    }

    #[test]
    fn a_broken_permit_file_is_never_a_permit() {
        let folder = tempfile::tempdir().unwrap();
        assert!(Permits::read(folder.path()).unwrap().scope("2027-01-05".parse().unwrap()).is_err());
        fs::write(folder.path().join(PERMITS), "{\"G2\":").unwrap();
        assert!(Permits::read(folder.path()).is_err());
    }

    #[test]
    fn stages_widen_one_step_at_a_time() {
        let covered = |stage| Account::ALL.into_iter().flat_map(|account| Endpoint::ALL.into_iter().map(move |endpoint| (account, endpoint)))
            .filter(|(account, endpoint)| Scope { stage, limit: 1 }.covers(*account, *endpoint)).count();
        assert_eq!([covered(1), covered(2), covered(3)], [1, 2, 8]);
    }
}
