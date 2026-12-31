//! Penarikan ke agregat harian: satu berkas per akun, endpoint, dan tanggal. Berkas itu sekaligus checkpoint.
//! Versi naik hanya bila angkanya berubah, dan kegagalan tidak pernah mengganti angka terakhir yang sah.
//! Tidak ada bagian di sini yang menerbitkan atau membaca briefing.

use super::{Account, Endpoint, Login, Settings, aggregate::{self, Basis, Figures, Reservations, Totals}, client::Client, probe, profile};
use crate::snapshots::write_json;
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Days, FixedOffset, NaiveDate};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fmt::Write, fs::{self, File, OpenOptions}, path::Path};

/// API tidak punya filter waktu perubahan, jadi penarikan memakai rentang pendek yang diulang.
pub(super) const CHUNK_DAYS: i64 = 7;
/// Booking yang diubah atau dibatalkan sesudah hari pembuatannya baru terlihat pada tarikan ulang.
const CREATED_BACK: u64 = 2;
const NIGHTS_AHEAD: u64 = 6;
/// Tanggal yang baru diperiksa tidak diminta lagi, jadi job yang terputus melanjutkan sisanya saja.
const FRESH_HOURS: i64 = 4;

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Stored {
    pub(super) version: u32,
    /// Saat angka versi ini pertama kali terbaca.
    pub(super) loaded_at: DateTime<FixedOffset>,
    pub(super) checked_at: DateTime<FixedOffset>,
    pub(super) failed_at: Option<DateTime<FixedOffset>>,
    /// Hari yang masih berjalan belum lengkap.
    pub(super) complete: bool,
    pub(super) synthetic: bool,
    pub(super) figures: Figures,
    /// Angka yang sama per properti. Kosong bila propertinya tidak dapat dipastikan.
    #[serde(default)]
    pub(super) properties: BTreeMap<String, Figures>,
    /// Perubahan angka terakhir antara dua pembacaan nyata.
    #[serde(default)]
    pub(super) changed: Option<Change>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Change {
    pub(super) at: DateTime<FixedOffset>,
    /// Booking, room nights, dan revenue sebelum dan sesudahnya, hanya untuk properti yang berubah.
    pub(super) totals: BTreeMap<String, [Totals; 2]>,
}

impl Change {
    fn between(old: &BTreeMap<String, Figures>, new: &BTreeMap<String, Figures>, at: DateTime<FixedOffset>) -> Option<Self> {
        const NONE: Totals = [0; 3];
        let totals = |figures: Option<&Figures>| match figures {
            Some(Figures::PickUp { totals, .. }) => *totals,
            _ => NONE,
        };
        // Simpanan tanpa rincian properti bukan titik awal yang dapat dibandingkan.
        let names = old.keys().chain(new.keys()).filter(|_| !old.is_empty() && !new.is_empty());
        let totals: BTreeMap<_, _> = names.map(|name| (name.clone(), [totals(old.get(name)), totals(new.get(name))])).filter(|(_, [old, new])| old != new).collect();
        (!totals.is_empty()).then_some(Self { at, totals })
    }
}

/// `None` hanya bila berkasnya memang belum ada. Berkas yang rusak adalah kegagalan, bukan awal yang baru.
pub(super) fn stored(data: &Path, account: Account, endpoint: Endpoint, date: NaiveDate) -> Result<Option<Stored>> {
    let path = data.join(account.id()).join(endpoint.id()).join(format!("{date}.json"));
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some)
            .with_context(|| format!("Simpanan VHP {} {} {date} rusak. Tidak ditimpa.", account.id(), endpoint.id())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("Simpanan VHP tidak dapat dibuka."),
    }
}

/// Satu penarikan pada satu waktu untuk kedua akun.
pub(super) fn exclusive(data: &Path) -> Result<File> {
    let lock = OpenOptions::new().create(true).truncate(false).write(true).open(data.join(".tarik.lock"))?;
    FileExt::try_lock_exclusive(&lock).ok().context("Penarikan VHP lain sedang berjalan. Tidak ada request yang dikirim.")?;
    Ok(lock)
}

