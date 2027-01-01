//! Perbandingan Pick Up VHP langsung dengan snapshot Supabase untuk tanggal yang sama. Keduanya hanya
//! dibandingkan, tidak pernah dijumlahkan, dan hasilnya tidak mengganti sumber resmi.

use super::{Account, Endpoint, aggregate::{Figures, Totals}, pull::stored};
use crate::{sales_production::WITA, sales_scope::Property, snapshots::Snapshots, supabase_sales::Produced};
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, FixedOffset, NaiveDate};
use std::{collections::{BTreeMap, BTreeSet}, env, fmt::Write, path::{Path, PathBuf}};

const METRICS: [&str; 3] = ["Booking", "Room nights", "Revenue"];

pub(super) fn run(data: &Path, date: NaiveDate, now: DateTime<FixedOffset>) -> Result<String> {
    check(data, date, now).map(|(_, text)| text)
}

/// Apakah kedua sumber sama untuk tanggal itu, beserta rinciannya. Gagal bila salah satunya belum ada.
pub(super) fn check(data: &Path, date: NaiveDate, now: DateTime<FixedOffset>) -> Result<(bool, String)> {
    let vhp = stored(data, Account::Uluwatu, Endpoint::Reservations, date)?.context("Belum ada tarikan rsvList Uluwatu untuk tanggal ini.")?;
    let tasks = env::var_os("TASK_DATA_DIR").map(PathBuf::from).context("TASK_DATA_DIR belum diatur.")?;
    let (supabase, synthetic) = Snapshots::new(&tasks).stored_day(Property::Uluwatu, date).context("Belum ada snapshot Supabase untuk tanggal ini.")?;
    ensure!(vhp.synthetic == synthetic, "Satu sumber sintetis dan satu lagi asli, jadi tidak dibandingkan.");
    let Figures::PickUp { totals, channels, statuses, last_modified, .. } = &vhp.figures else {
        bail!("rsvList terbukti memakai tanggal inap, jadi tidak setara dengan Pick Up Supabase.");
    };
    let mut out = format!("Pick Up GRÜN Uluwatu, tanggal booking {date}{}\nVHP dibaca {}, Supabase dimuat {} ({}).\n",
        if synthetic { " (SINTETIS)" } else { "" }, vhp.checked_at.format("%d-%m-%Y %H:%M WITA"),
        supabase.loaded.with_timezone(&WITA).format("%d-%m-%Y %H:%M WITA"), if supabase.complete { "lengkap" } else { "ditandai belum lengkap" });
    let same = compare(&mut out, *totals, channels, &supabase);
    writeln!(out, "Semua status di VHP: {}", statuses.iter().map(|(status, [bookings, nights, _])| format!("{status}: {bookings} booking/{nights} malam")).collect::<Vec<_>>().join(", ")).unwrap();
    if last_modified.is_some_and(|day| day >= supabase.loaded.with_timezone(&WITA).date_naive()) {
        out += "Ada reservasi yang diubah pada atau sesudah hari pemuatan Supabase, jadi selisih dapat berasal dari perubahan itu.\n";
    }
    writeln!(out, "VHP tidak menyebut mata uang; revenue dibandingkan seolah keduanya IDR.\nHasil: {}. Sumber resmi tetap Supabase. Diperiksa {}.",
        if same { "cocok untuk tanggal ini" } else { "BERBEDA" }, now.format("%d-%m-%Y %H:%M WITA")).unwrap();
    Ok((same, out))
}

fn compare(out: &mut String, totals: Totals, channels: &BTreeMap<String, Totals>, supabase: &Produced) -> bool {
    let other = supabase.metrics.map(|value| value as i64);
    for ((name, vhp), supabase) in METRICS.iter().zip(totals).zip(other) {
        writeln!(out, "{name}: VHP {vhp}, Supabase {supabase}, selisih {:+}", vhp - supabase).unwrap();
    }
    let Some(rows) = &supabase.channels else {
        out.push_str("Kanal: rincian Supabase tidak tersedia, jadi belum dibandingkan.\n");
        return false;
    };
    // Supabase menulis nama kanal dengan huruf besar, VHP tidak: `RSV BY WHATSAPP` dan `RSV by Whatsapp`.
    let merge = |rows: &mut dyn Iterator<Item = (&str, Totals)>| {
        let mut found: BTreeMap<String, Totals> = BTreeMap::new();
        for (name, metrics) in rows {
            let total = found.entry(name.trim().to_uppercase()).or_default();
            *total = std::array::from_fn(|index| total[index] + metrics[index]);
        }
        found
    };
    let channels = merge(&mut channels.iter().map(|(name, totals)| (name.as_str(), *totals)));
    let theirs = merge(&mut rows.iter().map(|(name, metrics)| {
        (name.as_deref().filter(|name| !name.trim().is_empty()).unwrap_or("Other"), metrics.map(|value| value as i64))
    }));
    let names: BTreeSet<_> = channels.keys().chain(theirs.keys()).collect();
    let different: Vec<_> = names.into_iter().filter(|name| channels.get(*name) != theirs.get(*name)).collect();
    for name in &different {
        let show = |found: Option<&Totals>| found.map_or("tidak ada".into(), |[bookings, nights, revenue]| format!("{bookings}/{nights}/{revenue}"));
        writeln!(out, "Kanal {name}: VHP {}, Supabase {}", show(channels.get(*name)), show(theirs.get(*name))).unwrap();
    }
    if different.is_empty() {
        writeln!(out, "Kanal: {} kanal sama.", channels.len()).unwrap();
    }
    totals == other && different.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_match_needs_totals_and_channels() {
        let supabase = |metrics, channels| Produced { metrics, channels, loaded: DateTime::parse_from_rfc3339("2026-12-22T18:57:00+08:00").unwrap(), complete: true, channels_failed: false };
        let ours = BTreeMap::from([("OTA".to_owned(), [2, 5, 900]), ("Other".to_owned(), [1, 1, 100])]);
        let rows = |ota: [u64; 3]| Some(vec![(Some("ota ".to_owned()), ota), (None, [1, 1, 100])]);
        let check = |supabase: Produced| {
            let mut out = String::new();
            (compare(&mut out, [3, 6, 1000], &ours, &supabase), out)
        };
        assert!(check(supabase([3, 6, 1000], rows([2, 5, 900]))).0);
        let (same, out) = check(supabase([3, 7, 1000], rows([2, 6, 900])));
        assert!(!same && out.contains("Room nights: VHP 6, Supabase 7, selisih -1") && out.contains("Kanal OTA: VHP 2/5/900, Supabase 2/6/900"), "{out}");
        assert!(!check(supabase([3, 6, 1000], None)).0, "tanpa kanal belum dapat disebut cocok");
    }
}
