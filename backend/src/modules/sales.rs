//! Bagian Sales & Pick Up yang melengkapi dokumen Sales Production: angka hari berjalan, kekuatan hari, on the books,
//! price check, corong pemasaran, dan B2B. Setiap bagian memakai sumbernya sendiri dan hanya tampil bila datanya ada.

use super::pricing;
use crate::{
    briefing::{day, short_day},
    consent::{self, Source},
    google_hotels::PriceCheck,
    reports::{self, ChartSpec, Document, Kind, Missing, Section, Table, Unit},
    sales_blocks::{self, Blocks, DIRECT},
    sales_production::WITA,
    sales_scope::{DateRange, Property},
    sources::Sources,
    vhp::Direct,
};
use chrono::{DateTime, Days, FixedOffset, NaiveDate};
use serde_json::{Value, json};

const PROPERTIES: [Property; 3] = [Property::Uluwatu, Property::Canggu, Property::Ubud];
/// Batas kuat dan lemah menurut acuan, dalam persen terhadap rata-rata pembandingnya.
const STRONG: f64 = 10.0;

/// Produksi hari berjalan. Angkanya milik saat simpanan itu dibaca, jadi waktunya selalu ditulis.
fn live_now(direct: &Direct, today: NaiveDate) -> Option<Section> {
    let range = DateRange::day(today);
    let found: Vec<_> = PROPERTIES.into_iter().filter_map(|property| Some((property.label(), direct.produced(property, range, range)?.remove(&today)?))).collect();
    let checked = found.iter().map(|(_, day)| day.loaded).min()?;
    Some(Section::new("Live Now", Table::new(&[("Properti", Unit::Text), ("Room nights", Unit::Count), ("Booking", Unit::Count), ("Revenue booked", Unit::Idr)],
        found.iter().map(|(name, day)| vec![json!(name), json!(day.metrics[1]), json!(day.metrics[0]), json!(day.metrics[2])]).collect()))
        .chart(ChartSpec::ranking("Produksi hari ini sampai pembacaan terakhir", "Properti mana yang sudah menjual hari ini?", &[1, 3]))
        .note(format!("{DIRECT}, dibaca {} WITA. Hari masih berjalan, jadi angkanya belum dibandingkan.", checked.with_timezone(&WITA).format("%H.%M"))))
}

/// Satu hari penuh terhadap rata-rata kemarinnya dan hari yang sama minggu sebelumnya.
fn strength(direct: &Direct, property: Property, date: NaiveDate) -> Option<(Section, String)> {
    let nights = |date: NaiveDate| direct.produced(property, DateRange::day(date), DateRange::day(date))?.remove(&date).filter(|day| day.complete).map(|day| day.metrics[1]);
    let (before, week) = (date - Days::new(1), date - Days::new(7));
    let (now, first, second) = (nights(date)?, nights(before)?, nights(week)?);
    let average = (first + second) as f64 / 2.0;
    if average <= 0.0 {
        return None;
    }
    let change = (now as f64 / average - 1.0) * 100.0;
    let verdict = if change >= STRONG { "kuat" } else if change < -STRONG { "lemah" } else { "normal" };
    let moved = reports::shown(&json!(change), Unit::Change).unwrap_or_default();
    let told = format!("Hari {verdict}: room nights {moved} terhadap rata-rata kemarinnya dan hari yang sama minggu lalu.");
    let section = Section::new("Strength of the Day", Table::new(&[("Hari", Unit::Text), ("Room nights", Unit::Count)], vec![
        vec![json!(day(date)), json!(now)], vec![json!(format!("Kemarinnya, {}", short_day(before, date))), json!(first)], vec![json!(format!("Minggu lalu, {}", short_day(week, date))), json!(second)],
    ])).chart(ChartSpec::ranking("Room nights terhadap dua hari pembanding", "Apakah hari ini lebih kuat dari biasanya?", &[1]).ordered())
        .note(format!("Hari {verdict}: {moved} terhadap rata-rata kedua pembanding. Kuat berarti sedikitnya 10% di atasnya, lemah berarti lebih dari 10% di bawahnya. Sumber {DIRECT}."));
    Some((section, told))
}

/// Corong pemasaran dari iklan sampai booking. Tahap tanpa izin baca tetap terlihat kosong.
fn funnel(nights: &Value, bookings: &Value) -> Section {
    let closed = |stage: &str, name: &str, why: &str| vec![json!(stage), json!(name), Value::Null, json!(why)];
    Section::new("Marketing funnel", Table::new(&[("Tahap", Unit::Text), ("Ukuran", Unit::Text), ("Jumlah", Unit::Count), ("Keterangan", Unit::Text)], vec![
        closed("Top", "Klik Google Ads", "Agregat akun belum boleh dibaca"),
        closed("Top", "Klik Meta Ads", "Akun belum dihubungkan"),
        closed("Middle", "WhatsApp Enquiries", "Role pembaca belum diberi akses"),
        closed("Middle", "Sesi situs, Google Analytics", "Role pembaca belum diberi akses"),
        vec![json!("Bottom"), json!("Booking"), bookings.clone(), json!("VHP, tanggal booking")],
        vec![json!("Bottom"), json!("Room nights"), nights.clone(), json!("VHP, tanggal booking")],
    ])).note("Rasio antartahap baru dihitung setelah ketiga tahap memakai periode dan properti yang sama.")
}