fn days(start: NaiveDate, end: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    start.iter_days().take_while(move |date| *date <= end)
}

/// Menghitung dan menyimpan. Seluruh rentang lolos pemeriksaan dulu, baru ada berkas yang ditulis.
pub(super) fn keep(client: &Client, endpoint: Endpoint, start: NaiveDate, end: NaiveDate, rows: &[Value], basis: Option<Basis>, now: DateTime<FixedOffset>) -> Result<String> {
    let compute = |rows: &[Value]| -> Result<BTreeMap<NaiveDate, Figures>> { Ok(match endpoint {
        Endpoint::Reservations => {
            let list = Reservations::read(rows)?;
            let basis = basis.context("Dasar tanggal filter rsvList belum terbukti. Jalankan pilot lebih dulu.")?;
            ensure!(list.count(basis, start, end) == list.len(), "Sebagian baris rsvList tidak cocok dengan {}, padahal itu dasar filter yang terbukti di pilot.", basis.label());
            match basis {
                Basis::Creation => days(start, end).map(|date| (date, list.pick_up(date))).collect(),
                Basis::Stay => days(start, end).map(|date| (date, list.on_the_books(date))).collect(),
                // Daftar kedatangan tidak memuat tamu yang datang lebih awal, dan tidak lengkap per tanggal booking.
                Basis::Arrival => BTreeMap::new(),
            }
        }
        Endpoint::Inhouse => aggregate::in_house(rows, start, end)?,
        Endpoint::OutOfOrder => {
            let today = now.date_naive();
            ensure!(end >= today, "historyOOO hanya memuat kamar yang masih ditutup, jadi malam yang sudah lewat tidak dapat dihitung.");
            aggregate::out_of_order(rows, start.max(today), end)?
        }
        Endpoint::Journal => anyhow::bail!("foJournal hanya untuk pilot. Belum ada metrik yang memakainya, jadi tidak ditarik."),
    }) };
    let found = compute(rows)?;
    if found.is_empty() {
        return Ok("  Filter kedatangan tidak cukup untuk Pick Up maupun On the books, jadi tidak ada angka yang disimpan.\n".into());
    }
    // Daftar OOO memakai nama tipe kamar, bukan kodenya, jadi untuk Collective belum dapat dipisah.
    let split = if endpoint == Endpoint::OutOfOrder && client.account == Account::Collective { None } else { aggregate::split(client.account, rows) };
    let parts = split.iter().flatten().map(|(name, rows)| Ok((*name, compute(rows)?))).collect::<Result<BTreeMap<_, _>>>()?;
    // Tanpa satu baris pun, angka yang sudah ada lebih dipercaya daripada nol.
    let mut before = BTreeMap::new();
    for date in found.keys() {
        before.insert(*date, stored(&client.data, client.account, endpoint, *date)?);
    }
    let emptied = rows.is_empty() && before.values().flatten().any(|old| !old.figures.is_zero());
    ensure!(!emptied, "Respons kosong untuk tanggal yang sebelumnya berisi. Angka terakhir dipertahankan.");
    let folder = client.folder().join(endpoint.id());
    fs::create_dir_all(&folder)?;
    let mut out = String::new();
    if split.is_none() {
        out += "  Properti sebagian baris belum dapat dipastikan dari tipe kamarnya, jadi angkanya tidak dipisah per properti.\n";
    }
    for (date, figures) in found {
        let properties: BTreeMap<_, _> = parts.iter().filter_map(|(name, days)| Some((name.to_string(), days.get(&date)?.clone()))).collect();
        let old = before.remove(&date).flatten();
        let complete = date < now.date_naive();
        let same = old.as_ref().filter(|old| old.figures == figures && old.complete == complete && old.synthetic == client.synthetic()
            && (old.properties.is_empty() || old.properties == properties));
        let new = match same {
            Some(old) => Stored { checked_at: now, failed_at: None, properties, ..old.clone() },
            None => {
                let changed = old.as_ref().and_then(|old| Change::between(&old.properties, &properties, now).or_else(|| old.changed.clone()));
                Stored { version: old.as_ref().map_or(1, |old| old.version + 1), loaded_at: now, checked_at: now, failed_at: None, complete, synthetic: client.synthetic(), figures, properties, changed }
            }
        };
        write_json(&folder, &format!("{date}.json"), &new)?;
        writeln!(out, "  {date} v{}{}: {}{}", new.version, if same.is_some() { " (tidak berubah)" } else { "" }, new.figures.line(), if complete { "" } else { ", belum lengkap" }).unwrap();
    }
    Ok(out)
}

