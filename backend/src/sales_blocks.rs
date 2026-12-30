//! Blok laporan Sales Production menurut acuan "Grün · Sales Production". Panel Reporting Desk
//! dan chat memakai struktur yang sama, jadi angkanya tidak dihitung dua kali.

use crate::{
    sales_production::{WITA, adr},
    sales_scope::{DateRange, Property, Selection},
    sales_v3::{add_metrics, channel_label, vhp_group},
    supabase_sales::{Produced, SalesSource},
};
use chrono::{DateTime, Days, FixedOffset, NaiveDate};
use serde::Serialize;
use std::{collections::BTreeMap, fmt::Write};

const UNAVAILABLE: &str = "data belum tersedia";
const PROPERTIES: [Property; 3] = [Property::Uluwatu, Property::Canggu, Property::Ubud];
/// Acuan menampilkan sedikitnya 14 tanggal pada Day by day.
const WINDOW: u64 = 14;
pub(crate) const UNVERIFIED: &str = "belum terverifikasi";
const CAPACITY_NOTE: &str = "Target delapan puluh persen belum terverifikasi. Jumlah kamar yang dapat dijual berbeda antaracuan dan belum dikonfirmasi.";

/// Kamar yang dapat dijual menurut inventaris resmi, beserta tanggal berlakunya.
#[derive(Clone, Copy)]
pub(crate) struct Capacity {
    property: Property,
    rooms: u32,
    from: NaiveDate,
    /// `None` berarti masih berlaku.
    until: Option<NaiveDate>,
    source: &'static str,
}

/// Hanya inventaris yang sudah dikonfirmasi pemiliknya. Angka 67, 15, dan 3 di Issue #18 adalah
/// parameter rancangan, jadi tidak dicatat di sini. Lihat contracts/sales-production-scope.md.
const CAPACITIES: &[Capacity] = &[];

impl Capacity {
    fn need(self) -> f64 {
        f64::from(self.rooms) * 0.8
    }

    fn covers(self, property: Property, range: DateRange) -> bool {
        self.property == property
            && self.from <= range.start
            && self.until.is_none_or(|until| range.end <= until)
    }

