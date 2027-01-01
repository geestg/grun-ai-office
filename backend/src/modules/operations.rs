//! Operations: Guest Happiness, kesiapan tim, dan kamar yang tidak dapat dijual. Guest Happiness hanya terbaca dari
//! laporan ruang sintetis sampai pemilik prosesnya memberi izin. Kamar out of order berasal dari agregat VHP tanpa data tamu.

use crate::{
    briefing::day,
    consent::Source,
    hermes::{OPERATIONS_UNAVAILABLE, Room},
    on_the_books::Forecast,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, span},
    sales_scope::Property,
    vhp::Direct,
};
use crate::sales_scope::DateRange;
use anyhow::{Context, Result};
use chrono::{DateTime, Days, FixedOffset, NaiveDate};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const PROPOSAL: &str = "Aturan prioritas dan ambang kesiapan masih usulan dan belum dikonfirmasi pemilik proses.";

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn text(value: &Value) -> &str {
    value.as_str().filter(|text| !text.is_empty()).unwrap_or("belum tersedia")
}

fn title(report: &Value, id: &Value) -> String {
    text(&report["sources"][text(id)]["title"]).replace(" (sintetis)", "")
}

/// Laporan ruang Operations yang sintetis, dengan aturan dan urutan prioritas yang sudah ada di sana.
pub(super) fn fixture() -> Result<Document> {
    let report = Room::Operations.chat_fixture().map_err(|status| anyhow::anyhow!("Laporan ruang Operations: {status}"))?;
    from_room(&report)
}