fn fetch(client: &Client, endpoint: Endpoint, start: NaiveDate, end: NaiveDate, now: DateTime<FixedOffset>) -> Result<String> {
    let proven = probe::pilot(&client.data, client.account).remove(endpoint.id())
        .with_context(|| format!("{} {} belum diuji. Jalankan pilot lebih dulu.", client.account.id(), endpoint.id()))?;
    ensure!(endpoint != Endpoint::Journal, "foJournal hanya untuk pilot. Belum ada metrik yang memakainya, jadi tidak ditarik.");
    ensure!(endpoint != Endpoint::Reservations || proven.basis.is_some(), "Dasar tanggal filter rsvList belum terbukti. Jalankan pilot lebih dulu.");
    client.rows(endpoint, start, end).and_then(|rows| keep(client, endpoint, start, end, &rows, proven.basis, now)).inspect_err(|_| {
        for date in days(start, end) {
            if let Ok(Some(old)) = stored(&client.data, client.account, endpoint, date) {
                let _ = write_json(&client.folder().join(endpoint.id()), &format!("{date}.json"), &Stored { failed_at: Some(now), ..old });
            }
        }
    })
}

pub(super) fn range(client: &Client, endpoint: Endpoint, start: NaiveDate, end: NaiveDate, now: DateTime<FixedOffset>) -> Result<String> {
    let _lock = exclusive(&client.data)?;
    Ok(format!("VHP {} {}\n{}", client.account.id(), endpoint.id(), fetch(client, endpoint, start, end, now)?))
}

/// Rentang rutin untuk endpoint yang sudah lolos pilot.
fn plan(pilot: &probe::Pilot, today: NaiveDate) -> Vec<(Endpoint, NaiveDate, NaiveDate)> {
    [Endpoint::Reservations, Endpoint::Inhouse, Endpoint::OutOfOrder].into_iter().filter_map(|endpoint| {
        let (start, end) = match (endpoint, pilot.get(endpoint.id())?.basis) {
            (Endpoint::Reservations, Some(Basis::Creation)) => (today - Days::new(CREATED_BACK), today),
            (Endpoint::Reservations, Some(Basis::Stay)) => (today, today + Days::new(NIGHTS_AHEAD)),
            (Endpoint::Reservations, _) => return None,
            (Endpoint::Inhouse, _) => (today - Days::new(1), today - Days::new(1)),
            _ => (today, today),
        };
        Some((endpoint, start, end))
    }).collect()
}