    fn note(self) -> String {
        format!(
            "Target delapan puluh persen dari {} kamar yang dapat dijual di {} menurut {}, berlaku sejak {}.",
            self.rooms, self.property.label(), self.source, self.from
        )
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Blocks {
    fill: bool,
    channels: bool,
    days: bool,
    rooms: bool,
    otb: bool,
    hours: bool,
}

impl Blocks {
    pub(crate) const ALL: Self = Self {
        fill: true,
        channels: true,
        days: true,
        rooms: true,
        otb: true,
        hours: true,
    };

    /// Nama blok yang juga dipakai di luar laporan ("day by day", "channels") perlu istilah penjualan.
    pub(crate) fn asked(question: &str) -> Option<Self> {
        let has = |phrases: &[&str]| phrases.iter().any(|phrase| question.contains(phrase));
        if has(&["sales production lengkap"]) {
            return Some(Self::ALL);
        }
        let words = || question.split(|c: char| !c.is_alphanumeric());
        let fill = has(&["fill-up target", "fill up target", "target fill-up", "target hunian"]);
        let rooms = has(&ROOM_PRODUCTION_NAMES);
        let otb = words().any(|word| word == "otb") || has(&["on the books"]);
        let sales = fill
            || otb
            || words().any(|word| {
                matches!(word, "sales" | "produksi" | "penjualan" | "booking" | "revenue" | "blok")
            });
        let asked = Self {
            fill,
            rooms,
            otb,
            channels: sales
                && words().any(|word| word == "channels")
                && !has(&["sales by channels"]),
            days: sales && has(&["day by day"]),
            hours: sales && has(&["hour by hour"]),
        };
        (asked != Self::default()).then_some(asked)
    }

    /// Hanya blok berbasis tanggal booking yang punya sumber, jadi yang lain tidak memicu kueri.
    pub(crate) fn reads(self) -> bool {
        self.fill || self.channels || self.days
    }

    /// Room Production memakai tanggal inap, jadi tidak pernah dijawab dengan angka Pick Up.
    pub(crate) fn room_production(self) -> bool {
        self.rooms
    }
}

#[derive(Clone, Serialize)]
struct Metrics {
    bookings: u64,
    room_nights: u64,
    revenue_idr: u64,
    adr_idr: Option<String>,
}

impl From<[u64; 3]> for Metrics {
    fn from([bookings, room_nights, revenue_idr]: [u64; 3]) -> Self {
        Self {
            bookings,
            room_nights,
            revenue_idr,
            adr_idr: adr(Some(revenue_idr), Some(room_nights)),
        }
    }
}

#[derive(Serialize)]
struct Channel {
    label: String,
    group: &'static str,
    #[serde(flatten)]
    metrics: Metrics,
    /// Porsi revenue dalam persen, satu desimal.
    share: Option<f64>,
}

#[derive(Serialize)]
struct Day {
    date: NaiveDate,
    room_nights: Option<u64>,
}

#[derive(Serialize)]
struct Fill {
    property: &'static str,
    /// Kosong selama kapasitas resminya belum dikonfirmasi untuk periode ini.
    rooms: Option<u32>,
    need: Option<f64>,
    sold: Option<f64>,
    percent: Option<u64>,
}

#[derive(Serialize)]
pub(crate) struct Gap {
    pub(crate) block: &'static str,
    pub(crate) needs: &'static str,
}

#[derive(Serialize)]
pub(crate) struct SalesReport {
    property: &'static str,
    period_start: NaiveDate,
    period_end: NaiveDate,
    synthetic: bool,
    source: &'static str,
    loaded_at: Option<String>,
    #[serde(skip)]
    loaded: Option<DateTime<FixedOffset>>,
    /// "lengkap", "parsial", "belum tersedia", atau "gagal dibaca".
    status: &'static str,
    coverage: Option<String>,
    totals: Option<Metrics>,
    fill: Vec<Fill>,
    capacity_note: String,
    channels: Option<Vec<Channel>>,
    channels_failed: bool,
    days: Vec<Day>,
    gaps: Vec<Gap>,
    /// Versi snapshot yang menjadi dasar angka ini. Kosong untuk pembacaan langsung.
    snapshot_version: Option<u32>,
}

pub(crate) const ROOM_PRODUCTION_NAMES: [&str; 2] = ["room production", "produksi kamar"];
pub(crate) const ROOM_PRODUCTION: Gap = Gap {
    block: "Room Production",
    needs: "Perlu kamar terjual dan revenue per malam inap yang sudah lewat. View yang diizinkan hanya memuat tanggal booking.",
};

pub(crate) const ON_THE_BOOKS: Gap = Gap {
    block: "On the books",
    needs: "Perlu kamar terisi per tanggal inap (kedatangan sampai sebelum keberangkatan). View yang diizinkan hanya memuat tanggal booking.",
};
const HOURS: Gap = Gap {
    block: "Today, hour by hour",
    needs: "VHP mencatat tanggal booking tanpa jam, dan chat WhatsApp per jam belum diizinkan.",
};
const OTHERS: [Gap; 2] = [
    Gap {
        block: "Pembanding tahun lalu dan jumlah pembatalan",
        needs: "Belum ada di view yang diizinkan. Booking batal dan complimentary sudah dikecualikan dari angka di atas.",
    },
    Gap {
        block: "Google Ads dan Meta Ads",
        needs: "Kontrak data sudah disiapkan. Akun belum dihubungkan.",
    },
];

fn tenth(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Membaca sumber bila cakupannya diizinkan. Panggil dari thread blocking.
pub(crate) fn read(
    source: Option<&SalesSource>,
    property: Property,
    range: DateRange,
    now: DateTime<FixedOffset>,
    blocks: Blocks,
) -> SalesReport {
    let found = source
        .filter(|_| blocks.reads())
        .map(|source| fetch(source, property, range, now))
        .transpose();
    let (days, failed) = match found {
        Ok(days) => (days.flatten(), false),
        Err(error) => {
            eprintln!("{error}");
            (None, true)
        }
    };
    let synthetic = source.is_some_and(SalesSource::synthetic);
    rebuild(property, range, days, now, synthetic, failed)
}

/// Tanggal yang tampil di Day by day untuk periode ini.
fn window(range: DateRange) -> DateRange {
    let length = range.dates().count() as u64;
    DateRange { start: range.end - Days::new(length.max(WINDOW) - 1), end: range.end }
}

/// Agregat sumber untuk satu laporan. `None` berarti di luar cakupan dan sumber tidak dipanggil.
pub(crate) fn fetch(
    source: &SalesSource,
    property: Property,
    range: DateRange,
    now: DateTime<FixedOffset>,
) -> anyhow::Result<Option<BTreeMap<NaiveDate, Produced>>> {
    source.produced(property, range, window(range), now)
}

/// Laporan dari agregat yang sudah dibaca, langsung dari sumber atau dari snapshot.
pub(crate) fn rebuild(
    property: Property,
    range: DateRange,
    days: Option<BTreeMap<NaiveDate, Produced>>,
    now: DateTime<FixedOffset>,
    synthetic: bool,
    failed: bool,
) -> SalesReport {
    build(property, range, window(range), days, now, synthetic, failed, CAPACITIES)
}

#[allow(clippy::too_many_arguments)]
fn build(
    property: Property,
    range: DateRange,
    window: DateRange,
    days: Option<BTreeMap<NaiveDate, Produced>>,
    now: DateTime<FixedOffset>,
    synthetic: bool,
    failed: bool,
    capacities: &[Capacity],
) -> SalesReport {
    let covered = days.is_some();
    let days = days.unwrap_or_default();
    let selected: Option<Vec<_>> = range.dates().map(|date| days.get(&date)).collect();
    let totals = selected.as_ref().and_then(|days| {
        days.iter().try_fold([0; 3], |total, day| add_metrics(total, day.metrics))
    });
    let channels = selected.as_ref().zip(totals).and_then(|(days, totals)| {
        let mut merged: BTreeMap<Option<&str>, [u64; 3]> = BTreeMap::new();
        for day in days {
            for (label, metrics) in day.channels.as_ref()? {
                let total = merged.entry(label.as_deref()).or_default();
                *total = add_metrics(*total, *metrics)?;
            }
        }
        let mut rows: Vec<_> = merged
            .into_iter()
            .map(|(label, metrics)| Channel {
                label: channel_label(label),
                group: vhp_group(label),
                metrics: metrics.into(),
                share: (totals[2] > 0)
                    .then(|| tenth(metrics[2] as f64 * 100.0 / totals[2] as f64)),
            })
            .collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.metrics.revenue_idr));
        Some(rows)
    });
    // Pemuatan paling lama membatasi kesegaran seluruh periode.
    let loaded = selected.as_ref().and_then(|days| days.iter().map(|day| day.loaded).min());
    let sold = totals.map(|total| total[1] as f64 / range.dates().count() as f64);
    let today = now.with_timezone(&WITA).date_naive();
    let complete = range.end < today
        && selected.as_ref().is_some_and(|days| days.iter().all(|day| day.complete));
    let capacity = |item| capacities.iter().copied().find(|known| known.covers(item, range));
    SalesReport {
        property: property.label(),
        period_start: range.start,
        period_end: range.end,
        synthetic,
        source: if synthetic { "Fixture sintetis" } else { "VHP via Supabase" },
        loaded,
        loaded_at: loaded.map(|at| at.with_timezone(&WITA).format("%Y-%m-%d %H:%M:%S WITA").to_string()),
        status: match (failed, totals.is_some(), complete) {
            (true, ..) => "gagal dibaca",
            (_, false, _) => "belum tersedia",
            (_, _, true) => "lengkap",
            _ => "parsial",
        },
        coverage: (!covered && !failed).then(crate::supabase_sales::coverage),
        fill: PROPERTIES
            .into_iter()
            .map(|item| {
                let sold = sold.filter(|_| item == property);
                let need = capacity(item).map(Capacity::need);
                Fill {
                    property: item.label(),
                    rooms: capacity(item).map(|known| known.rooms),
                    need: need.map(tenth),
                    sold: sold.map(tenth),
                    percent: sold.zip(need).map(|(sold, need)| (sold / need * 100.0).round() as u64),
                }
            })
            .collect(),
        capacity_note: capacity(property).map_or_else(|| CAPACITY_NOTE.into(), Capacity::note),
        totals: totals.map(Metrics::from),
        channels,
        channels_failed: selected
            .as_ref()
            .is_some_and(|days| days.iter().any(|day| day.channels_failed)),
        days: window
            .dates()
            .map(|date| Day {
                date,
                room_nights: days.get(&date).map(|day| day.metrics[1]),
            })
            .collect(),
        gaps: [ROOM_PRODUCTION, ON_THE_BOOKS, HOURS].into_iter().chain(OTHERS).collect(),
        snapshot_version: None,
    }
}

impl SalesReport {
    pub(crate) fn with_snapshot(mut self, version: u32) -> Self {
        self.snapshot_version = Some(version);
        self
    }

