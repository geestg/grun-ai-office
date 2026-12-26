use std::{collections::BTreeMap, fmt::Write};

use anyhow::{Result, ensure};
use chrono::{DateTime, FixedOffset, NaiveDate};
use serde::Deserialize;

use crate::{
    sales_production::{WITA, adr},
    sales_scope::{DateRange, Property},
    sales_v3::{PickUpChannel, add_metrics, pickup_totals, write_pickup_table},
};

use super::{COLUMNS, DailySales, PILOT_DATE, SalesSource, UNAVAILABLE};

pub(super) const VIEW: &str = "ai_office_sales_daily_v3";

#[derive(Deserialize)]
struct Day {
    #[serde(flatten)]
    daily: DailySales,
    pick_up: Option<PickUp>,
}

#[derive(Deserialize)]
struct PickUp {
    last_loaded_at: DateTime<FixedOffset>,
    channels: Vec<PickUpChannel>,
}

impl Day {
    fn available(
        &self,
        date: NaiveDate,
        now: DateTime<FixedOffset>,
    ) -> Option<([u64; 3], DateTime<FixedOffset>)> {
        let loaded = self.daily.last_loaded_at?.with_timezone(&WITA);
        let complete = self.daily.is_complete?;
        let values = [
            self.daily.bookings?,
            self.daily.room_nights?,
            self.daily.revenue_booked_idr?,
        ];
        (loaded <= now && loaded.date_naive() >= date && (values != [0; 3] || complete))
            .then_some((values, loaded))
    }
}

impl SalesSource {
    pub(crate) fn has_period_fixture(&self) -> bool {
        self.credentials.is_none()
            && self.endpoint.path().strip_prefix("/rest/v1/") == Some(VIEW)
    }

    fn read_period(
        &self,
        property: Property,
        range: DateRange,
    ) -> Result<BTreeMap<NaiveDate, Day>> {
        ensure!(
            self.has_period_fixture(),
            "View Sales Production periode belum tersedia."
        );
        let days = range.dates().count();
        ensure!(
            (1..=31).contains(&days),
            "Periode Sales Production di luar kontrak view."
        );
        let mut endpoint = self.endpoint.clone();
        endpoint.set_query(None);
        {
            let mut query = endpoint.query_pairs_mut();
            query.append_pair("select", &format!("{COLUMNS},pick_up"));
            query.append_pair("property", &format!("eq.{}", property.label()));
            if range.start == range.end {
                query.append_pair("business_date", &format!("eq.{}", range.start));
            } else {
                query.append_pair("business_date", &format!("gte.{}", range.start));
                query.append_pair("business_date", &format!("lte.{}", range.end));
            }
            query.append_pair("limit", &(days + 1).to_string());
        }
        let mut daily = BTreeMap::new();
        for row in self.read_rows::<Day>(&endpoint, "65536")? {
            ensure!(
                row.property == property.label()
                    && (range.start..=range.end).contains(&row.business_date)
                    && daily.insert(row.business_date, row.data).is_none(),
                "Respons Sales Production berisi baris ganda atau di luar cakupan."
            );
        }
        Ok(daily)
    }
}

pub(crate) fn pilot_coverage(out: &mut String) {
    writeln!(
        out,
        "Cakupan sumber live VHP via Supabase: GRÜN Uluwatu · {PILOT_DATE} WITA (produksi harian dan Pick Up)."
    )
    .unwrap();
}