fn from_room(report: &Value) -> Result<Document> {
    let date: NaiveDate = report["business_date"].as_str().context("Tanggal bisnis Operations tidak ada.")?.parse()?;
    let mut out = Document::new(Kind::GuestHappiness, text(&report["property"]), "tanggal bisnis WITA", date, date);
    out.synthetic = report["synthetic"] == true;
    out.sources = vec![Source::Operations];
    let derived = &report["derived"];
    let cases: BTreeMap<_, _> = items(&report["cases"]).filter_map(|case| Some((case["id"].as_str()?, case))).collect();
    // Daftar kasus yang kosong hanya berarti nol bila sumbernya mengonfirmasi.
    let confirmed = !cases.is_empty() || derived["cases_confirmed_note"].is_string();
    let band = |name: &str, staying: bool| confirmed.then(|| cases.values().filter(|case| case["derived"]["band"] == name && (!staying || case["in_house"] == true)).count());
    let unhappy = band("unhappy", true);
    let ready = &derived["readiness"];
    out.kpis.push(Kpi { label: "Tamu in-house unhappy".into(), unit: Unit::Count, value: json!(unhappy) });
    for (label, key) in [("Tamu menginap", "in_house"), ("Kedatangan", "arrivals"), ("Keberangkatan", "departures")] {
        out.kpis.push(Kpi { label: label.into(), unit: Unit::Count, value: json!(ready[key].as_u64()) });
    }
    // Indikator dari sumber yang terlambat atau gagal dibaca tidak tampil sebagai angka hari ini.
    let indicator = |key: &str| Some(&derived["indicators"][key]).filter(|found| found["status"] == "terkini").and_then(|found| found["value"].as_f64());
    out.kpis.push(Kpi { label: "Tingkat ulasan".into(), unit: Unit::Percent, value: json!(indicator("review_rate")) });

    let scores = [("Unhappy", "unhappy"), ("Not sure", "not sure"), ("Happy", "happy")];
    out.sections.push(Section::new("Kepuasan tamu", Table::new(&[("Penilaian", Unit::Text), ("Kasus", Unit::Count), ("Masih menginap", Unit::Count)],
        scores.iter().map(|(label, name)| vec![json!(label), json!(band(name, false)), json!(band(name, true))]).collect()))
        .chart(ChartSpec::grouped("Kasus menurut penilaian tamu", "Berapa tamu yang belum puas, dan siapa yang masih menginap?", &[1, 2]).ordered()));
    let order: Vec<_> = items(&derived["priority"]).filter_map(|id| cases.get(id.as_str()?).copied()).collect();
    if !order.is_empty() {
        out.sections.push(Section::new("Urutan prioritas", Table::new(
            &[("Kasus", Unit::Text), ("Kategori", Unit::Text), ("Penilaian", Unit::Text), ("Status", Unit::Text), ("Ditangani", Unit::Text)],
            order.iter().map(|case| vec![case["id"].clone(), json!(text(&case["category"])), json!(text(&case["derived"]["band"])), json!(text(&case["derived"]["status"])), json!(text(&case["handled_by_role"]))]).collect(),
        )).note(PROPOSAL));
    }
    let goals: Vec<_> = [("Tingkat ulasan", "review_rate"), ("Belanja per tamu per hari", "spend_per_guest_day"), ("Makan per malam tamu", "meals_per_guest_night")].into_iter().filter_map(|(label, key)| {
        let (value, target) = (indicator(key)?, report["indicators"][key]["target"].as_f64().filter(|target| *target > 0.0)?);
        Some(vec![json!(label), json!(value / target * 100.0), json!(100.0), json!(value), json!(target)])
    }).collect();
    if !goals.is_empty() {
        out.sections.push(Section::new("Indikator terhadap target", Table::new(
            &[("Indikator", Unit::Text), ("Capaian", Unit::Percent), ("Target", Unit::Percent), ("Nilai", Unit::Decimal), ("Nilai target", Unit::Decimal)], goals.clone(),
        )).chart(ChartSpec::bullet("Capaian terhadap target", "Indikator mana yang belum mencapai target?", 1, 2)).note("Setiap nilai dibagi targetnya sendiri, jadi satuan yang berbeda dapat dibandingkan."));
    }
    let days: Vec<_> = items(&report["readiness"]["days"]).collect();
    if !days.is_empty() {
        let load = |entry: &Value, key: &str| entry["derived"][key].clone();
        out.sections.push(Section::new("Kesiapan tim", Table::new(
            &[("Tanggal", Unit::Text), ("Kamar per housekeeper", Unit::Decimal), ("Keberangkatan per front desk", Unit::Decimal), ("Tamu sarapan per server", Unit::Decimal), ("Kesiapan", Unit::Text)],
            days.iter().map(|entry| vec![entry["date"].clone(), load(entry, "housekeeping_per_stylist"), load(entry, "desk_per_agent"), load(entry, "breakfast_per_server"), json!(text(&entry["derived"]["level"]))]).collect(),
        )).chart(ChartSpec::grouped("Beban per petugas", "Hari mana yang timnya paling ketat?", &[1, 2, 3]).ordered()).note(PROPOSAL));
    }
    let left: Vec<_> = items(&report["checkouts"]).map(|entry| vec![json!(text(&entry["case_id"])), entry["departure"].clone(), json!(entry["checkout_score"].as_f64().map(|score| score.to_string()).unwrap_or_else(|| "belum tercatat".into())), json!(text(&entry["derived"]["followup_status"]))]).collect();
    if !left.is_empty() {
        out.sections.push(Section::new("Check-out dan follow-up", Table::new(&[("Kasus", Unit::Text), ("Keberangkatan", Unit::Text), ("Skor check-out", Unit::Text), ("Follow-up", Unit::Text)], left)));
    }
    let incidents = &derived["indicators"]["incidents_logged"]["value"];
    if incidents["count"].is_number() {
        out.sections.push(Section::new("Insiden", Table::new(&[("Ukuran", Unit::Text), ("Jumlah", Unit::Count)],
            vec![vec![json!("Insiden tercatat"), incidents["count"].clone()], vec![json!("Tanpa penyelesai"), incidents["without_solved_by"].clone()]])));
    }

    if let Some(first) = order.first() {
        out.findings.push(format!("Prioritas pertama {}: {}, {}.", text(&first["id"]), text(&first["category"]), text(&first["derived"]["status"])));
        out.recommendations.push(format!("Tangani {} lebih dulu dan catat penyelesainya.", text(&first["id"])));
    }
    if let Some(tight) = days.iter().find(|entry| entry["derived"]["level"] == "titik macet").or_else(|| days.iter().find(|entry| entry["derived"]["level"] == "ketat")) {
        let when = tight["date"].as_str().and_then(|date| date.parse().ok()).map_or_else(|| "Satu hari".into(), day);
        out.findings.push(format!("Kesiapan tim {when}: {}.", text(&tight["derived"]["level"])));
        out.recommendations.push(format!("Periksa jadwal petugas {when} sebelum tamu tiba."));
    }
    if let Some(open) = incidents["without_solved_by"].as_u64().filter(|open| *open > 0) {
        out.findings.push(format!("{open} insiden belum punya nama penyelesai."));
        out.recommendations.push("Lengkapi penyelesai pada insiden yang sudah ditangani.".into());
    }
    if out.findings.is_empty() {
        out.findings.push(derived["cases_confirmed_note"].as_str().unwrap_or("Tidak ada kasus terbuka di laporan ini.").to_owned());
    }
    if out.recommendations.is_empty() {
        out.recommendations.push("Tidak ada tindakan mendesak dari laporan yang terbaca.".into());
    }
    out.missing.push(Missing { title: "Aturan Operations".into(), reason: PROPOSAL.into() });
    for gap in items(&derived["gaps"]).filter_map(Value::as_str) {
        let (name, reason) = gap.split_once(": ").unwrap_or(("Perlu diperiksa", gap));
        let known = report["sources"][name].is_object().then(|| title(report, &json!(name)));
        out.missing.push(Missing { title: known.unwrap_or_else(|| name.into()), reason: format!("{}{}.", reason[..1].to_uppercase(), &reason[1..]) });
    }
    for clash in items(&report["conflicts"]) {
        let values: Vec<_> = items(&clash["values"]).map(|entry| format!("{} {}", title(report, &entry["source"]), entry["value"])).collect();
        out.missing.push(Missing { title: format!("Bertentangan: {}", text(&clash["subject"])), reason: values.join(", ") });
    }
    for source in report["sources"].as_object().into_iter().flatten().map(|(_, source)| source) {
        let fresh = source["derived"]["freshness"].as_str().or(source["read_status"].as_str()).unwrap_or("belum tersedia");
        out.origins.push(Origin {
            name: text(&source["title"]).into(), agent: "Operations Desk".into(), time: source["last_updated"].as_str().map(str::to_owned),
            status: if ["terkini", "ok"].contains(&fresh) { COMPLETE } else { PARTIAL }.into(), scope: "Laporan ruang Operations".into(),
        });
    }
    out.settle();
    Ok(out)
}

