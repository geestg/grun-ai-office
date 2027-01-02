//! Blok laporan Sales Production menurut acuan "Grün · Sales Production". Panel Reporting Desk
//! dan chat memakai struktur yang sama, jadi angkanya tidak dihitung dua kali.

use crate::{
    sales_production::{WITA, adr},
    sales_scope::{DateRange, Property, Selection},
    sales_v3::{add_metrics, channel_label, mix_group, vhp_group},
    supabase_sales::{Produced, SalesSource},
};
use chrono::{DateTime, Datelike, Days, FixedOffset, Months, NaiveDate};
use serde::Serialize;
use std::{collections::BTreeMap, fmt::Write};

pub(crate) mod charts;
mod document;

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
    matrix: bool,
    by_channel: bool,
}

impl Blocks {
    pub(crate) const ALL: Self = Self {
        fill: true,
        channels: true,
        days: true,
        rooms: true,
        otb: true,
        hours: true,
        matrix: true,
        by_channel: true,
    };
    /// Pick Up tanpa pembanding bulan berjalan per kanal, yang memerlukan tiga pembacaan tambahan.
    pub(crate) const PICK_UP: Self = Self { by_channel: false, ..Self::ALL };

    pub(crate) const ROOMS: Self = Self {
        fill: false, channels: false, days: false, rooms: true, otb: false, hours: false, matrix: false, by_channel: false,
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
            matrix: has(&["property × channel", "property x channel", "properti × kanal", "properti x kanal"]),
            // Laporan funnel v3 membawa Sales by Channels versi workbook sendiri.
            by_channel: has(&["sales by channels"]) && !words().any(|word| matches!(word, "v3" | "funnel")),
            days: sales && has(&["day by day"]),
            hours: sales && has(&["hour by hour"]),
        };
        (asked != Self::default()).then_some(asked)
    }

    /// Hanya blok berbasis tanggal booking yang punya sumber, jadi yang lain tidak memicu kueri.
    pub(crate) fn reads(self) -> bool {
        self.fill || self.channels || self.days || self.matrix
    }

    /// Blok yang dijawab dari sumber produksi, termasuk pembanding bulan berjalan.
    pub(crate) fn answers(self) -> bool {
        self.reads() || self.by_channel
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
    last_year_idr: Option<u64>,
}

/// Satu grup Pick Up Report. Porsinya dari room nights, sesuai acuan.
#[derive(Serialize)]
struct Group {
    label: &'static str,
    #[serde(flatten)]
    metrics: Metrics,
    nights_share: Option<f64>,
}

/// Periode pembanding dengan panjang yang sama. Kosong bila ada tanggal yang tidak terbaca.
#[derive(Serialize)]
struct Comparison {
    label: &'static str,
    start: NaiveDate,
    end: NaiveDate,
    totals: Metrics,
    /// Perubahan periode terpilih terhadap pembanding ini, dalam persen bulat.
    room_nights: Option<i64>,
    revenue: Option<i64>,
    adr: Option<i64>,
}

#[derive(Serialize)]
struct Cell {
    label: String,
    adr_idr: Option<String>,
    per_day: f64,
    /// Kurang dari satu room night per hari: ADR-nya tidak cukup kuat untuk dibandingkan.
    thin: bool,
}

/// Satu properti pada matriks ADR. Kosong bila propertinya di luar cakupan sumber.
#[derive(Serialize)]
struct Column {
    property: &'static str,
    cells: Option<Vec<Cell>>,
}

#[derive(Serialize)]
struct ChannelRow {
    label: String,
    /// Baris jumlah grup atau total.
    total: bool,
    /// Tahun lalu, bulan lalu, bulan ini.
    room_nights: [u64; 3],
    revenue_idr: [u64; 3],
    mom_nights: Option<i64>,
    mom_revenue: Option<i64>,
    yoy_nights: Option<i64>,
    yoy_revenue: Option<i64>,
}

/// Bulan berjalan sampai kemarin, dibanding tanggal yang sama bulan lalu dan tahun lalu.
#[derive(Serialize)]
struct ByChannel {
    /// Tahun lalu, bulan lalu, bulan ini.
    periods: [(NaiveDate, NaiveDate); 3],
    rows: Vec<ChannelRow>,
}

type Read = BTreeMap<NaiveDate, Produced>;

/// Bacaan tambahan di luar properti dan periode terpilih. Kosong untuk laporan dari snapshot.
#[derive(Default)]
struct Context {
    others: Vec<(Property, Read)>,
    previous: Option<Read>,
    last_year: Option<Read>,
    by_channel: Option<ByChannel>,
}

#[derive(Serialize)]
struct Day {
    date: NaiveDate,
    room_nights: Option<u64>,
}

/// Kamar in-house pada satu malam inap yang sudah lewat.
#[derive(Serialize)]
struct StayNight {
    date: NaiveDate,
    rooms: u64,
    complimentary: u64,
    checked_at: DateTime<FixedOffset>,
}

