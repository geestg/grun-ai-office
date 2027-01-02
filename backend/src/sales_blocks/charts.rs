//! Bagian laporan Sales Production dari bentuk JSON-nya. Laporan yang baru dihitung dan yang tersimpan bersama briefing
//! memakai bentuk yang sama, jadi panel, hasil agen, HTML, dan PDF menggambar tabel dan grafik yang sama.

use chrono::Datelike;
use crate::reports::{ChartSpec, Section, Table, Unit, shown};
use serde_json::{Map, Value, json};

const DAYS_TITLE: &str = "Room nights per tanggal booking";

fn rows<'a>(sales: &'a Value, key: &str) -> &'a [Value] {
    sales[key].as_array().map(Vec::as_slice).unwrap_or_default()
}

/// ADR dikirim sebagai teks desimal supaya tidak kehilangan ketelitian.
pub(crate) fn amount(value: &Value) -> Value {
    json!(value.as_f64().or_else(|| value.as_str()?.parse().ok()))
}

fn sold(row: &Value) -> bool {
    row["room_nights"].as_u64().is_some_and(|nights| nights > 0)
}

pub(crate) fn groups(sales: &Value) -> Option<Section> {
    let groups = rows(sales, "groups");
    groups.iter().any(sold).then(|| {
        Section::new("Pick Up Report", Table::new(
            &[("Grup", Unit::Text), ("Booking", Unit::Count), ("Room nights", Unit::Count), ("Porsi room nights", Unit::Percent), ("Revenue booked", Unit::Idr), ("ADR", Unit::Idr)],
            groups.iter().map(|row| vec![row["label"].clone(), row["bookings"].clone(), row["room_nights"].clone(), row["nights_share"].clone(), row["revenue_idr"].clone(), amount(&row["adr_idr"])]).collect(),
        )).chart(ChartSpec::ranking("Produksi per grup", "Grup mana yang membawa produksi terbesar?", &[2, 4, 1]))
    })
}

pub(crate) fn comparisons(sales: &Value) -> Option<Section> {
    let found = rows(sales, "comparisons");
    let section = (!found.is_empty()).then(|| Section::new("Pembanding", Table::new(
        &[("Pembanding", Unit::Text), ("Tanggal booking", Unit::Text), ("Room nights", Unit::Count), ("Revenue booked", Unit::Idr), ("Perubahan room nights", Unit::Change), ("Perubahan revenue", Unit::Change), ("Perubahan ADR", Unit::Change)],
        found.iter().map(|row| vec![
            row["label"].clone(), json!(dates(&row["start"], &row["end"])), row["totals"]["room_nights"].clone(),
            row["totals"]["revenue_idr"].clone(), row["room_nights"].clone(), row["revenue"].clone(), row["adr"].clone(),
        ]).collect(),
    )).note("Perubahan membandingkan periode laporan terhadap baris ini. Tahun lalu berarti hari yang sama 52 minggu sebelumnya."))?;
    // Ukuran tanpa satu pun pembanding tidak ditawarkan sebagai pilihan.
    let measures: Vec<_> = [("revenue", 5), ("room_nights", 4), ("adr", 6)].into_iter().filter(|(key, _)| found.iter().any(|row| row[key].is_number())).map(|(_, at)| at).collect();
    Some(if measures.is_empty() { section } else {
        section.chart(ChartSpec::diverging("Perubahan terhadap periode pembanding", "Apakah periode ini naik atau turun?", &measures, "Periode pembanding"))
    })
}

