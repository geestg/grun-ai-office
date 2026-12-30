use std::{collections::BTreeMap, fmt::Write};

use anyhow::{Result, ensure};
use chrono::{DateTime, FixedOffset, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::{
    sales_production::{WITA, adr},
    sales_scope::{DateRange, Property},
    sales_v3::{Brief, PickUpChannel, add_metrics, pickup_totals, write_pickup_table},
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

pub(crate) fn coverage() -> String {
    format!(
        "Cakupan sumber live VHP via Supabase: GRÜN Uluwatu · {PILOT_DATE} WITA (produksi harian dan Pick Up)."
    )
}

pub(crate) fn pilot_coverage(out: &mut String) {
    writeln!(out, "{}", coverage()).unwrap();
}

/// Produksi satu tanggal booking yang sudah lolos pemeriksaan pemuatan. Hanya agregat, tanpa data tamu.
#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Produced {
    pub(crate) metrics: [u64; 3],
    pub(crate) loaded: DateTime<FixedOffset>,
    pub(crate) complete: bool,
    /// Kosong bila total kanal tidak cocok dengan angka harian pada pemuatan yang sama.
    pub(crate) channels: Option<Vec<ChannelMetrics>>,
    pub(crate) channels_failed: bool,
}

type ChannelMetrics = (Option<String>, [u64; 3]);

fn channel_metrics(rows: &[PickUpChannel]) -> Option<Vec<ChannelMetrics>> {
    rows.iter()
        .map(|row| Some((row.source_of_business.clone(), row.metrics()?)))
        .collect()
}

impl SalesSource {
    pub(crate) fn synthetic(&self) -> bool {
        self.credentials.is_none()
    }

    /// Tanggal booking terbaru yang boleh dibaca untuk briefing pada `date`.
    pub(crate) fn latest_booking_date(&self, date: NaiveDate) -> NaiveDate {
        if self.has_period_fixture() {
            date.pred_opt().unwrap_or(date)
        } else {
            PILOT_DATE.min(date)
        }
    }

    /// `None` berarti permintaan di luar cakupan dan sumber tidak dipanggil.
    pub(crate) fn produced(
        &self,
        property: Property,
        range: DateRange,
        window: DateRange,
        now: DateTime<FixedOffset>,
    ) -> Result<Option<BTreeMap<NaiveDate, Produced>>> {
        let today = now.with_timezone(&WITA).date_naive();
        if self.has_period_fixture() {
            if range.end > today {
                return Ok(None);
            }
            let days = self.read_period(property, window)?;
            return Ok(Some(
                days.into_iter()
                    .filter_map(|(date, day)| {
                        let (metrics, loaded) = day.available(date, now)?;
                        let channels = day.pick_up.as_ref().filter(|pick_up| {
                            pick_up.last_loaded_at == loaded
                                && pickup_totals(&pick_up.channels) == Some(metrics)
                        });
                        Some((date, Produced {
                            metrics,
                            loaded,
                            complete: day.daily.is_complete == Some(true),
                            channels: channels.and_then(|pick_up| channel_metrics(&pick_up.channels)),
                            channels_failed: false,
                        }))
                    })
                    .collect(),
            ));
        }
        if property != Property::Uluwatu || range != DateRange::day(PILOT_DATE) {
            return Ok(None);
        }
        let mut days = BTreeMap::new();
        let Some(daily) = self.read::<DailySales>(&self.endpoint)? else {
            return Ok(Some(days));
        };
        let found = daily
            .last_loaded_at
            .filter(|at| *at <= now && at.with_timezone(&WITA).date_naive() >= PILOT_DATE)
            .and_then(|loaded| {
                Some((loaded, [daily.bookings?, daily.room_nights?, daily.revenue_booked_idr?]))
            });
        if let Some((loaded, metrics)) = found {
            // Kanal adalah rincian; kegagalannya tidak menyembunyikan angka harian.
            let (brief, channels_failed) = match self.v3_endpoint.as_ref().map(|endpoint| self.read::<Brief>(endpoint)).transpose() {
                Ok(brief) => (brief.flatten(), false),
                Err(error) => {
                    eprintln!("{error}");
                    (None, true)
                }
            };
            let channels = brief
                .as_ref()
                .and_then(|brief| brief.pilot_channels(now, &daily))
                .and_then(channel_metrics);
            days.insert(PILOT_DATE, Produced {
                metrics,
                loaded,
                complete: daily.is_complete == Some(true),
                channels,
                channels_failed,
            });
        }
        Ok(Some(days))
    }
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