/// Harga tampil properti ini untuk malam ini.
fn price_check(out: &mut Document, check: Option<PriceCheck>, property: Property, today: NaiveDate) {
    let Some(prices) = check.and_then(|check| check.document(Some(property), today)) else {
        out.missing.push(Missing { title: "Price check Google Hotels".into(), reason: "Belum ada harga tersimpan untuk malam ini.".into() });
        return;
    };
    out.sections.extend(prices.sections.into_iter().map(|section| section.titled("Price check Google Hotels")));
    out.origins.extend(prices.origins);
    out.missing.extend(prices.missing);
    consent::add(&mut out.sources, &[Source::GoogleHotels]);
}

pub(super) fn read(sources: &Sources, kind: Kind, property: Property, range: DateRange, now: DateTime<FixedOffset>) -> Result<Document, String> {
    let sales = sources.sales.as_deref();
    let blocks = match kind { Kind::PickUp => Blocks::PICK_UP, Kind::RoomProduction => Blocks::ROOMS, _ => Blocks::ALL };
    let report = sales_blocks::read(sales, property, range, now, blocks);
    if kind == Kind::RoomProduction {
        return report.room_production().ok_or_else(|| sales_blocks::ROOM_PRODUCTION.needs.into());
    }
    let mut out = report.document(kind)?;
    if kind == Kind::Channels {
        return Ok(out);
    }
    let today = now.with_timezone(&WITA).date_naive();
    if let Some(direct) = sales.and_then(|sales| sales.direct()) {
        // Sesudah grafik utama laporan ini, supaya jawabannya tetap yang pertama terbaca.
        let at = out.sections.len().min(1);
        if range.start == range.end && range.end < today {
            if let Some((section, told)) = strength(direct, property, range.end) {
                out.sections.insert(at, section);
                // Setelah kalimat jumlahnya, sebelum rincian kanal.
                out.findings.insert(out.findings.len().min(1), told);
            }
        }
        out.sections.extend(live_now(direct, today));
    }
    let forecast = sources.forecast.as_deref().and_then(|path| crate::on_the_books::Forecast::load(path).inspect_err(|error| eprintln!("Forecast VHP: {error:#}")).ok());
    if let Some((section, origin, _)) = forecast.as_ref().and_then(|record| pricing::forecast(record, property, today, 30)) {
        out.missing.retain(|gap| gap.title != sales_blocks::ON_THE_BOOKS.block);
        out.missing.push(Missing { title: sales_blocks::ON_THE_BOOKS.block.into(), reason: "Hanya kamar terisi dari Daily Forecast VHP yang dicatat manual. Revenue dan pick up per malam inap menunggu view on the books.".into() });
        out.sections.push(section);
        out.origins.push(origin);
    }
    if kind == Kind::SalesProduction {
        let value = |label: &str| out.kpis.iter().find(|kpi| kpi.label == label).map_or(Value::Null, |kpi| kpi.value.clone());
        let section = funnel(&value("Room nights"), &value("Booking"));
        out.sections.push(section);
        price_check(&mut out, sources.hotels.as_deref().and_then(|directory| PriceCheck::read(directory, today)), property, today);
    } else {
        match sources.pipeline(today) {
            Some(Ok(pipeline)) => {
                let found = reports::b2b_document(&pipeline, today);
                out.findings.extend(found.findings.into_iter().take(1).map(|text| format!("B2B: {text}")));
                // Tahapan pipeline punya tempatnya di fungsi B2B; di sini cukup siapa yang perlu ditindaklanjuti.
                out.sections.extend(found.sections.into_iter().filter(|section| section.title != reports::STAGES));
                out.missing.extend(found.missing);
                out.origins.extend(found.origins);
                consent::add(&mut out.sources, &found.sources);
            }
            Some(Err(error)) => {
                eprintln!("Sales CRM: {error:#}");
                out.missing.push(Missing { title: "Prioritas B2B".into(), reason: "Sales CRM gagal dibaca.".into() });
            }
            None => out.missing.push(Missing { title: "Prioritas B2B".into(), reason: crate::b2b::UNAVAILABLE.into() }),
        }
    }
    out.settle();
    Ok(out)
}

/// Bagian yang tersimpan bersama briefing, dengan harga dari pemindaian yang sama.
pub(super) fn stored(stored: &crate::briefing::Stored) -> Result<Document, String> {
    let mut out = stored.sales_document().ok_or("Briefing ini tidak memuat Sales Production.")?;
    if let (Some(property), Some(prices)) = (PROPERTIES.into_iter().find(|property| out.property == property.label()), &stored.prices) {
        price_check(&mut out, PriceCheck::stored(prices), property, stored.briefing.date);
    }
    out.settle();
    Ok(out)
}