    pub(crate) fn business_date(&self) -> NaiveDate {
        self.period_end
    }

    pub(crate) fn failed(&self) -> bool {
        self.status == "gagal dibaca" || self.channels_failed
    }

    pub(crate) fn status(&self) -> &'static str {
        self.status
    }

    pub(crate) fn source(&self) -> &'static str {
        self.source
    }

    pub(crate) fn loaded(&self) -> Option<DateTime<FixedOffset>> {
        self.loaded
    }

    /// Booking, room nights, revenue, dan ADR.
    pub(crate) fn figures(&self) -> Option<(u64, u64, u64, Option<f64>)> {
        let total = self.totals.as_ref()?;
        let adr = total.adr_idr.as_deref().and_then(|adr| adr.parse().ok());
        Some((total.bookings, total.room_nights, total.revenue_idr, adr))
    }

    /// Target room nights per hari dan capaiannya dalam persen. `None` bila kapasitasnya belum dikonfirmasi.
    pub(crate) fn target(&self) -> Option<(f64, u64)> {
        let row = self.fill.iter().find(|row| row.property == self.property)?;
        row.need.zip(row.percent)
    }

    pub(crate) fn capacity_note(&self) -> &str {
        &self.capacity_note
    }

    /// Kanal, room nights, revenue, dan porsi revenue dalam persen.
    pub(crate) fn channel_rows(&self) -> impl Iterator<Item = (&str, u64, u64, Option<f64>)> {
        self.channels
            .iter()
            .flatten()
            .map(|row| (row.label.as_str(), row.metrics.room_nights, row.metrics.revenue_idr, row.share))
    }

    /// Angka yang tampil di panel, termasuk ADR yang dibulatkan, untuk penjaga pesan ke Luna.
    pub(crate) fn shown(&self) -> Option<String> {
        self.totals.as_ref()?;
        let mut text = self.markdown(Blocks::ALL);
        let rows = self.channels.iter().flatten().map(|row| &row.metrics);
        for adr in rows.chain(&self.totals).filter_map(|metrics| metrics.adr_idr.as_deref()) {
            writeln!(text, "- ADR: IDR {:.0}", adr.parse::<f64>().unwrap_or_default().round()).unwrap();
        }
        Some(text)
    }

    pub(crate) fn markdown(&self, blocks: Blocks) -> String {
        let mut out = String::new();
        let label = if self.synthetic { " (sintetis)" } else { "" };
        let period = if self.period_start == self.period_end {
            self.period_start.to_string()
        } else {
            format!("{} sampai {}", self.period_start, self.period_end)
        };
        writeln!(out, "## Sales Production · {}{label}\n", self.property).unwrap();
        if blocks.reads() {
            writeln!(out, "### Pick Up\n\nTanggal booking {period} WITA. Booking batal dan complimentary tidak dihitung.").unwrap();
            self.summary(&mut out);
        }
        if blocks.fill {
            self.fill_up(&mut out);
        }
        if blocks.channels {
            self.channel_table(&mut out);
        }
        if blocks.days {
            self.day_by_day(&mut out);
        }
        for (asked, gap) in [(blocks.rooms, &ROOM_PRODUCTION), (blocks.otb, &ON_THE_BOOKS), (blocks.hours, &HOURS)] {
            if asked {
                writeln!(out, "\n### {}\n\n{UNAVAILABLE}. {}", gap.block, gap.needs).unwrap();
            }
        }
        if blocks == Blocks::ALL {
            for gap in &OTHERS {
                writeln!(out, "\n### {}\n\n{UNAVAILABLE}. {}", gap.block, gap.needs).unwrap();
            }
        }
        out
    }

    fn summary(&self, out: &mut String) {
        let loaded = self.loaded_at.as_deref().unwrap_or(UNAVAILABLE);
        let version = self.snapshot_version.map_or_else(String::new, |version| format!(" · snapshot v{version}"));
        writeln!(out, "Sumber {} · pemuatan {loaded} · status {}{version}.\n", self.source, self.status).unwrap();
        match &self.totals {
            Some(total) => writeln!(
                out,
                "- Booking: {}\n- Room nights: {}\n- Revenue booked: IDR {}\n- ADR: {}",
                total.bookings,
                total.room_nights,
                total.revenue_idr,
                idr(total.adr_idr.as_deref()),
            )
            .unwrap(),
            None if self.status == "gagal dibaca" => writeln!(
                out,
                "Produksi: {UNAVAILABLE}. Supabase gagal dibaca, silakan ulangi."
            )
            .unwrap(),
            None => writeln!(out, "Produksi: {UNAVAILABLE}.").unwrap(),
        }
        if let Some(coverage) = &self.coverage {
            writeln!(out, "{coverage}").unwrap();
        }
    }

    fn fill_up(&self, out: &mut String) {
        out.push_str("\n### Fill-up target\n\n");
        // Target tanpa produksi bukan hasil pembacaan sumber.
        if self.totals.is_none() {
            writeln!(out, "{UNAVAILABLE}.").unwrap();
            return;
        }
        out.push_str("| Properti | Room nights terjual per hari | Target per hari | Capaian |\n| --- | --- | --- | --- |\n");
        for row in &self.fill {
            let sold = row.sold.map_or_else(|| UNAVAILABLE.to_owned(), |sold| sold.to_string());
            let percent = row.percent.map_or_else(|| "—".to_owned(), |percent| format!("{percent}%"));
            let need = row.need.map_or_else(|| UNVERIFIED.to_owned(), |need| need.to_string());
            writeln!(out, "| {} | {sold} | {need} | {percent} |", row.property).unwrap();
        }
        writeln!(out, "\n{}", self.capacity_note).unwrap();
    }

    fn channel_table(&self, out: &mut String) {
        out.push_str("\n### Channels\n\n");
        if self.channels_failed {
            writeln!(out, "{UNAVAILABLE}. Rincian kanal gagal dibaca dari Supabase, silakan ulangi.").unwrap();
            return;
        }
        let Some((rows, total)) = self.channels.as_ref().zip(self.totals.as_ref()) else {
            writeln!(out, "{UNAVAILABLE}. Kanal hanya tampil bila totalnya cocok dengan view harian pada pemuatan yang sama.").unwrap();
            return;
        };
        out.push_str("| Kanal VHP | Grup | Booking | Room nights | Revenue booked IDR | ADR IDR | Porsi revenue |\n| --- | --- | --- | --- | --- | --- | --- |\n");
        for row in rows {
            let share = row.share.map_or_else(|| "—".to_owned(), |share| format!("{share}%"));
            writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} | {share} |",
                row.label.replace('|', "\\|"),
                row.group,
                row.metrics.bookings,
                row.metrics.room_nights,
                row.metrics.revenue_idr,
                row.metrics.adr_idr.as_deref().unwrap_or("—"),
            )
            .unwrap();
        }
        writeln!(
            out,
            "| Total | | {} | {} | {} | {} | |\n\nTotal kanal cocok dengan view harian pada pemuatan yang sama.",
            total.bookings,
            total.room_nights,
            total.revenue_idr,
            total.adr_idr.as_deref().unwrap_or("—"),
        )
        .unwrap();
    }

    fn day_by_day(&self, out: &mut String) {
        out.push_str("\n### Day by day\n\n");
        let known: Vec<_> = self
            .days
            .iter()
            .filter_map(|day| Some((day.date, day.room_nights?)))
            .collect();
        if !known.is_empty() {
            out.push_str("| Tanggal booking WITA | Room nights |\n| --- | --- |\n");
            for (date, nights) in &known {
                writeln!(out, "| {date} | {nights} |").unwrap();
            }
            out.push('\n');
        }
        let missing = self.days.len() - known.len();
        if missing > 0 {
            writeln!(
                out,
                "{missing} dari {} tanggal sampai {}: {UNAVAILABLE}.",
                self.days.len(),
                self.period_end
            )
            .unwrap();
        }
    }
}

