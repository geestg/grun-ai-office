//! Pick Up terbaru dari simpanan VHP langsung, di samping Morning Board. Versi briefing yang tersimpan tidak berubah
//! karenanya, jadi briefing resmi dan jadwalnya tetap memakai Supabase saja.

use super::{Item, Table, Topic, day, figure, lead, moment, number, rupiah, short_day};
use crate::{consent::Source, sales_blocks::{DIRECT, DIRECT_NOTE}, sales_production::WITA, sales_scope::{DateRange, Property}, vhp::Direct};
use chrono::{DateTime, FixedOffset};

/// `None` bila belum ada tarikan yang dapat dipisah per properti.
pub(crate) fn direct_item(direct: &Direct, now: DateTime<FixedOffset>) -> Option<Item> {
    let today = now.with_timezone(&WITA).date_naive();
    let date = direct.newest()?.min(today);
    let range = DateRange::day(date);
    let found: Vec<_> = [Property::Uluwatu, Property::Canggu, Property::Ubud].into_iter()
        .filter_map(|property| Some((property.label(), direct.produced(property, range, range)?.remove(&date)?))).collect();
    let [bookings, nights, revenue] = found.iter().fold([0; 3], |sum, (_, day)| std::array::from_fn(|at| sum[at] + day.metrics[at]));
    let checked = found.iter().map(|(_, day)| day.loaded).min()?;
    let complete = found.iter().all(|(_, day)| day.complete);
    let names: Vec<_> = found.iter().map(|(name, _)| name.trim_start_matches("GRÜN ")).collect();
    let finding = format!("{} room nights dari {} booking di {}, tanggal booking {}.", number(nights as f64), number(bookings as f64), names.join(", "), day(date));
    Some(Item {
        topic: Topic::Langsung,
        title: if date == today { "Pick Up hari ini".into() } else { "Pick Up terakhir dibaca".into() },
        lead: lead(number(nights as f64), "room nights"),
        context: format!("{} booking · data {} · {}", number(bookings as f64), short_day(date, today), if complete { "lengkap" } else { "parsial" }),
        table: Table::new(["Properti", "Booking", "Room nights", "Revenue booked"], found.iter().map(|(name, day)| {
            let [bookings, nights, revenue] = day.metrics;
            [(*name).into(), number(bookings as f64), number(nights as f64), rupiah(revenue as f64)]
        })),
        headline: finding.clone(),
        finding,
        action: None,
        owner: None,
        property: names.join(", "),
        basis: "tanggal booking".into(),
        period_start: date,
        period_end: date,
        source: DIRECT.into(),
        time_label: "dibaca".into(),
        source_time: Some(moment(checked)),
        snapshot_version: None,
        completeness: if complete { "lengkap" } else { "parsial" }.into(),
        stale_days: Some((today - date).num_days()).filter(|age| *age > 1),
        figures: vec![
            figure("Booking", number(bookings as f64)),
            figure("Room nights", number(nights as f64)),
            figure("Revenue booked", rupiah(revenue as f64)),
        ],
        note: Some(format!("{DIRECT_NOTE} Villa Canggu tidak dihitung di sini.")),
        link: String::new(),
        sources: vec![Source::Vhp],
        weight: 0,
    })
}
