//! Pilot satu endpoint: satu request kecil yang mencatat kolom yang benar-benar datang. Yang dicetak hanya nama
//! kolom, tipe, jumlah terisi, rentang tanggal, dan nilai kategori. Isi kolom lain tidak pernah dicetak.

use super::{Account, Endpoint, aggregate::{Basis, Reservations, day}, client::Client, pull};
use crate::snapshots::write_json;
use anyhow::Result;
use chrono::{DateTime, FixedOffset, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::{BTreeMap, BTreeSet}, fmt::Write, fs, path::Path};

pub(super) const MAX_DAYS: i64 = 3;

/// Kolom berisi kode, bukan data tamu. Hanya nilai yang muncul sedikitnya dua kali yang ditampilkan.
const CATEGORIES: [&str; 14] = ["reservation-status", "is-active", "complimentary", "room-qty", "room-type", "source-of-business", "source-of-booking",
    "market-segment", "segment", "roomtype", "ind", "rec-type", "Department", "Shift"];
const DATES: [&str; 13] = ["creation-date", "arrival-date", "departure-date", "modified-date", "inhouse-date", "arrival", "departure", "created",
    "from-date", "to-date", "sysdate", "Date", "SystemDate"];
/// Potongan nama yang menjawab pertanyaan pilot: properti, mata uang, jam, dan pembatalan.
const WANTED: [(&str, &[&str]); 4] = [
    ("identitas properti", &["hotel", "property", "branch", "outlet-name", "htl"]),
    ("mata uang", &["currency", "curr", "valuta"]),
    ("jam", &["time", "jam", "hour"]),
    ("pembatalan", &["cancel", "cxl"]),
];

/// Yang terbukti dari pilot satu endpoint. Penarikan hanya berjalan untuk endpoint yang tercatat di sini.
#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Proven {
    pub(super) at: DateTime<FixedOffset>,
    pub(super) rows: usize,
    pub(super) fields: Vec<String>,
    pub(super) basis: Option<Basis>,
}

pub(super) type Pilot = BTreeMap<String, Proven>;