/// Satu putaran penjadwal. Aman diulang: tanggal yang baru diperiksa dilewati.
pub(super) fn sync(settings: &Settings, now: DateTime<FixedOffset>) -> Result<String> {
    fs::create_dir_all(&settings.data)?;
    let _lock = exclusive(&settings.data)?;
    let values = profile(&settings.file)?;
    let (mut out, mut failed) = (String::new(), 0);
    for account in Account::ALL {
        if !matches!(Login::load(account, &values), Ok(None)) {
            let plan = plan(&probe::pilot(&settings.data, account), now.date_naive());
            if plan.is_empty() {
                writeln!(out, "{}: belum ada endpoint yang lolos pilot, tidak ada request.", account.id()).unwrap();
                continue;
            }
            let due: Vec<_> = plan.into_iter().filter(|(endpoint, start, end)| !days(*start, *end).all(|date| {
                stored(&settings.data, account, *endpoint, date).ok().flatten().is_some_and(|old| old.failed_at.is_none() && (now - old.checked_at).num_hours() < FRESH_HOURS)
            })).collect();
            if due.is_empty() {
                writeln!(out, "{}: semua tanggal baru saja diperiksa, tidak ada request.", account.id()).unwrap();
                continue;
            }
            // Login diperiksa sekali. Bila ditolak, endpoint lain tidak mencoba password yang sama lagi.
            let client = match settings.client(account).and_then(|client| client.check(now).map(|_| client)) {
                Ok(client) => client,
                Err(error) => {
                    failed += 1;
                    writeln!(out, "{}: {error:#}", account.id()).unwrap();
                    continue;
                }
            };
            for (endpoint, start, end) in due {
                match fetch(&client, endpoint, start, end, now) {
                    Ok(text) => write!(out, "{} {}\n{text}", account.id(), endpoint.id()).unwrap(),
                    Err(error) => {
                        failed += 1;
                        writeln!(out, "{} {}: {error:#}", account.id(), endpoint.id()).unwrap();
                    }
                }
            }
        } else {
            writeln!(out, "{}: kredensial belum lengkap, dilewati.", account.id()).unwrap();
        }
    }
    if failed > 0 {
        print!("{out}");
        anyhow::bail!("{failed} penarikan VHP gagal. Angka terakhir yang sah dipertahankan.");
    }
    Ok(out)
}

/// Ringkasan simpanan per endpoint untuk status.
pub(super) fn describe(data: &Path, account: Account) -> String {
    let mut out = String::new();
    for (name, proven) in probe::pilot(data, account) {
        let latest = Endpoint::parse(&name).ok().and_then(|endpoint| {
            let day = fs::read_dir(data.join(account.id()).join(&name)).ok()?
                .filter_map(|entry| entry.ok()?.file_name().to_str()?.strip_suffix(".json")?.parse::<NaiveDate>().ok()).max()?;
            Some((day, stored(data, account, endpoint, day).ok()??))
        });
        write!(out, "  {name}: pilot {} ({} baris{})", proven.at.format("%d-%m-%Y"), proven.rows,
            proven.basis.map(|basis| format!(", filter {}", basis.label())).unwrap_or_default()).unwrap();
        if let Some((day, stored)) = latest {
            write!(out, ", terakhir {day} v{}, diperiksa {}{}", stored.version, stored.checked_at.format("%d-%m-%Y %H:%M WITA"),
                if stored.failed_at.is_some() { ", pembacaan terakhir gagal" } else { "" }).unwrap();
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_needs_two_comparable_readings() {
        let now = DateTime::parse_from_rfc3339("2026-12-31T12:30:00+08:00").unwrap();
        let day = |found: &[(&str, Totals)]| -> BTreeMap<String, Figures> {
            found.iter().map(|(name, totals)| (name.to_string(), Figures::PickUp { totals: *totals, channels: BTreeMap::new(), statuses: BTreeMap::new(),
                room_nights_by_type: BTreeMap::new(), complimentary_lines: 0, duplicates: 0, last_modified: None })).collect()
        };
        let old = day(&[("GRÜN Canggu", [2, 3, 100]), ("GRÜN Ubud", [1, 1, 50])]);
        let new = day(&[("GRÜN Canggu", [2, 3, 100]), ("Villa Canggu", [1, 1, 70])]);
        let change = Change::between(&old, &new, now).unwrap();
        assert_eq!(change.totals, BTreeMap::from([("GRÜN Ubud".into(), [[1, 1, 50], [0; 3]]), ("Villa Canggu".into(), [[0; 3], [1, 1, 70]])]));
        assert!(Change::between(&old, &old, now).is_none());
        assert!(Change::between(&day(&[]), &new, now).is_none(), "simpanan lama tanpa rincian properti");
    }
}
