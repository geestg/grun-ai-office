//! Laporan yang diminta manajer lewat Koordinator. Angkanya berasal dari pembaca sumber yang sama dengan
//! panel dan chat. Luna tidak ikut menyusun dokumen: temuan dan saran mengikuti aturan backend, lalu
//! `validate` menolak dokumen yang angkanya tidak ada di tabelnya atau yang mengaku lengkap tanpa dasar.

use crate::{
    b2b::{self, Reason},
    briefing::{Briefings, day},
    consent::Source,
    google_hotels::{PriceCheck, PriceNights},
    modules, parity, reporting,
    sales_blocks::{self, Blocks},
    sales_production::WITA,
    sales_scope::DateRange,
    snapshots::write_json,
    sources::{self, Sources},
};
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, FixedOffset, NaiveDate};
use grun_ai_office::linkedin_report::PAGES;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fmt::Write as _,
    fs::{self, File},
    path::{Path, PathBuf},
};
use uuid::Uuid;

mod chart;
mod glance;
mod html;
mod pdf;
mod question;
mod request;
mod spec;
pub(crate) use glance::{archive, functions};
pub(crate) use html::render as html;
pub(crate) use pdf::render as pdf;
pub(crate) use question::asks_here;
pub(crate) use request::{Order, Request};
pub(crate) use chart::hidden;
pub(crate) use spec::{ChartSpec, outliers};

pub(crate) const COMPLETE: &str = "lengkap";
pub(crate) const PARTIAL: &str = "parsial";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Kind {
    SalesProduction,
    PickUp,
    Channels,
    Prices,
    B2b,
    Linkedin,
    MorningBoard,
    OnTheBooks,
    RoomProduction,
    Hours,
    GuestHappiness,
    Audience,
    Ads,
    SocialMedia,
    Pricing,
    RepeatGuest,
    Compset,
    OtaRank,
    Mailbox,
}

impl Kind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::SalesProduction => "Sales Production",
            Self::PickUp => "Pick Up",
            Self::Channels => "Channels",
            Self::Prices => "Harga tampil Google Hotels",
            Self::B2b => "Prioritas B2B",
            Self::Linkedin => "Tayangan LinkedIn",
            Self::MorningBoard => "Morning Board",
            Self::OnTheBooks => "On the Books",
            Self::RoomProduction => "Room Production",
            Self::Hours => "Hour by Hour",
            Self::GuestHappiness => "Guest Happiness",
            Self::Audience => "WhatsApp dan Google Analytics",
            Self::Ads => "Google Ads dan Meta Ads",
            Self::SocialMedia => "Social Media",
            Self::Pricing => "Pricing & Yielding",
            Self::RepeatGuest => "Repeat Guest",
            Self::Compset => "Hotel pembanding",
            Self::OtaRank => "Peringkat OTA",
            Self::Mailbox => "Kotak masuk GRÜN Mail",
        }
    }

    /// Agen yang memegang sumbernya.
    pub(crate) fn reader(self) -> &'static str {
        match self {
            Self::Prices | Self::Compset => parity::AGENT,
            Self::OtaRank => "ota-rank",
            Self::Mailbox => "grun-mail",
            Self::Linkedin | Self::SocialMedia => "social-media",
            Self::MorningBoard | Self::GuestHappiness => reporting::DESK,
            Self::Ads => "google-ads",
            _ => "revenue-yield",
        }
    }

    /// Alasan laporan ini belum bisa dibuat. Tidak ada angka pengganti.
    fn missing(self) -> Option<&'static str> {
        Some(match self {
            Self::OnTheBooks => sales_blocks::ON_THE_BOOKS.needs,
            Self::Hours => sales_blocks::HOURS.needs,
            Self::GuestHappiness => crate::hermes::OPERATIONS_UNAVAILABLE,
            Self::Audience => "Agregat percakapan WhatsApp dan sesi situs sudah ada di database, tetapi role pembaca aplikasi belum diberi akses.",
            Self::Ads => "Agregat Google Ads belum boleh dibaca aplikasi, dan akun Meta Ads belum dihubungkan.",
            Self::Compset => sources::COMPSET_UNCONNECTED,
            Self::OtaRank => sources::OTA_RANK_UNCONNECTED,
            Self::Mailbox => sources::MAIL_UNCONNECTED,
            _ => return None,
        })
    }
}