#[derive(Serialize)]
struct Fill {
    property: &'static str,
    /// Kosong selama kapasitas resminya belum dikonfirmasi untuk periode ini.
    rooms: Option<u32>,
    need: Option<f64>,
    sold: Option<f64>,
    percent: Option<u64>,
    last_year: Option<f64>,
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
    comparisons: Vec<Comparison>,
    groups: Option<Vec<Group>>,
    fill: Vec<Fill>,
    capacity_note: String,
    channels: Option<Vec<Channel>>,
    channels_failed: bool,
    matrix: Vec<Column>,
    by_channel: Option<ByChannel>,
    days: Vec<Day>,
    /// Rata-rata room nights per hari, hanya bila semua tanggalnya terbaca.
    day_average: Option<f64>,
    gaps: Vec<Gap>,
    /// Versi snapshot yang menjadi dasar angka ini. Kosong untuk pembacaan langsung.
    snapshot_version: Option<u32>,
    /// Angkanya dari simpanan VHP langsung, bukan dari view Supabase.
    direct: bool,
    /// Room Production. Kosong bila malamnya belum pernah ditarik.
    nights: Vec<StayNight>,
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
pub(crate) const HOURS: Gap = Gap {
    block: "Today, hour by hour",
    needs: "VHP mencatat tanggal booking tanpa jam, dan chat WhatsApp per jam belum boleh dibaca. Sampai keduanya ada, Live Now dan Strength of the Day memakai total hari, bukan jam yang sama.",
};
const COMPARISONS: Gap = Gap {
    block: "Pembanding periode sebelumnya dan tahun lalu",
    needs: "Perlu produksi pada tanggal pembandingnya. Izin baca VHP hanya mencakup 22 Desember 2026.",
};
/// Alasan yang sama untuk simpanan VHP langsung, yang cakupannya tanggal yang pernah ditarik.
const DIRECT_COMPARISONS: Gap = Gap {
    block: COMPARISONS.block,
    needs: "Tanggal pembandingnya belum ditarik dari VHP, atau salah satu harinya dibaca sebelum hari itu selesai.",
};
const DIRECT_BY_CHANNEL: Gap = Gap {
    block: BY_CHANNEL.block,
    needs: "Perlu seluruh tanggal 1 sampai kemarin untuk bulan ini, bulan lalu, dan tahun lalu. Belum semuanya ditarik dari VHP.",
};
const BY_CHANNEL: Gap = Gap {
    block: "Sales by Channels, MoM dan YoY",
    needs: "Perlu produksi per kanal dari tanggal 1 sampai kemarin untuk bulan ini, bulan lalu, dan tahun lalu. Izin baca VHP hanya mencakup 22 Desember 2026.",
};
const OTHERS: [Gap; 3] = [
    Gap {
        block: "Jumlah pembatalan",
        needs: "Belum ada di view yang diizinkan. Booking batal dan complimentary sudah dikecualikan dari angka di atas.",
    },
    Gap {
        block: "WhatsApp Enquiries dan Google Analytics",
        needs: "Chat tamu baru, permintaan kamar, dan sesi situs ada di database grun-resorts, tetapi role pembaca aplikasi belum diberi akses ke agregatnya.",
    },
    Gap {
        block: "Google Ads dan Meta Ads",
        needs: "Kontrak data sudah disiapkan. Akun belum dihubungkan.",
    },
];

fn share(part: u64, whole: u64) -> Option<f64> {
    (whole > 0).then(|| tenth(part as f64 * 100.0 / whole as f64))
}

fn tenth(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Perubahan dalam persen bulat, sesuai acuan. Kosong bila pembandingnya nol.
fn change(now: f64, base: f64) -> Option<i64> {
    (base > 0.0).then(|| ((now / base - 1.0) * 100.0).round() as i64)
}

/// Jumlah periode, hanya bila semua tanggalnya terbaca.
fn total(range: DateRange, days: &Read) -> Option<[u64; 3]> {
    range.dates().try_fold([0; 3], |total, date| add_metrics(total, days.get(&date)?.metrics))
}

type Merged = BTreeMap<Option<String>, [u64; 3]>;

fn merged(range: DateRange, days: &Read) -> Option<Merged> {
    let mut merged = Merged::new();
    for date in range.dates() {
        for (label, metrics) in days.get(&date)?.channels.as_ref()? {
            let total = merged.entry(label.clone()).or_default();
            *total = add_metrics(*total, *metrics)?;
        }
    }
    Some(merged)
}

fn shifted(range: DateRange, days: u64) -> DateRange {
    DateRange { start: range.start - Days::new(days), end: range.end - Days::new(days) }
}

fn length(range: DateRange) -> u64 {
    range.dates().count() as u64
}

/// Tahun lalu berarti hari yang sama 52 minggu sebelumnya.
const LAST_YEAR: u64 = 364;

/// Tanggal 1 sampai kemarin untuk tahun lalu, bulan lalu, dan bulan ini. Bulan yang lebih pendek
/// berhenti di hari terakhirnya.
fn month_to_date(today: NaiveDate) -> [DateRange; 3] {
    let end = today - Days::new(1);
    [12, 1, 0].map(|months| {
        let end = end - Months::new(months);
        DateRange { start: end.with_day(1).expect("tanggal 1 selalu ada"), end }
    })
}

/// Baris per kanal, jumlah per grup Pick Up Report, lalu total.
fn channel_rows(periods: &[Merged; 3]) -> Option<Vec<ChannelRow>> {
    let row = |label: String, total: bool, found: [[u64; 3]; 3]| {
        let [last_year, last_month, now] = found;
        let against = |base: [u64; 3], metric: usize| change(now[metric] as f64, base[metric] as f64);
        ChannelRow {
            label,
            total,
            room_nights: found.map(|metrics| metrics[1]),
            revenue_idr: found.map(|metrics| metrics[2]),
            mom_nights: against(last_month, 1),
            mom_revenue: against(last_month, 2),
            yoy_nights: against(last_year, 1),
            yoy_revenue: against(last_year, 2),
        }
    };
    let add = |left: [[u64; 3]; 3], right: [[u64; 3]; 3]| {
        Some([add_metrics(left[0], right[0])?, add_metrics(left[1], right[1])?, add_metrics(left[2], right[2])?])
    };
    let labels: std::collections::BTreeSet<_> = periods.iter().flat_map(Merged::keys).collect();
    let mut rows = Vec::new();
    let mut all = [[0; 3]; 3];
    for group in PICK_UP_GROUPS {
        let mut members = labels
            .iter()
            .filter(|label| vhp_group(label.as_deref()) == group)
            .map(|label| (*label, periods.each_ref().map(|period| period.get(*label).copied().unwrap_or_default())))
            .collect::<Vec<_>>();
        if members.is_empty() {
            continue;
        }
        members.sort_by_key(|(_, found)| std::cmp::Reverse(found[2][2]));
        let sum = members.iter().try_fold([[0; 3]; 3], |sum, (_, found)| add(sum, *found))?;
        rows.extend(members.into_iter().map(|(label, found)| row(channel_label(label.as_deref()), false, found)));
        rows.push(row(format!("Total {group}"), true, sum));
        all = add(all, sum)?;
    }
    rows.push(row("Total".into(), true, all));
    Some(rows)
}

const PICK_UP_GROUPS: [&str; 4] = ["Direct", "B2B", "OTA", "Belum terpetakan"];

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
    let (mut days, failed) = match found {
        Ok(days) => (days.flatten(), false),
        Err(error) => {
            eprintln!("{error}");
            (None, true)
        }
    };
    let stored = source.and_then(SalesSource::direct);
    // Di luar cakupan view, simpanan VHP langsung yang dipakai. Satu laporan hanya memakai satu dari keduanya.
    let direct = stored.filter(|_| days.is_none() && !failed);
    if let Some(direct) = direct.filter(|_| blocks.reads()) {
        days = direct.produced(property, range, window(range));
    }
    // Bacaan tambahan hanya melengkapi; kegagalannya tidak menyembunyikan angka periode terpilih.
    let extra = |item: Property, range: DateRange| {
        if let Some(direct) = direct {
            return direct.produced(item, range, range);
        }
        source?.produced(item, range, range, now).unwrap_or_else(|error| {
            eprintln!("{error}");
            None
        })
    };
    // Hari yang ditarik siang hari tetap setengah hari, juga setelah tanggalnya lewat. Membandingkannya dengan hari yang utuh
    // akan terbaca sebagai penurunan yang tidak terjadi.
    let whole = |days: &Read| direct.is_none() || days.values().all(|day| day.complete);
    let finished = days.as_ref().is_some_and(|days| direct.is_none() || range.dates().all(|date| days.get(&date).is_some_and(|day| day.complete)));
    let mut context = Context::default();
    if days.is_some() {
        context.others = PROPERTIES
            .into_iter()
            .filter(|item| *item != property)
            .filter_map(|item| Some((item, extra(item, range)?)))
            .collect();
        let over = range.end < now.with_timezone(&WITA).date_naive() && finished;
        if over || direct.is_none() {
            context.previous = extra(property, shifted(range, length(range))).filter(whole);
        }
        // Hari yang masih berjalan tidak dibandingkan dengan satu hari penuh tahun lalu.
        if over {
            context.last_year = extra(property, shifted(range, LAST_YEAR)).filter(whole);
        }
    }
    if blocks.by_channel {
        let periods = month_to_date(now.with_timezone(&WITA).date_naive());
        let [last_year, last_month, month] =
            periods.map(|range| extra(property, range).filter(whole).and_then(|days| merged(range, &days)));
        context.by_channel = last_year
            .zip(last_month)
            .zip(month)
            .and_then(|((last_year, last_month), month)| channel_rows(&[last_year, last_month, month]))
            .map(|rows| ByChannel { periods: periods.map(|range| (range.start, range.end)), rows });
    }
    let synthetic = source.is_some_and(SalesSource::synthetic);
    let from_direct = direct.is_some() && days.is_some();
    let mut report = build(property, range, window(range), days, now, synthetic, failed, CAPACITIES, context);
    if from_direct {
        (report.source, report.direct) = (DIRECT, true);
        for gap in &mut report.gaps {
            if let Some(reason) = [DIRECT_COMPARISONS, DIRECT_BY_CHANNEL].into_iter().find(|reason| reason.block == gap.block) {
                *gap = reason;
            }
        }
    }
    // Di luar view dan simpanan, yang dibutuhkan pembaca adalah tanggal terakhir yang dapat dibuka.
    if let (Some(coverage), Some(last)) = (report.coverage.as_mut(), stored.and_then(|direct| direct.newest_complete(property))) {
        *coverage = format!("Hari lengkap terakhir yang tersimpan: {}. Penarikan harian dari VHP belum diaktifkan.", crate::briefing::day(last));
    }
    report.nights = stored.map(|direct| direct.nights(property, range)).unwrap_or_default().into_iter()
        .map(|night| StayNight { date: night.date, rooms: night.rooms, complimentary: night.complimentary, checked_at: night.checked_at }).collect();
    if !report.nights.is_empty() {
        report.gaps.retain(|gap| gap.block != ROOM_PRODUCTION.block);
    }
    report
}

pub(crate) const DIRECT: &str = "VHP Direct API";
pub(crate) const DIRECT_NOTE: &str = "Dibaca langsung dari VHP untuk tanggal di luar cakupan Supabase. Sumber resmi tetap Supabase sampai rekonsiliasinya diterima.";
const NIGHTS_NOTE: &str = "Dari daftar tamu in-house VHP, termasuk complimentary. Revenue per malam menunggu keputusan definisi V11.";

/// Jawaban chat dari simpanan VHP langsung. `None` bila periodenya milik view atau belum pernah ditarik.
pub(crate) fn from_direct(source: Option<&SalesSource>, property: Property, range: DateRange, now: DateTime<FixedOffset>) -> Option<String> {
    source?.direct()?;
    let report = read(source, property, range, now, Blocks::PICK_UP);
    (report.direct && report.totals.is_some()).then(|| report.markdown(Blocks { fill: false, rooms: false, otb: false, hours: false, ..Blocks::PICK_UP }))
}

/// Tanggal yang tampil di Day by day untuk periode ini.
fn window(range: DateRange) -> DateRange {
    DateRange { start: range.end - Days::new(length(range).max(WINDOW) - 1), end: range.end }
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
    build(property, range, window(range), days, now, synthetic, failed, CAPACITIES, Context::default())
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
    context: Context,
) -> SalesReport {
    let covered = days.is_some();
    let days = days.unwrap_or_default();
    let selected: Option<Vec<_>> = range.dates().map(|date| days.get(&date)).collect();
    let totals = total(range, &days);
    let found = merged(range, &days).zip(totals);
    let last_year = context.last_year.as_ref().and_then(|days| merged(shifted(range, LAST_YEAR), days));
    let channels = found.as_ref().map(|(found, totals)| {
        let mut rows: Vec<_> = found
            .iter()
            .map(|(label, metrics)| Channel {
                label: channel_label(label.as_deref()),
                group: mix_group(label.as_deref()),
                metrics: (*metrics).into(),
                share: share(metrics[2], totals[2]),
                last_year_idr: last_year.as_ref().map(|known| known.get(label).map_or(0, |metrics| metrics[2])),
            })
            .collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.metrics.revenue_idr));
        rows
    });
    let groups = found.as_ref().and_then(|(found, totals)| {
        PICK_UP_GROUPS
            .into_iter()
            .map(|label| {
                let sum = found
                    .iter()
                    .filter(|(channel, _)| vhp_group(channel.as_deref()) == label)
                    .try_fold([0; 3], |sum, (_, metrics)| add_metrics(sum, *metrics))?;
                Some(Group { label, metrics: sum.into(), nights_share: share(sum[1], totals[1]) })
            })
            // Kanal tanpa padanan hanya disebut bila ada; ketiga grup acuan selalu tampil.
            .filter(|group| group.as_ref().is_none_or(|group| group.label != "Belum terpetakan" || group.metrics.bookings > 0))
            .collect::<Option<Vec<_>>>()
    });
    let per_day = |nights: u64| nights as f64 / length(range) as f64;
    let other = |item: Property| context.others.iter().find(|(known, _)| *known == item).map(|(_, days)| days);
    let matrix = PROPERTIES
        .into_iter()
        .map(|item| Column {
            property: item.label(),
            cells: if item == property { found.as_ref().map(|(found, _)| found.clone()) } else { other(item).and_then(|days| merged(range, days)) }
                .map(|found| {
                    let all = found.values().try_fold([0; 3], |sum, metrics| add_metrics(sum, *metrics)).unwrap_or_default();
                    let cell = |label: String, metrics: [u64; 3]| Cell {
                        label,
                        adr_idr: adr(Some(metrics[2]), Some(metrics[1])),
                        per_day: tenth(per_day(metrics[1])),
                        thin: per_day(metrics[1]) < 1.0,
                    };
                    found
                        .iter()
                        .map(|(label, metrics)| cell(channel_label(label.as_deref()), *metrics))
                        .chain([cell("Semua kanal".into(), all)])
                        .collect()
                }),
        })
        .collect();
    let comparisons = [
        ("Periode sebelumnya", length(range), &context.previous),
        ("Tahun lalu", LAST_YEAR, &context.last_year),
    ]
    .into_iter()
    .filter_map(|(label, back, days)| {
        let period = shifted(range, back);
        let base = total(period, days.as_ref()?)?;
        let now = totals?;
        let ratio = |metrics: [u64; 3]| metrics[2] as f64 / metrics[1] as f64;
        Some(Comparison {
            label,
            start: period.start,
            end: period.end,
            totals: base.into(),
            room_nights: change(now[1] as f64, base[1] as f64),
            revenue: change(now[2] as f64, base[2] as f64),
            adr: (now[1] > 0 && base[1] > 0).then(|| change(ratio(now), ratio(base))).flatten(),
        })
    })
    .collect::<Vec<_>>();
    // Pemuatan paling lama membatasi kesegaran seluruh periode.
    let loaded = selected.as_ref().and_then(|days| days.iter().map(|day| day.loaded).min());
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
                let sold = if item == property { totals } else { other(item).and_then(|days| total(range, days)) }
                    .map(|total| per_day(total[1]));
                let need = capacity(item).map(Capacity::need);
                Fill {
                    property: item.label(),
                    rooms: capacity(item).map(|known| known.rooms),
                    need: need.map(tenth),
                    sold: sold.map(tenth),
                    percent: sold.zip(need).map(|(sold, need)| (sold / need * 100.0).round() as u64),
                    last_year: context.last_year.as_ref().filter(|_| item == property)
                        .and_then(|days| total(shifted(range, LAST_YEAR), days))
                        .map(|total| tenth(per_day(total[1]))),
                }
            })
            .collect(),
        capacity_note: capacity(property).map_or_else(|| CAPACITY_NOTE.into(), Capacity::note),
        totals: totals.map(Metrics::from),
        gaps: [ROOM_PRODUCTION, ON_THE_BOOKS, HOURS]
            .into_iter()
            .chain(comparisons.is_empty().then_some(COMPARISONS))
            .chain(context.by_channel.is_none().then_some(BY_CHANNEL))
            .chain(OTHERS)
            .collect(),
        comparisons,
        groups,
        matrix,
        by_channel: context.by_channel,
        day_average: total(window, &days).map(|total| tenth(total[1] as f64 / length(window) as f64)),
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
        snapshot_version: None,
        direct: false,
        nights: Vec::new(),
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
            self.pick_up_groups(&mut out);
            self.comparison_table(&mut out);
        }
        if blocks.fill {
            self.fill_up(&mut out);
        }
        if blocks.channels {
            self.channel_table(&mut out);
        }
        if blocks.matrix {
            self.matrix_table(&mut out);
        }
        if blocks.by_channel {
            self.by_channel_table(&mut out);
        }
        if blocks.days {
            self.day_by_day(&mut out);
        }
        if blocks.rooms && !self.nights.is_empty() {
            writeln!(out, "\n### {}\n\n{NIGHTS_NOTE}\n\n| Tanggal inap | Kamar in-house | Complimentary |\n| --- | --- | --- |", ROOM_PRODUCTION.block).unwrap();
            for night in &self.nights {
                writeln!(out, "| {} | {} | {} |", night.date, night.rooms, night.complimentary).unwrap();
            }
        }
        for (asked, gap) in [(blocks.rooms && self.nights.is_empty(), &ROOM_PRODUCTION), (blocks.otb, &ON_THE_BOOKS), (blocks.hours, &HOURS)] {
            if asked {
                writeln!(out, "\n### {}\n\n{UNAVAILABLE}. {}", gap.block, gap.needs).unwrap();
            }
        }
        if blocks == Blocks::ALL {
            for gap in self.comparisons.is_empty().then_some(if self.direct { &DIRECT_COMPARISONS } else { &COMPARISONS }).into_iter().chain(&OTHERS) {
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
        if self.direct {
            writeln!(out, "\n{DIRECT_NOTE}").unwrap();
        }
        if let Some(coverage) = &self.coverage {
            writeln!(out, "{coverage}").unwrap();
        }
    }

    /// Pick Up Report per grup. Tanpa rincian kanal, bagian ini cukup diwakili blok Channels.
    fn pick_up_groups(&self, out: &mut String) {
        let Some(groups) = &self.groups else { return };
        out.push_str("\n| Grup Pick Up Report | Booking | Room nights | Porsi room nights | Revenue booked IDR | ADR IDR |\n| --- | --- | --- | --- | --- | --- |\n");
        for row in groups {
            writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} |",
                row.label,
                row.metrics.bookings,
                row.metrics.room_nights,
                row.nights_share.map_or_else(|| "—".to_owned(), |share| format!("{share}%")),
                row.metrics.revenue_idr,
                row.metrics.adr_idr.as_deref().unwrap_or("—"),
            )
            .unwrap();
        }
    }

    fn comparison_table(&self, out: &mut String) {
        if self.comparisons.is_empty() {
            return;
        }
        out.push_str("\n| Pembanding | Tanggal booking | Room nights | Revenue booked IDR | Perubahan room nights | Perubahan revenue | Perubahan ADR |\n| --- | --- | --- | --- | --- | --- | --- |\n");
        for row in &self.comparisons {
            writeln!(
                out,
                "| {} | {} sampai {} | {} | {} | {} | {} | {} |",
                row.label,
                row.start,
                row.end,
                row.totals.room_nights,
                row.totals.revenue_idr,
                percent(row.room_nights),
                percent(row.revenue),
                percent(row.adr),
            )
            .unwrap();
        }
    }

    fn matrix_table(&self, out: &mut String) {
        out.push_str("\n### Property × Channel\n\n");
        if self.matrix.iter().all(|column| column.cells.is_none()) {
            writeln!(out, "{UNAVAILABLE}.").unwrap();
            return;
        }
        out.push_str("| Properti | Kanal VHP | ADR IDR | Room nights per hari |\n| --- | --- | --- | --- |\n");
        for column in &self.matrix {
            let Some(cells) = &column.cells else {
                writeln!(out, "| {} | {UNAVAILABLE} | — | — |", column.property).unwrap();
                continue;
            };
            for cell in cells {
                let thin = if cell.thin { " (di bawah 1)" } else { "" };
                let label = cell.label.replace('|', "\\|");
                writeln!(out, "| {} | {label} | {} | {}{thin} |", column.property, cell.adr_idr.as_deref().unwrap_or("—"), cell.per_day).unwrap();
            }
        }
    }

    fn by_channel_table(&self, out: &mut String) {
        writeln!(out, "\n### {}\n", BY_CHANNEL.block).unwrap();
        let Some(report) = &self.by_channel else {
            writeln!(out, "{UNAVAILABLE}. {}", BY_CHANNEL.needs).unwrap();
            return;
        };
        let [last_year, last_month, month] = report.periods.map(|(start, end)| format!("{start} sampai {end}"));
        writeln!(out, "Tanggal booking {month}, dibanding {last_month} (MoM) dan {last_year} (YoY).\n").unwrap();
        out.push_str("| Kanal | Room nights | Revenue booked IDR | MoM room nights | MoM revenue | YoY room nights | YoY revenue |\n| --- | --- | --- | --- | --- | --- | --- |\n");
        for row in &report.rows {
            writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} | {} |",
                row.label.replace('|', "\\|"),
                row.room_nights[2],
                row.revenue_idr[2],
                percent(row.mom_nights),
                percent(row.mom_revenue),
                percent(row.yoy_nights),
                percent(row.yoy_revenue),
            )
            .unwrap();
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
            "| Total | | {} | {} | {} | {} | |\n\nTotal kanal {}.",
            total.bookings,
            total.room_nights,
            total.revenue_idr,
            total.adr_idr.as_deref().unwrap_or("—"),
            if self.direct { "dihitung dari bacaan VHP yang sama" } else { "cocok dengan view harian pada pemuatan yang sama" },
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
        if let Some(average) = self.day_average {
            writeln!(out, "Rata-rata {average} room nights per hari dari {} tanggal.", self.days.len()).unwrap();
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

fn percent(value: Option<i64>) -> String {
    match value {
        None => "—".into(),
        Some(0) => "0%".into(),
        Some(value) => format!("{value:+}%"),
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
        build(Property::Uluwatu, range, window, days, now, false, false, CAPACITIES, Context::default())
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
    fn a_period_with_a_gap_still_shows_its_known_days_without_a_total() {
        use crate::reports::{Kind, PARTIAL};
        let range = DateRange { start: day("2026-12-26"), end: day("2027-01-01") };
        let some = |dates: &[(&str, u64)]| dates.iter().map(|(date, nights)| (day(date), produced([1, *nights, 100], &[("OTA", [1, *nights, 100])]))).collect::<BTreeMap<_, _>>();
        let days = some(&[("2026-12-26", 3), ("2026-12-27", 8), ("2026-12-28", 0), ("2026-12-30", 5)]);
        for kind in [Kind::PickUp, Kind::SalesProduction] {
            let found = report(range, Some(days.clone())).document(kind).unwrap();
            found.validate().unwrap();
            assert_eq!(found.status, PARTIAL);
            assert!(found.kpis.is_empty(), "total sebagian tidak ditampilkan sebagai total");
            assert_eq!(found.recommendations.len(), 1, "laju biasa tidak ditandai pencilan");
            assert!(found.missing[0].reason.starts_with("4 dari 7 tanggal terbaca. Tanpa data: 29 Desember 2026, 31 Desember 2026 sampai 1 Januari 2027."), "{}", found.missing[0].reason);
            let public = found.public();
            assert_eq!(public["sections"].as_array().unwrap().len(), 1, "kanal dan pembanding menunggu periode utuh");
            // Nol yang dikonfirmasi tetap nol, tanggal tanpa data tetap kosong.
            assert_eq!(public["sections"][0]["chart"]["measures"][0]["series"][0]["values"], serde_json::json!([3.0, 8.0, 0.0, null, 5.0, null, null]));
        }
        let mut week = some(&[("2026-12-26", 3), ("2026-12-27", 4), ("2026-12-28", 3), ("2026-12-29", 5), ("2026-12-30", 90), ("2026-12-31", 4)]);
        week.extend(some(&[("2026-12-20", 2), ("2026-12-21", 5), ("2026-12-22", 4), ("2026-12-23", 3), ("2026-12-24", 6), ("2026-12-25", 2)]));
        let spike = report(range, Some(week)).document(Kind::PickUp).unwrap();
        spike.validate().unwrap();
        assert!(spike.recommendations[0].starts_with("Room nights 30 Desember 2026 jauh di atas hari lain."), "{:?}", spike.recommendations);
        assert!(report(range, Some(days.clone())).document(Kind::Channels).is_err());
        assert!(report(range, Some(some(&[("2026-12-26", 3)]))).document(Kind::PickUp).is_err(), "satu tanggal bukan laju");
        assert!(report(range, None).document(Kind::PickUp).is_err(), "sumber yang gagal tetap menyebut kegagalannya");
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
            build(Property::Uluwatu, range, range, Some(days), now, false, false, capacities, Context::default())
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
    fn the_two_reference_groupings_stay_apart() {
        let date = day("2026-12-22");
        let rows: &[(&str, [u64; 3])] = &[
            ("RSV BY WHATSAPP", [2, 4, 400]), ("Event", [1, 10, 2_000]), ("Other", [1, 2, 300]), ("TRAVEL AGENT", [1, 4, 300]),
        ];
        let days = BTreeMap::from([(date, produced([5, 20, 3_000], rows))]);
        let report = report(DateRange::day(date), Some(days));
        let mix: Vec<_> = report.channels.as_ref().unwrap().iter().map(|row| (row.label.as_str(), row.group)).collect();
        assert_eq!(mix, [("Event", "Event"), ("RSV BY WHATSAPP", "Direct"), ("Other", "Agen & wholesale"), ("TRAVEL AGENT", "Agen & wholesale")]);
        let groups: Vec<_> = report.groups.as_ref().unwrap().iter()
            .map(|row| (row.label, row.metrics.room_nights, row.nights_share)).collect();
        assert_eq!(groups, [("Direct", 14, Some(70.0)), ("B2B", 4, Some(20.0)), ("OTA", 2, Some(10.0))]);
        assert_eq!(report.matrix.iter().map(|column| column.cells.is_some()).collect::<Vec<_>>(), [true, false, false]);
        let cells = report.matrix[0].cells.as_ref().unwrap();
        assert_eq!((cells.last().unwrap().adr_idr.as_deref(), cells.last().unwrap().per_day), (Some("150.00"), 20.0));
    }

    #[test]
    fn comparisons_use_the_reference_dates() {
        let date = day("2026-12-22");
        let one = |date: &str, metrics| BTreeMap::from([(day(date), produced(metrics, &[("OTA", metrics)]))]);
        let context = Context {
            previous: Some(one("2026-12-21", [4, 20, 2_000])),
            last_year: Some(one("2025-12-23", [2, 10, 4_000])),
            ..Context::default()
        };
        let now = DateTime::parse_from_rfc3339("2026-12-29T12:00:00Z").unwrap();
        let range = DateRange::day(date);
        let report = build(Property::Uluwatu, range, range, Some(one("2026-12-22", [6, 30, 3_000])), now, false, false, CAPACITIES, context);
        let found: Vec<_> = report.comparisons.iter()
            .map(|row| (row.start.to_string(), row.room_nights, row.revenue, row.adr)).collect();
        assert_eq!(found, [("2026-12-21".to_owned(), Some(50), Some(50), Some(0)), ("2025-12-23".to_owned(), Some(200), Some(-25), Some(-75))]);
        assert_eq!((report.fill[0].last_year, report.channels.as_ref().unwrap()[0].last_year_idr), (Some(10.0), Some(4_000)));
        assert!(!report.gaps.iter().any(|gap| gap.block == COMPARISONS.block));

        let dates = |today: &str| month_to_date(day(today)).map(|range| (range.start.to_string(), range.end.to_string()));
        let pair = |start: &str, end: &str| (start.to_owned(), end.to_owned());
        assert_eq!(dates("2026-12-30"), [pair("2025-12-01", "2025-12-29"), pair("2026-11-01", "2026-11-29"), pair("2026-12-01", "2026-12-29")]);
        // Tanggal 1 masih melaporkan bulan yang baru selesai, dan bulan pendek berhenti di hari terakhirnya.
        assert_eq!(dates("2027-01-01"), [pair("2025-12-01", "2025-12-31"), pair("2026-11-01", "2026-11-30"), pair("2026-12-01", "2026-12-31")]);
        let rows = channel_rows(&[
            Merged::from([(Some("OTA".into()), [1, 10, 100])]), Merged::new(),
            Merged::from([(Some("OTA".into()), [1, 15, 50]), (Some("Event".into()), [1, 5, 50])]),
        ]).unwrap();
        let shown: Vec<_> = rows.iter().map(|row| (row.label.as_str(), row.room_nights[2], row.mom_nights, row.yoy_nights, row.yoy_revenue)).collect();
        assert_eq!(shown, [("Event", 5, None, None, None), ("Total Direct", 5, None, None, None), ("OTA", 15, None, Some(50), Some(-50)),
            ("Total OTA", 15, None, Some(50), Some(-50)), ("Total", 20, None, Some(100), Some(0))]);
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
            "sales by channels v3 uluwatu",
        ] {
            assert!(Blocks::asked(other).is_none(), "{other}");
        }
        let by_channel = Blocks::asked("sales by channels uluwatu").unwrap();
        assert!(by_channel.by_channel && by_channel.answers() && !by_channel.reads() && !by_channel.channels);
        assert!(Blocks::asked("channels sales production uluwatu 22 desember 2026").unwrap().channels);
        assert!(panel_selection("Uluwatu", "2026-12-22").is_ok());
        assert!(panel_selection("Uluwatu", "20 sampai 22 desember 2026").is_err());
        assert!(panel_selection("Seminyak", "kemarin").is_err());
    }

    #[test]
    fn direct_vhp_answers_only_outside_the_view_and_names_itself() {
        use crate::vhp::samples::{direct, store};
        let folder = tempfile::tempdir().unwrap();
        for (date, uluwatu, canggu) in [("2026-12-29", [2, 4, 4_000_000], [1, 2, 1_000_000]), ("2026-12-30", [3, 6, 9_000_000], [2, 2, 3_000_000])] {
            store(folder.path(), "uluwatu", date, &[("GRÜN Uluwatu", uluwatu)], true, serde_json::json!({}));
            store(folder.path(), "collective", date, &[("GRÜN Canggu", canggu)], true, serde_json::json!({}));
        }
        let source = SalesSource::only_direct(direct(folder.path()));
        let now = DateTime::parse_from_rfc3339("2026-12-31T12:45:00+08:00").unwrap();
        let read = |date: &str| super::read(Some(&source), Property::Uluwatu, DateRange::day(day(date)), now, Blocks::ALL);
        let report = read("2026-12-30");
        assert_eq!((report.source, report.direct, report.status), (DIRECT, true, "lengkap"));
        assert_eq!(report.figures().unwrap().1, 6);
        assert_eq!(report.comparisons[0].revenue, Some(125), "hari sebelumnya dari simpanan yang sama");
        assert!(report.matrix.iter().all(|column| column.cells.is_some()), "ketiga properti terbaca");
        let document = report.document(crate::reports::Kind::PickUp).unwrap();
        document.validate().unwrap();
        assert!(report.markdown(Blocks::PICK_UP).contains(DIRECT_NOTE));
        // Tanggal pilot milik view. Kegagalannya tidak ditutup dengan sumber lain.
        store(folder.path(), "uluwatu", "2026-12-22", &[("GRÜN Uluwatu", [9, 9, 9])], true, serde_json::json!({}));
        assert!(report.markdown(Blocks::ALL).contains("Total kanal dihitung dari bacaan VHP yang sama."));
        store(folder.path(), "uluwatu", "2026-12-31", &[("GRÜN Uluwatu", [1, 1, 1_000_000])], false, serde_json::json!({}));
        let running = read("2026-12-31");
        assert!(running.totals.is_some() && running.comparisons.is_empty(), "hari berjalan tidak dibandingkan dengan hari yang utuh");
        assert!(running.gaps.iter().any(|gap| gap.needs == DIRECT_COMPARISONS.needs));
        // Besoknya tarikan siang itu tetap setengah hari: tidak dibandingkan, dan tidak menjadi dasar pembanding.
        store(folder.path(), "uluwatu", "2027-01-01", &[("GRÜN Uluwatu", [4, 8, 9_000_000])], true, serde_json::json!({}));
        let later = DateTime::parse_from_rfc3339("2027-01-02T12:45:00+08:00").unwrap();
        let after = |date: &str| super::read(Some(&source), Property::Uluwatu, DateRange::day(day(date)), later, Blocks::ALL);
        assert!(after("2026-12-31").totals.is_some() && after("2026-12-31").comparisons.is_empty());
        assert!(after("2027-01-01").comparisons.is_empty(), "setengah hari bukan pembanding");
        let stored = source.direct().unwrap();
        assert_eq!((stored.newest_complete(Property::Uluwatu), stored.newest_complete(Property::Canggu)), (Some(day("2027-01-01")), Some(day("2026-12-30"))));
        let refused = after("2027-01-02").document(crate::reports::Kind::PickUp).err().unwrap();
        assert!(refused.contains("belum tersedia. Hari lengkap terakhir yang tersimpan: 1 Januari 2027"), "{refused}");
        std::fs::remove_file(folder.path().join("uluwatu/rsvList/2027-01-01.json")).unwrap();
        let pilot = read("2026-12-22");
        assert!(!pilot.direct && pilot.totals.is_none());
        let absent = read("2026-12-28");
        assert!(!absent.direct && absent.totals.is_none() && absent.coverage.is_some());
        assert!(from_direct(Some(&source), Property::Canggu, DateRange::day(day("2026-12-30")), now).unwrap().contains("VHP Direct API"));
        assert!(from_direct(Some(&source), Property::Canggu, DateRange::day(day("2026-12-28")), now).is_none());

        let item = serde_json::to_value(crate::briefing::direct_item(source.direct().unwrap(), now).unwrap()).unwrap();
        assert_eq!((item["topic"].as_str(), item["lead"]["value"].as_str(), item["property"].as_str()), (Some("langsung"), Some("1"), Some("Uluwatu")));
        assert_eq!(item["context"], "1 booking · data 31 Des · parsial");
    }

    #[test]
    fn room_production_reports_only_the_nights_it_has() {
        use crate::vhp::samples::{direct, night};
        let folder = tempfile::tempdir().unwrap();
        for (date, rooms) in [("2026-12-28", 11), ("2026-12-29", 12), ("2026-12-30", 15)] {
            night(folder.path(), date, rooms, true);
        }
        let source = SalesSource::only_direct(direct(folder.path()));
        let now = DateTime::parse_from_rfc3339("2026-12-31T12:45:00+08:00").unwrap();
        let read = |start: &str| super::read(Some(&source), Property::Uluwatu, DateRange { start: day(start), end: day("2026-12-30") }, now, Blocks::ROOMS);
        let whole = read("2026-12-28").room_production().unwrap();
        whole.validate().unwrap();
        assert_eq!(whole.findings, ["38 room nights in-house, 6 di antaranya complimentary."]);
        assert!(!whole.missing.iter().any(|item| item.title == "Malam tanpa data"));
        let partial = read("2026-12-27").room_production().unwrap();
        partial.validate().unwrap();
        assert!(partial.missing.iter().any(|item| item.reason == "1 dari 4 malam belum ditarik dari VHP."));
        assert!(super::read(Some(&source), Property::Ubud, DateRange::day(day("2026-12-30")), now, Blocks::ROOMS).room_production().is_none());
    }
}
