//! Briefing harian Koordinator. Satu versi tersimpan per tanggal bisnis WITA menjadi sumber untuk
//! bubble, pesan percakapan, Morning Board, dan panel rincian. Versi dibuat saat kantor pertama dibuka
//! pada tanggal itu, atau oleh `--briefing-daily` yang memeriksa ulang sumber dan aman dijalankan berulang.
//! Kantor yang mengikuti briefing resmi (modul `official`) hanya menyalin versi dan tidak pernah membuatnya.

use crate::{
    b2b::{self, Pipeline, Question, Reason},
    consent::Source,
    coordinator_report::ReportQuestion,
    google_hotels::{self, PriceCheck},
    hermes::{self, Room},
    on_the_books::{Forecast, OnTheBooks},
    sales_blocks::{Blocks, ON_THE_BOOKS, ROOM_PRODUCTION, ROOM_PRODUCTION_NAMES, UNVERIFIED},
    sales_production::WITA,
    sales_scope::{DateRange, Property},
    snapshots::{Snapshot, Snapshots, write_json},
    sources::{self, Sources},
};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, Days, FixedOffset, NaiveDate, Utc};
use fs2::FileExt;
use grun_ai_office::linkedin_report::PAGES;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    path::PathBuf,
    sync::Mutex,
    time::{Instant, SystemTime},
};

mod direct;
mod document;
mod notice;
mod official;
mod results;
pub(crate) use direct::{direct_chart, direct_item};
pub(crate) use notice::{Notice, notices};
pub(crate) use results::{outcomes, unavailable};