/// Kamar yang dipakai tamu pada tujuh malam terakhir yang sudah selesai. Hanya jumlah kamar, tanpa data tamu.
fn in_house(out: &mut Document, direct: &Direct, properties: &[Property], today: NaiveDate) {
    let range = DateRange { start: today - Days::new(7), end: today - Days::new(1) };
    let found: Vec<_> = properties.iter().map(|property| (property.label(), direct.nights(*property, range))).filter(|(_, nights)| !nights.is_empty()).collect();
    let Some(checked) = found.iter().flat_map(|(_, nights)| nights).map(|night| night.checked_at).min() else {
        out.missing.push(Missing { title: "Kamar in-house".into(), reason: "Daftar in-house VHP untuk tujuh malam terakhir belum ditarik.".into() });
        return;
    };
    let columns: Vec<_> = std::iter::once(("Malam", Unit::Text)).chain(found.iter().map(|(name, _)| (*name, Unit::Count))).collect();
    let rows: Vec<_> = range.dates().map(|date| std::iter::once(json!(date.to_string()))
        .chain(found.iter().map(|(_, nights)| json!(nights.iter().find(|night| night.date == date).map(|night| night.rooms)))).collect()).collect();
    for (name, nights) in &found {
        let last = nights.last().expect("sudah ada malam");
        let label = if found.len() > 1 { format!("In-house {name}") } else { "Kamar in-house malam terakhir".into() };
        out.kpis.push(Kpi { label, unit: Unit::Count, value: json!(last.rooms) });
    }
    let measures: Vec<_> = (1..=found.len()).collect();
    let latest = found.iter().filter_map(|(_, nights)| nights.last()).map(|night| night.date).max().expect("sudah ada malam");
    out.sections.push(Section::new("Kamar in-house per malam", Table::new(&columns, rows))
        .chart(ChartSpec::line("Kamar in-house per malam", "Seberapa penuh properti beberapa malam terakhir?", &measures))
        .note(format!("Kamar yang benar-benar ditempati menurut VHP, termasuk complimentary. Malam terakhir yang lengkap {}. Jumlah tamunya tidak dibaca.", day(latest))));
    out.origins.push(Origin { name: "Daftar in-house VHP".into(), agent: "Operations Desk".into(), time: Some(read_at(checked)), status: COMPLETE.into(), scope: "Jumlah kamar per malam".into() });
}