/// Alasan agen tanpa jadwal belum punya hasil di halaman Koordinator.
pub(crate) fn unavailable(agent: &str) -> Option<&'static str> {
    Some(match agent {
        reporting::DESK => "Belum ada laporan khusus yang diminta. Data Operations juga belum tersedia, karena persetujuan membaca sumber resminya masih menunggu pemilik proses.",
        "ota-rank" => sources::OTA_RANK_UNCONNECTED,
        "grun-mail" => sources::MAIL_UNCONNECTED,
        "google-ads" => "Agregat Google Ads belum boleh dibaca aplikasi.",
        "meta-ads" => "Akun Meta Ads belum dihubungkan.",
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Unit {
    Text,
    Count,
    /// Satu desimal, misalnya room nights per hari.
    Decimal,
    Idr,
    /// Porsi, satu desimal.
    Percent,
    /// Perubahan bertanda, persen bulat.
    Change,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Column {
    label: String,
    unit: Unit,
}

/// Sel berupa teks, angka mentah, atau `null` bila datanya belum tersedia.
#[derive(Clone, Default, Deserialize, Serialize)]
pub(crate) struct Table {
    columns: Vec<Column>,
    rows: Vec<Vec<Value>>,
    #[serde(default)]
    total: Option<Vec<Value>>,
}

impl Table {
    pub(crate) fn new(columns: &[(&str, Unit)], rows: Vec<Vec<Value>>) -> Self {
        Self { columns: columns.iter().map(|(label, unit)| Column { label: (*label).into(), unit: *unit }).collect(), rows, total: None }
    }

    pub(crate) fn with_total(mut self, total: Option<Vec<Value>>) -> Self {
        self.total = total;
        self
    }

    fn lines(&self) -> impl Iterator<Item = &Vec<Value>> {
        self.rows.iter().chain(&self.total)
    }

    fn numeric(&self, column: usize) -> bool {
        self.columns[column].unit != Unit::Text
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Section {
    pub(crate) title: String,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    chart: Option<ChartSpec>,
    table: Table,
}

impl Section {
    pub(crate) fn new(title: &str, table: Table) -> Self {
        Self { title: title.into(), note: None, chart: None, table }
    }

    /// Baris yang ditulis di PDF dan HTML. Tanggal kosong sudah terlihat di kalendernya, jadi tidak ditulis lagi.
    fn written(&self) -> impl Iterator<Item = (usize, &Vec<Value>)> {
        let dated = self.chart.as_ref().is_some_and(ChartSpec::dated);
        self.table.rows.iter().enumerate().filter(move |(_, row)| !dated || row.iter().skip(1).any(|value| !value.is_null() && value != "—"))
    }

    pub(crate) fn charted(&self) -> bool {
        self.chart.is_some()
    }

    /// Judul lain saat bagian ini dipakai di dokumen yang lebih besar.
    pub(crate) fn titled(mut self, title: &str) -> Self {
        self.title = title.into();
        self
    }

    pub(crate) fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub(crate) fn chart(mut self, chart: ChartSpec) -> Self {
        self.chart = Some(chart);
        self
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Kpi {
    pub(crate) label: String,
    pub(crate) unit: Unit,
    pub(crate) value: Value,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Origin {
    pub(crate) name: String,
    /// Agen yang membacanya.
    pub(crate) agent: String,
    pub(crate) time: Option<String>,
    pub(crate) status: String,
    pub(crate) scope: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Missing {
    pub(crate) title: String,
    pub(crate) reason: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Step {
    agent: String,
    done: String,
    at: DateTime<FixedOffset>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Document {
    id: String,
    kind: Kind,
    pub(crate) title: String,
    pub(crate) property: String,
    /// Dasar tanggal, misalnya "tanggal booking WITA".
    pub(crate) basis: String,
    pub(crate) start: NaiveDate,
    pub(crate) end: NaiveDate,
    created_at: DateTime<FixedOffset>,
    pub(crate) synthetic: bool,
    pub(crate) status: String,
    /// "pdf", "html", atau keduanya, sesuai permintaan.
    formats: Vec<String>,
    pub(crate) kpis: Vec<Kpi>,
    pub(crate) findings: Vec<String>,
    pub(crate) recommendations: Vec<String>,
    pub(crate) sections: Vec<Section>,
    pub(crate) missing: Vec<Missing>,
    pub(crate) origins: Vec<Origin>,
    pub(crate) sources: Vec<Source>,
    steps: Vec<Step>,
}

/// Satu sel seperti yang dibaca manajer. `None` berarti datanya belum tersedia.
pub(crate) fn shown(value: &Value, unit: Unit) -> Option<String> {
    if let Some(text) = value.as_str() {
        return Some(text.to_owned());
    }
    let amount = value.as_f64()?;
    let digits = |places: usize| {
        let text = format!("{:.places$}", amount.abs());
        let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
        let mut out = String::new();
        for (index, digit) in whole.chars().enumerate() {
            if index > 0 && (whole.len() - index).is_multiple_of(3) {
                out.push('.');
            }
            out.push(digit);
        }
        if fraction.chars().any(|c| c != '0') {
            write!(out, ",{fraction}").unwrap();
        }
        out
    };
    let negative = |text: &str| amount < 0.0 && text.contains(|c: char| c.is_ascii_digit() && c != '0');
    let signed = |text: String| if negative(&text) { format!("−{text}") } else { text };
    Some(match unit {
        Unit::Text | Unit::Count => signed(digits(0)),
        Unit::Decimal => signed(digits(1)),
        Unit::Idr => format!("{}Rp{}", if amount < 0.0 { "−" } else { "" }, digits(0)),
        Unit::Percent => format!("{}%", signed(digits(1))),
        Unit::Change => {
            let text = digits(0);
            format!("{}{text}%", if text == "0" { "" } else if amount < 0.0 { "−" } else { "+" })
        }
    })
}

pub(crate) fn span(start: NaiveDate, end: NaiveDate) -> String {
    if start == end { day(end) } else { format!("{} sampai {}", day(start), day(end)) }
}

impl Document {
    pub(crate) fn new(kind: Kind, property: impl Into<String>, basis: &str, start: NaiveDate, end: NaiveDate) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            kind,
            title: String::new(),
            property: property.into(),
            basis: basis.into(),
            start,
            end,
            created_at: crate::clock::now().with_timezone(&WITA),
            synthetic: false,
            status: PARTIAL.into(),
            formats: Vec::new(),
            kpis: Vec::new(),
            findings: Vec::new(),
            recommendations: Vec::new(),
            sections: Vec::new(),
            missing: Vec::new(),
            origins: Vec::new(),
            sources: Vec::new(),
            steps: Vec::new(),
        }
    }

    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn created_at(&self) -> DateTime<FixedOffset> {
        self.created_at
    }

    /// Hasil terjadwal: identitas dan waktunya mengikuti versi tersimpan, bukan saat halaman dibuka.
    pub(crate) fn scheduled(mut self, id: String, at: DateTime<FixedOffset>, synthetic: bool) -> Self {
        // Judul yang sudah ditetapkan modulnya tidak diganti dengan nama jenisnya.
        if self.title.is_empty() {
            self.title = format!("{} · {}", self.kind.label(), self.property);
        }
        self.formats = vec!["pdf".into(), "html".into()];
        (self.id, self.created_at, self.synthetic) = (id, at, synthetic);
        self
    }

    /// Nama sumbernya, tanpa pengulangan.
    fn source_names(&self) -> String {
        let mut names: Vec<&str> = Vec::new();
        for origin in self.origins.iter().filter(|origin| !origin.name.starts_with("Morning Board")) {
            if !names.contains(&origin.name.as_str()) {
                names.push(&origin.name);
            }
        }
        names.join(", ")
    }

    /// Analisis satu fungsi bisnis: dokumen lengkap beserta nama sumbernya.
    pub(crate) fn analysis(&self) -> Value {
        let mut public = self.public();
        public["source"] = json!(self.source_names());
        public
    }

    /// Baris untuk halaman Koordinator: kartu ditambah agen, sumber, dan angka utamanya.
    pub(crate) fn entry(&self, agent: &str, checked_at: Option<DateTime<FixedOffset>>) -> Value {
        let mut entry = self.card();
        entry["agent"] = json!(agent);
        entry["scheduled"] = json!(checked_at.is_some());
        entry["checked_at"] = json!(checked_at.unwrap_or(self.created_at));
        entry["source"] = json!(self.source_names());
        entry["kpis"] = json!(self.shown_kpis());
        entry["findings"] = json!(self.findings.iter().take(3).collect::<Vec<_>>());
        entry
    }

    fn shown_kpis(&self) -> Vec<Value> {
        self.kpis.iter().map(|kpi| json!({"label": kpi.label, "value": shown(&kpi.value, kpi.unit)})).collect()
    }

    /// Angka utama yang tersedia, sebagai kalimat pendek.
    pub(crate) fn figures(&self, count: usize) -> Vec<String> {
        self.kpis.iter().filter_map(|kpi| Some(format!("{} {}", kpi.label, shown(&kpi.value, kpi.unit)?))).take(count).collect()
    }

    /// Agen yang menghasilkan laporan ini.
    pub(crate) fn agent(&self) -> &'static str {
        if self.kind == Kind::MorningBoard { "coordinator" } else { self.kind.reader() }
    }

    pub(crate) fn step(&mut self, agent: &str, done: impl Into<String>) {
        self.steps.push(Step { agent: agent.into(), done: done.into(), at: crate::clock::now().with_timezone(&WITA) });
    }

    /// Baris yang turun paling besar di satu kolom perubahan, misalnya kanal dengan MoM terendah. Baris total tidak ikut.
    pub(crate) fn steepest(&self, title: &str, column: &str) -> Option<(String, String)> {
        let table = &self.sections.iter().find(|section| section.title == title)?.table;
        let at = table.columns.iter().position(|known| known.label == column)?;
        let rows = table.rows.iter().filter_map(|row| Some((row.first()?.as_str()?, row.get(at)?.as_f64()?)));
        let (name, value) = rows.filter(|(name, value)| *value < 0.0 && !name.starts_with("Total")).min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some((name.to_owned(), shown(&json!(value), table.columns[at].unit)?))
    }

    /// Sumber, periode, dan statusnya dalam satu baris.
    pub(crate) fn evidence(&self) -> String {
        format!("{}, {}, status data {}", self.source_names(), self.period(), self.status)
    }

    pub(crate) fn period(&self) -> String {
        format!("{} · {}", span(self.start, self.end), self.basis)
    }

    fn created(&self) -> String {
        format!("{} {} WITA", day(self.created_at.date_naive()), self.created_at.format("%H:%M"))
    }

    /// Nama berkas unduhan tanpa karakter khusus.
    pub(crate) fn file_name(&self, extension: &str) -> String {
        let plain: String = format!("{} {}", self.kind.label(), self.property)
            .replace('Ü', "U")
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { ' ' })
            .collect();
        let name = plain.split_whitespace().take(8).collect::<Vec<_>>().join("-");
        let period = if self.start == self.end { self.end.to_string() } else { format!("{}_{}", self.start, self.end) };
        format!("{name}-{period}.{extension}")
    }

    /// Ringkasan untuk riwayat, kartu percakapan, dan notifikasi.
    pub(crate) fn card(&self) -> Value {
        json!({
            "id": self.id, "kind": self.kind, "title": self.title, "property": self.property, "period": self.period(),
            "created_at": self.created_at, "synthetic": self.synthetic, "status": self.status, "formats": self.formats,
            "finding": self.findings.first(), "missing": self.missing.len(),
        })
    }

    pub(crate) fn notice(&self) -> crate::briefing::Notice {
        crate::briefing::Notice {
            id: format!("laporan:{}", self.id),
            priority: "rendah",
            at: self.created_at,
            agent: reporting::DESK,
            title: format!("Laporan {} siap", self.kind.label()),
            text: format!("{}, {}. Status data {}.", self.property, span(self.start, self.end), self.status),
            link: format!("ruang-koordinator/laporan/{}", self.id),
        }
    }

    /// Dokumen lengkap dengan sel yang sudah diformat, supaya browser tidak memformat ulang angka.
    pub(crate) fn public(&self) -> Value {
        let mut public = self.card();
        let cells = |table: &Table, row: &Vec<Value>| -> Vec<Option<String>> {
            row.iter().zip(&table.columns).map(|(value, column)| shown(value, column.unit)).collect()
        };
        let context = self.chart_context();
        public["created"] = json!(self.created());
        public["kpis"] = json!(self.shown_kpis());
        public["findings"] = json!(self.findings);
        public["recommendations"] = json!(self.recommendations);
        public["gaps"] = json!(self.missing);
        public["origins"] = json!(self.origins);
        public["steps"] = json!(self.steps);
        public["sections"] = self.sections.iter().map(|section| {
            let table = &section.table;
            json!({
                "title": section.title, "note": section.note, "chart": section.public_chart(&context),
                "head": table.columns.iter().map(|column| &column.label).collect::<Vec<_>>(),
                "numeric": (0..table.columns.len()).map(|at| table.numeric(at)).collect::<Vec<_>>(),
                "rows": table.rows.iter().map(|row| cells(table, row)).collect::<Vec<_>>(),
                "total": table.total.as_ref().map(|row| cells(table, row)),
            })
        }).collect();
        public
    }

    /// Isi laporan sebagai Markdown, untuk percakapan dan untuk mengenali salinannya sebelum pesan ke Luna.
    pub(crate) fn markdown(&self, full: bool) -> String {
        let mut out = format!("## {}\n\n", self.title);
        if self.synthetic {
            out.push_str("Data contoh, bukan hasil live.\n\n");
        }
        writeln!(out, "Periode {}. Status data: {}.\n", self.period(), self.status).unwrap();
        for kpi in &self.kpis {
            writeln!(out, "- {}: {}", kpi.label, shown(&kpi.value, kpi.unit).unwrap_or_else(|| "belum tersedia".into())).unwrap();
        }
        let list = |out: &mut String, title: &str, items: &[String]| {
            writeln!(out, "\n### {title}\n").unwrap();
            for item in items {
                writeln!(out, "- {item}").unwrap();
            }
        };
        list(&mut out, "Temuan utama", &self.findings);
        list(&mut out, "Rekomendasi", &self.recommendations);
        if full {
            for section in &self.sections {
                let table = &section.table;
                writeln!(out, "\n### {}\n", section.title).unwrap();
                let head = table.columns.iter().map(|column| column.label.as_str()).collect::<Vec<_>>().join(" | ");
                writeln!(out, "| {head} |\n|{}", " --- |".repeat(table.columns.len())).unwrap();
                for row in table.lines() {
                    let cells = row.iter().zip(&table.columns).map(|(value, column)| {
                        shown(value, column.unit).unwrap_or_else(|| "—".into()).replace('|', "\\|")
                    });
                    writeln!(out, "| {} |", cells.collect::<Vec<_>>().join(" | ")).unwrap();
                }
            }
        }
        if !self.missing.is_empty() {
            writeln!(out, "\n### Data yang belum tersedia\n").unwrap();
            for gap in &self.missing {
                writeln!(out, "- {}. {}", gap.title, gap.reason).unwrap();
            }
        }
        out.trim_end().to_owned()
    }

    /// Dijalankan sebelum Reporting Desk menerbitkan dokumen. Mengembalikan jumlah angka yang dicocokkan.
    pub(crate) fn validate(&self) -> Result<usize> {
        ensure!(!self.sections.is_empty() && self.sections.iter().any(|section| section.chart.is_some()), "Laporan belum memiliki tabel dan grafik.");
        ensure!(!self.findings.is_empty() && !self.recommendations.is_empty(), "Laporan belum memiliki temuan dan rekomendasi.");
        ensure!(!self.origins.is_empty() && self.start <= self.end, "Laporan belum memiliki sumber dan periode.");
        let mut known = std::collections::BTreeSet::new();
        for section in &self.sections {
            let table = &section.table;
            ensure!(table.lines().all(|row| row.len() == table.columns.len()), "Tabel {} tidak rata.", section.title);
            if let Some(chart) = &section.chart {
                chart.validate(table)?;
            }
            for (at, column) in table.columns.iter().enumerate().filter(|(_, column)| matches!(column.unit, Unit::Count | Unit::Idr)) {
                // ADR bukan jumlah, jadi hanya kolom yang ditandai dapat dijumlahkan yang dicocokkan.
                if column.label.contains("ADR") {
                    continue;
                }
                let parts: Option<Vec<_>> = table.rows.iter().map(|row| row[at].as_f64()).collect();
                if let Some((parts, total)) = parts.zip(table.total.as_ref().and_then(|row| row[at].as_f64())) {
                    ensure!((parts.iter().sum::<f64>() - total).abs() < 0.5, "Total {} pada {} tidak cocok dengan rinciannya.", column.label, section.title);
                }
            }
            known.extend(section.note.iter().flat_map(|note| sources::figures(note)));
            for row in table.lines() {
                known.extend(row.iter().zip(&table.columns).filter_map(|(value, column)| shown(value, column.unit)).flat_map(|text| sources::figures(&text)));
            }
        }
        known.extend(self.kpis.iter().filter_map(|kpi| shown(&kpi.value, kpi.unit)).flat_map(|text| sources::figures(&text)));
        known.extend(sources::figures(&self.period()));
        for text in self.missing.iter().map(|gap| &gap.reason).chain(self.origins.iter().flat_map(|origin| [&origin.scope, &origin.name])) {
            known.extend(sources::figures(text));
        }
        let mut checked = 0;
        for text in self.findings.iter().chain(&self.recommendations) {
            for figure in sources::figures(text) {
                ensure!(known.contains(&figure), "Kalimat laporan memuat angka yang tidak ada di tabelnya: {text}");
                checked += 1;
            }
        }
        match self.status.as_str() {
            COMPLETE => ensure!(
                self.missing.is_empty() && self.origins.iter().all(|origin| origin.status == COMPLETE),
                "Laporan tidak boleh dinyatakan lengkap selama sumbernya parsial."
            ),
            PARTIAL => ensure!(!self.missing.is_empty(), "Laporan parsial harus menyebut data yang belum tersedia."),
            other => bail!("Status laporan tidak dikenal: {other}"),
        }
        Ok(checked)
    }

    /// Status mengikuti kekosongan dan sumbernya, tidak pernah diisi manual.
    pub(crate) fn settle(&mut self) {
        let complete = self.missing.is_empty() && self.origins.iter().all(|origin| origin.status == COMPLETE);
        self.status = if complete { COMPLETE } else { PARTIAL }.into();
        if !complete && self.missing.is_empty() {
            self.missing.push(Missing { title: "Kelengkapan sumber".into(), reason: "Sumber belum menyatakan periode ini lengkap.".into() });
        }
    }
}

/// Hasil pembacaan sumber: dokumen siap diperiksa, atau alasan mengapa tidak ada dokumen.
pub(crate) enum Gathered {
    Draft(Box<Document>),
    Unavailable(String),
}

/// Membaca sumber untuk satu pesanan. Panggil dari thread blocking.
pub(crate) fn gather(sources: &Sources, briefings: &Briefings, order: &Order, now: DateTime<FixedOffset>) -> Result<Gathered> {
    if let Some(reason) = order.kind.missing() {
        return Ok(Gathered::Unavailable(reason.into()));
    }
    let today = now.with_timezone(&WITA).date_naive();
    let gone = |text: String| Ok(Gathered::Unavailable(text));
    let mut draft = match order.kind {
        Kind::SalesProduction | Kind::PickUp | Kind::Channels => {
            let property = order.property.context("Properti laporan belum dipilih.")?;
            let blocks = if order.kind == Kind::PickUp { Blocks::PICK_UP } else { Blocks::ALL };
            let report = sales_blocks::read(sources.sales.as_deref(), property, order.range, now, blocks);
            match report.document(order.kind) {
                Ok(draft) => draft,
                Err(reason) => return gone(reason),
            }
        }
        Kind::RoomProduction => {
            let property = order.property.context("Properti laporan belum dipilih.")?;
            let report = sales_blocks::read(sources.sales.as_deref(), property, order.range, now, Blocks::ROOMS);
            match report.room_production() {
                Some(draft) => draft,
                None => return gone(sales_blocks::ROOM_PRODUCTION.needs.into()),
            }
        }
        Kind::Prices => {
            let check = sources.hotels.as_deref().and_then(|directory| PriceCheck::read(directory, order.range.start));
            let Some(mut draft) = check.and_then(|check| check.document(order.property, today)) else {
                return gone(format!("Belum ada harga tampil tersimpan untuk inap {}.", day(order.range.start)));
            };
            if let Some(nights) = sources.hotels.as_deref().and_then(|directory| PriceNights::read(directory, today)) {
                let end = draft.sections.len();
                nights.extend(&mut draft, end, order.property, today);
            }
            draft
        }
        Kind::B2b => match sources.pipeline(today) {
            None => return gone(b2b::UNAVAILABLE.into()),
            Some(Err(error)) => {
                eprintln!("Sales CRM: {error:#}");
                return gone("Sales CRM gagal dibaca. Coba lagi sebentar.".into());
            }
            Some(Ok(pipeline)) => b2b_document(&pipeline, today),
        },
        Kind::SocialMedia | Kind::Pricing | Kind::RepeatGuest => match modules::draft(sources, order.kind, order.property, order.range, now)? {
            Ok(draft) => draft,
            Err(reason) => return gone(reason),
        },
        Kind::Linkedin => {
            if crate::hermes::fixture_enabled() || grun_ai_office::linkedin::api_key().is_none() {
                return gone("Sumber LinkedIn belum terhubung.".into());
            }
            match sources::linkedin_snapshot(order.range) {
                Ok(snapshot) => linkedin_document(&snapshot, order.range)?,
                Err(error) => {
                    eprintln!("LinkedIn: {error}");
                    return gone("Data LinkedIn belum dapat dibaca dari Windsor.ai.".into());
                }
            }
        }
        Kind::MorningBoard => {
            let stored = briefings.recent()?.into_iter().find(|stored| !order.dated || stored.briefing.date == order.range.end);
            let Some(stored) = stored else {
                return gone("Belum ada Morning Board tersimpan untuk tanggal itu.".into());
            };
            stored.document()
        }
        _ => bail!("Jenis laporan belum memiliki pembaca."),
    };
    draft.title = format!("Laporan {} · {}", draft.kind.label(), draft.property);
    draft.formats = order.formats.iter().map(|format| (*format).to_owned()).collect();
    Ok(Gathered::Draft(Box::new(draft)))
}

/// Bagian tahapan Sales CRM di laporan B2B.
pub(crate) const STAGES: &str = "Tahapan pipeline";

pub(crate) fn b2b_document(pipeline: &b2b::Pipeline, today: NaiveDate) -> Document {
    let mut out = Document::new(Kind::B2b, pipeline.properties(), "tindak lanjut WITA", today, today);
    out.synthetic = crate::hermes::fixture_enabled();
    out.sources = vec![Source::SalesCrm];
    let found = pipeline.priorities(today);
    let groups = [
        ("Lewat tenggat", Reason::Overdue),
        ("Menunggu balasan kita", Reason::Reply),
        ("Perlu ditutup", Reason::Closing),
        ("Diam 14 hari atau lebih", Reason::Quiet),
    ];
    let counts = groups.map(|(label, reason)| (label, pipeline.count(today, &[reason])));
    out.kpis = pipeline.figures(today).into_iter().map(|(label, value)| Kpi { label: label.into(), unit: Unit::Text, value: value.into() }).collect();
    out.sections.push(
        Section::new("Alasan tindak lanjut", Table::new(
            &[("Alasan", Unit::Text), ("Kontak", Unit::Count)],
            counts.iter().map(|(label, count)| vec![json!(label), json!(count)]).collect(),
        ).with_total(Some(vec![json!("Total"), json!(found.len())])))
        .chart(ChartSpec::ranking("Kontak yang perlu ditindaklanjuti", "Alasan tindak lanjut mana yang paling banyak?", &[1])),
    );
    let stages = pipeline.stages(today);
    if stages.len() > 1 {
        out.sections.push(Section::new(STAGES, Table::new(&[("Tahap CRM", Unit::Text), ("Peluang", Unit::Count), ("Nilai yang tercatat", Unit::Idr)],
            stages.iter().map(|(name, deals, value)| vec![json!(name), json!(deals), json!(value)]).collect()))
            .chart(ChartSpec::ranking("Peluang menurut tahap", "Di tahap mana peluang paling banyak menunggu?", &[1, 2]).ordered())
            .note("Peluang acara dan grup yang belum lewat dan belum hilang, tanpa agen. Nilai yang kosong di CRM tidak dihitung."));
    }
    let outstanding = pipeline.outstanding(today);
    let waiting: usize = outstanding.iter().map(|(_, count)| count).sum();
    if waiting > 0 {
        out.sections.push(Section::new("Langkah yang belum selesai", Table::new(&[("Tenggat", Unit::Text), ("Kontak", Unit::Count)],
            outstanding.iter().map(|(label, count)| vec![json!(label), json!(count)]).collect()).with_total(Some(vec![json!("Total"), json!(waiting)])))
            .chart(ChartSpec::ranking("Langkah berikutnya menurut tenggat", "Langkah mana yang harus selesai lebih dulu?", &[1]).ordered())
            .note("Langkah yang tercatat di CRM, atau kontak yang menunggu balasan kita. Yang sudah pasti hanya dihitung bila masih ada yang harus kita kerjakan."));
    }
    let accounts = pipeline.accounts(today);
    if accounts.len() > 1 {
        out.sections.push(Section::new("Jenis akun", Table::new(&[("Jenis", Unit::Text), ("Kontak", Unit::Count), ("Perlu ditindaklanjuti", Unit::Count), ("Nilai yang tercatat", Unit::Idr)],
            accounts.iter().map(|(kind, deals, waiting, value)| vec![json!(kind), json!(deals), json!(waiting), json!(value)]).collect()))
            .chart(ChartSpec::ranking("Kontak aktif menurut jenis akun", "Jenis akun mana yang paling banyak dikerjakan?", &[1, 2, 3])));
    }
    let partners = pipeline.partners(today);
    if !partners.is_empty() {
        out.sections.push(Section::new("Travel agent", Table::new(&[("Tahap kerja sama", Unit::Text), ("Agen", Unit::Count)],
            partners.iter().map(|(stage, count)| vec![json!(stage), json!(count)]).collect()))
            .chart(ChartSpec::ranking("Travel agent menurut tahap kerja sama", "Agen mana yang belum selesai diikat?", &[1])));
    }
    let owners = pipeline.owners(today);
    if !owners.is_empty() {
        out.sections.push(Section::new("Beban per pemilik", Table::new(&[("Pemilik", Unit::Text), ("Perlu ditindaklanjuti", Unit::Count), ("Peluang terbuka", Unit::Count)],
            owners.iter().map(|(owner, deals, waiting)| vec![json!(owner), json!(waiting), json!(deals)]).collect()))
            .chart(ChartSpec::ranking("Tindak lanjut per pemilik", "Siapa yang perlu dibantu lebih dulu?", &[1, 2])));
    }
    if !found.is_empty() {
        out.sections.push(Section::new("Urutan tindak lanjut", Table::new(
            &[("Kontak", Unit::Text), ("Alasan", Unit::Text), ("Tindakan", Unit::Text), ("Pemilik", Unit::Text)],
            found.iter().take(15).map(|(deal, reason)| {
                vec![json!(deal.name), json!(deal.why(*reason, today)), json!(deal.action(*reason)), json!(deal.owner)]
            }).collect(),
        )));
    }
    let largest = counts.iter().max_by_key(|(_, count)| *count).expect("empat alasan");
    out.findings.push(format!("{} kontak perlu ditindaklanjuti.", found.len()));
    if largest.1 > 0 {
        out.findings.push(format!("Alasan terbanyak: {}, {} kontak.", largest.0.to_lowercase(), largest.1));
    }
    match found.first() {
        Some((deal, reason)) => {
            out.findings.push(format!("Paling dulu {}: {}.", deal.name, deal.why(*reason, today)));
            out.recommendations.extend(found.iter().take(3).map(|(deal, reason)| format!("{}: {}", deal.name, deal.action(*reason))));
        }
        None => out.recommendations.push("Tidak ada tindak lanjut yang mendesak. Periksa lagi setelah CRM diperbarui.".into()),
    }
    if let Some(note) = pipeline.note() {
        out.missing.push(Missing { title: "Isian CRM".into(), reason: note });
        out.recommendations.push("Rapikan isian CRM yang tidak terbaca supaya ikut dihitung.".into());
    }
    if let Some(days) = pipeline.stale_days(today) {
        out.missing.push(Missing { title: "Kesegaran CRM".into(), reason: format!("CRM terakhir diubah {days} hari lalu, jadi balasan setelah itu belum terhitung.") });
    }
    out.origins.push(Origin {
        name: pipeline.source.clone(),
        agent: "Revenue & Yield".into(),
        time: Some(format!("diubah {} {} WITA", day(pipeline.modified.date_naive()), pipeline.modified.format("%H:%M"))),
        status: if out.missing.is_empty() { COMPLETE } else { PARTIAL }.into(),
        scope: "Kontak dan peluang yang tercatat di CRM".into(),
    });
    out.settle();
    out
}

pub(crate) fn linkedin_document(snapshot: &Value, range: DateRange) -> Result<Document> {
    let mut out = Document::new(Kind::Linkedin, PAGES.map(|page| page.1).join(" dan "), "tanggal UTC", range.start, range.end);
    out.sources = vec![Source::Linkedin];
    let mut totals = Vec::new();
    for (id, name, _) in PAGES {
        let account = snapshot["accounts"].as_array().into_iter().flatten().find(|account| account["account_id"] == id)
            .with_context(|| format!("Akun {name} tidak ada di snapshot."))?;
        let known: std::collections::BTreeMap<_, _> = account["daily"].as_array().into_iter().flatten()
            .filter_map(|row| Some((row["date"].as_str()?.parse::<NaiveDate>().ok()?, row["impressions"].as_u64()))).collect();
        let rows: Vec<_> = range.dates().map(|date| (date, known.get(&date).copied().flatten())).collect();
        let empty = rows.iter().filter(|(_, count)| count.is_none()).count();
        if empty > 0 {
            out.missing.push(Missing { title: format!("Tayangan {name}"), reason: format!("{empty} dari {} hari tidak punya nilai di Windsor.ai.", rows.len()) });
        }
        let total = account["total_impressions"].as_u64().filter(|_| empty == 0);
        totals.push((name, total));
        if rows.iter().any(|(_, count)| count.is_some()) {
            out.sections.push(
                Section::new(name, Table::new(
                    &[("Tanggal UTC", Unit::Text), ("Tayangan organik", Unit::Count)],
                    rows.iter().map(|(date, count)| vec![json!(date.to_string()), json!(count)]).collect(),
                ).with_total(total.map(|total| vec![json!("Total"), json!(total)])))
                .chart(if rows.len() - empty > 1 {
                    ChartSpec::line("Tayangan organik per hari", "Hari mana yang tayangannya naik atau turun?", &[1])
                } else {
                    ChartSpec::ranking("Tayangan organik per hari", "Berapa tayangan hari itu?", &[1])
                }),
            );
        }
        if let Some((date, count)) = rows.iter().filter_map(|(date, count)| Some((date, (*count)?))).max_by_key(|(_, count)| *count) {
            out.findings.push(format!("Hari tertinggi {name}: {} dengan {} tayangan.", day(*date), shown(&json!(count), Unit::Count).unwrap()));
        }
    }
    ensure!(!out.sections.is_empty(), "Periode ini tidak punya nilai tayangan.");
    for (name, total) in &totals {
        out.kpis.push(Kpi { label: format!("Tayangan {name}"), unit: Unit::Count, value: json!(total) });
        if let Some(total) = total {
            out.findings.insert(0, format!("{name}: {} tayangan organik.", shown(&json!(total), Unit::Count).unwrap()));
        }
    }
    out.recommendations.push("Bandingkan jenis post pada hari tertinggi dan terendah sebelum mengubah jadwal. Sumber ini tidak mencatat penyebabnya.".into());
    out.origins.push(Origin {
        name: "LinkedIn Organic via Windsor.ai".into(),
        agent: "Social Media".into(),
        time: snapshot["retrieved_at_utc"].as_str().map(|at| format!("diambil {at}")),
        status: if out.missing.is_empty() { COMPLETE } else { PARTIAL }.into(),
        scope: "Tayangan organik per hari".into(),
    });
    out.settle();
    Ok(out)
}

/// Laporan terbit di folder tugas, satu berkas JSON per laporan. PDF dan HTML dirender dari isi yang sama.
pub(crate) struct Library {
    directory: PathBuf,
}

impl Library {
    pub(crate) fn new(tasks: &Path) -> Self {
        Self { directory: tasks.join("reports") }
    }

    /// Kedua format dirender lebih dulu, jadi laporan yang tersimpan selalu dapat diunduh.
    pub(crate) fn publish(&self, document: &Document) -> Result<()> {
        document.validate()?;
        ensure!(html(document).contains("</html>") && pdf(document).ends_with(b"%%EOF\n"), "Laporan tidak dapat dirender.");
        fs::create_dir_all(&self.directory)?;
        write_json(&self.directory, &format!("{}.json", document.id), document)
    }

    pub(crate) fn get(&self, id: &str) -> Result<Option<Document>> {
        if Uuid::parse_str(id).is_err() {
            return Ok(None);
        }
        match File::open(self.directory.join(format!("{id}.json"))) {
            Ok(file) => Ok(Some(serde_json::from_reader(std::io::BufReader::new(file)).context("Laporan tersimpan tidak valid.")?)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Dari yang terbaru. Berkas yang rusak dilewati dan dicatat di log.
    pub(crate) fn list(&self) -> Result<Vec<Document>> {
        let files = match fs::read_dir(&self.directory) {
            Ok(files) => files,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let mut found = Vec::new();
        for entry in files {
            let name = entry?.file_name();
            let Some(id) = name.to_str().and_then(|name| name.strip_suffix(".json")) else { continue };
            match self.get(id) {
                Ok(document) => found.extend(document),
                Err(error) => eprintln!("Laporan {id}: {error:#}"),
            }
        }
        found.sort_by_key(|document| std::cmp::Reverse(document.created_at));
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> Document {
        let day: NaiveDate = "2026-12-22".parse().unwrap();
        let mut out = Document::new(Kind::PickUp, "GRÜN Uluwatu", "tanggal booking WITA", day, day);
        out.title = "Laporan uji (a\\b) & <c>".into();
        out.sections.push(
            Section::new("Channels", Table::new(
                &[("Kanal", Unit::Text), ("Room nights", Unit::Count), ("Porsi", Unit::Percent)],
                vec![vec![json!("OTA"), json!(1200), json!(67.4)], vec![json!("Website"), json!(31), Value::Null]],
            ).with_total(Some(vec![json!("Total"), json!(1231), json!("")])))
            .chart(ChartSpec::ranking("Room nights", "Kanal mana yang terbesar?", &[1])),
        );
        out.findings.push("OTA membawa 1.200 dari 1.231 room nights, 67,4%.".into());
        out.recommendations.push("Periksa lagi besok.".into());
        out.origins.push(Origin { name: "VHP".into(), agent: "Revenue".into(), time: None, status: COMPLETE.into(), scope: "Produksi".into() });
        out.settle();
        out
    }

    #[test]
    fn a_document_with_invented_or_inconsistent_figures_is_refused() {
        assert_eq!((draft().status.as_str(), draft().validate().unwrap()), (COMPLETE, 3));
        type Change = fn(&mut Document);
        let cases: [(&str, Change); 7] = [
            ("tidak ada di tabelnya", |out| out.findings.push("Naik 45% dari pekan lalu.".into())),
            ("tidak ada di tabelnya", |out| out.recommendations.push("Kejar 900 room nights.".into())),
            ("tidak cocok", |out| out.sections[0].table.rows[0][1] = json!(1201)),
            ("tidak boleh dinyatakan lengkap", |out| out.missing.push(Missing { title: "Kanal".into(), reason: "Belum ada.".into() })),
            ("tidak boleh dinyatakan lengkap", |out| out.origins[0].status = PARTIAL.into()),
            ("harus menyebut data", |out| out.status = PARTIAL.into()),
            ("tabel dan grafik", |out| out.sections[0].chart = None),
        ];
        for (reason, change) in cases {
            let mut out = draft();
            change(&mut out);
            let error = out.validate().expect_err(reason).to_string();
            assert!(error.contains(reason), "{error}");
        }
        let mut out = draft();
        out.origins[0].status = PARTIAL.into();
        out.settle();
        assert_eq!((out.status.as_str(), out.missing.len()), (PARTIAL, 1));
        out.validate().unwrap();
    }

    #[test]
    fn both_formats_carry_the_same_cells_and_mark_missing_ones() {
        let (page, file) = (html(&draft()), pdf(&draft()));
        let file: String = file.iter().map(|byte| *byte as char).collect();
        for part in ["1.200", "67,4%", "belum tersedia", "Temuan utama", "Rekomendasi", "Kelengkapan data"] {
            assert!(page.contains(part) && file.contains(part), "{part}");
        }
        assert!(page.contains("(a\\b) &amp; &lt;c&gt;") && file.contains("\\(a\\\\b\\) & <c>"));
        let start: usize = file.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        assert!(file[..].chars().skip(start).collect::<String>().starts_with("xref\n0 "));
    }

    #[test]
    fn cells_read_the_indonesian_way() {
        for (value, unit, text) in [
            (json!(1234567), Unit::Idr, "Rp1.234.567"), (json!(3245.45), Unit::Idr, "Rp3.245"), (json!(-16.4), Unit::Change, "−16%"),
            (json!(-0.2), Unit::Change, "0%"), (json!(5), Unit::Change, "+5%"), (json!(15.6), Unit::Decimal, "15,6"), (json!(20.0), Unit::Decimal, "20"),
        ] {
            assert_eq!(shown(&value, unit).as_deref(), Some(text));
        }
        assert_eq!(shown(&Value::Null, Unit::Count), None);
    }
}