/// Rentang tanggal seperti di judul laporan, bukan bentuk ISO dari datanya.
fn dates(start: &Value, end: &Value) -> String {
    match (text(start).parse::<chrono::NaiveDate>(), text(end).parse::<chrono::NaiveDate>()) {
        // Satu bulan ditulis sekali, supaya muat di kolom tabel PDF.
        (Ok(start), Ok(end)) if start < end && (start.year(), start.month()) == (end.year(), end.month()) => format!("{}–{}", start.day(), crate::briefing::day(end)),
        (Ok(start), Ok(end)) => crate::reports::span(start, end),
        _ => format!("{} sampai {}", text(start), text(end)),
    }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

pub(crate) fn days(sales: &Value) -> Option<Section> {
    let days = rows(sales, "days");
    let known = days.iter().filter(|day| day["room_nights"].is_number()).count();
    if known == 0 {
        return None;
    }
    let section = Section::new("Day by Day", Table::new(
        &[("Tanggal booking", Unit::Text), ("Room nights", Unit::Count)],
        days.iter().map(|day| vec![day["date"].clone(), day["room_nights"].clone()]).collect(),
    ));
    // Satu tanggal bukan tren.
    if known < 2 {
        return Some(section);
    }
    let chart = ChartSpec::line(DAYS_TITLE, "Bagaimana laju booking dari hari ke hari?", &[1]);
    Some(match sales["day_average"].as_f64() {
        Some(average) => section.note(format!("Rata-rata {} room nights per hari.", shown(&json!(average), Unit::Decimal).unwrap_or_default()))
            .chart(chart.against("Rata-rata", (average * 10.0).round() / 10.0)),
        None => section.chart(chart),
    })
}

pub(crate) fn channels(sales: &Value) -> Option<Section> {
    let (found, totals) = (rows(sales, "channels"), &sales["totals"]);
    found.iter().any(sold).then(|| {
        Section::new("Channels", Table::new(
            &[("Kanal VHP", Unit::Text), ("Grup", Unit::Text), ("Booking", Unit::Count), ("Room nights", Unit::Count), ("Revenue booked", Unit::Idr), ("ADR", Unit::Idr), ("Porsi revenue", Unit::Percent)],
            found.iter().map(|row| vec![row["label"].clone(), row["group"].clone(), row["bookings"].clone(), row["room_nights"].clone(), row["revenue_idr"].clone(), amount(&row["adr_idr"]), row["share"].clone()]).collect(),
        ).with_total(Some(vec![json!("Total"), json!(""), totals["bookings"].clone(), totals["room_nights"].clone(), totals["revenue_idr"].clone(), amount(&totals["adr_idr"]), json!("")])))
        .chart(ChartSpec::ranking("Produksi per kanal", "Kanal mana yang membawa produksi terbesar?", &[4, 3, 2]))
    })
}

pub(crate) fn matrix(sales: &Value) -> Option<Section> {
    let cells: Vec<_> = rows(sales, "matrix").iter().flat_map(|column| {
        rows(column, "cells").iter().map(|cell| vec![column["property"].clone(), cell["label"].clone(), amount(&cell["adr_idr"]), cell["per_day"].clone()])
    }).collect();
    (!cells.is_empty()).then(|| {
        let section = Section::new("Property × Channel", Table::new(
            &[("Properti", Unit::Text), ("Kanal VHP", Unit::Text), ("ADR", Unit::Idr), ("Room nights per hari", Unit::Decimal)], cells,
        )).chart(ChartSpec::heatmap("Room nights per hari menurut kanal dan properti", "Kanal mana yang kuat di properti mana?", 1, 0, 3).skip("Semua kanal"));
        if sales["period_start"] == sales["period_end"] { section } else {
            section.note("ADR dengan kurang dari satu room night per hari belum cukup kuat untuk dibandingkan.")
        }
    })
}

/// Revenue tiga periode berdampingan, lalu perubahannya.
pub(crate) fn by_channel(sales: &Value) -> Vec<Section> {
    let report = &sales["by_channel"];
    let found = rows(report, "rows");
    if found.is_empty() {
        return Vec::new();
    }
    let period = |at: usize| dates(&report["periods"][at][0], &report["periods"][at][1]);
    let note = format!("Tanggal booking {}, dibanding {} (MoM) dan {} (YoY).", period(2), period(1), period(0));
    let mut out = vec![Section::new("Sales by Channels", Table::new(
        &[("Kanal", Unit::Text), ("Bulan berjalan", Unit::Idr), ("Bulan lalu", Unit::Idr), ("Tahun lalu", Unit::Idr)],
        found.iter().map(|row| vec![row["label"].clone(), row["revenue_idr"][2].clone(), row["revenue_idr"][1].clone(), row["revenue_idr"][0].clone()]).collect(),
    )).chart(ChartSpec::grouped("Revenue booked per kanal pada tanggal yang sama", "Kanal mana yang berubah dari bulan lalu dan tahun lalu?", &[1, 2, 3]).skip("Total")).note(note.clone())];
    let measures: Vec<_> = [("mom_revenue", 4), ("yoy_revenue", 6), ("mom_nights", 3), ("yoy_nights", 5)].into_iter()
        .filter(|(key, _)| found.iter().any(|row| row[key].is_number() && !text(&row["label"]).starts_with("Total"))).map(|(_, at)| at).collect();
    let changes = Section::new("Sales by Channels, MoM dan YoY", Table::new(
        &[("Kanal", Unit::Text), ("Room nights", Unit::Count), ("Revenue booked", Unit::Idr), ("MoM room nights", Unit::Change), ("MoM revenue", Unit::Change), ("YoY room nights", Unit::Change), ("YoY revenue", Unit::Change)],
        found.iter().map(|row| vec![row["label"].clone(), row["room_nights"][2].clone(), row["revenue_idr"][2].clone(), row["mom_nights"].clone(), row["mom_revenue"].clone(), row["yoy_nights"].clone(), row["yoy_revenue"].clone()]).collect(),
    )).note(note);
    out.push(if measures.is_empty() { changes } else {
        changes.chart(ChartSpec::diverging("Perubahan per kanal", "Kanal mana yang naik dan turun?", &measures, "Periode pembanding").skip("Total"))
    });
    out
}

pub(crate) fn fill(sales: &Value) -> Option<Section> {
    let found = rows(sales, "fill");
    if found.is_empty() {
        return None;
    }
    let section = Section::new("Fill-up Target", Table::new(
        &[("Properti", Unit::Text), ("Room nights per hari", Unit::Decimal), ("Target per hari", Unit::Decimal), ("Capaian", Unit::Percent)],
        found.iter().map(|row| vec![row["property"].clone(), row["sold"].clone(), row["need"].clone(), row["percent"].clone()]).collect(),
    )).note(text(&sales["capacity_note"]));
    // Tanpa kapasitas resmi tidak ada target, jadi tidak ada grafik capaian.
    let measured = found.iter().any(|row| row["need"].is_number() && row["sold"].is_number());
    Some(if measured { section.chart(ChartSpec::bullet("Room nights per hari terhadap target", "Seberapa dekat dengan target 80%?", 1, 2)) } else { section })
}

/// Kamar in-house untuk setiap malam yang diminta. Malam yang belum ditarik menjadi baris kosong.
pub(crate) fn nights(sales: &Value) -> Option<Section> {
    let found = rows(sales, "nights");
    let date = |value: &Value| text(value).parse::<chrono::NaiveDate>().ok();
    let (first, last) = (date(&found.first()?["date"])?, date(&found.last()?["date"])?);
    let all: Vec<_> = first.iter_days().take_while(|day| *day <= last).map(|day| {
        let night = found.iter().find(|night| date(&night["date"]) == Some(day));
        vec![json!(day.to_string()), night.map_or(Value::Null, |night| night["rooms"].clone()), night.map_or(Value::Null, |night| night["complimentary"].clone())]
    }).collect();
    let sum = |key: &str| found.iter().filter_map(|night| night[key].as_u64()).sum::<u64>();
    let total = if all.len() == found.len() { "Total" } else { "Total malam yang tersedia" };
    let section = Section::new("Kamar in-house per malam", Table::new(
        &[("Tanggal inap", Unit::Text), ("Kamar in-house", Unit::Count), ("Complimentary", Unit::Count)], all,
    ).with_total(Some(vec![json!(total), json!(sum("rooms")), json!(sum("complimentary"))]))).note(super::NIGHTS_NOTE);
    Some(if found.len() > 1 {
        section.chart(ChartSpec::line("Kamar in-house per tanggal inap, termasuk complimentary", "Berapa kamar terisi setiap malam?", &[1, 2]))
    } else {
        section.chart(ChartSpec::ranking("Kamar in-house per tanggal inap, termasuk complimentary", "Berapa kamar terisi malam itu?", &[1, 2]))
    })
}

/// Grafik setiap blok panel Sales Production, menurut nama bloknya. Blok tanpa data tidak punya kunci.
pub(crate) fn panel(sales: &Value) -> Value {
    let (start, end) = (text(&sales["period_start"]), text(&sales["period_end"]));
    let context = |basis: &str| json!({
        "property": sales["property"], "period": if start == end { format!("{end} · {basis}") } else { format!("{start} sampai {end} · {basis}") },
        "source": sales["source"], "status": sales["status"], "stale": false, "retrieved": sales["loaded_at"],
    });
    let mut out = Map::new();
    let mut put = |key: &str, section: Option<Section>, basis: &str| {
        if let Some(chart) = section.and_then(|section| section.chart_for(&context(basis))) {
            out.insert(key.into(), chart);
        }
    };
    let booked = "tanggal booking WITA";
    put("groups", groups(sales), booked);
    put("comparisons", comparisons(sales), booked);
    put("days", days(sales), booked);
    put("channels", channels(sales), booked);
    put("matrix", matrix(sales), booked);
    let mut months = by_channel(sales).into_iter();
    put("by_channel", months.next(), "bulan berjalan, tanggal booking WITA");
    put("changes", months.next(), "bulan berjalan, tanggal booking WITA");
    put("fill", fill(sales), booked);
    put("nights", nights(sales), "tanggal inap");
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixture tampilan memakai grafik yang benar-benar dihasilkan backend dari angka fixture itu.
    #[test]
    fn the_fixture_charts_come_from_this_code() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../test/fixtures/sales-production-report.json");
        let sales: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut charts = panel(&sales);
        let prices = crate::google_hotels::PriceCheck::stored(&sales["prices"]).unwrap();
        charts["prices"] = json!(prices.document(None, prices.night()).unwrap().chart_named("Uluwatu"));
        assert_eq!(sales["charts"], charts);
    }

    #[test]
    fn a_target_chart_needs_an_official_target() {
        let mut sales = json!({"fill": [{"property": "GRÜN Uluwatu", "sold": 31.0, "need": null, "percent": null}], "capacity_note": "Belum dikonfirmasi."});
        assert!(!fill(&sales).unwrap().charted());
        sales["fill"][0]["need"] = json!(40.0);
        assert!(fill(&sales).unwrap().charted());
    }

    #[test]
    fn a_night_that_was_never_pulled_stays_empty() {
        let night = |date: &str| json!({"date": date, "rooms": 5, "complimentary": 1});
        let chart = nights(&json!({"nights": [night("2026-12-24"), night("2026-12-26")]})).unwrap().chart_for(&json!({})).unwrap();
        assert_eq!(chart["measures"][0]["series"][0]["values"], json!([5.0, null, 5.0]));
        assert_eq!(chart["labels"], json!(["2026-12-24", "2026-12-25", "2026-12-26"]));
    }
}