/// Satu baris yang perlu diperiksa: malam, yang ditemukan, dan tindakannya.
type Oddity = (NaiveDate, String, &'static str);

/// Kamar siap jual 14 malam ke depan, dan malam yang angkanya tidak wajar.
fn availability(out: &mut Document, record: &Forecast, today: NaiveDate) -> Vec<Oddity> {
    let end = today + Days::new(13);
    let nights: Vec<_> = record.since(Property::Uluwatu, today).into_iter().filter(|night| night.stay_date <= end).collect();
    let Some(last) = nights.last().map(|night| night.stay_date) else { return Vec::new() };
    let ready = |night: &crate::on_the_books::ForecastNight| night.available_after_out_of_order;
    let range = DateRange { start: today, end: last };
    let rows: Vec<_> = range.dates().map(|date| {
        let night = nights.iter().find(|night| night.stay_date == date);
        vec![json!(date.to_string()), json!(night.map(|night| ready(night))), json!(night.map(|night| night.occupied)), json!(night.map(|night| night.active.saturating_sub(night.out_of_order))), json!(night.map(|night| night.out_of_order))]
    }).collect();
    if let Some(tonight) = nights.iter().find(|night| night.stay_date == today) {
        out.kpis.push(Kpi { label: "Kamar siap jual malam ini".into(), unit: Unit::Count, value: json!(ready(tonight)) });
    }
    let section = Section::new("Ketersediaan kamar", Table::new(&[("Tanggal inap", Unit::Text), ("Kamar siap jual", Unit::Count), ("Kamar terisi", Unit::Count), ("Kamar aktif tanpa out of order", Unit::Count), ("Out of order", Unit::Count)], rows));
    let purpose = "Malam mana yang kamarnya hampir habis?";
    out.sections.push(if range.dates().count() > 1 {
        section.chart(ChartSpec::line("Kamar terisi dan kamar aktif per malam", purpose, &[2, 3]))
    } else {
        section.chart(ChartSpec::ranking("Kamar terisi dan kamar aktif malam ini", purpose, &[2, 3]))
    }.note(format!("Dicatat dari layar Daily Forecast VHP pada {}. Kamar siap jual sudah dikurangi kamar terisi dan out of order.", day(record.read_on))));
    out.origins.push(Origin { name: "Daily Forecast VHP".into(), agent: "Operations Desk".into(), time: Some(format!("dicatat {}", day(record.read_on))), status: PARTIAL.into(), scope: "Kamar per malam inap GRÜN Uluwatu".into() });
    nights.iter().filter(|night| ready(night) < 0)
        .map(|night| (night.stay_date, format!("Kamar terisi dan out of order melebihi kamar aktif, selisih {}", ready(night).abs()), "Selesaikan perbaikan atau pindahkan booking"))
        .collect()
}

/// Kamar yang tidak dapat dijual menurut VHP, hari ini ke depan. Akun Collective memuat beberapa properti tanpa pemisah.
pub(super) fn current(direct: Option<&Direct>, forecast: Option<&Forecast>, uluwatu: bool, today: NaiveDate) -> Result<Document, String> {
    let nights = direct.map(|direct| direct.closed(uluwatu, today)).unwrap_or_default();
    let (Some(first), Some(last)) = (nights.first(), nights.last()) else { return Err(OPERATIONS_UNAVAILABLE.into()) };
    let mut out = Document::new(Kind::GuestHappiness, if uluwatu { "GRÜN Uluwatu" } else { "GRÜN Canggu dan Ubud" }, "tanggal inap WITA", first.date, last.date);
    out.sources = vec![Source::Vhp];
    let mut odd = forecast.filter(|_| uluwatu).map(|record| availability(&mut out, record, today)).unwrap_or_default();
    let places: &[Property] = if uluwatu { &[Property::Uluwatu] } else { &[Property::Canggu, Property::Ubud] };
    if let Some(direct) = direct {
        in_house(&mut out, direct, places, today);
    }
    let peak = nights.iter().max_by_key(|night| night.rooms).expect("sudah ada malam");
    let mut kinds = BTreeMap::<&str, i64>::new();
    for (kind, rooms) in nights.iter().flat_map(|night| &night.kinds) {
        *kinds.entry(kind).or_default() += rooms;
    }
    let mut kinds: Vec<_> = kinds.into_iter().collect();
    kinds.sort_by_key(|(name, rooms)| (std::cmp::Reverse(*rooms), *name));
    for (label, value) in [
        ("Out of order malam pertama", first.rooms), ("Tertinggi per malam", peak.rooms),
        ("Room nights tidak dapat dijual", nights.iter().map(|night| night.rooms).sum()), ("Tipe kamar terdampak", kinds.len() as i64),
    ] {
        out.kpis.push(Kpi { label: label.into(), unit: Unit::Count, value: json!(value) });
    }
    // Laporan lain dari VHP sendiri: Daily Forecast mencatat out of order per malam pada tanggal bacanya.
    let pairs: Vec<_> = nights.iter().filter_map(|night| Some((night.rooms, i64::from(forecast?.night(Property::Uluwatu, night.date).filter(|_| uluwatu)?.out_of_order)))).collect();
    let checked = forecast.filter(|_| !pairs.is_empty()).map_or_else(String::new, |record| format!(
        " Daily Forecast VHP yang dibaca {} mencatat jumlah yang sama pada {} dari {} malam.", day(record.read_on), pairs.iter().filter(|(now, then)| now == then).count(), pairs.len(),
    ));
    // Setiap tanggal di dalam rentang punya barisnya sendiri; yang belum ditarik tetap kosong.
    let rows: Vec<_> = first.date.iter_days().take_while(|date| *date <= last.date)
        .map(|date| vec![json!(date.to_string()), json!(nights.iter().find(|night| night.date == date).map(|night| night.rooms))]).collect();
    let table = Table::new(&[("Tanggal inap", Unit::Text), ("Kamar out of order", Unit::Count)], rows);
    let section = Section::new("Out of order per malam", table);
    out.sections.push(if nights.len() > 2 {
        section.chart(ChartSpec::line("Kamar out of order per malam", "Kapan kamar yang tidak dapat dijual paling banyak?", &[1]))
    } else {
        section.chart(ChartSpec::ranking("Kamar out of order per malam", "Berapa kamar yang tidak dapat dijual?", &[1]).ordered())
    }.note(format!("Dari daftar out of order VHP. Satu kamar dihitung sekali per malam, dan alasan perbaikannya tidak dibaca.{checked}")));
    if !kinds.is_empty() {
        out.sections.push(Section::new("Menurut tipe kamar", Table::new(&[("Tipe kamar VHP", Unit::Text), ("Room nights", Unit::Count)], kinds.iter().map(|(name, rooms)| vec![json!(name), json!(rooms)]).collect()))
            .chart(ChartSpec::ranking("Room nights out of order menurut tipe kamar", "Tipe kamar mana yang paling banyak tidak dapat dijual?", &[1])));
    }
    odd.extend(nights.iter().filter_map(|night| {
        let then = i64::from(forecast.filter(|_| uluwatu)?.night(Property::Uluwatu, night.date)?.out_of_order);
        (then != night.rooms).then(|| (night.date, format!("Out of order {} di daftar VHP, {then} di Daily Forecast", night.rooms), "Samakan kedua catatan di VHP"))
    }));
    odd.sort_by_key(|found| found.0);
    let urgent = odd.iter().find(|found| found.1.starts_with("Kamar terisi")).cloned();
    if !odd.is_empty() {
        out.sections.push(Section::new("Yang perlu diperiksa", Table::new(&[("Tanggal inap", Unit::Text), ("Yang ditemukan", Unit::Text), ("Tindakan", Unit::Text)],
            odd.iter().take(14).map(|(date, found, action)| vec![json!(date.to_string()), json!(found), json!(action)]).collect())));
    }
    if let Some((date, _, action)) = &urgent {
        out.findings.push(format!("Kamar tidak cukup pada {}.", day(*date)));
        out.recommendations.push(format!("{action} untuk malam {}.", day(*date)));
    }
    let jump = nights.windows(2).filter(|pair| pair[1].rooms > pair[0].rooms).max_by_key(|pair| pair[1].rooms - pair[0].rooms);
    if let Some([before, after]) = jump {
        out.findings.push(format!("Out of order naik dari {} menjadi {} kamar mulai {}.", before.rooms, after.rooms, day(after.date)));
        out.recommendations.push(format!("Pastikan jadwal out of order mulai {} benar di VHP sebelum malam itu ditutup dari penjualan.", day(after.date)));
    } else {
        out.findings.push(format!("Tidak ada kenaikan kamar out of order pada {}.", span(first.date, last.date)));
    }
    if let Some((name, rooms)) = kinds.first() {
        out.findings.push(format!("Tipe {name} paling banyak terdampak, {rooms} room nights."));
    }
    out.recommendations.push("Cocokkan jumlah ini dengan daftar perbaikan Engineering. VHP tidak mencatat kapan perbaikannya selesai.".into());
    out.missing.push(Missing { title: "Guest Happiness".into(), reason: OPERATIONS_UNAVAILABLE.into() });
    out.missing.push(Missing { title: "Kesiapan tim".into(), reason: "Jadwal petugas belum punya sumber yang disetujui.".into() });
    if !uluwatu {
        out.missing.push(Missing { title: "Pemisahan Canggu dan Ubud".into(), reason: "Akun VHP Collective memuat beberapa properti, dan daftar out of order-nya tidak menyebut propertinya.".into() });
    }
    let checked = nights.iter().map(|night| night.checked_at).min().expect("sudah ada malam");
    out.origins.push(Origin { name: crate::sales_blocks::DIRECT.into(), agent: "Operations Desk".into(), time: Some(read_at(checked)), status: PARTIAL.into(), scope: "Kamar out of order per malam dan tipe kamar".into() });
    out.settle();
    // Isinya kamar, bukan kepuasan tamu, jadi judul berkasnya juga menyebut kamar.
    out.title = format!("Ketersediaan kamar · {}", out.property);
    Ok(out)
}

fn read_at(at: DateTime<FixedOffset>) -> String {
    let at = at.with_timezone(&crate::sales_production::WITA);
    format!("dibaca {} {} WITA", day(at.date_naive()), at.format("%H:%M"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vhp::samples::{closed, direct, night};

    #[test]
    fn the_room_fixture_becomes_one_labelled_document() {
        let out = fixture().unwrap();
        assert!(out.synthetic && out.validate().is_ok(), "{:?}", out.validate().err());
        assert_eq!(out.kpis.len(), 5);
        assert!(out.sections.iter().filter(|section| section.charted()).count() >= 3);
        assert!(out.missing.iter().any(|gap| gap.reason.contains("usulan")), "aturan usulan tidak ditampilkan sebagai keputusan");
        assert!(out.recommendations.len() <= 3);
    }

    #[test]
    fn late_failed_and_conflicting_sources_stay_visible() {
        let read = |name: &str| -> Document {
            let path = format!("{}/../rooms/operations-performance/fixtures/derived/{name}.json", env!("CARGO_MANIFEST_DIR"));
            let out = from_room(&serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()).unwrap();
            assert!(out.validate().is_ok(), "{name}: {:?}", out.validate().err());
            out
        };
        let value = |out: &Document, label: &str| out.kpis.iter().find(|kpi| kpi.label == label).unwrap().value.clone();
        for (name, rate) in [("lengkap", json!(15.0)), ("insiden-terbuka-tanpa-bukti", json!(15.0)), ("gagal-dibaca", json!(null)), ("terlambat", json!(null))] {
            assert_eq!(value(&read(name), "Tingkat ulasan"), rate, "{name}");
        }
        assert!(read("gagal-dibaca").missing.iter().any(|gap| gap.title == "Review Database" && gap.reason == "Gagal dibaca."));
        let clash = read("bertentangan");
        assert_eq!(value(&clash, "Keberangkatan"), json!(null), "angka yang bertentangan tidak dipilihkan");
        assert_eq!(clash.missing.iter().filter(|gap| gap.title.starts_with("Bertentangan")).count(), 3);
        let empty = read("kosong");
        assert_eq!([value(&empty, "Tamu in-house unhappy"), value(&empty, "Keberangkatan")], [json!(0), json!(null)]);
        assert!(empty.findings[0].contains("terkonfirmasi"));
    }

    #[test]
    fn rooms_out_of_order_come_from_the_stored_aggregate_only() {
        let folder = std::env::temp_dir().join(format!("grun-operasi-{}", uuid::Uuid::new_v4()));
        for (date, rooms) in [("2026-12-31", 4), ("2027-01-01", 6), ("2027-01-03", 27)] {
            closed(&folder, "uluwatu", date, rooms);
        }
        let today = "2026-12-31".parse().unwrap();
        let found = current(Some(&direct(&folder)), None, true, today).unwrap();
        // Lewat jalan yang sama dengan halaman, PDF, dan HTML.
        let found = found.scheduled("uji".into(), "2026-12-31T16:00:00+08:00".parse().unwrap(), false);
        assert_eq!(found.title, "Ketersediaan kamar · GRÜN Uluwatu");
        found.validate().unwrap();
        assert_eq!(found.kpis.iter().map(|kpi| kpi.value.as_i64().unwrap()).collect::<Vec<_>>(), [4, 27, 37, 1]);
        assert!(found.findings[0].contains("dari 6 menjadi 27 kamar"), "{}", found.findings[0]);
        assert_eq!(found.public()["sections"][0]["rows"][2], json!(["2027-01-02", null]), "tanggal yang belum ditarik tetap kosong");
        assert!(found.missing.iter().any(|gap| gap.title == "Guest Happiness"));
        assert!(current(Some(&direct(&folder)), None, false, today).err().unwrap().contains("belum tersedia"), "akun lain tidak dipakai sebagai pengganti");
        assert!(current(None, None, true, today).is_err());
        assert!(found.missing.iter().any(|gap| gap.title == "Kamar in-house"), "in-house yang belum ditarik disebut, bukan nol");
        std::fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn availability_and_in_house_rooms_flag_the_nights_to_check() {
        let folder = tempfile::tempdir().unwrap();
        for (date, rooms) in [("2026-12-31", 6), ("2027-01-01", 6)] {
            closed(folder.path(), "uluwatu", date, rooms);
        }
        night(folder.path(), "2026-12-28", 30, true);
        night(folder.path(), "2026-12-30", 38, true);
        let of = |date: &str, occupied: i64, out: i64| json!({"stay_date": date, "active": 50, "occupied": occupied, "out_of_order": out, "available": 50 - occupied, "available_after_out_of_order": 50 - occupied - out});
        let record: Forecast = serde_json::from_value(json!({"property": "GRÜN Uluwatu", "read_on": "2026-12-30", "filters": {"simulate_guaranteed_as_in_house": true, "exclude_in_house": false, "show_occupied_include_tentative": false, "show_available_less_out_of_order": true},
            "nights": [of("2026-12-31", 40, 6), of("2027-01-01", 46, 7), of("2027-01-20", 5, 0)]})).unwrap();
        let today = "2026-12-31".parse().unwrap();
        let found = current(Some(&direct(folder.path())), Some(&record), true, today).unwrap();
        let found = found.scheduled("uji".into(), "2026-12-31T16:00:00+08:00".parse().unwrap(), false);
        found.validate().unwrap();
        let public = found.public();
        let rows = |title: &str| public["sections"].as_array().unwrap().iter().find(|section| section["title"] == title).unwrap()["rows"].clone();
        assert_eq!(rows("Ketersediaan kamar"), json!([["2026-12-31", "4", "40", "44", "6"], ["2027-01-01", "−3", "46", "43", "7"]]), "malam di luar 14 hari tidak ikut");
        let house = rows("Kamar in-house per malam");
        assert_eq!([&house[4], &house[5], &house[6]], [&json!(["2026-12-28", "30"]), &json!(["2026-12-29", null]), &json!(["2026-12-30", "38"])]);
        let odd = rows("Yang perlu diperiksa");
        assert_eq!(odd.as_array().unwrap().len(), 2, "{odd}");
        assert!(odd[0][1].as_str().unwrap().contains("selisih 3") && odd[1][1].as_str().unwrap().contains("6 di daftar VHP, 7 di Daily Forecast"), "{odd}");
        assert!(found.findings[0].contains("Kamar tidak cukup"), "{:?}", found.findings);
        assert_eq!(found.kpis[..2].iter().map(|kpi| (kpi.label.as_str(), kpi.value.clone())).collect::<Vec<_>>(), [("Kamar siap jual malam ini", json!(4)), ("Kamar in-house malam terakhir", json!(38))]);
        // Daily Forecast hanya mencatat Uluwatu, jadi akun lain tidak memakainya.
        closed(folder.path(), "collective", "2026-12-31", 1);
        let other = current(Some(&direct(folder.path())), Some(&record), false, today).unwrap();
        assert!(!other.sections.iter().any(|section| section.title == "Ketersediaan kamar"));
    }
}