/// Perubahan mingguan di bawah batas ini tidak dianggap sinyal media sosial.
const SOCIAL_SIGNAL: f64 = 20.0;
/// Pembacaan yang gagal dicoba lagi saat kantor dibuka setelah jeda ini.
const RETRY_MINUTES: i64 = 2;
const KEEP_DAYS: u64 = 14;
/// Naik bila cara menyusun briefing berubah, supaya versi hari ini dari build lama disusun ulang.
const FORMAT: u32 = 6;
const MONTHS: [&str; 12] = [
    "Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September",
    "Oktober", "November", "Desember",
];

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Topic {
    Penjualan,
    Yielding,
    Inap,
    Tamu,
    B2b,
    Sosial,
    /// Pick Up dari simpanan VHP langsung. Hanya ditampilkan di samping briefing, tidak pernah menjadi isinya.
    Langsung,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Figure {
    label: String,
    value: String,
}

/// Satu angka utama yang terbaca sekilas, misalnya "31" dan "room nights".
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Lead {
    value: String,
    unit: String,
}

/// Rincian yang tampil saat temuan dibuka. Selnya sudah diformat.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Table {
    head: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Table {
    fn new<const N: usize>(head: [&str; N], rows: impl Iterator<Item = [String; N]>) -> Option<Self> {
        let rows: Vec<_> = rows.map(Vec::from).collect();
        (!rows.is_empty()).then(|| Self { head: head.map(str::to_owned).into(), rows })
    }

    fn markdown(&self) -> String {
        let line = |cells: &[String]| format!("| {} |\n", cells.join(" | "));
        let rule = vec!["---".to_owned(); self.head.len()];
        [&self.head, &rule].into_iter().chain(&self.rows).map(|cells| line(cells)).collect()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Item {
    topic: Topic,
    title: String,
    /// Kosong pada versi yang ditulis build lama.
    #[serde(default)]
    lead: Option<Lead>,
    /// Satu konteks untuk angka utama. Tidak mengulang angkanya.
    #[serde(default)]
    context: String,
    #[serde(default)]
    table: Option<Table>,
    /// Kalimat pendek untuk bubble.
    headline: String,
    finding: String,
    action: Option<String>,
    /// Hanya terisi bila sumbernya mencatat pemilik tindakan.
    owner: Option<String>,
    property: String,
    /// Dasar tanggal, misalnya "tanggal booking" atau "tanggal inap".
    basis: String,
    period_start: NaiveDate,
    period_end: NaiveDate,
    source: String,
    /// "dimuat" untuk waktu pemuatan sumber, "diambil" untuk waktu kita membacanya.
    time_label: String,
    source_time: Option<String>,
    /// Versi snapshot sumber, sama dengan yang tampil di panel rincian.
    #[serde(default)]
    snapshot_version: Option<u32>,
    completeness: String,
    /// Umur data dalam hari bila sudah usang untuk tanggal bisnis ini.
    stale_days: Option<i64>,
    figures: Vec<Figure>,
    note: Option<String>,
    link: String,
    sources: Vec<Source>,
    /// Nol berarti dipantau saja dan tidak masuk prioritas.
    weight: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Gap {
    title: String,
    reason: String,
    /// Terisi bila sumbernya ada tetapi gagal dibaca, dengan temuan yang terpengaruh.
    failed: Option<Topic>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Briefing {
    pub id: String,
    pub date: NaiveDate,
    pub revision: u32,
    pub created_at: DateTime<FixedOffset>,
    pub synthetic: bool,
    pub headline: String,
    /// Pesan percakapan dalam Markdown.
    pub text: String,
    pub items: Vec<Item>,
    pub gaps: Vec<Gap>,
}

/// Briefing beserta laporan lengkap yang menjadi dasarnya, supaya panel membaca versi yang sama.
#[derive(Clone, Deserialize, Serialize)]
pub struct Stored {
    pub briefing: Briefing,
    pub sales: Option<Value>,
    /// Price check ketiga properti dari pembacaan yang sama.
    #[serde(default)]
    pub prices: Option<Value>,
    pub linkedin: Option<Value>,
    /// Laporan Sales Production lengkap dari pembacaan yang sama, untuk chat.
    #[serde(default)]
    pub sales_text: Option<String>,
    /// Catatan CRM dari pembacaan yang sama, untuk chat. Tidak dikirim ke browser.
    #[serde(default)]
    b2b: Option<Pipeline>,
    #[serde(default)]
    pub format: u32,
    pub checked_at: DateTime<FixedOffset>,
    /// Pemeriksaan terakhir tidak berhasil membaca semua sumber.
    pub refresh_failed: bool,
    /// Awal kegagalan yang masih berlangsung, supaya pemeriksaan ulang tidak menjadi kejadian baru.
    #[serde(default)]
    failed_since: Option<DateTime<FixedOffset>>,
    /// Snapshot Pick Up pada pemeriksaan terakhir. Pemuatan baru tanpa koreksi hanya memajukan bagian ini.
    #[serde(default)]
    pick_up: Option<Checked>,
}

/// Keadaan sumber saat diperiksa, terpisah dari isi versi yang tidak pernah berubah.
#[derive(Clone, Deserialize, Serialize)]
struct Checked {
    business_date: NaiveDate,
    version: u32,
    loaded_at: DateTime<FixedOffset>,
    late: bool,
    failed: bool,
}

impl Checked {
    fn new(snapshot: &Snapshot, failed: bool) -> Self {
        Self {
            business_date: snapshot.business_date,
            version: snapshot.version,
            loaded_at: snapshot.loaded_at,
            late: snapshot.late(),
            failed,
        }
    }
}

#[derive(Default)]
pub struct Collected {
    items: Vec<Item>,
    gaps: Vec<Gap>,
    synthetic: bool,
    sales: Option<Value>,
    sales_text: Option<String>,
    prices: Option<Value>,
    linkedin: Option<Value>,
    b2b: Option<Pipeline>,
    pick_up: Option<Checked>,
}

/// Tanggal data di dalam kalimat. Tahunnya hanya ditulis bila berbeda dari tanggal briefing.
fn day_near(date: NaiveDate, briefing: NaiveDate) -> String {
    if date.year() == briefing.year() {
        format!("{} {}", date.day(), MONTHS[date.month0() as usize])
    } else {
        day(date)
    }
}

pub(crate) fn day(date: NaiveDate) -> String {
    format!("{} {} {}", date.day(), MONTHS[date.month0() as usize], date.year())
}

/// "22 Des", dengan tahun hanya bila berbeda dari tanggal briefing.
pub(crate) fn short_day(date: NaiveDate, briefing: NaiveDate) -> String {
    let year = if date.year() == briefing.year() { String::new() } else { format!(" {}", date.year()) };
    format!("{} {}{year}", date.day(), &MONTHS[date.month0() as usize][..3])
}

fn span(start: NaiveDate, end: NaiveDate) -> String {
    if start == end { day(end) } else { format!("{} sampai {}", day(start), day(end)) }
}

fn moment(at: DateTime<FixedOffset>) -> String {
    let at = at.with_timezone(&WITA);
    format!("{} {} WITA", day(at.date_naive()), at.format("%H:%M"))
}

/// Pemisah ribuan titik dan desimal koma, sama dengan tampilan panel.
pub(crate) fn number(value: f64) -> String {
    let tenths = (value * 10.0).round() as u64;
    let (whole, fraction) = (tenths / 10, tenths % 10);
    let digits = whole.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push('.');
        }
        out.push(digit);
    }
    if fraction > 0 {
        write!(out, ",{fraction}").unwrap();
    }
    out
}

pub(crate) fn rupiah(value: f64) -> String {
    format!("Rp{}", number(value.round()))
}

fn figure(label: &str, value: impl Into<String>) -> Figure {
    Figure { label: label.into(), value: value.into() }
}

fn lead(value: impl Into<String>, unit: impl Into<String>) -> Option<Lead> {
    Some(Lead { value: value.into(), unit: unit.into() })
}

fn gap(title: &str, reason: &str) -> Gap {
    Gap { title: title.into(), reason: reason.into(), failed: None }
}

const REFUSED: &str = "Supabase menolak sesi pembaca. Login ulang di Asus diperlukan.";

fn failure(title: &str, source: &str, topic: Topic) -> Gap {
    Gap { title: title.into(), reason: format!("{source} gagal dibaca."), failed: Some(topic) }
}

impl Item {
    fn status(&self) -> String {
        match self.stale_days {
            Some(days) => format!("{}, usang {days} hari", self.completeness),
            None => self.completeness.clone(),
        }
    }

    fn evidence(&self) -> String {
        let time = self.source_time.as_deref().unwrap_or("waktu belum tersedia");
        format!(
            "{} · {} {} · {}, {} {time} · {}",
            self.property,
            self.basis,
            span(self.period_start, self.period_end),
            self.source,
            self.time_label,
            self.status()
        )
    }

    /// Isi yang menentukan apakah sebuah versi benar-benar baru. Pemuatan atau pengambilan ulang dengan
    /// angka yang sama bukan versi baru.
    fn content(&self) -> Self {
        Self { source_time: None, ..self.clone() }
    }
}

impl Collected {
    /// Membaca sumber yang diizinkan. Panggil dari thread blocking.
    pub fn read(sources: &Sources, snapshots: &Snapshots, date: NaiveDate, now: DateTime<FixedOffset>) -> Self {
        let mut found = Self { synthetic: hermes::fixture_enabled(), ..Self::default() };
        // Penjualan, LinkedIn, dan CRM sama-sama menunggu jaringan, jadi dibaca bersamaan.
        let mut social = Self { synthetic: found.synthetic, ..Self::default() };
        let pipeline = std::thread::scope(|scope| {
            let pipeline = scope.spawn(|| sources.pipeline(date));
            scope.spawn(|| social.social(now));
            found.sales(sources, snapshots, date, now);
            pipeline.join().expect("pembaca Sales CRM")
        });
        found.prices(sources, date);
        found.nights(sources, date);
        found.guests(date);
        found.b2b(pipeline, date);
        found.items.append(&mut social.items);
        found.gaps.append(&mut social.gaps);
        found.linkedin = social.linkedin;
        found.items.sort_by_key(|item| std::cmp::Reverse(item.weight));
        found
    }

    fn sales(&mut self, sources: &Sources, snapshots: &Snapshots, date: NaiveDate, now: DateTime<FixedOffset>) {
        const TITLE: &str = "Pick Up";
        let Some(source) = sources.sales.as_deref() else {
            self.gaps.push(gap(TITLE, "Sumber VHP belum dikonfigurasi."));
            return;
        };
        let property = Property::Uluwatu;
        let reading = match snapshots.pick_up(source, property, source.latest_booking_date(date), now) {
            Ok(reading) => reading,
            Err(error) => {
                eprintln!("Snapshot Pick Up: {error:#}");
                self.gaps.push(failure(TITLE, "Snapshot", Topic::Penjualan));
                return;
            }
        };
        let broken = |title: &str| {
            let gap = failure(title, "Supabase", Topic::Penjualan);
            if source.refused().is_some() { Gap { reason: REFUSED.into(), ..gap } } else { gap }
        };
        self.pick_up = reading.snapshot.as_ref().map(|snapshot| Checked::new(snapshot, reading.failed));
        let report = reading.report;
        // Bila sumber gagal, ini tanggal snapshot terakhir.
        let booked = report.business_date();
        self.sales = serde_json::to_value(&report).ok();
        self.sales_text = Some(report.markdown(Blocks::ALL));
        let Some((bookings, nights, revenue, adr)) = report.figures() else {
            self.gaps.push(if report.failed() {
                broken(TITLE)
            } else {
                gap(TITLE, "Produksi belum tersedia pada cakupan yang diizinkan.")
            });
            return;
        };
        if reading.failed {
            let title = if self.pick_up.is_some() { TITLE } else { "Rincian kanal Pick Up" };
            self.gaps.push(broken(title));
        }
        let target = report.target();
        let age = (date - booked).num_days();
        let stale_days = (age > 1).then_some(age);
        let mut figures = vec![
            figure("Booking", number(bookings as f64)),
            figure("Room nights", number(nights as f64)),
            figure("Revenue booked", rupiah(revenue as f64)),
            figure("ADR", adr.map_or_else(|| "tidak ada".into(), rupiah)),
            figure("Target room nights per hari", target.map_or_else(|| UNVERIFIED.into(), |(need, _)| number(need))),
        ];
        if let Some((_, percent)) = target {
            figures.push(figure("Capaian target", format!("{percent}%")));
        }
        // Tanggal datanya selalu disebut, supaya angka lama tidak terbaca sebagai angka hari ini.
        let when = match age {
            0 => format!("Pick Up hari ini, {}", day_near(booked, date)),
            1 => format!("Pick Up kemarin, {}", day_near(booked, date)),
            _ => format!("Pick Up terakhir tersedia untuk {}", day_near(booked, date)),
        };
        let today = if stale_days.is_some() { " Data hari ini belum tersedia." } else { "" };
        let zero = if nights == 0 && bookings == 0 { " Angka nol ini terkonfirmasi sumber." } else { "" };
        let completeness = match &self.pick_up {
            Some(checked) if checked.failed => format!("{}, sumber gagal dibaca", report.status()),
            _ => report.status().into(),
        };
        self.items.push(Item {
            topic: Topic::Penjualan,
            title: "Pick Up Uluwatu".into(),
            lead: lead(number(nights as f64), "room nights"),
            context: format!("{} booking · data {} · {completeness}", number(bookings as f64), short_day(booked, date)),
            table: Table::new(
                ["Kanal VHP", "Room nights", "Revenue booked", "Porsi"],
                report.channel_rows().map(|(label, nights, revenue, share)| {
                    [label.into(), number(nights as f64), rupiah(revenue as f64),
                        share.map_or_else(|| "—".into(), |share| format!("{}%", number(share)))]
                }),
            ),
            headline: format!(
                "{when}: {} room nights{}.{today}",
                number(nights as f64),
                target.map_or_else(String::new, |(_, percent)| format!(", {percent}% dari target harian")),
            ),
            finding: format!(
                "{when}: {} room nights dari {} booking.{zero}{today} {}",
                number(nights as f64),
                number(bookings as f64),
                target.map_or_else(
                    || format!("Target harian {UNVERIFIED}."),
                    |(need, percent)| format!("Capaian {percent}% dari target harian {}.", number(need)),
                )
            ),
            action: if stale_days.is_some() {
                Some("Izin baca VHP berhenti di tanggal itu. Tanggal berikutnya memerlukan persetujuan tertulis pemilik VHP.".into())
            } else {
                target.filter(|(_, percent)| *percent < 100).map(|(need, _)| {
                    format!("Tutup selisih {} room nights per hari.", number(need - nights as f64))
                })
            },
            owner: None,
            property: property.label().into(),
            basis: "tanggal booking".into(),
            period_start: booked,
            period_end: booked,
            source: report.source().into(),
            time_label: "dimuat".into(),
            source_time: report.loaded().map(moment),
            snapshot_version: self.pick_up.as_ref().map(|checked| checked.version),
            completeness,
            stale_days,
            figures,
            note: Some(report.capacity_note().into()),
            link: "ruang-koordinator/fungsi/sales-pick-up".into(),
            sources: vec![Source::Vhp],
            // Tanpa target, Pick Up tetap membuka briefing karena umur datanya perlu terbaca lebih dulu.
            weight: match target {
                Some((_, percent)) => {
                    let signal = if percent < 100 { 100 } else { 10 };
                    signal - if stale_days.is_some() { 15 } else { 0 }
                }
                None => 95,
            },
        });
    }

    fn prices(&mut self, sources: &Sources, date: NaiveDate) {
        const TITLE: &str = "Yielding";
        // Uluwatu lebih dulu. Properti berikutnya dipakai bila Google tidak menampilkan harganya.
        let points = sources.hotels.as_deref().and_then(|directory| {
            [Property::Uluwatu, Property::Canggu, Property::Ubud].into_iter().find_map(|property| {
                let name = property.label().trim_start_matches("GRÜN ");
                price_item(&google_hotels::captured(directory, name, date).ok()?, date, property)
            })
        });
        let check = sources.hotels.as_deref().and_then(|directory| PriceCheck::read(directory, date));
        match points {
            Some(mut item) => {
                let others: Vec<_> = check
                    .iter()
                    .flat_map(|check| &check.properties)
                    .filter(|scan| !item.property.ends_with(scan.property))
                    .filter_map(|scan| Some((scan.property, scan.lowest.as_ref()?)))
                    .map(|(property, (seller, gap))| format!("{property}: {seller} {}{}%", if *gap < 0.0 { "−" } else { "+" }, gap.abs().round()))
                    .collect();
                let mut notes = Vec::new();
                if !others.is_empty() {
                    notes.push(format!("Termurah dibanding Situs Resmi di properti lain, {}.", others.join("; ")));
                }
                for scan in check.iter().flat_map(|check| &check.properties).filter(|scan| scan.is_empty()) {
                    notes.push(format!("Google Hotels tidak menampilkan harga {} saat dipindai.", scan.property));
                }
                item.note = (!notes.is_empty()).then(|| notes.join(" "));
                self.items.push(item);
            }
            None => self.gaps.push(gap(TITLE, "Belum ada harga tampil untuk inap malam ini.")),
        }
        self.prices = check.and_then(|check| serde_json::to_value(check).ok());
        self.gaps.push(gap(ROOM_PRODUCTION.block, ROOM_PRODUCTION.needs));
    }

    /// Tanpa view tanggal inap yang berizin, hanya fixture sintetis yang mengisi On the books.
    /// Catatan forecast VHP tampil sebagai pembanding dengan namanya sendiri.
    fn nights(&mut self, sources: &Sources, date: NaiveDate) {
        match hermes::fixture_enabled().then(|| OnTheBooks::fixture(date)) {
            Some(Ok(report)) => self.items.push(nights_item(&report, date)),
            Some(Err(error)) => {
                eprintln!("On the books: {error:#}");
                self.gaps.push(gap(ON_THE_BOOKS.block, "Fixture On the books tidak valid."));
            }
            None => {
                self.gaps.push(gap(ON_THE_BOOKS.block, ON_THE_BOOKS.needs));
                match sources.forecast.as_deref().map(Forecast::load) {
                    Some(Ok(forecast)) => self.items.extend(forecast_item(&forecast, date)),
                    Some(Err(error)) => {
                        eprintln!("Forecast VHP: {error:#}");
                        self.gaps.push(gap("Forecast VHP", "Catatan forecast tidak lolos pemeriksaan."));
                    }
                    None => {}
                }
            }
        }
    }

    fn b2b(&mut self, pipeline: Option<Result<Pipeline>>, date: NaiveDate) {
        const TITLE: &str = "Prioritas B2B";
        match pipeline {
            Some(Ok(pipeline)) => {
                self.items.push(b2b_item(&pipeline, date));
                self.b2b = Some(pipeline);
            }
            Some(Err(error)) => {
                eprintln!("Sales CRM: {error:#}");
                self.gaps.push(failure(TITLE, "Sales CRM", Topic::B2b));
            }
            None => self.gaps.push(gap(TITLE, b2b::UNAVAILABLE)),
        }
    }

    fn guests(&mut self, date: NaiveDate) {
        const TITLE: &str = "Guest Happiness";
        let item = hermes::fixture_enabled()
            .then(|| Room::Operations.chat_fixture().ok())
            .flatten()
            .and_then(|report| guest_item(&report, date));
        match item {
            Some(item) => self.items.push(item),
            None => self.gaps.push(gap(TITLE, hermes::OPERATIONS_UNAVAILABLE)),
        }
    }

    fn social(&mut self, now: DateTime<FixedOffset>) {
        const TITLE: &str = "Social Media";
        if self.synthetic || grun_ai_office::linkedin::api_key().is_none() {
            self.gaps.push(gap(TITLE, "Sumber LinkedIn belum terhubung."));
            return;
        }
        let week = sources::linkedin_week(now.with_timezone(&Utc));
        let before = DateRange { start: week.start - Days::new(7), end: week.start - Days::new(1) };
        let read = |range| sources::linkedin_snapshot(range).or_else(|_| sources::linkedin_snapshot(range));
        // Pekan ini dibaca terakhir supaya panel memakai salinan yang sama.
        let previous = read(before);
        if previous.is_err() {
            self.gaps.push(failure("Pembanding LinkedIn", "Windsor.ai", Topic::Sosial));
        }
        match read(week) {
            Ok(snapshot) => {
                match social_item(&snapshot, previous.as_ref().ok(), week) {
                    Some(item) => self.items.push(item),
                    None => self.gaps.push(gap(TITLE, "Data LinkedIn pekan ini tidak lengkap.")),
                }
                self.linkedin = Some(snapshot);
            }
            Err(error) => {
                eprintln!("LinkedIn: {error}");
                self.gaps.retain(|gap| gap.failed.is_none());
                self.gaps.push(failure(TITLE, "Windsor.ai", Topic::Sosial));
            }
        }
    }

    fn failed(&self) -> bool {
        self.gaps.iter().any(|gap| gap.failed.is_some())
    }

    /// Temuan yang kali ini gagal dibaca memakai hasil versi hari ini yang sudah ada.
    fn carry(&mut self, current: &Stored) {
        for topic in [Topic::Penjualan, Topic::B2b, Topic::Sosial] {
            let broken = self.gaps.iter().any(|gap| gap.failed == Some(topic));
            let known = current.briefing.gaps.iter().any(|gap| gap.failed == Some(topic));
            let Some(item) = current.briefing.items.iter().find(|item| item.topic == topic) else {
                continue;
            };
            if !broken || (known && self.items.iter().any(|item| item.topic == topic)) {
                continue;
            }
            self.items.retain(|item| item.topic != topic);
            self.items.push(item.clone());
            self.gaps.retain(|gap| gap.failed != Some(topic));
            self.gaps.extend(current.briefing.gaps.iter().filter(|gap| gap.failed == Some(topic)).cloned());
            match topic {
                Topic::Penjualan => {
                    self.sales.clone_from(&current.sales);
                    self.sales_text.clone_from(&current.sales_text);
                }
                Topic::B2b => self.b2b.clone_from(&current.b2b),
                _ => self.linkedin.clone_from(&current.linkedin),
            }
        }
        self.items.sort_by_key(|item| std::cmp::Reverse(item.weight));
    }

    fn content(&self) -> (Vec<Item>, &[Gap]) {
        (self.items.iter().map(Item::content).collect(), &self.gaps)
    }

    fn into_stored(self, date: NaiveDate, revision: u32, now: DateTime<FixedOffset>) -> Stored {
        let id = format!("{date}.{revision}");
        let headline = self
            .items
            .iter()
            .find(|item| item.weight > 0)
            .map_or_else(|| "Belum ada data yang dapat dijadikan prioritas hari ini.".into(), |item| item.headline.clone());
        let mut briefing = Briefing {
            id,
            date,
            revision,
            created_at: now,
            synthetic: self.synthetic,
            headline,
            text: String::new(),
            items: self.items,
            gaps: self.gaps,
        };
        briefing.text = briefing.message();
        Stored {
            pick_up: self.pick_up,
            briefing,
            sales: self.sales,
            prices: self.prices,
            linkedin: self.linkedin,
            sales_text: self.sales_text,
            b2b: self.b2b,
            format: FORMAT,
            checked_at: now,
            refresh_failed: false,
            failed_since: None,
        }
    }
}

/// Pembanding untuk malam ini selama On the books belum punya sumber. Tidak ada selisih atau okupansi.
fn forecast_item(forecast: &Forecast, date: NaiveDate) -> Option<Item> {
    let property = Property::Uluwatu;
    let night = forecast.night(property, date)?;
    let signed = |rooms: i64| format!("{}{}", if rooms < 0 { "−" } else { "" }, number(rooms.unsigned_abs() as f64));
    let occupied = number(night.occupied.into());
    let finding = format!(
        "Forecast VHP mencatat {occupied} kamar in-house atau dijamin untuk inap {}. On the books belum tersedia, jadi selisihnya belum dapat dihitung.",
        day(night.stay_date)
    );
    let age = (date - forecast.read_on).num_days();
    Some(Item {
        topic: Topic::Inap,
        title: "Forecast VHP Uluwatu".into(),
        lead: lead(occupied, "kamar in-house atau dijamin"),
        context: format!("inap {} · pembanding On the books", short_day(night.stay_date, date)),
        table: None,
        headline: finding.clone(),
        finding,
        action: None,
        owner: None,
        property: property.label().into(),
        basis: "tanggal inap".into(),
        period_start: night.stay_date,
        period_end: night.stay_date,
        source: "Daily Forecast of Room Occupancy, VHP Cloud".into(),
        time_label: "dicatat dari browser".into(),
        source_time: Some(day(forecast.read_on)),
        snapshot_version: None,
        completeness: "forecast".into(),
        stale_days: (age > 0).then_some(age),
        figures: vec![
            figure("Kamar aktif, termasuk OOO", number(night.active.into())),
            figure("OOO", number(night.out_of_order.into())),
            figure("Available Rooms", signed(night.available)),
            figure("Available Rooms setelah OOO", signed(night.available_after_out_of_order)),
        ],
        note: Some("Reservasi tentative tidak dihitung. Kamar aktif bukan kapasitas jual; kapasitas untuk target 80% belum terverifikasi.".into()),
        link: String::new(),
        sources: vec![Source::Vhp],
        weight: 0,
    })
}

fn nights_item(report: &OnTheBooks, date: NaiveDate) -> Item {
    let rooms = |value: Option<u32>| value.map_or_else(|| "belum tersedia".into(), |value| number(value.into()));
    let signed = |gap: i64| match gap {
        0 => "0".to_owned(),
        gap => format!("{}{}", if gap < 0 { "−" } else { "+" }, number(gap.unsigned_abs() as f64)),
    };
    let tonight = report.tonight();
    let compared = match tonight.gap() {
        None => "forecast VHP belum tersedia".into(),
        Some(0) => "sama dengan forecast VHP".into(),
        Some(gap) => format!(
            "{} kamar di {} forecast VHP",
            number(gap.unsigned_abs() as f64),
            if gap < 0 { "bawah" } else { "atas" }
        ),
    };
    let finding = format!("{} kamar on the books untuk inap {}, {compared}.", rooms(tonight.rooms), day(tonight.date));
    Item {
        topic: Topic::Inap,
        title: "On the books Uluwatu".into(),
        lead: lead(tonight.rooms.map_or_else(|| "—".into(), |value| number(value.into())), "kamar on the books"),
        context: format!("inap {} · {compared}", short_day(tonight.date, date)),
        table: Table::new(
            ["Malam inap", "On the books", "Forecast VHP", "Selisih"],
            report.nights.iter().map(|night| {
                [short_day(night.date, date), rooms(night.rooms), night.forecast.map_or_else(|| "—".into(), |value| number(value.into())),
                    night.gap().map_or_else(|| "—".into(), signed)]
            }),
        ),
        headline: finding.clone(),
        finding,
        action: None,
        owner: None,
        property: report.property.label().into(),
        basis: "tanggal inap".into(),
        period_start: report.range.start,
        period_end: report.range.end,
        source: "Fixture sintetis".into(),
        time_label: "dimuat".into(),
        source_time: Some(moment(report.loaded_wita())),
        snapshot_version: None,
        completeness: if report.complete { "lengkap" } else { "parsial" }.into(),
        stale_days: None,
        figures: Vec::new(),
        note: Some("Forecast VHP hanya pembanding. Okupansi tidak dihitung karena kapasitas jual belum disahkan.".into()),
        link: String::new(),
        sources: vec![Source::Vhp],
        // Tanpa laju tahun lalu atau anggaran, angka ini dipantau dan bukan prioritas.
        weight: 0,
    }
}

/// Satu orang yang harus dihubungi lebih dulu, alasannya, dan tindakannya.
fn b2b_item(pipeline: &Pipeline, date: NaiveDate) -> Item {
    let found = pipeline.priorities(date);
    let stale_days = pipeline.stale_days(date);
    let waiting = pipeline.count(date, &[Reason::Overdue, Reason::Reply]);
    let (count, unit) = if waiting > 0 { (waiting, "menunggu tindakan kita") } else { (found.len(), "perlu ditindaklanjuti") };
    let figures = pipeline.figures(date);
    let open = figures.iter().find(|figure| figure.0 == "Peluang terbuka").map(|figure| figure.1.clone()).unwrap_or_default();
    let (headline, context, weight) = match found.first() {
        Some((deal, reason)) => (
            format!("{count} kontak B2B {unit}. Paling dulu {}: {}.", deal.name, deal.why(*reason, date)),
            format!("{} · {}", deal.name, deal.why(*reason, date)),
            match reason {
                Reason::Reply | Reason::Overdue if deal.soon(date) => 92,
                Reason::Reply | Reason::Overdue => 78,
                _ => 60,
            } - if stale_days.is_some() { 15 } else { 0 },
        ),
        None => (format!("Tidak ada tindak lanjut B2B yang mendesak dari {open} peluang terbuka."), format!("{open} peluang terbuka"), 0),
    };
    let stale = stale_days.map_or_else(String::new, |_| format!(" CRM terakhir diubah {}.", day_near(pipeline.modified.date_naive(), date)));
    Item {
        topic: Topic::B2b,
        title: "Prioritas B2B".into(),
        lead: lead(count.to_string(), format!("kontak {unit}")),
        context,
        table: Table::new(
            ["Kontak", "Tindakan"],
            found.iter().take(5).map(|(deal, reason)| [deal.name.clone(), deal.cell(*reason, date)]),
        ),
        finding: format!("{headline}{stale}"),
        headline: format!("{headline}{stale}"),
        action: found.first().map(|(deal, reason)| deal.action(*reason)),
        owner: found.first().and_then(|(deal, _)| deal.owner.clone()),
        property: pipeline.properties(),
        basis: "tindak lanjut".into(),
        period_start: date,
        period_end: date,
        source: pipeline.source.clone(),
        time_label: "diubah".into(),
        source_time: Some(moment(pipeline.modified)),
        snapshot_version: None,
        completeness: if pipeline.unread == 0 { "sesuai isian CRM" } else { "parsial" }.into(),
        stale_days,
        figures: figures.into_iter().map(|(label, value)| figure(label, value)).collect(),
        note: pipeline.note(),
        link: String::new(),
        sources: vec![Source::SalesCrm],
        weight,
    }
}

fn price_item(report: &Value, date: NaiveDate, property: Property) -> Option<Item> {
    let name = property.label().trim_start_matches("GRÜN ");
    let offers = report["offers"].as_array()?;
    let official = offers.iter().find(|offer| offer["official"] == true)?["amount"].as_f64()?;
    let compared: Vec<_> = offers
        .iter()
        .filter_map(|offer| {
            let status = offer["comparison"]["status"].as_str()?;
            Some((offer["seller"].as_str()?, offer["amount"].as_f64()?, status))
        })
        .collect();
    let lowest = compared.iter().min_by(|a, b| a.1.total_cmp(&b.1))?;
    let under = compared.iter().filter(|offer| offer.2 == "Undercut").count();
    let checked = DateTime::parse_from_rfc3339(report["checked_at_wita"].as_str()?).ok()?;
    let age = (date - checked.with_timezone(&WITA).date_naive()).num_days();
    let stale_days = (age > 0).then_some(age);
    let mut below: Vec<_> = compared.iter().filter(|offer| offer.2 == "Undercut").collect();
    below.sort_by(|a, b| a.1.total_cmp(&b.1));
    Some(Item {
        topic: Topic::Yielding,
        title: format!("Harga tampil {name}"),
        lead: lead(under.to_string(), "penawaran di bawah Situs Resmi"),
        context: format!(
            "dari {} untuk inap {} · harga {}",
            compared.len(),
            short_day(date, date),
            short_day(checked.with_timezone(&WITA).date_naive(), date)
        ),
        table: Table::new(
            ["Penjual", "Harga tampil", "Selisih"],
            below.iter().map(|offer| {
                [offer.0.into(), rupiah(offer.1), format!("−{}%", number((1.0 - offer.1 / official) * 100.0))]
            }),
        ),
        headline: format!(
            "{under} dari {} penawaran {name} malam ini tampil di bawah Situs Resmi{}.",
            compared.len(),
            if stale_days.is_some() {
                format!(", menurut harga yang diambil {}", day_near(checked.with_timezone(&WITA).date_naive(), date))
            } else {
                String::new()
            }
        ),
        finding: format!(
            "{under} dari {} penawaran untuk inap {} tampil lebih dari 2% di bawah Situs Resmi. Terendah {} {}, Situs Resmi {}.",
            compared.len(),
            day(date),
            lowest.0,
            rupiah(lowest.1),
            rupiah(official)
        ),
        action: if stale_days.is_some() {
            Some("Ambil ulang harga sebelum mengubah rate.".into())
        } else {
            (under > 0).then(|| format!("Cocokkan harga {} dengan booking engine.", lowest.0))
        },
        owner: None,
        property: property.label().into(),
        basis: "tanggal inap".into(),
        period_start: date,
        period_end: date,
        source: "Google Hotels".into(),
        time_label: "diambil".into(),
        source_time: Some(moment(checked)),
        snapshot_version: None,
        completeness: "lengkap".into(),
        stale_days,
        figures: vec![
            figure("Penawaran dibandingkan", compared.len().to_string()),
            figure("Di bawah Situs Resmi lebih dari 2%", under.to_string()),
            figure(&format!("Terendah, {}", lowest.0), rupiah(lowest.1)),
            figure("Situs Resmi", rupiah(official)),
        ],
        note: None,
        link: "rate-parity".into(),
        sources: vec![Source::GoogleHotels],
        weight: if under == 0 { 0 } else if stale_days.is_some() { 75 } else { 90 },
    })
}

fn guest_item(report: &Value, date: NaiveDate) -> Option<Item> {
    let business: NaiveDate = report["business_date"].as_str()?.parse().ok()?;
    let cases = report["cases"].as_array()?;
    let unhappy = cases
        .iter()
        .filter(|case| case["in_house"] == true && case["derived"]["band"] == "unhappy")
        .count();
    let first = report["derived"]["priority"].get(0)?;
    let case = cases.iter().find(|case| case["id"] == *first)?;
    let (id, room, category) =
        (case["id"].as_str()?, case["room_code"].as_str()?, case["category"].as_str()?);
    let age = (date - business).num_days();
    let stale_days = (age > 0).then_some(age);
    let action = case["derived"]["escalation"].get(0).and_then(Value::as_str);
    Some(Item {
        topic: Topic::Tamu,
        title: "Guest Happiness Uluwatu".into(),
        lead: lead(unhappy.to_string(), "tamu in-house unhappy"),
        context: format!("mulai dari kamar {room} · data {}", short_day(business, date)),
        table: None,
        headline: format!("{unhappy} tamu in-house perlu dipulihkan, mulai dari kamar {room}."),
        finding: format!("{unhappy} tamu in-house berstatus unhappy. Urutan pertama {id}, kamar {room}: {category}."),
        action: action.map(|step| format!("Eskalasi [USULAN]: {step}.")),
        owner: case["senior_owner"].as_str().map(str::to_owned),
        property: report["property"].as_str().unwrap_or("GRÜN Uluwatu").into(),
        basis: "tanggal bisnis".into(),
        period_start: business,
        period_end: business,
        source: report["source"].as_str().unwrap_or("Operations").into(),
        time_label: "dibaca".into(),
        source_time: report["read_at"]
            .as_str()
            .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
            .map(moment),
        snapshot_version: None,
        completeness: "aturan masih usulan".into(),
        stale_days,
        figures: vec![
            figure("Tamu in-house unhappy", unhappy.to_string()),
            figure("Kasus dalam prioritas", report["derived"]["priority"].as_array()?.len().to_string()),
        ],
        note: None,
        link: "ruang-koordinator/fungsi/operations".into(),
        sources: vec![Source::Operations],
        weight: if unhappy == 0 { 0 } else if stale_days.is_some() { 65 } else { 80 },
    })
}

fn social_item(snapshot: &Value, previous: Option<&Value>, week: DateRange) -> Option<Item> {
    let total = |snapshot: &Value, id: &str| {
        snapshot["accounts"].as_array()?.iter().find(|account| account["account_id"] == *id)?
            ["total_impressions"]
            .as_u64()
    };
    let mut figures = Vec::new();
    let mut changes = Vec::new();
    for (id, name, slug) in PAGES {
        let now = total(snapshot, id)?;
        figures.push(figure(&format!("Tayangan {name}, 7 hari"), number(now as f64)));
        if let Some(before) = previous.and_then(|snapshot| total(snapshot, id)).filter(|n| *n > 0) {
            figures.push(figure(&format!("Tayangan {name}, 7 hari sebelumnya"), number(before as f64)));
            changes.push((name, slug, now, before, (now as f64 / before as f64 - 1.0) * 100.0));
        }
    }
    let largest = changes.iter().max_by(|a, b| a.4.abs().total_cmp(&b.4.abs()));
    let retrieved = DateTime::parse_from_rfc3339(snapshot["retrieved_at_utc"].as_str()?).ok()?;
    let days = if week.start.month() == week.end.month() {
        format!("{}–{}", week.start.day(), short_day(week.end, week.end))
    } else {
        format!("{}–{}", short_day(week.start, week.end), short_day(week.end, week.end))
    };
    let (finding, slug, signal, name, context) = match largest {
        Some((name, slug, now, before, change)) => {
            let direction = if *change < 0.0 { "turun" } else { "naik" };
            (
                format!(
                    "Tayangan organik LinkedIn {name} {direction} {:.0}% menjadi {}, dari {} pada 7 hari sebelumnya.",
                    change.abs(), number(*now as f64), number(*before as f64)
                ),
                *slug,
                change.abs() >= SOCIAL_SIGNAL,
                *name,
                format!("{direction} {:.0}% dari 7 hari sebelumnya · {days}", change.abs()),
            )
        }
        None => (
            "Pembanding pekan sebelumnya belum tersedia untuk LinkedIn.".into(),
            PAGES[0].2,
            false,
            PAGES[0].1,
            format!("tanpa pembanding pekan sebelumnya · {days}"),
        ),
    };
    let shown = figures.iter().find(|figure| figure.label == format!("Tayangan {name}, 7 hari"))?.value.clone();
    Some(Item {
        topic: Topic::Sosial,
        title: "LinkedIn organik".into(),
        lead: lead(shown, format!("tayangan {name}")),
        context,
        table: None,
        headline: finding.clone(),
        finding,
        action: signal.then(|| "Bandingkan jumlah dan jenis post kedua pekan sebelum menyimpulkan penyebabnya.".into()),
        owner: None,
        property: PAGES.map(|page| page.1).join(" dan "),
        basis: "tanggal UTC".into(),
        period_start: week.start,
        period_end: week.end,
        source: "Windsor.ai".into(),
        time_label: "diambil".into(),
        source_time: Some(moment(retrieved)),
        snapshot_version: None,
        completeness: "lengkap".into(),
        stale_days: None,
        figures,
        note: None,
        link: format!("ruang-koordinator/fungsi/social-media?platform=linkedin&brand={slug}"),
        sources: vec![Source::Linkedin],
        weight: if signal { 40 } else { 0 },
    })
}

impl Briefing {
    /// Pesan pendek: satu temuan utama, lalu prioritas B2B dengan tindakannya. Sisanya di Morning Board.
    fn message(&self) -> String {
        let label = if self.synthetic { " · data contoh" } else { "" };
        // Koreksi pada hari yang sama tetap dapat dibedakan di riwayat.
        let updated = if self.revision > 1 { format!(" · diperbarui {}", self.created_at.with_timezone(&WITA).format("%H:%M WITA")) } else { String::new() };
        let mut out = format!("Briefing {}{label}{updated}\n\n{}", day(self.date), self.headline);
        if let Some(item) = self.items.iter().find(|item| item.topic == Topic::B2b && item.weight > 0) {
            // Bila B2B yang utama, kalimatnya sudah menjadi pembuka.
            let finding = if item.headline == self.headline { String::new() } else { format!("{} ", item.headline) };
            write!(out, "\n\n{finding}{}", item.action.as_deref().unwrap_or_default()).unwrap();
        }
        let broken: Vec<_> = self.gaps.iter().filter(|gap| gap.failed.is_some()).map(|gap| gap.title.as_str()).collect();
        if !broken.is_empty() && !self.items.iter().any(|item| item.weight > 0) {
            write!(out, "\n\nGagal dibaca, akan dicoba lagi: {}.", broken.join(", ")).unwrap();
        }
        out
    }

    pub fn sources(&self) -> Vec<Source> {
        let mut sources = Vec::new();
        for item in &self.items {
            crate::consent::add(&mut sources, &item.sources);
        }
        sources
    }

    fn has_failure(&self) -> bool {
        self.gaps.iter().any(|gap| gap.failed.is_some())
    }

    /// Jawaban untuk pertanyaan tentang angka briefing, dengan konteks versi yang sedang dibahas.
    /// `None` berarti permintaan itu bukan tentang briefing dan mengikuti jalur biasa.
    pub fn answer(&self, latest: &Self, request: &str) -> Option<(String, Vec<Source>)> {
        /// Permintaan membuat sesuatu atau meminta nasihat.
        const TASKS: [&str; 24] = [
            "buat", "buatkan", "membuat", "susun", "menyusun", "tulis", "tuliskan", "kirim", "kirimkan",
            "delegasikan", "tugaskan", "terbitkan", "jadwalkan", "terjemahkan", "caption", "draf",
            "strategi", "cara", "saran", "ide", "idenya", "tips", "bandingkan", "rencana",
        ];
        /// Metrik dan cakupan yang tidak ada di briefing.
        const OTHER: [&str; 20] = [
            "engagement", "instagram", "tiktok", "facebook", "pinterest", "followers", "pengikut",
            "iklan", "ads", "okupansi", "occupancy", "otb", "pace", "village", "bukit", "retreat",
            "kompetitor", "peringkat", "rank", "ulasan",
        ];
        const DATA: [&str; 10] = [
            "berapa", "sumber", "sumbernya", "kenapa", "mengapa", "penyebab", "penyebabnya", "rincian",
            "rinci", "jelaskan",
        ];
        let lower = request.to_lowercase();
        let words: Vec<_> =
            lower.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
        let has = |terms: &[&str]| words.iter().any(|word| terms.contains(word));
        // Laporan tanggal inap dijawab dari temuannya sendiri bila ada, tidak pernah dengan angka Pick Up.
        let books = lower.contains("on the books") || has(&["otb"]);
        let rooms = ROOM_PRODUCTION_NAMES.iter().any(|name| lower.contains(name));
        if lower.starts_with('/') || rooms || has(&TASKS) || (!books && has(&OTHER)) {
            return None;
        }
        let named = has(&["briefing"]);
        let figures = sources::figures(request);
        // Angka satu digit terlalu umum untuk menunjuk satu temuan.
        let quoted = |item: &Item| {
            let cells = item.table.iter().flat_map(|table| table.rows.iter().flatten());
            item.figures
                .iter()
                .map(|figure| &figure.value)
                .chain(cells)
                .flat_map(|value| sources::figures(value))
                .any(|value| value.len() > 1 && figures.contains(&value))
        };
        let topical = |item: &Item| {
            has(match item.topic {
                Topic::Penjualan => &["penjualan", "pick", "pickup", "booking", "nights", "revenue", "adr", "target", "capaian", "kanal", "terjual"],
                Topic::Yielding => &["harga", "undercut", "paritas", "parity", "penawaran"],
                Topic::Inap => &["otb", "books"],
                Topic::Tamu => &["tamu", "guest", "happiness", "unhappy", "insiden"],
                Topic::B2b => &["b2b", "crm", "pipeline"],
                Topic::Sosial => &["linkedin", "tayangan"],
                Topic::Langsung => &[],
            })
        };
        let asks = lower.trim_end().ends_with('?') || has(&DATA);
        let scoped = |item: &Item| {
            Property::mentioned(&words).all(|property| item.property.contains(property.label()))
                && same_period(&words, named, item, self.date)
        };
        let mut items: Vec<_> = self
            .items
            .iter()
            .filter(|item| {
                scoped(item)
                    && if books {
                        item.topic == Topic::Inap
                    } else {
                        (asks && quoted(item)) || (has(&DATA) && topical(item))
                    }
            })
            .collect();
        // "Apa isi briefing hari ini?" tanpa topik membaca seluruh prioritas.
        if items.is_empty() && !books && named && asks && !self.items.iter().any(|item| topical(item)) {
            items = self.items.iter().filter(|item| item.weight > 0 && scoped(item)).collect();
        }
        if items.is_empty() {
            return None;
        }
        let label = if self.synthetic { " Data contoh, bukan hasil live." } else { "" };
        let mut out = format!("Mengacu briefing {}, versi {}.{label}\n", day(self.date), self.id);
        let mut used = Vec::new();
        for item in &items {
            crate::consent::add(&mut used, &item.sources);
            writeln!(out, "\n### {}\n\n{}\n\n{}.\n", item.title, item.finding, item.evidence()).unwrap();
            for figure in &item.figures {
                writeln!(out, "- {}: {}", figure.label, figure.value).unwrap();
            }
            if let Some(table) = &item.table {
                write!(out, "\n{}", table.markdown()).unwrap();
            }
            if let Some(note) = &item.note {
                writeln!(out, "\n{note}").unwrap();
            }
            let newer = latest.items.iter().find(|other| other.topic == item.topic);
            if let Some(newer) = newer.filter(|other| latest.id != self.id && other.content() != item.content()) {
                writeln!(out, "\nVersi {} sudah lebih baru: {} ({})", latest.id, newer.finding, newer.evidence()).unwrap();
            }
        }
        if has(&["kenapa", "mengapa", "penyebab", "penyebabnya"]) {
            out.push_str("\nSumber ini tidak mencatat penyebabnya.\n");
        }
        Some((out.trim_end().to_owned(), used))
    }
}

/// Periode yang disebut harus sama dengan periode temuan. Kata waktu yang tidak dikenali ditolak,
/// supaya pertanyaan tentang hari lain dijawab dari sumbernya.
fn same_period(words: &[&str], named: bool, item: &Item, today: NaiveDate) -> bool {
    let today_named = words.windows(2).any(|pair| pair == ["hari", "ini"]);
    // Data usang menjawab pertanyaan "hari ini" dengan menyebut bahwa datanya belum tersedia.
    if today_named && (named || (item.stale_days.is_some() && item.period_end < today)) {
        return true;
    }
    match DateRange::mentioned(words, today) {
        Some(Ok(range)) => (range.start, range.end) == (item.period_start, item.period_end),
        Some(Err(_)) => false,
        None => {
            let month = words.iter().position(|word| MONTHS.iter().any(|month| month.eq_ignore_ascii_case(word)));
            match month {
                Some(at) => {
                    let day = at.checked_sub(1).and_then(|before| words[before].parse::<u32>().ok());
                    let name = MONTHS[item.period_end.month0() as usize];
                    day == Some(item.period_end.day())
                        && item.period_start == item.period_end
                        && name.eq_ignore_ascii_case(words[at])
                }
                None => !words.iter().any(|word| {
                    matches!(*word, "hari" | "besok" | "lusa" | "kemarin" | "minggu" | "pekan" | "bulan" | "tahun" | "malam" | "nanti")
                }),
            }
        }
    }
}

pub struct Briefings {
    directory: PathBuf,
    pub snapshots: Snapshots,
    /// Salinan per versi, dibaca ulang bila berkasnya berubah, misalnya oleh `--briefing-daily`.
    kept: Mutex<HashMap<(NaiveDate, u32), (SystemTime, Stored)>>,
    finished: Mutex<Option<Instant>>,
    official: Option<official::Official>,
}

impl Briefings {
    pub fn new(tasks: &std::path::Path) -> Self {
        Self {
            directory: tasks.join("briefings"),
            snapshots: Snapshots::new(tasks),
            kept: Mutex::default(),
            finished: Mutex::default(),
            official: None,
        }
    }

    /// Kunci berkas juga menahan `--briefing-daily` yang berjalan bersamaan dengan server.
    fn lock(&self) -> Result<File> {
        fs::create_dir_all(&self.directory)?;
        let lock = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(self.directory.join(".lock"))?;
        FileExt::lock_exclusive(&lock)?;
        Ok(lock)
    }

    fn versions(&self) -> Result<Vec<(NaiveDate, u32)>> {
        match list(&self.directory) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            found => Ok(found?),
        }
    }

    fn load(&self, version: (NaiveDate, u32)) -> Result<Stored> {
        let mut kept = self.kept.lock().expect("mutex briefing");
        let file = File::open(self.directory.join(format!("{}.{}.json", version.0, version.1)))?;
        let changed = file.metadata()?.modified()?;
        if let Some((_, stored)) = kept.get(&version).filter(|(at, _)| *at == changed) {
            return Ok(stored.clone());
        }
        let stored: Stored = serde_json::from_reader(std::io::BufReader::new(file)).context("Briefing tersimpan tidak valid.")?;
        kept.insert(version, (changed, stored.clone()));
        Ok(stored)
    }

    pub fn get(&self, id: &str) -> Result<Option<Stored>> {
        self.sync();
        let Some(version) = parse_id(id).filter(|version| {
            self.versions().is_ok_and(|versions| versions.contains(version))
        }) else {
            return Ok(None);
        };
        self.load(version).map(Some)
    }

    /// Semua versi yang masih mungkin ada di riwayat browser, dari yang terbaru. Berkas yang rusak
    /// dilewati; teksnya tetap tidak dikenali, jadi tidak ikut dikirim ke Luna.
    pub fn recent(&self) -> Result<Vec<Stored>> {
        self.sync();
        Ok(self.versions()?.into_iter().rev().filter_map(|version| self.readable(version)).collect())
    }

    fn readable(&self, version: (NaiveDate, u32)) -> Option<Stored> {
        self.load(version)
            .inspect_err(|error| eprintln!("Briefing {}.{}: {error:#}", version.0, version.1))
            .ok()
    }

    fn save(&self, stored: &Stored) -> Result<()> {
        write_json(&self.directory, &format!("{}.json", stored.briefing.id), stored)?;
        let mut kept = self.kept.lock().expect("mutex briefing");
        // Waktu ubah berkasnya bisa sama dengan penulisan sebelumnya, jadi simpanan lamanya dilepas di sini.
        if let Some(version) = parse_id(&stored.briefing.id) {
            kept.remove(&version);
        }
        for (date, revision) in self.versions()? {
            if date + Days::new(KEEP_DAYS) < stored.briefing.date {
                fs::remove_file(self.directory.join(format!("{date}.{revision}.json")))?;
                kept.remove(&(date, revision));
            }
        }
        Ok(())
    }

    /// Briefing tanggal bisnis ini. Sumber hanya dibaca bila briefingnya belum ada, atau saat
    /// pembacaan sebelumnya gagal dan jedanya sudah lewat.
    pub fn open(
        &self,
        now: DateTime<FixedOffset>,
        collect: impl FnOnce(NaiveDate) -> Collected,
    ) -> Result<Stored> {
        self.produce(now, collect, |stored| {
            stored.format != FORMAT || stored.briefing.has_failure() && (now - stored.checked_at).num_minutes() >= RETRY_MINUTES
        })
    }

    /// Membaca ulang sumber. Versi baru hanya terbit bila isinya berubah.
    pub fn refresh(
        &self,
        now: DateTime<FixedOffset>,
        collect: impl FnOnce(NaiveDate) -> Collected,
    ) -> Result<Stored> {
        self.produce(now, collect, |_| true)
    }

    fn produce(
        &self,
        now: DateTime<FixedOffset>,
        collect: impl FnOnce(NaiveDate) -> Collected,
        renew: impl FnOnce(&Stored) -> bool,
    ) -> Result<Stored> {
        ensure!(self.official.is_none(), "Kantor ini mengikuti briefing resmi, jadi tidak menerbitkan versi sendiri.");
        let asked = Instant::now();
        let _lock = self.lock()?;
        let now = now.with_timezone(&WITA);
        let date = now.date_naive();
        let last = self.versions()?.into_iter().rev().find(|version| version.0 == date);
        // Berkas hari ini yang rusak diperlakukan seperti belum ada, dengan nomor versi berikutnya.
        let current = last.and_then(|version| self.readable(version));
        // Permintaan lain mungkin sudah membaca sumber selama yang ini menunggu giliran.
        let just_read = self.finished.lock().expect("mutex briefing").is_some_and(|at| at > asked);
        if let Some(current) = &current
            && ((just_read && current.format == FORMAT) || !renew(current))
        {
            return Ok(current.clone());
        }
        let mut found = collect(date);
        let refresh_failed = found.failed();
        let failed_since = refresh_failed.then(|| {
            current.as_ref().and_then(|current| current.failed_since).unwrap_or(now)
        });
        if let Some(mut current) = current.filter(|current| current.format == FORMAT) {
            found.carry(&current);
            let kept = &current.briefing;
            // Waktu pemindaian boleh maju; harga yang berubah adalah isi baru.
            let same_prices = |a: &Option<Value>, b: &Option<Value>| match (a, b) {
                (Some(a), Some(b)) => a["platforms"] == b["platforms"],
                _ => a.is_none() && b.is_none(),
            };
            if same_prices(&found.prices, &current.prices)
                && found.content() == (kept.items.iter().map(Item::content).collect(), kept.gaps.as_slice())
            {
                // Identitas dan teksnya tetap; hanya waktu pemeriksaan yang maju.
                current.checked_at = now;
                current.refresh_failed = refresh_failed;
                current.failed_since = failed_since;
                current.pick_up = found.pick_up;
                current.b2b = found.b2b;
                self.save(&current)?;
                *self.finished.lock().expect("mutex briefing") = Some(Instant::now());
                return Ok(current);
            }
        }
        let mut stored = found.into_stored(date, last.map_or(1, |version| version.1 + 1), now);
        stored.refresh_failed = refresh_failed;
        stored.failed_since = failed_since;
        self.save(&stored)?;
        *self.finished.lock().expect("mutex briefing") = Some(Instant::now());
        Ok(stored)
    }
}

/// Versi yang tersimpan di satu folder, dari yang terlama.
fn list(directory: &std::path::Path) -> std::io::Result<Vec<(NaiveDate, u32)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(directory)? {
        let name = entry?.file_name();
        if let Some(version) = name.to_str().and_then(|name| parse_id(name.strip_suffix(".json")?)) {
            found.push(version);
        }
    }
    found.sort_unstable();
    Ok(found)
}

fn parse_id(id: &str) -> Option<(NaiveDate, u32)> {
    let (date, revision) = id.split_once('.')?;
    let version = (date.parse().ok()?, revision.parse().ok().filter(|n| *n > 0)?);
    (format!("{}.{}", version.0, version.1) == id).then_some(version)
}

pub fn ensure_id(id: &str) -> Result<()> {
    ensure!(parse_id(id).is_some(), "ID briefing tidak valid.");
    Ok(())
}

impl Stored {
    pub fn public(&self) -> Value {
        let mut public = json!(self.briefing);
        public["charts"] = Value::Object(self.charts());
        public["refresh_failed"] = json!(self.refresh_failed);
        public["source_check"] = json!(self.source_check());
        public["source_alert"] = json!(self.refresh_failed || self.pick_up.as_ref().is_some_and(|checked| checked.late));
        public
    }

    /// Keadaan sumber pada pemeriksaan terakhir. Ini boleh berubah tanpa menerbitkan versi atau pesan baru.
    fn source_check(&self) -> String {
        let mut text = format!("Diperiksa {}.", moment(self.checked_at));
        if let Some(checked) = &self.pick_up {
            write!(text, " Pemuatan VHP terakhir {}, snapshot Pick Up {} v{}.", moment(checked.loaded_at), day(checked.business_date), checked.version)
                .unwrap();
            if checked.late {
                text.push_str(" Pemuatan berikutnya terlambat.");
            }
        }
        if self.refresh_failed {
            text.push_str(" Sebagian sumber gagal dibaca, jadi angka terakhir dipertahankan.");
        }
        text
    }

    /// Hasil satu kali jalan untuk log penjadwal, tanpa angka bisnis.
    pub fn job_report(&self, now: DateTime<FixedOffset>) -> String {
        let outcome = if self.briefing.created_at == now { "versi baru" } else { "tidak berubah" };
        format!("Briefing {}: {outcome}. {}", self.briefing.id, self.source_check())
    }

    /// Laporan lengkap dari versi ini bila permintaannya mencakup properti dan tanggal yang sama.
    /// Cakupan lain mengikuti jalur biasa, yang memeriksa izin sebelum membaca sumber.
    pub fn report(&self, request: &str, now: DateTime<FixedOffset>) -> Option<(String, Vec<Source>)> {
        let selection = ReportQuestion::parse(request)?.whole_report()?;
        let range = selection.range(now)?;
        let item = self.briefing.items.iter().find(|item| item.topic == Topic::Penjualan)?;
        if item.property != selection.property.label() || (item.period_start, item.period_end) != (range.start, range.end) {
            return None;
        }
        let text = self.sales_text.as_deref()?.trim_end();
        Some((
            format!("Mengacu briefing {}, versi {}.\n\n{text}", day(self.briefing.date), self.briefing.id),
            item.sources.clone(),
        ))
    }

    /// Pertanyaan pipeline atau nama klien, dijawab dari catatan CRM versi ini.
    pub fn b2b_answer(&self, request: &str) -> Option<(String, Vec<Source>)> {
        let pipeline = self.b2b.as_ref()?;
        let question = Question::parse(request).or_else(|| Question::about(request, pipeline))?;
        let label = if self.briefing.synthetic { " Data contoh, bukan hasil live." } else { "" };
        Some((
            format!("Mengacu briefing {}, versi {}.{label}\n\n{}", day(self.briefing.date), self.briefing.id, pipeline.answer(&question, self.briefing.date)),
            vec![Source::SalesCrm],
        ))
    }

    /// Kalimat briefing. Potongannya di pesan pengguna diperlakukan sebagai data sumber.
    pub fn phrases(&self) -> Vec<String> {
        // Nama klien dan agen ikut dijaga, karena CRM memuat data pihak lain.
        let mut phrases: Vec<_> = self.b2b.iter().flat_map(|pipeline| &pipeline.deals).map(|deal| deal.name.clone()).collect();
        for item in &self.briefing.items {
            phrases.push(item.headline.clone());
            // Kalimat tanpa angka, misalnya "Data hari ini belum tersedia", boleh ditulis siapa saja.
            phrases.extend(
                item.finding.split(". ").filter(|text| text.contains(|c: char| c.is_ascii_digit())).map(str::to_owned),
            );
            for figure in &item.figures {
                match figure.label.as_str() {
                    "Room nights" => phrases.push(format!("{} room nights", figure.value)),
                    "Booking" => phrases.push(format!("{} booking", figure.value)),
                    _ if figure.value.starts_with("Rp") => phrases.push(figure.value.clone()),
                    _ => {}
                }
            }
        }
        phrases
    }

    /// Angka di pesan dan panel sebagai butir, supaya salinannya dikenali penjaga pesan ke Luna.
    pub fn guard(&self) -> String {
        let mut out = String::new();
        for figure in self.briefing.items.iter().flat_map(|item| &item.figures) {
            writeln!(out, "- {}: {}", figure.label, figure.value).unwrap();
        }
        for table in self.briefing.items.iter().filter_map(|item| item.table.as_ref()) {
            write!(out, "\n{}\n", table.markdown()).unwrap();
        }
        let sales = self.sales.iter().flat_map(|report| {
            let rows = |name: &str| report[name].as_array().into_iter().flatten();
            rows("channels").chain(rows("groups")).chain([&report["totals"]])
        });
        for row in sales {
            let revenue = row["revenue_idr"].as_u64().unwrap_or_default();
            let adr = row["adr_idr"].as_str().and_then(|adr| adr.parse::<f64>().ok()).unwrap_or_default();
            writeln!(out, "- Revenue: {revenue}\n- ADR: {adr:.2}\n- ADR: {:.0}", adr.round()).unwrap();
        }
        let platforms = self.prices.iter().flat_map(|check| check["platforms"].as_array()).flatten();
        for amount in platforms.flat_map(|row| row["prices"].as_array()).flatten().filter_map(|price| price["amount"].as_f64()) {
            writeln!(out, "- Harga: {amount:.0}").unwrap();
        }
        out
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::cell::Cell;

    fn at(text: &str) -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339(text).unwrap()
    }

    fn item(topic: Topic, nights: &str, weight: i32) -> Item {
        let date = "2026-12-22".parse().unwrap();
        Item {
            topic,
            title: "Penjualan Uluwatu".into(),
            lead: lead(nights, "room nights"),
            context: "data 22 Des · parsial".into(),
            table: None,
            headline: format!("Uluwatu menjual {nights} room nights."),
            finding: format!("Uluwatu menjual {nights} room nights, 58% dari target harian."),
            action: Some("Tutup selisih.".into()),
            owner: None,
            property: "GRÜN Uluwatu".into(),
            basis: "tanggal booking".into(),
            period_start: date,
            period_end: date,
            source: "VHP via Supabase".into(),
            time_label: "dimuat".into(),
            source_time: Some("29 Desember 2026 18:57 WITA".into()),
            snapshot_version: None,
            completeness: "parsial".into(),
            stale_days: Some(8),
            figures: vec![figure("Room nights", nights), figure("Capaian target", "58%")],
            note: None,
            link: "ruang-koordinator/fungsi/sales-pick-up".into(),
            sources: vec![Source::Vhp],
            weight,
        }
    }

    pub(super) fn found(nights: &str) -> Collected {
        Collected { items: vec![item(Topic::Penjualan, nights, 85)], ..Collected::default() }
    }

    fn broken() -> Collected {
        Collected { gaps: vec![failure("Pick Up", "Supabase", Topic::Penjualan)], ..Collected::default() }
    }

    #[test]
    fn one_version_per_wita_date_and_no_repeated_reads() {
        let directory = tempfile::tempdir().unwrap();
        let briefings = Briefings::new(directory.path());
        let reads = Cell::new(0);
        let collect = |nights: &'static str| {
            let reads = &reads;
            move |_: NaiveDate| {
                reads.set(reads.get() + 1);
                found(nights)
            }
        };
        let first = briefings.open(at("2026-12-29T16:00:00Z"), collect("31")).unwrap().briefing;
        assert_eq!((first.id.as_str(), first.date.to_string().as_str()), ("2026-12-30.1", "2026-12-30"));
        for time in ["2026-12-29T16:01:00Z", "2026-12-30T15:59:59Z"] {
            assert_eq!(briefings.open(at(time), collect("40")).unwrap().briefing.id, "2026-12-30.1");
        }
        assert_eq!(reads.get(), 1, "membuka ulang tidak membaca sumber lagi");

        // Pembaruan tanpa perubahan isi tetap versi yang sama; perubahan isi menerbitkan versi baru.
        assert_eq!(briefings.refresh(at("2026-12-30T01:00:00Z"), collect("31")).unwrap().briefing.id, "2026-12-30.1");
        let second = briefings.refresh(at("2026-12-30T02:00:00Z"), collect("35")).unwrap().briefing;
        assert_eq!(second.id, "2026-12-30.2");
        assert_eq!(second.text, "Briefing 30 Desember 2026 · diperbarui 10:00 WITA\n\nUluwatu menjual 35 room nights.");
        // Sumber yang gagal sesaat tidak menghapus isi yang sudah ada, dan kegagalannya dilaporkan.
        let kept = briefings.refresh(at("2026-12-30T03:00:00Z"), |_| broken()).unwrap();
        assert_eq!((kept.briefing.id.as_str(), kept.refresh_failed), ("2026-12-30.2", true));
        assert_eq!(kept.briefing.text, second.text, "teks satu versi tidak pernah berubah");

        let next = briefings.open(at("2026-12-30T16:00:00Z"), collect("31")).unwrap().briefing;
        assert_eq!(next.id, "2026-12-31.1");
        assert!(briefings.get("2026-12-30.1").unwrap().is_some());
        assert!(briefings.get("../rahasia").unwrap().is_none());
        briefings.open(at("2027-02-01T00:00:00Z"), collect("31")).unwrap();
        assert_eq!(briefings.versions().unwrap().len(), 1, "versi lama dibersihkan");
    }

    #[test]
    fn a_new_load_with_the_same_figures_keeps_the_message() {
        let directory = tempfile::tempdir().unwrap();
        let briefings = Briefings::new(directory.path());
        let load = |at: &str, version| {
            let mut found = found("34");
            found.items[0].source_time = Some(at.into());
            found.items[0].snapshot_version = Some(version);
            found
        };
        let first = briefings.refresh(at("2026-12-30T00:05:00Z"), |_| load("07:57", 1)).unwrap();
        assert!(first.job_report(at("2026-12-30T00:05:00Z")).starts_with("Briefing 2026-12-30.1: versi baru."));
        // Proses lain memeriksa ulang; server yang masih menyimpan salinannya membaca hasil terbaru.
        let job = Briefings::new(directory.path());
        let same = job.refresh(at("2026-12-30T05:05:00Z"), |_| load("12:57", 1)).unwrap();
        assert_eq!((same.briefing.id.as_str(), &same.briefing.text), ("2026-12-30.1", &first.briefing.text));
        let seen = briefings.open(at("2026-12-30T05:06:00Z"), |_| panic!("sudah ada")).unwrap();
        assert!(seen.source_check().starts_with("Diperiksa 30 Desember 2026 13:05 WITA."), "{}", seen.source_check());
        assert_eq!(job.refresh(at("2026-12-30T11:05:00Z"), |_| load("18:57", 2)).unwrap().briefing.id, "2026-12-30.2");
    }

    #[test]
    fn a_briefing_from_an_older_build_is_written_again() {
        let directory = tempfile::tempdir().unwrap();
        let briefings = Briefings::new(directory.path());
        let now = at("2026-12-30T00:00:00Z");
        briefings.open(now, |_| found("34")).unwrap();
        // Build lama tidak menulis `format`; kalimatnya masih memakai target yang belum terverifikasi.
        let path = directory.path().join("briefings/2026-12-30.1.json");
        let mut old: Value = serde_json::from_reader(File::open(&path).unwrap()).unwrap();
        old.as_object_mut().unwrap().retain(|key, _| key != "format" && key != "sales_text");
        fs::write(&path, old.to_string()).unwrap();
        let renewed = Briefings::new(directory.path());
        // Pembacaan yang gagal tidak membawa kalimat lama ke versi baru.
        let failed = renewed.open(now, |_| broken()).unwrap().briefing;
        assert_eq!((failed.id.as_str(), failed.items.len()), ("2026-12-30.2", 0));
        assert!(renewed.get("2026-12-30.1").unwrap().is_some(), "pesan lama tetap dapat ditelusuri");
        assert_eq!(renewed.open(now, |_| panic!("sudah disusun ulang")).unwrap().briefing.id, failed.id);
    }

    #[test]
    fn a_failed_source_is_retried_after_a_pause() {
        let directory = tempfile::tempdir().unwrap();
        let briefings = Briefings::new(directory.path());
        let first = briefings.open(at("2026-12-30T00:00:00Z"), |_| broken()).unwrap().briefing;
        assert!(first.headline.contains("Belum ada data") && first.text.contains("Gagal dibaca, akan dicoba lagi: Pick Up."));
        let soon = briefings.open(at("2026-12-30T00:01:00Z"), |_| panic!("belum waktunya")).unwrap();
        assert_eq!(soon.briefing.id, first.id);
        let path = directory.path().join("briefings").join(format!("{}.json", first.id));
        let written = fs::metadata(&path).unwrap().modified().unwrap();
        assert_eq!(briefings.open(at("2026-12-30T00:02:00Z"), |_| broken()).unwrap().briefing.id, first.id);
        // Dua penulisan dapat jatuh pada waktu ubah yang sama. Yang terbaca tetap yang terakhir.
        OpenOptions::new().write(true).open(&path).unwrap().set_modified(written).unwrap();
        briefings.open(at("2026-12-30T00:03:00Z"), |_| panic!("jeda dihitung ulang")).unwrap();
        assert_eq!(briefings.open(at("2026-12-30T00:05:00Z"), |_| found("34")).unwrap().briefing.id, "2026-12-30.2");
    }

    #[test]
    fn a_later_failure_keeps_each_topic_that_was_already_read() {
        let directory = tempfile::tempdir().unwrap();
        let briefings = Briefings::new(directory.path());
        let social = |failed: bool| {
            let mut found = found("34");
            if failed {
                found.gaps.push(failure("Social Media", "Windsor.ai", Topic::Sosial));
            } else {
                found.items.push(item(Topic::Sosial, "458", 40));
            }
            found
        };
        briefings.open(at("2026-12-30T00:00:00Z"), |_| social(true)).unwrap();
        let both = briefings.open(at("2026-12-30T00:03:00Z"), |_| {
            let mut found = broken();
            found.items.push(item(Topic::Sosial, "458", 40));
            found
        });
        let both = both.unwrap().briefing;
        assert_eq!(both.id, "2026-12-30.2");
        assert_eq!(both.items.iter().map(|item| item.topic).collect::<Vec<_>>(), [Topic::Penjualan, Topic::Sosial]);
        assert!(both.gaps.is_empty());

        // Berkas yang rusak tidak menghentikan briefing atau penjaga pesan ke Luna.
        fs::write(directory.path().join("briefings/2026-12-30.2.json"), "{").unwrap();
        let fresh = Briefings::new(directory.path());
        assert_eq!(fresh.recent().unwrap().len(), 1);
        assert_eq!(fresh.open(at("2026-12-30T01:00:00Z"), |_| social(false)).unwrap().briefing.id, "2026-12-30.3");
    }

    #[test]
    fn follow_up_questions_keep_the_version_property_and_period() {
        let now = at("2026-12-30T00:00:00Z");
        let old = found("34").into_stored(now.date_naive(), 1, now).briefing;
        let new = found("35").into_stored(now.date_naive(), 2, now).briefing;
        let (text, sources) = old.answer(&old, "Kenapa cuma 58%?").unwrap();
        for part in [
            "versi 2026-12-30.1", "GRÜN Uluwatu · tanggal booking 22 Desember 2026", "- Room nights: 34",
            "dimuat 29 Desember 2026 18:57 WITA", "parsial, usang 8 hari", "tidak mencatat penyebabnya",
        ] {
            assert!(text.contains(part), "{part}\n{text}");
        }
        assert_eq!(sources, [Source::Vhp]);
        assert!(!text.contains("lebih baru"));
        let (text, _) = old.answer(&new, "Berapa room nights Uluwatu 22 Desember 2026?").unwrap();
        assert!(text.contains("- Room nights: 34") && text.contains("Versi 2026-12-30.2 sudah lebih baru"));
        assert!(old.answer(&old, "Apa isi briefing hari ini?").is_some());
        for kept in ["Sumbernya apa untuk 34 room nights?", "Berapa revenue di briefing?", "Berapa booking 22 Desember?"] {
            assert!(old.answer(&old, kept).is_some(), "{kept}");
        }
        for other in [
            "Berapa booking 20 Desember?",
            "Berapa booking bulan ini?",
            "Berapa booking minggu ini di Uluwatu?",
            "Berapa booking besok?",
            "Bandingkan booking Uluwatu dan Canggu, berapa selisihnya?",
            "Berapa booking Uluwatu dan Canggu?",
            "Berapa booking Family Village?",
            "Di briefing, berapa booking Canggu kemarin?",
            "Bagaimana cara membuat briefing untuk tim housekeeping?",
            "Bisa buatkan caption promo harga kamar?",
            "Bagaimana strategi menaikkan ADR tahun depan?",
            "Berapa engagement rate Instagram?",
            "Apa target booking untuk tim?",
            "Berapa booking Canggu?",
            "Berapa revenue Room Production Uluwatu 22 Desember 2026?",
            "Berapa booking on the books Uluwatu?",
            "Berapa room nights Uluwatu 20 Desember 2026?",
            "Tampilkan Pick Up Uluwatu untuk 20 sampai 22 Desember 2026, berapa totalnya?",
            "Buat caption tentang booking kamar, apa idenya?",
            "/tim Berapa target booking?",
            "Bagaimana cara rapat yang baik?",
            "Terima kasih",
        ] {
            assert!(old.answer(&old, other).is_none(), "{other}");
        }
    }

    #[test]
    fn a_question_about_today_names_the_missing_date() {
        let now = at("2026-12-30T00:00:00Z");
        let mut found = found("34");
        found.sales_text = Some("## Sales Production\n\n- Room nights: 34\n".into());
        let stored = found.into_stored(now.date_naive(), 1, now);
        for question in ["Berapa pick up hari ini?", "Berapa booking Uluwatu hari ini?"] {
            let (text, _) = stored.briefing.answer(&stored.briefing, question).expect(question);
            assert!(text.contains("tanggal booking 22 Desember 2026") && text.contains("usang 8 hari"), "{text}");
        }
        assert!(stored.briefing.answer(&stored.briefing, "Berapa booking Canggu hari ini?").is_none());
        let mut fresh = stored.briefing.clone();
        fresh.items[0].stale_days = None;
        assert!(fresh.answer(&fresh, "Berapa booking Uluwatu hari ini?").is_none(), "sumber yang masih segar dibaca sendiri");

        // Laporan dengan cakupan yang sama memakai pembacaan briefing; cakupan lain tidak.
        for question in [
            "Tampilkan Sales Production lengkap Uluwatu 22 Desember 2026.",
            "Tampilkan Pick Up Uluwatu untuk 22 Desember 2026 WITA, rinci per kanal.",
            "Tampilkan Pick Up Report per kanal GRÜN Uluwatu pada 22 Desember 2026 WITA.",
        ] {
            let (text, sources) = stored.report(question, now).expect(question);
            assert!(text.starts_with("Mengacu briefing 30 Desember 2026, versi 2026-12-30.1.") && text.ends_with("- Room nights: 34"));
            assert_eq!(sources, [Source::Vhp]);
        }
        for question in [
            "Tampilkan Sales Production lengkap Uluwatu hari ini.",
            "Tampilkan Sales Production lengkap Canggu 22 Desember 2026.",
            "Tampilkan Pick Up Uluwatu untuk 20 sampai 22 Desember 2026 WITA, rinci per kanal.",
            "Tampilkan Sales Production v3 Uluwatu 22 Desember 2026.",
            "Halo",
        ] {
            assert!(stored.report(question, now).is_none(), "{question}");
        }
    }

    #[test]
    fn sentences_without_figures_are_not_treated_as_source_data() {
        let now = at("2026-12-30T00:00:00Z");
        let mut found = found("34");
        found.items[0].finding =
            "Pick Up terakhir tersedia untuk 22 Desember: 34 room nights dari 14 booking. Data hari ini belum tersedia. Target harian belum terverifikasi.".into();
        let phrases = found.into_stored(now.date_naive(), 1, now).phrases();
        assert!(phrases.iter().any(|text| text.contains("34 room nights")));
        assert!(!phrases.iter().any(|text| text.starts_with("Data hari ini") || text.starts_with("Target")));
        assert_eq!(day_near("2026-12-22".parse().unwrap(), "2027-01-02".parse().unwrap()), "22 Desember 2026");
    }

    #[test]
    fn priorities_need_a_signal_and_say_when_data_is_stale() {
        let snapshot = |a: u64, b: u64| json!({"retrieved_at_utc": "2026-12-30T01:00:00Z", "accounts": [
            {"account_id": PAGES[0].0, "total_impressions": a}, {"account_id": PAGES[1].0, "total_impressions": b}]});
        let week = DateRange { start: "2026-12-23".parse().unwrap(), end: "2026-12-29".parse().unwrap() };
        let steady = social_item(&snapshot(100, 460), Some(&snapshot(97, 458)), week).unwrap();
        assert_eq!(steady.weight, 0);
        let drop = social_item(&snapshot(100, 200), Some(&snapshot(97, 400)), week).unwrap();
        assert_eq!(drop.weight, 40);
        assert!(drop.finding.contains("GRÜN Resorts turun 50% menjadi 200, dari 400"), "{}", drop.finding);
        assert!(social_item(&json!({"retrieved_at_utc": "x"}), None, week).is_none());

        let offer = |seller: &str, amount: f64, status: Option<&str>| json!({"seller": seller, "amount": amount,
            "official": status.is_none(), "comparison": status.map(|status| json!({"status": status}))});
        let report = json!({"checked_at_wita": "2026-12-22T13:00:00+08:00", "offers": [
            offer("Hotel", 1_000_000.0, None), offer("Agoda", 900_000.0, Some("Undercut")), offer("Trip", 1_000_000.0, Some("Parity"))]});
        let price = price_item(&report, "2026-12-30".parse().unwrap(), Property::Uluwatu).unwrap();
        assert_eq!((price.stale_days, price.weight), (Some(8), 75));
        assert!(price.finding.contains("1 dari 2 penawaran") && price.finding.contains("Agoda Rp900.000"));
        assert!(price.status().contains("usang 8 hari") && price.headline.ends_with("menurut harga yang diambil 22 Desember."));

        // Papan memuat satu angka dan satu konteks per temuan, tanpa mengulang angkanya.
        let glance = |item: &Item| (item.lead.clone().map(|lead| format!("{} {}", lead.value, lead.unit)), item.context.clone());
        assert_eq!(glance(&price), (Some("1 penawaran di bawah Situs Resmi".into()), "dari 2 untuk inap 30 Des · harga 22 Des".into()));
        assert_eq!(price.table.as_ref().unwrap().rows, [["Agoda", "Rp900.000", "−10%"]]);
        assert_eq!(glance(&drop), (Some("200 tayangan GRÜN Resorts".into()), "turun 50% dari 7 hari sebelumnya · 23–29 Des".into()));

        let stored = Collected { items: vec![price, steady], ..Collected::default() }
            .into_stored("2026-12-30".parse().unwrap(), 1, at("2026-12-30T00:00:00Z"));
        assert!(!stored.briefing.text.contains("LinkedIn"), "tanpa sinyal hanya dipantau di panel");
        assert_eq!([53.6, 12_345_678.0, 12.0, 9.99].map(number), ["53,6", "12.345.678", "12", "10"]);
    }

    #[test]
    fn on_the_books_stays_on_its_own_basis() {
        let now = at("2026-12-30T00:00:00Z");
        let mut collected = found("34");
        collected.items.push(nights_item(&OnTheBooks::fixture(now.date_naive()).unwrap(), now.date_naive()));
        let briefing = collected.into_stored(now.date_naive(), 1, now).briefing;
        let nights = &briefing.items[1];
        assert_eq!((nights.lead.as_ref().unwrap().value.as_str(), nights.weight), ("42", 0));
        assert_eq!(nights.context, "inap 30 Des · 3 kamar di bawah forecast VHP");
        assert_eq!(nights.table.as_ref().unwrap().rows[0], ["30 Des", "42", "45", "−3"]);
        assert_eq!(nights.table.as_ref().unwrap().rows[6], ["5 Jan 2027", "26", "—", "—"]);
        let written = serde_json::to_string(nights).unwrap();
        assert!(!written.contains('%') && !written.contains("50"), "tanpa okupansi atau kamar aktif: {written}");
        assert!(!briefing.text.contains("on the books"));

        let (text, _) = briefing.answer(&briefing, "Berapa on the books Uluwatu?").unwrap();
        assert!(text.contains("tanggal inap") && text.contains("| 30 Des | 42 | 45 | −3 |") && !text.contains("34 room nights"), "{text}");
        assert!(briefing.answer(&briefing, "Berapa on the books Canggu?").is_none());
        let old = found("34").into_stored(now.date_naive(), 1, now).briefing;
        assert!(old.answer(&old, "Berapa OTB Uluwatu?").is_none(), "Pick Up tidak menjawab tanggal inap");
    }

    #[test]
    fn a_recorded_forecast_is_shown_as_a_comparator_only() {
        let now = at("2026-12-30T00:00:00Z");
        let date = now.date_naive();
        let fixture: Value = serde_json::from_str(include_str!("../fixtures/on-the-books.json")).unwrap();
        let forecast: Forecast = serde_json::from_value(fixture["vhp_forecast"].clone()).unwrap();
        assert!(forecast_item(&forecast, date + chrono::Days::new(10)).is_none(), "malam tanpa catatan tidak diisi");
        let item = forecast_item(&forecast, date).unwrap();
        assert_eq!((item.title.as_str(), item.lead.as_ref().unwrap().value.as_str(), item.weight), ("Forecast VHP Uluwatu", "45", 0));
        assert_eq!(item.figures.last().unwrap().value, "−1");
        assert!(!serde_json::to_string(&item).unwrap().replace("target 80%", "").contains('%'), "tanpa okupansi");

        let mut collected = found("34");
        collected.items.push(item);
        let briefing = collected.into_stored(date, 1, now).briefing;
        assert!(!briefing.text.contains("Forecast"));
        let (text, sources) = briefing.answer(&briefing, "Berapa on the books Uluwatu?").unwrap();
        assert!(text.contains("On the books belum tersedia") && !text.contains("34 room nights"), "{text}");
        assert_eq!(sources, [Source::Vhp], "izin Luna mengikuti sumber VHP");
    }

    #[test]
    fn guest_fixture_reports_priority_without_inventing_an_owner() {
        let report: Value = serde_json::from_str(include_str!(
            "../../rooms/operations-performance/fixtures/derived/lengkap.json"
        ))
        .unwrap();
        let item = guest_item(&report, "2026-12-30".parse().unwrap()).unwrap();
        assert!(item.finding.contains("GH-UL-001, kamar K-03"), "{}", item.finding);
        assert!(item.owner.is_none() && item.stale_days.is_some());
        assert_eq!(item.sources, [Source::Operations]);
    }
}