pub(crate) fn answer_period(
    out: &mut String,
    source: Option<&SalesSource>,
    now: DateTime<FixedOffset>,
    property: Property,
    range: DateRange,
    show_channels: bool,
) {
    let fixture = source.filter(|source| source.has_period_fixture());
    let label = if fixture.is_some() { " (sintetis)" } else { "" };
    writeln!(out, "## Sales Production · {}{label}\n\nPeriode pembuatan booking {}–{} WITA (Asia/Makassar).\n",
        property.label(), range.start, range.end).unwrap();
    let Some(fixture) = fixture else {
        writeln!(out, "Sales Production: {UNAVAILABLE}.").unwrap();
        if show_channels {
            writeln!(out, "Pick Up Report: {UNAVAILABLE}.").unwrap();
        }
        pilot_coverage(out);
        return;
    };
    writeln!(out, "Sumber fixture agregat sintetis · {VIEW}.\n").unwrap();
    let today = now.with_timezone(&WITA).date_naive();
    if range.end > today {
        writeln!(
            out,
            "Sales Production: {UNAVAILABLE} · periode mencakup tanggal yang belum berjalan."
        )
        .unwrap();
        return;
    }
    let daily = match fixture.read_period(property, range) {
        Ok(rows) => rows,
        Err(error) => {
            eprintln!("{error}");
            writeln!(out, "Sales Production: {UNAVAILABLE}.").unwrap();
            return;
        }
    };
    let format_adr =
        |idr, nights| adr(Some(idr), Some(nights)).unwrap_or_else(|| UNAVAILABLE.to_owned());
    out.push_str("| Tanggal WITA | Booking | Room nights | Revenue booked IDR | ADR IDR | Pemuatan WITA | Status |\n| --- | --- | --- | --- | --- | --- | --- |\n");
    let mut totals = Some([0; 3]);
    let mut channels = show_channels.then(BTreeMap::new);
    let mut complete = true;
    for date in range.dates() {
        let day = daily.get(&date);
        if let Some((day, (values @ [bookings, nights, idr], loaded))) =
            day.and_then(|day| Some((day, day.available(date, now)?)))
        {
            let status = match (
                day.daily.is_complete == Some(true),
                date < today,
                values == [0; 3],
            ) {
                (_, false, true) => "nol terkonfirmasi pada pemuatan ini · hari berjalan",
                (_, _, true) => "nol terkonfirmasi",
                (true, true, false) => "lengkap",
                _ => "parsial",
            };
            complete &= day.daily.is_complete == Some(true) && date < today;
            let loaded_text = loaded.format("%Y-%m-%d %H:%M:%S");
            writeln!(
                out,
                "| {date} | {bookings} | {nights} | {idr} | {} | {loaded_text} | {status} |",
                format_adr(idr, nights)
            )
            .unwrap();
            totals = totals.and_then(|total| add_metrics(total, values));
            channels =
                channels.and_then(|channels| add_day_channels(channels, day, values, loaded));
        } else {
            writeln!(out, "| {date} | — | — | — | — | — | {UNAVAILABLE} |").unwrap();
            totals = None;
            channels = None;
            complete = false;
        }
    }
    if let Some([bookings, nights, idr]) = totals {
        let status = if complete { "lengkap" } else { "parsial" };
        writeln!(out, "\nTotal periode ({status}): {bookings} booking · {nights} room nights · revenue booked IDR {idr} · ADR IDR {}.", format_adr(idr, nights)).unwrap();
    } else {
        writeln!(out, "\nTotal periode: {UNAVAILABLE}.").unwrap();
    }
    if show_channels {
        out.push_str("\n### Pick Up Report\n\n");
        if let Some((total, channels)) = totals.zip(channels) {
            write_pickup_table(out, total, channels);
            out.push_str(
                "Total kanal cocok dengan total harian pada pemuatan masing-masing tanggal.\n",
            );
        } else {
            writeln!(
                out,
                "{UNAVAILABLE} · total atau pemuatan kanal belum cocok untuk seluruh periode."
            )
            .unwrap();
        }
    }
}

fn add_day_channels<'a>(
    mut channels: BTreeMap<Option<&'a str>, [u64; 3]>,
    day: &'a Day,
    values: [u64; 3],
    loaded: DateTime<FixedOffset>,
) -> Option<BTreeMap<Option<&'a str>, [u64; 3]>> {
    let pickup = day.pick_up.as_ref()?;
    if pickup.last_loaded_at != loaded || pickup_totals(&pickup.channels)? != values {
        return None;
    }
    for row in &pickup.channels {
        let total = channels
            .entry(row.source_of_business.as_deref())
            .or_default();
        *total = add_metrics(*total, row.metrics()?)?;
    }
    Some(channels)
}