fn idr(value: Option<&str>) -> String {
    value.map_or_else(|| UNAVAILABLE.to_owned(), |value| format!("IDR {value}"))
}

/// Permintaan panel memakai aturan properti dan periode yang sama dengan chat.
pub(crate) fn panel_selection(property: &str, period: &str) -> Result<Selection, &'static str> {
    let request = format!("{property} {period}").to_lowercase();
    let words: Vec<_> = request
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    Selection::parse(&words, true).unwrap_or(Err(crate::sales_scope::CHOOSE_SCOPE))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn produced(metrics: [u64; 3], channels: &[(&str, [u64; 3])]) -> Produced {
        Produced {
            metrics,
            loaded: DateTime::parse_from_rfc3339("2026-12-29T10:57:19Z").unwrap(),
            complete: false,
            channels_failed: false,
            channels: Some(
                channels.iter().map(|(label, metrics)| (Some((*label).to_owned()), *metrics)).collect(),
            ),
        }
    }

    fn report(range: DateRange, days: Option<BTreeMap<NaiveDate, Produced>>) -> SalesReport {
        let window = DateRange { start: range.end - Days::new(13), end: range.end };
        let now = DateTime::parse_from_rfc3339("2026-12-29T12:00:00Z").unwrap();
        build(Property::Uluwatu, range, window, days, now, false, false, CAPACITIES)
    }

    #[test]
    fn one_day_matches_the_reference_formulas() {
        let date = day("2026-12-22");
        let days = BTreeMap::from([(
            date,
            produced([12, 31, 100_000], &[("OTA", [8, 20, 64_300]), ("RSV BY WHATSAPP", [4, 11, 35_700])]),
        )]);
        let report = report(DateRange::day(date), Some(days));
        assert_eq!((report.status, report.fill[0].sold), ("parsial", Some(31.0)));
        assert_eq!((report.fill[1].percent, report.fill[2].sold), (None, None));
        let channels = report.channels.as_ref().unwrap();
        assert_eq!((channels[0].group, channels[0].share), ("OTA", Some(64.3)));
        assert_eq!((channels[1].group, channels[1].metrics.adr_idr.as_deref()), ("Direct", Some("3245.45")));
        assert_eq!(report.days.iter().filter(|day| day.room_nights.is_none()).count(), 13);
        let text = report.markdown(Blocks::ALL);
        for part in [
            "Tanggal booking 2026-12-22 WITA",
            "pemuatan 2026-12-29 18:57:19 WITA · status parsial",
            "| GRÜN Uluwatu | 31 | belum terverifikasi | — |",
            "| GRÜN Canggu | data belum tersedia | belum terverifikasi | — |",
            "Target delapan puluh persen belum terverifikasi.",
            "| OTA | OTA | 8 | 20 | 64300 | 3215.00 | 64.3% |",
            "13 dari 14 tanggal sampai 2026-12-22: data belum tersedia.",
            "### On the books\n\ndata belum tersedia",
            "### Today, hour by hour\n\ndata belum tersedia",
        ] {
            assert!(text.contains(part), "{part}\n{text}");
        }
    }

    #[test]
    fn a_target_needs_confirmed_capacity_for_the_property_and_period() {
        let date = day("2026-12-22");
        let known = Capacity {
            property: Property::Uluwatu,
            rooms: 50,
            from: day("2026-12-01"),
            until: Some(day("2026-12-31")),
            source: "inventaris uji",
        };
        let report = |capacities: &[Capacity]| {
            let days = BTreeMap::from([(date, produced([12, 31, 100_000], &[("OTA", [12, 31, 100_000])]))]);
            let now = DateTime::parse_from_rfc3339("2026-12-29T12:00:00Z").unwrap();
            let range = DateRange::day(date);
            build(Property::Uluwatu, range, range, Some(days), now, false, false, capacities)
        };
        let verified = report(&[known]);
        assert_eq!(verified.target(), Some((40.0, 78)));
        assert_eq!((verified.fill[0].rooms, verified.fill[1].need), (Some(50), None));
        let text = verified.markdown(Blocks::ALL);
        assert!(text.contains("| GRÜN Uluwatu | 31 | 40 | 78% |"), "{text}");
        assert!(text.contains("50 kamar yang dapat dijual di GRÜN Uluwatu menurut inventaris uji, berlaku sejak 2026-12-01"));

        // Kapasitas properti lain atau di luar masa berlaku tidak dipakai, dan angka aktual tetap tampil.
        for other in [
            Capacity { property: Property::Canggu, ..known },
            Capacity { from: day("2026-12-23"), ..known },
            Capacity { until: Some(day("2026-12-21")), ..known },
        ] {
            let report = report(&[other]);
            assert_eq!((report.target(), report.fill[0].sold), (None, Some(31.0)));
            assert_eq!(report.capacity_note, CAPACITY_NOTE);
        }
        assert!(CAPACITIES.is_empty(), "isi hanya setelah inventaris resmi dan tanggal berlakunya dikonfirmasi");
    }

    #[test]
    fn a_failed_channel_read_is_not_reported_as_a_mismatch() {
        let date = day("2026-12-22");
        let mut row = produced([1, 2, 300], &[]);
        (row.channels, row.channels_failed) = (None, true);
        let text = report(DateRange::day(date), Some(BTreeMap::from([(date, row)]))).markdown(Blocks::ALL);
        assert!(text.contains("Rincian kanal gagal dibaca") && text.contains("- Booking: 1"), "{text}");
    }

    #[test]
    fn a_missing_date_hides_period_totals() {
        let range = DateRange { start: day("2026-12-21"), end: day("2026-12-22") };
        let days = BTreeMap::from([(range.end, produced([1, 2, 300], &[("OTA", [1, 2, 300])]))]);
        let report = report(range, Some(days));
        assert!(report.totals.is_none() && report.channels.is_none() && report.fill[0].sold.is_none());
        assert_eq!(report.days.last().unwrap().room_nights, Some(2));
        assert_eq!(report.status, "belum tersedia");
    }

    #[test]
    fn blocks_are_named_explicitly() {
        assert!(Blocks::asked("tampilkan sales production lengkap uluwatu 22 desember 2026") == Some(Blocks::ALL));
        let otb = Blocks::asked("on the books uluwatu").unwrap();
        assert!(otb.otb && !otb.reads());
        let rooms = Blocks::asked("berapa revenue room production uluwatu 22 desember 2026").unwrap();
        assert!(rooms.room_production() && !rooms.reads(), "tanggal inap tidak dijawab dengan Pick Up");
        for other in [
            "tampilkan pick up uluwatu, rinci per kanal",
            "buat caption acara nonton football di uluwatu",
            "buatkan itinerary day by day untuk tamu di ubud 22 desember 2026",
            "jelaskan distribution channels untuk canggu",
            "sales by channels uluwatu",
        ] {
            assert!(Blocks::asked(other).is_none(), "{other}");
        }
        assert!(Blocks::asked("channels sales production uluwatu 22 desember 2026").unwrap().channels);
        assert!(panel_selection("Uluwatu", "2026-12-22").is_ok());
        assert!(panel_selection("Uluwatu", "20 sampai 22 desember 2026").is_err());
        assert!(panel_selection("Seminyak", "kemarin").is_err());
    }
}