pub(super) fn pilot(data: &Path, account: Account) -> Pilot {
    fs::read(data.join(account.id()).join("pilot.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "angka",
        Value::String(_) => "teks",
        Value::Array(_) => "daftar",
        Value::Object(_) => "objek",
    }
}

fn shown(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.trim().chars().take(40).collect()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn describe(rows: &[Value]) -> (Vec<String>, String) {
    let mut fields: BTreeMap<&str, (BTreeSet<&str>, Vec<&Value>)> = BTreeMap::new();
    for (name, value) in rows.iter().filter_map(Value::as_object).flatten() {
        let (kinds, filled) = fields.entry(name).or_default();
        kinds.insert(kind(value));
        if !value.is_null() && value.as_str().is_none_or(|text| !text.trim().is_empty()) {
            filled.push(value);
        }
    }
    let mut out = String::new();
    for (name, (kinds, filled)) in &fields {
        write!(out, "  {name}: {}, terisi {}/{}", kinds.iter().copied().collect::<Vec<_>>().join("/"), filled.len(), rows.len()).unwrap();
        if DATES.contains(name) {
            let days: Vec<_> = filled.iter().filter_map(|value| day(value)).collect();
            if let (Some(first), Some(last)) = (days.iter().min(), days.iter().max()) {
                write!(out, ", {first} sampai {last}").unwrap();
            }
        } else if CATEGORIES.contains(name) {
            let mut seen: BTreeMap<String, usize> = BTreeMap::new();
            for value in filled.iter().filter_map(|value| shown(value)) {
                *seen.entry(value).or_default() += 1;
            }
            let single = seen.values().filter(|count| **count == 1).count();
            let common: Vec<_> = seen.iter().filter(|(_, count)| **count > 1).map(|(value, count)| format!("{value}={count}")).collect();
            write!(out, ", [{}]{}", common.join(", "), if single > 0 { format!(" dan {single} nilai yang muncul sekali") } else { String::new() }).unwrap();
        }
        out.push('\n');
    }
    for (what, parts) in WANTED {
        let found: Vec<_> = fields.keys().filter(|name| parts.iter().any(|part| name.to_lowercase().contains(part))).copied().collect();
        writeln!(out, "  Kolom {what}: {}", if found.is_empty() { "tidak ada".into() } else { found.join(", ") }).unwrap();
    }
    (fields.keys().map(|name| name.to_string()).collect(), out)
}

pub(super) fn run(client: &Client, endpoint: Endpoint, start: NaiveDate, end: NaiveDate, now: DateTime<FixedOffset>) -> Result<String> {
    let _lock = pull::exclusive(&client.data)?;
    let rows = client.rows(endpoint, start, end)?;
    let mut out = format!("VHP {} {} {start} sampai {end}: {} baris\n", client.account.id(), endpoint.id(), rows.len());
    if rows.is_empty() {
        out += "Tidak ada baris, jadi kolomnya belum terbukti. Coba satu tanggal yang pasti berisi.\n";
        return Ok(out);
    }
    let (fields, text) = describe(&rows);
    out += &text;
    let mut pilot = pilot(&client.data, client.account);
    let earlier = pilot.get(endpoint.id()).and_then(|proven| proven.basis);
    let mut basis = None;
    // Kolom yang bentuknya di luar dugaan tidak menghilangkan inventaris dari request yang sudah dipakai.
    let list = (endpoint == Endpoint::Reservations).then(|| Reservations::read(&rows)).transpose();
    if let Ok(Some(found)) = &list {
        for item in [Basis::Creation, Basis::Arrival, Basis::Stay] {
            writeln!(out, "  Cocok dengan {}: {}/{}", item.label(), found.count(item, start, end), found.len()).unwrap();
        }
        basis = found.basis(start, end);
        out += &match (basis, earlier) {
            (Some(new), Some(old)) if new != old => format!("  Dasar filter berubah dari {} ke {}. Periksa sebelum menarik data.\n", old.label(), new.label()),
            (Some(new), _) => format!("  Dasar filter terbukti: {}.\n", new.label()),
            (None, Some(old)) => format!("  Tanggal ini tidak membuktikan dasar filter. Bukti sebelumnya tetap dipakai: {}.\n", old.label()),
            (None, None) => "  Dasar filter belum terbukti, jadi angkanya tidak disimpan. Coba tanggal lain.\n".into(),
        };
    }
    let basis = basis.or(earlier);
    pilot.insert(endpoint.id().into(), Proven { at: now, rows: rows.len(), fields, basis });
    write_json(&client.folder(), "pilot.json", &pilot)?;
    if let Err(error) = &list {
        writeln!(out, "  Angkanya belum dapat dihitung: {error:#}").unwrap();
        return Ok(out);
    }
    // Baris yang sudah ditarik langsung diagregasi, supaya tanggal yang sama tidak diminta dua kali.
    if endpoint != Endpoint::Journal && (endpoint != Endpoint::Reservations || basis.is_some()) {
        match pull::keep(client, endpoint, start, end, &rows, basis, now) {
            Ok(text) => out += &text,
            Err(error) => writeln!(out, "  Angkanya belum dapat disimpan: {error:#}").unwrap(),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_inventory_never_shows_guest_values() {
        let row = |number: i64, source: &str| json!({"reservation-number": number, "guest-name": "Budi Rahasia", "email-address": "budi@example.com",
            "phone-number": "0812", "voucher-number": "V-9", "creation-date": "2026-12-22", "source-of-business": source, "created-time": null});
        let (fields, out) = describe(&[row(778899, "OTA"), row(778900, "OTA"), row(778901, "Ibu Rahasia")]);
        for secret in ["Rahasia", "budi@", "0812", "V-9", "7788"] {
            assert!(!out.contains(secret), "{secret}\n{out}");
        }
        assert!(out.contains("[OTA=2] dan 1 nilai yang muncul sekali") && out.contains("creation-date: teks, terisi 3/3, 2026-12-22 sampai 2026-12-22"), "{out}");
        assert!(out.contains("Kolom jam: created-time") && out.contains("Kolom mata uang: tidak ada") && fields.len() == 8, "{out}");
    }
}
