//! Keputusan manager atas rekomendasi, diberikan lewat Koordinator. Satu berkas per rekomendasi yang pernah diputuskan,
//! dan riwayatnya hanya bertambah. Mencatat keputusan tidak menjalankan apa pun: iklan, tarif, booking, email, dan CRM
//! tidak disentuh.
//!
//! Loop dari Brief AI Office: hipotesis dan angka prediksi dicatat sebelum dikerjakan, hasilnya dibandingkan dengan
//! prediksi itu, dan keyakinan fungsinya mengikuti hasil. Angka prediksi ditetapkan manager, tidak pernah dikarang di sini.

use crate::{
    briefing::day,
    consent::{self, Source},
    reports::Document,
    sales_production::WITA,
    sales_scope::MONTHS,
    snapshots::write_json,
};
use anyhow::{Context, Result};
use chrono::{DateTime, Datelike, FixedOffset, NaiveDate};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs::{self, File},
    path::{Path, PathBuf},
    sync::Mutex,
};

const NOTHING_RUN: &str = "Keputusan ini hanya dicatat. Iklan, tarif, booking, email, dan CRM tidak diubah.";
/// Dari Brief AI Office: keyakinan naik setelah tiga hasil baik berturut-turut dan turun setelah dua yang gagal.
const RISES_AFTER: usize = 3;
const FALLS_AFTER: usize = 2;
const LEVELS: [&str; 3] = ["dugaan", "mungkin", "terbukti"];
const LISTED: usize = 12;
const NOTE: usize = 300;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Verdict {
    /// Diusulkan dalam rekomendasi pekanan dan belum diputuskan.
    Proposed,
    Approved,
    Rejected,
    /// Hipotesis, prediksi, percobaan, atau porsinya ditambah setelah disetujui.
    Planned,
    Worked,
    Failed,
}

impl Verdict {
    fn label(self) -> &'static str {
        match self {
            Self::Proposed => "Diusulkan",
            Self::Approved => "Disetujui",
            Self::Rejected => "Ditolak",
            Self::Planned => "Rencana dicatat",
            Self::Worked => "Berhasil",
            Self::Failed => "Gagal",
        }
    }

    fn outcome(self) -> bool {
        matches!(self, Self::Worked | Self::Failed)
    }
}

/// Porsi percobaan menurut Brief: sebagian besar mengulang yang terbukti, sisanya mencari yang baru.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Mix {
    Proven,
    Variation,
    Fresh,
}

impl Mix {
    const ALL: [(Self, &'static str, usize); 3] = [(Self::Proven, "pola terbukti", 70), (Self::Variation, "variasi", 20), (Self::Fresh, "ide baru", 10)];

    fn label(self) -> &'static str {
        Self::ALL.iter().find(|(mix, ..)| *mix == self).expect("semua porsi terdaftar").1
    }
}

/// Angka yang diprediksi sebelum dikerjakan, seperti ditulis manager.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct Expected {
    value: f64,
    text: String,
    /// Hasilnya harus paling tinggi sebesar ini, misalnya biaya per booking.
    #[serde(default)]
    most: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    until: Option<NaiveDate>,
}

impl Expected {
    fn met(&self, actual: f64) -> bool {
        if self.most { actual <= self.value } else { actual >= self.value }
    }

    fn told(&self) -> String {
        let until = self.until.map_or_else(String::new, |date| format!(" sampai {}", day(date)));
        format!("{}{}{until}", if self.most { "paling banyak " } else { "" }, self.text)
    }
}

/// Yang ditulis manager di samping keputusannya: “target 20 room nights sampai 16 Januari 2027, hipotesis …, eksperimen …, porsi variasi”.
#[derive(Debug, Default, PartialEq)]
struct Plan {
    hypothesis: Option<String>,
    expected: Option<Expected>,
    experiment: Option<String>,
    mix: Option<Mix>,
}

const PARTS: [&str; 6] = ["target", "prediksi", "hipotesis", "eksperimen", "percobaan", "porsi"];

fn bare(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
}

/// Angka Indonesia di satu kata: `20`, `1,5×`, `Rp4.500.000`, `≥35%`, atau `dua`. Huruf lain di depannya berarti nama, bukan angka.
fn number(word: &str) -> Option<f64> {
    const SPELLED: [&str; 10] = ["satu", "dua", "tiga", "empat", "lima", "enam", "tujuh", "delapan", "sembilan", "sepuluh"];
    if let Some(at) = SPELLED.iter().position(|name| *name == bare(word)) {
        return Some(at as f64 + 1.0);
    }
    let start = word.find(|c: char| c.is_ascii_digit())?;
    let lead = word[..start].to_lowercase();
    if !lead.trim_start_matches(['≥', '≤', '<', '>', '=', '(', '“', '"']).trim_start_matches("rp").trim_matches('.').is_empty() {
        return None;
    }
    let digits: String = word[start..].chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect();
    let digits = digits.trim_end_matches(['.', ',']);
    let grouped = digits.split('.').skip(1).all(|group| group.len() == 3);
    let plain = if digits.contains(',') { digits.replace('.', "").replace(',', ".") } else if grouped { digits.replace('.', "") } else { digits.to_owned() };
    let scale = match word[start + digits.len()..].trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase().as_str() {
        "rb" | "ribu" => 1e3,
        "jt" | "juta" => 1e6,
        _ => 1.0,
    };
    plain.parse::<f64>().ok().map(|value| value * scale)
}

/// Setiap angka beserta tempatnya. Pengali boleh ditulis terpisah: “Rp4,5 juta”.
fn numbers(words: &[&str]) -> Vec<(usize, f64)> {
    words.iter().enumerate().filter_map(|(at, word)| {
        let scale = match words.get(at + 1).map(|next| bare(next)).as_deref() {
            Some("ribu" | "rb") => 1e3,
            Some("juta" | "jt") => 1e6,
            Some("miliar") => 1e9,
            _ => 1.0,
        };
        Some((at, number(word)? * scale))
    }).collect()
}

/// “16 Januari 2027”, “16 Januari”, atau “2027-01-16”. Tanpa tahun berarti tanggal itu yang berikutnya.
fn deadline(words: &[&str], today: NaiveDate) -> Option<NaiveDate> {
    let first = bare(words.first()?);
    if let Ok(date) = first.parse() {
        return Some(date);
    }
    let number: u32 = first.parse().ok()?;
    let month = MONTHS.iter().position(|name| *name == words.get(1).map(|word| bare(word)).unwrap_or_default())? as u32 + 1;
    match words.get(2).and_then(|word| bare(word).parse::<i32>().ok()).filter(|year| (2020..2100).contains(year)) {
        Some(year) => NaiveDate::from_ymd_opt(year, month, number),
        None => NaiveDate::from_ymd_opt(today.year(), month, number).filter(|date| *date >= today).or_else(|| NaiveDate::from_ymd_opt(today.year() + 1, month, number)),
    }
}

impl Plan {
    fn parse(text: &str, today: NaiveDate) -> Self {
        let words: Vec<_> = text.split_whitespace().collect();
        // “Target” tanpa angka di dekatnya adalah kata biasa di dalam kalimat.
        let starts: Vec<_> = words.iter().enumerate().filter_map(|(at, word)| {
            let part = *PARTS.iter().find(|part| **part == bare(word))?;
            let counted = !matches!(part, "target" | "prediksi") || words[at + 1..].iter().take_while(|word| !PARTS.contains(&bare(word).as_str())).take(8).any(|word| number(word).is_some());
            counted.then_some((at, part))
        }).collect();
        let mut out = Self::default();
        for (index, (at, part)) in starts.iter().enumerate() {
            let end = starts.get(index + 1).map_or(words.len(), |(next, _)| *next);
            let own = &words[at + 1..end];
            let whole = || Some(own.join(" ").trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '.')).chars().take(NOTE).collect::<String>()).filter(|text| !text.is_empty());
            match *part {
                "target" | "prediksi" => out.expected = Self::expected(own, today).or(out.expected),
                "hipotesis" => out.hypothesis = whole(),
                "porsi" => out.mix = own.iter().find_map(|word| match bare(word).as_str() {
                    "terbukti" => Some(Mix::Proven),
                    "variasi" => Some(Mix::Variation),
                    "baru" | "eksplorasi" => Some(Mix::Fresh),
                    _ => None,
                }),
                _ => out.experiment = whole(),
            }
        }
        out
    }

    fn expected(words: &[&str], today: NaiveDate) -> Option<Expected> {
        let (at, value) = *numbers(words).first()?;
        let most = words[at].starts_with(['≤', '<']) || words[..at].iter().any(|word| matches!(bare(word).as_str(), "maksimal" | "maks" | "turun" | "bawah" | "banyak"));
        let limit = words.iter().skip(at).position(|word| matches!(bare(word).as_str(), "sampai" | "hingga" | "sebelum")).map_or(words.len(), |found| at + found);
        let start = if at > 0 && bare(words[at - 1]) == "rp" { at - 1 } else { at };
        let text = words[start..limit].join(" ");
        let text = text.trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '.' | '≥' | '≤' | '<' | '>')).chars().take(80).collect();
        Some(Expected { value, text, most, until: words.get(limit + 1..).and_then(|rest| deadline(rest, today)) })
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Angka hasil di dalam catatan. Bila ada beberapa, yang dipakai yang satuannya sama dengan prediksinya.
fn actual(note: &str, expected: &Expected) -> Option<f64> {
    let words: Vec<_> = note.split_whitespace().collect();
    let found = numbers(&words);
    let unit: Vec<_> = expected.text.split_whitespace().map(bare).filter(|word| word.chars().count() > 1 && number(word).is_none()).collect();
    let near = found.iter().find(|(at, _)| words[at + 1..].iter().take(2).any(|word| unit.contains(&bare(word))));
    near.or_else(|| found.first().filter(|_| found.len() == 1)).map(|(_, value)| *value)
}

#[derive(Clone, Deserialize, Serialize)]
struct Mark {
    verdict: Verdict,
    at: DateTime<FixedOffset>,
    /// Nama pemegang kode manager. Kosong bila kantor memakai PIN bersama.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    /// Prediksi yang berlaku dan angka hasilnya, disimpan bersama hasilnya supaya prediksi tidak dapat disesuaikan belakangan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expected: Option<Expected>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    actual: Option<f64>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Entry {
    code: String,
    /// Fungsi bisnis yang mengusulkannya.
    function: String,
    property: String,
    text: String,
    /// Laporan tempat rekomendasi ini dibaca, dan angka utamanya saat itu.
    report: String,
    title: String,
    figures: Vec<String>,
    sources: Vec<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hypothesis: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expected: Option<Expected>,
    /// Nama iklan, post, atau kegiatan yang menjalankannya.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    experiment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mix: Option<Mix>,
    marks: Vec<Mark>,
}

impl Mark {
    /// Status, tanggal, dan nama orangnya bila tercatat.
    fn told(&self) -> String {
        let by = self.by.as_ref().map_or_else(String::new, |name| format!(" oleh {name}"));
        format!("{} {}{by}", self.verdict.label(), day(self.at.date_naive()))
    }

    /// Prediksi tercapai atau tidak. Kosong bila salah satu angkanya tidak ada.
    fn hit(&self) -> Option<bool> {
        Some(self.expected.as_ref()?.met(self.actual?))
    }
}

impl Entry {
    fn new(code: String, document: &Document, text: &str) -> Self {
        Self {
            code,
            function: document.function_name().into(),
            property: document.property.clone(),
            text: text.into(),
            report: document.id().into(),
            title: document.title.clone(),
            figures: document.figures(3),
            sources: document.sources.clone(),
            hypothesis: None,
            expected: None,
            experiment: None,
            mix: None,
            marks: Vec::new(),
        }
    }

    /// Keputusan atau hasil terakhir. Tambahan rencana tidak mengubah statusnya.
    fn last(&self) -> &Mark {
        self.marks.iter().rev().find(|mark| mark.verdict != Verdict::Planned).expect("rekomendasi dicatat bersama keputusannya")
    }

    fn waiting(&self) -> bool {
        self.last().verdict == Verdict::Approved
    }

    fn late(&self, today: NaiveDate) -> bool {
        self.waiting() && self.expected.as_ref().and_then(|expected| expected.until).is_some_and(|until| until < today)
    }

    /// Status, prediksi, dan hasilnya dalam satu baris.
    fn progress(&self, today: NaiveDate) -> String {
        let last = self.last();
        let mut parts = Vec::new();
        if let Some(expected) = if self.waiting() { self.expected.as_ref() } else { last.expected.as_ref() } {
            parts.push(format!("Prediksi {}", expected.told()));
        }
        if self.waiting() {
            parts.extend(self.experiment.as_ref().map(|name| format!("Berjalan: {name}")));
            parts.extend(self.late(today).then(|| "Lewat tenggat, hasilnya belum dicatat".to_owned()));
        }
        parts.extend(last.note.clone());
        parts.extend(last.hit().map(|hit| if hit { "Prediksi tercapai" } else { "Prediksi tidak tercapai" }.to_owned()));
        if parts.is_empty() { "—".into() } else { parts.join(". ") }
    }

    fn adopt(&mut self, plan: Plan) {
        self.hypothesis = plan.hypothesis.or(self.hypothesis.take());
        self.expected = plan.expected.or(self.expected.take());
        self.experiment = plan.experiment.or(self.experiment.take());
        self.mix = plan.mix.or(self.mix);
    }

    /// Yang perlu ada sebelum hasilnya dapat dibandingkan.
    fn plan(&self) -> String {
        let mut out = String::new();
        let mut line = |name: &str, text: Option<String>| if let Some(text) = text { writeln!(out, "- {name}: {text}").unwrap() };
        line("Hipotesis", self.hypothesis.clone());
        line("Prediksi", self.expected.as_ref().map(Expected::told));
        line("Percobaan", self.experiment.clone());
        line("Porsi", self.mix.map(|mix| mix.label().to_owned()));
        if self.expected.is_none() {
            writeln!(out, "- Belum ada angka prediksi, jadi hasilnya belum dapat dibandingkan. Tambahkan dengan “{} target 20 room nights sampai 16 Januari 2027”.", self.code).unwrap();
        }
        out
    }

    fn proposed_in(&self, document: &Document) -> bool {
        self.function == document.function_name() && self.property == document.property
    }
}

/// Yang diminta manager.
#[derive(Debug, PartialEq)]
pub(crate) enum Ask {
    Decide { target: Target, verdict: Word, note: Option<String> },
    /// Tambahan rencana untuk rekomendasi yang sudah disetujui.
    Plan { code: String, text: String },
    /// Angka hasil tanpa menyebut berhasil atau gagal. Prediksinya yang menentukan.
    Measure { code: String, text: String },
    Show(String),
    List,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Target {
    /// Nomor urut di laporan yang sedang dibuka.
    Number(usize),
    Code(String),
    Unclear,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Word(Verdict);

/// `R-2027-01-03`: tahun dan minggu ISO, lalu nomor urut di minggu itu.
fn code(word: &str) -> Option<String> {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric()).to_uppercase();
    let parts: Vec<_> = word.strip_prefix("R-")?.split('-').collect();
    let [year, week, number] = parts[..] else { return None };
    let digits = |text: &str, size: std::ops::RangeInclusive<usize>| size.contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit());
    (digits(year, 4..=4) && digits(week, 2..=2) && digits(number, 2..=4)).then_some(word)
}

impl Ask {
    /// `None` berarti pesannya bukan tentang keputusan, jadi mengikuti jalur biasa.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let words: Vec<_> = text.split_whitespace().collect();
        let plain: Vec<_> = words.iter().map(|word| bare(word)).collect();
        let first = plain.first()?.as_str();
        let coded = words.iter().position(|word| code(word).is_some());
        let named = plain.iter().position(|word| word == "rekomendasi");
        let rest = coded.map_or(words.len(), |at| at + 1);
        let planned = plain[rest..].iter().position(|word| PARTS.contains(&word.as_str())).map(|at| rest + at);
        let outcome = |word: &str| match word {
            "berhasil" => Some(Verdict::Worked),
            "gagal" => Some(Verdict::Failed),
            _ => None,
        };
        // Pertanyaan tidak pernah menjadi keputusan: “Apakah R-2027-01-03 berhasil?” hanya menampilkan catatannya.
        let asked = text.trim_end().ends_with('?') || matches!(first, "apa" | "apakah" | "bagaimana" | "kenapa" | "mengapa");
        let verdict = match first {
            _ if asked => None,
            "setujui" | "setuju" => Some((0, Verdict::Approved)),
            "tolak" => Some((0, Verdict::Rejected)),
            // “Berhasil” di dalam hipotesis bukan hasil.
            _ if coded.is_some() => plain.iter().take(planned.unwrap_or(plain.len())).enumerate().find_map(|(at, word)| Some((at, outcome(word)?))),
            _ => None,
        };
        if let Some((at, verdict)) = verdict {
            // "Setujui" tanpa menyebut rekomendasi adalah percakapan biasa.
            let place = coded.or(named)?;
            let numbered = named.and_then(|at| plain.get(at + 1)).and_then(|word| word.trim_start_matches("nomor").parse().ok());
            let (target, end) = match (coded, numbered) {
                (Some(at), _) => (Target::Code(code(words[at])?), at + 1),
                (None, Some(number)) => (Target::Number(number), place + 2),
                (None, None) => (Target::Unclear, place + 1),
            };
            let note = words[end.max(at + 1).min(words.len())..].join(" ");
            let note = note.trim_start_matches(|c: char| !c.is_alphanumeric());
            let note = note.strip_prefix("karena ").unwrap_or(note).chars().take(NOTE).collect::<String>();
            return Some(Self::Decide { target, verdict: Word(verdict), note: Some(note).filter(|note| !note.is_empty()) });
        }
        if let Some(code) = coded.and_then(|at| code(words[at])) {
            let text = words[rest..].join(" ");
            if !asked && planned.is_some() {
                return Some(Self::Plan { code, text });
            }
            if !asked && plain.iter().any(|word| matches!(word.as_str(), "hasil" | "hasilnya" | "aktual" | "realisasi")) && !numbers(&words[rest..]).is_empty() {
                return Some(Self::Measure { code, text });
            }
            if asked || words.len() == 1 || matches!(first, "status" | "tampilkan" | "lihat" | "rincian" | "hasil") {
                return Some(Self::Show(code));
            }
        }
        const ABOUT: [&str; 6] = ["keputusan", "disetujui", "ditolak", "diputuskan", "kode", "hasilnya"];
        (named.is_some() && plain.iter().any(|word| ABOUT.contains(&word.as_str()))).then_some(Self::List)
    }

    /// Hanya membaca catatan, jadi tidak memerlukan nama manager.
    pub(crate) fn reads(&self) -> bool {
        matches!(self, Self::List | Self::Show(_))
    }
}

pub(crate) struct Ledger {
    folder: PathBuf,
    writing: Mutex<()>,
}

impl Ledger {
    pub(crate) fn new(tasks: &Path) -> Self {
        Self { folder: tasks.join("keputusan"), writing: Mutex::default() }
    }

    /// Dari yang terakhir diputuskan. Berkas yang rusak menghentikan pembacaan, supaya keputusan tidak hilang diam-diam.
    fn entries(&self) -> Result<Vec<Entry>> {
        let files = match fs::read_dir(&self.folder) {
            Ok(files) => files,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let mut found: Vec<Entry> = Vec::new();
        for file in files {
            let path = file?.path();
            if path.extension().is_some_and(|kind| kind == "json") {
                found.push(serde_json::from_reader(std::io::BufReader::new(File::open(&path)?)).with_context(|| format!("Keputusan tersimpan tidak valid: {}", path.display()))?);
            }
        }
        found.sort_by(|a, b| b.last().at.cmp(&a.last().at).then_with(|| b.code.cmp(&a.code)));
        Ok(found)
    }

    /// Jawaban Koordinator beserta sumber angka di dalamnya.
    pub(crate) fn answer(&self, ask: &Ask, document: Option<&Document>, by: Option<String>, now: DateTime<FixedOffset>) -> Result<(String, Vec<Source>)> {
        let now = now.with_timezone(&WITA);
        match ask {
            Ask::List => self.list(now),
            Ask::Show(code) => self.show(code, document, now),
            Ask::Decide { target, verdict, note } => self.decide(target, verdict.0, note.clone(), document, by, now),
            Ask::Plan { code, text } => self.decide(&Target::Code(code.clone()), Verdict::Planned, Some(text.clone()), None, by, now),
            Ask::Measure { code, text } => {
                let missing = |reason: &str| Ok((format!("{reason} Tulis hasilnya dengan “{code} berhasil” atau “{code} gagal”."), Vec::new()));
                let Some(entry) = self.entries()?.into_iter().find(|entry| entry.code == *code) else { return Ok((unknown(code), Vec::new())) };
                let Some(expected) = &entry.expected else { return missing(&format!("{code} belum punya angka prediksi.")) };
                match actual(text, expected) {
                    Some(value) => self.decide(&Target::Code(code.clone()), if expected.met(value) { Verdict::Worked } else { Verdict::Failed }, Some(text.clone()), None, by, now),
                    None => missing(&format!("Angka hasilnya tidak jelas. Prediksinya {}.", expected.told())),
                }
            }
        }
    }

    /// Satu rekomendasi: rencana, riwayat, dan angka laporan yang sedang dibuka bila fungsi dan propertinya sama.
    fn show(&self, code: &str, document: Option<&Document>, now: DateTime<FixedOffset>) -> Result<(String, Vec<Source>)> {
        let Some(entry) = self.entries()?.into_iter().find(|entry| entry.code == code) else { return Ok((unknown(code), Vec::new())) };
        let mut out = format!("### {}\n\n{}\n\n{}", entry.code, entry.text, entry.plan());
        if !entry.figures.is_empty() {
            writeln!(out, "- Angka saat diusulkan: {}", entry.figures.join(", ")).unwrap();
        }
        let mut sources = entry.sources.clone();
        if let Some(document) = document.filter(|document| entry.proposed_in(document) && document.id() != entry.report) {
            let figures = document.figures(3);
            if !figures.is_empty() {
                writeln!(out, "- Angka di laporan yang sedang dibuka: {}", figures.join(", ")).unwrap();
                consent::add(&mut sources, &document.sources);
            }
        }
        out.push_str("\n**Riwayat**\n\n");
        for mark in &entry.marks {
            let hit = mark.hit().map_or("", |hit| if hit { ". Prediksi tercapai" } else { ". Prediksi tidak tercapai" });
            writeln!(out, "- {}{}{hit}", mark.told(), mark.note.as_ref().map_or_else(String::new, |note| format!(": {note}"))).unwrap();
        }
        if entry.late(now.date_naive()) {
            out.push_str("\nTenggatnya sudah lewat dan hasilnya belum dicatat.\n");
        }
        Ok((out.trim_end().into(), sources))
    }

    fn decide(&self, target: &Target, verdict: Verdict, note: Option<String>, document: Option<&Document>, by: Option<String>, now: DateTime<FixedOffset>) -> Result<(String, Vec<Source>)> {
        let _writing = self.writing.lock().expect("mutex keputusan");
        let known = self.entries()?;
        let say = |text: String| Ok((text, Vec::new()));
        let mut entry = match target {
            Target::Code(code) => match known.iter().find(|entry| entry.code == *code) {
                Some(entry) => entry.clone(),
                None => return say(unknown(code)),
            },
            Target::Number(_) | Target::Unclear => {
                let Some(document) = document.filter(|document| !document.is_briefing()) else {
                    return say("Buka dulu laporannya, lalu tulis nomor rekomendasinya, misalnya “Setujui rekomendasi 1”.".into());
                };
                let all = &document.recommendations;
                let text = match target {
                    Target::Number(number) => number.checked_sub(1).and_then(|at| all.get(at)),
                    _ => all.first().filter(|_| all.len() == 1),
                };
                let Some(text) = text else {
                    return say(match all.len() {
                        0 => "Laporan ini tidak memuat rekomendasi.".into(),
                        count => format!("Laporan ini memuat {count} rekomendasi. Sebut nomornya, 1 sampai {count}."),
                    });
                };
                // Rekomendasi yang sama di versi berikutnya memakai kode yang sama.
                known.iter().find(|entry| entry.proposed_in(document) && entry.text == *text).cloned().unwrap_or_else(|| Entry::new(next_code(&known, now), document, text))
            }
        };
        let last = entry.marks.iter().rev().map(|mark| mark.verdict).find(|verdict| *verdict != Verdict::Planned);
        let approved = entry.marks.iter().rev().map(|mark| mark.verdict).find(|verdict| matches!(verdict, Verdict::Approved | Verdict::Rejected)) == Some(Verdict::Approved);
        if (verdict.outcome() || verdict == Verdict::Planned) && !approved {
            return say(format!("{} belum disetujui, jadi {} belum dapat dicatat.", entry.code, if verdict == Verdict::Planned { "rencananya" } else { "hasilnya" }));
        }
        let plan = match &note {
            Some(note) if matches!(verdict, Verdict::Approved | Verdict::Planned) => Plan::parse(note, now.date_naive()),
            _ => Plan::default(),
        };
        match verdict {
            // Prediksi yang diubah setelah hasilnya diketahui bukan prediksi.
            Verdict::Planned if last.is_some_and(Verdict::outcome) => return say(format!("Hasil {} sudah dicatat, jadi rencananya tidak diubah. Untuk percobaan berikutnya, tulis “Setujui {} target …”.", entry.code, entry.code)),
            Verdict::Planned if plan.is_empty() => return say(format!("Rencananya tidak terbaca. Contoh: “{} target 20 room nights sampai 16 Januari 2027, hipotesis …, eksperimen …, porsi variasi”.", entry.code)),
            // Putaran baru dimulai tanpa prediksi dan percobaan yang lama.
            Verdict::Approved if last.is_some_and(Verdict::outcome) => (entry.expected, entry.experiment) = (None, None),
            _ => {}
        }
        entry.adopt(plan);
        let expected = entry.expected.clone().filter(|_| verdict.outcome());
        let actual = expected.as_ref().zip(note.as_deref()).and_then(|(expected, note)| actual(note, expected));
        entry.marks.push(Mark { verdict, at: now, by: by.clone(), note: note.clone(), expected, actual });
        fs::create_dir_all(&self.folder)?;
        write_json(&self.folder, &format!("{}.json", entry.code), &entry)?;

        let mut out = format!("**{}** · {} {} {} WITA{}\n\n{}\n", entry.code, verdict.label(), day(now.date_naive()), now.format("%H:%M"), by.map_or_else(String::new, |name| format!(", {name}")), entry.text);
        if let Some(note) = note {
            writeln!(out, "\nCatatan: {note}").unwrap();
        }
        if !entry.figures.is_empty() {
            writeln!(out, "\nAngka saat diusulkan: {}.", entry.figures.join(", ")).unwrap();
        }
        let mark = entry.marks.last().expect("baru ditambahkan");
        match verdict {
            Verdict::Approved | Verdict::Planned => {
                write!(out, "\n{}", entry.plan()).unwrap();
                if entry.mix == Some(Mix::Proven) && Trust::of(&known, &entry.function).level < LEVELS.len() - 1 {
                    writeln!(out, "- Keyakinan {} belum sampai terbukti, jadi porsi ini belum didukung hasil yang tercatat.", entry.function).unwrap();
                }
                write!(out, "\n{NOTHING_RUN} Cantumkan {} di nama iklan atau caption-nya. Setelah dikerjakan, catat hasilnya dengan “{} hasilnya …”, “{} berhasil”, atau “{} gagal”.", entry.code, entry.code, entry.code, entry.code).unwrap();
            }
            Verdict::Proposed | Verdict::Rejected => write!(out, "\n{NOTHING_RUN}").unwrap(),
            Verdict::Worked | Verdict::Failed => {
                match (&mark.expected, mark.hit()) {
                    (Some(expected), Some(hit)) => writeln!(out, "\nPrediksi {}: {}.", expected.told(), if hit { "tercapai" } else { "tidak tercapai" }).unwrap(),
                    (Some(expected), None) => writeln!(out, "\nPrediksi {}. Angka hasilnya belum disebut, jadi tidak ikut tingkat tepat prediksi.", expected.told()).unwrap(),
                    _ => {}
                }
                let mut all: Vec<_> = known.into_iter().filter(|known| known.code != entry.code).collect();
                all.push(entry.clone());
                write!(out, "\n{}", Trust::of(&all, &entry.function).told(&entry.function)).unwrap();
            }
        }
        Ok((out, entry.sources))
    }

    fn list(&self, now: DateTime<FixedOffset>) -> Result<(String, Vec<Source>)> {
        let all = self.entries()?;
        if all.is_empty() {
            return Ok(("Belum ada rekomendasi yang diputuskan. Buka satu laporan, lalu tulis “Setujui rekomendasi 1” atau “Tolak rekomendasi 1 karena …”.".into(), Vec::new()));
        }
        let mut out = String::from("### Keputusan rekomendasi\n\n| Kode | Fungsi | Rekomendasi | Status | Prediksi dan hasil |\n| --- | --- | --- | --- | --- |\n");
        let (mut sources, mut functions) = (Vec::new(), BTreeMap::new());
        for entry in &all {
            functions.insert(entry.function.clone(), ());
        }
        for entry in all.iter().take(LISTED) {
            let (cell, last) = (|text: &str| text.replace('|', "\\|").replace('\n', " "), entry.last());
            writeln!(out, "| {} | {} | {} | {} | {} |", entry.code, entry.function, cell(&entry.text), last.told(), cell(&entry.progress(now.date_naive()))).unwrap();
            consent::add(&mut sources, &entry.sources);
        }
        if all.len() > LISTED {
            writeln!(out, "\n{} keputusan yang lebih lama tidak ditampilkan.", all.len() - LISTED).unwrap();
        }
        let waiting = all.iter().filter(|entry| entry.waiting()).count();
        let late = all.iter().filter(|entry| entry.late(now.date_naive())).count();
        let late = if late > 0 { format!(" {late} sudah lewat tenggat.") } else { String::new() };
        let open = all.iter().filter(|entry| entry.last().verdict == Verdict::Proposed).count();
        let open = if open > 0 { format!(" {open} usulan belum diputuskan.") } else { String::new() };
        writeln!(out, "\n{waiting} rekomendasi sudah disetujui dan menunggu hasil.{late}{open}").unwrap();
        writeln!(out, "- {}", accuracy(&all, None, now).unwrap_or_else(|| "Tingkat tepat prediksi: belum ada hasil dengan angka prediksi bulan ini.".into())).unwrap();
        writeln!(out, "- {}", mix(&all, now)).unwrap();
        for function in functions.keys() {
            writeln!(out, "- {}", Trust::of(&all, function).told(function)).unwrap();
        }
        Ok((out.trim_end().into(), sources))
    }

    /// Mencatat rekomendasi sebagai usulan berkode, beserta status yang sudah ada. Usulan yang sama tidak dicatat dua kali.
    pub(crate) fn propose<'a>(&self, all: impl Iterator<Item = (&'a Document, &'a str)>, now: DateTime<FixedOffset>) -> Result<Vec<String>> {
        let _writing = self.writing.lock().expect("mutex keputusan");
        let (now, mut known, mut out) = (now.with_timezone(&WITA), self.entries()?, Vec::new());
        for (document, text) in all {
            if let Some(entry) = known.iter().find(|entry| entry.proposed_in(document) && entry.text == text) {
                let last = entry.last();
                out.push(if last.verdict == Verdict::Proposed { entry.code.clone() } else { format!("{} ({})", entry.code, last.told()) });
                continue;
            }
            let mut entry = Entry::new(next_code(&known, now), document, text);
            entry.marks.push(Mark { verdict: Verdict::Proposed, at: now, by: None, note: None, expected: None, actual: None });
            fs::create_dir_all(&self.folder)?;
            write_json(&self.folder, &format!("{}.json", entry.code), &entry)?;
            out.push(entry.code.clone());
            known.push(entry);
        }
        Ok(out)
    }

    /// Status terakhir untuk setiap rekomendasi di dokumen ini, sesuai urutannya.
    pub(crate) fn marks(&self, document: &Document) -> Vec<Option<String>> {
        let known = self.entries().inspect_err(|error| eprintln!("Keputusan: {error:#}")).unwrap_or_default();
        document.recommendations.iter().map(|text| {
            let entry = known.iter().find(|entry| entry.proposed_in(document) && entry.text == *text)?;
            let (last, plan) = (entry.last(), entry.expected.as_ref().filter(|_| entry.waiting()));
            let plan = plan.map(|expected| format!(" · target {}", expected.told())).or_else(|| last.hit().map(|hit| if hit { " · prediksi tercapai" } else { " · prediksi tidak tercapai" }.into()));
            Some(format!("{} · {}{}", last.told(), entry.code, plan.unwrap_or_default()))
        }).collect()
    }

    /// Tingkat tepat prediksi fungsi ini bulan ini, untuk laporannya. Kosong selama belum ada hasil yang dapat dibandingkan.
    pub(crate) fn accuracy(&self, document: &Document, now: DateTime<FixedOffset>) -> Option<String> {
        let known = self.entries().inspect_err(|error| eprintln!("Keputusan: {error:#}")).unwrap_or_default();
        accuracy(&known, Some(document.function_name()), now.with_timezone(&WITA))
    }
}

fn next_code(known: &[Entry], now: DateTime<FixedOffset>) -> String {
    let week = now.date_naive().iso_week();
    let prefix = format!("R-{}-{:02}-", week.year(), week.week());
    let last = known.iter().filter_map(|entry| entry.code.strip_prefix(&prefix)?.parse::<u32>().ok()).max().unwrap_or(0);
    format!("{prefix}{:02}", last + 1)
}

fn unknown(code: &str) -> String {
    format!("Tidak ada rekomendasi dengan kode {code}. Tulis “Keputusan rekomendasi” untuk melihat daftarnya.")
}

fn same_month(at: DateTime<FixedOffset>, now: DateTime<FixedOffset>) -> bool {
    let at = at.with_timezone(&WITA);
    (at.year(), at.month()) == (now.year(), now.month())
}

/// Bagian hasil bulan ini yang mencapai angka prediksinya. Hasil tanpa salah satu angka tidak dihitung.
fn accuracy(all: &[Entry], function: Option<&str>, now: DateTime<FixedOffset>) -> Option<String> {
    let hits: Vec<_> = all.iter().filter(|entry| function.is_none_or(|function| entry.function == function))
        .flat_map(|entry| &entry.marks).filter(|mark| same_month(mark.at, now)).filter_map(Mark::hit).collect();
    let met = hits.iter().filter(|hit| **hit).count();
    let today = day(now.date_naive());
    let month = today.split_once(' ').map_or("", |(_, month)| month);
    (!hits.is_empty()).then(|| format!("Tingkat tepat prediksi {month}: {met} dari {} ({}%).", hits.len(), met * 100 / hits.len()))
}

/// Porsi 70/20/10 dari rekomendasi yang disetujui bulan ini. Yang porsinya belum disebut tidak ditebak.
fn mix(all: &[Entry], now: DateTime<FixedOffset>) -> String {
    let started: Vec<_> = all.iter().filter(|entry| entry.marks.iter().any(|mark| mark.verdict == Verdict::Approved && same_month(mark.at, now))).collect();
    let count = |wanted: Mix| started.iter().filter(|entry| entry.mix == Some(wanted)).count();
    let sorted: usize = Mix::ALL.iter().map(|(mix, ..)| count(*mix)).sum();
    if sorted == 0 {
        return "Porsi percobaan bulan ini belum dicatat. Acuannya 70% pola terbukti, 20% variasi, 10% ide baru; tulis “porsi variasi” di samping kodenya.".into();
    }
    let parts: Vec<_> = Mix::ALL.iter().map(|(mix, name, goal)| format!("{name} {} (acuan {goal}%)", count(*mix))).collect();
    let open = started.len() - sorted;
    format!("Porsi percobaan bulan ini, dari {sorted}: {}.{}", parts.join(", "), if open > 0 { format!(" {open} lainnya belum disebut porsinya.") } else { String::new() })
}

/// Keyakinan satu fungsi: dimulai dari dugaan, lalu mengikuti urutan hasil rekomendasi yang disetujui.
struct Trust {
    level: usize,
    last: Option<Verdict>,
    run: usize,
    total: usize,
}

impl Trust {
    fn of(all: &[Entry], function: &str) -> Self {
        let mut results: Vec<_> = all.iter().filter(|entry| entry.function == function).flat_map(|entry| &entry.marks).filter(|mark| mark.verdict.outcome()).collect();
        results.sort_by_key(|mark| mark.at);
        let (mut level, mut streak, mut last) = (0, 0, None);
        for mark in &results {
            streak = if last == Some(mark.verdict) { streak + 1 } else { 1 };
            last = Some(mark.verdict);
            match mark.verdict {
                Verdict::Worked if streak == RISES_AFTER => (level, streak) = ((level + 1).min(LEVELS.len() - 1), 0),
                Verdict::Failed if streak == FALLS_AFTER => (level, streak) = (level.saturating_sub(1), 0),
                _ => {}
            }
        }
        let run = results.iter().rev().take_while(|mark| Some(mark.verdict) == last).count();
        Self { level, last, run, total: results.len() }
    }

    fn told(&self, function: &str) -> String {
        match self.last {
            None => format!("Keyakinan {function}: {}, belum ada hasil yang dicatat.", LEVELS[self.level]),
            Some(last) => format!("Keyakinan {function}: {}, {} {} berturut-turut dari {} hasil.", LEVELS[self.level], self.run, last.label().to_lowercase(), self.total),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{b2b::Pipeline, reports::b2b_document};

    fn at(text: &str) -> DateTime<FixedOffset> {
        text.parse().unwrap()
    }

    fn report(date: &str) -> Document {
        let today = date.parse().unwrap();
        b2b_document(&Pipeline::fixture(today).unwrap(), today).scheduled("uji".into(), at("2027-01-02T09:00:00+08:00"), false)
    }

    #[test]
    fn only_explicit_decisions_are_recognised() {
        let decide = |text: &str| match Ask::parse(text) {
            Some(Ask::Decide { target, verdict, note }) => Some((target, verdict.0, note)),
            _ => None,
        };
        assert_eq!(decide("Setujui rekomendasi 2"), Some((Target::Number(2), Verdict::Approved, None)));
        assert_eq!(decide("Setujui rekomendasi 1, target 20 room nights"), Some((Target::Number(1), Verdict::Approved, Some("target 20 room nights".into()))));
        assert_eq!(decide("Tolak rekomendasi 1 karena stok sudah habis."), Some((Target::Number(1), Verdict::Rejected, Some("stok sudah habis.".into()))));
        assert_eq!(decide("tolak R-2027-01-03: terlalu dini"), Some((Target::Code("R-2027-01-03".into()), Verdict::Rejected, Some("terlalu dini".into()))));
        assert_eq!(decide("Hasil r-2027-01-03 berhasil, 22 room nights"), Some((Target::Code("R-2027-01-03".into()), Verdict::Worked, Some("22 room nights".into()))));
        assert_eq!(decide("Setujui rekomendasi ini"), Some((Target::Unclear, Verdict::Approved, Some("ini".into()))));
        for text in ["Keputusan rekomendasi", "Rekomendasi apa yang sudah disetujui?", "Tampilkan rekomendasi yang ditolak"] {
            assert_eq!(Ask::parse(text), Some(Ask::List), "{text}");
        }
        for text in ["Apa rekomendasinya?", "Apa rekomendasi laporan ini?", "Setujui", "Setuju, lanjutkan", "Kenapa Pick Up gagal dibaca?", "Tampilkan Pick Up Uluwatu", "Apa itu R-2027?", "Buat caption untuk R-2027-01-03"] {
            assert_eq!(Ask::parse(text), None, "{text}");
        }
        let code = || "R-2027-01-03".to_owned();
        // Bertanya tentang hasil tidak mencatat hasil.
        for text in ["R-2027-01-03", "Apakah R-2027-01-03 berhasil?", "Status r-2027-01-03", "Kenapa R-2027-01-03 gagal?"] {
            assert_eq!(Ask::parse(text), Some(Ask::Show(code())), "{text}");
        }
        assert_eq!(Ask::parse("R-2027-01-03 hipotesis promo berhasil menarik keluarga"), Some(Ask::Plan { code: code(), text: "hipotesis promo berhasil menarik keluarga".into() }));
        assert_eq!(Ask::parse("R-2027-01-03 hasilnya 22 room nights"), Some(Ask::Measure { code: code(), text: "hasilnya 22 room nights".into() }));
    }

    #[test]
    fn a_plan_keeps_the_number_its_direction_and_its_deadline() {
        let today = "2027-01-02".parse().unwrap();
        let expected = |text: &str| Plan::parse(text, today).expected.map(|found| (found.value, found.most, found.told()));
        assert_eq!(expected("target 20 room nights sampai 16 Januari 2027"), Some((20.0, false, "20 room nights sampai 16 Januari 2027".into())));
        assert_eq!(expected("prediksi biaya per booking turun ke Rp4,5 juta"), Some((4_500_000.0, true, "paling banyak Rp4,5 juta".into())));
        assert_eq!(expected("target skor ≥1,5× sampai 1 Januari"), Some((1.5, false, "1,5× sampai 1 Januari 2028".into())));
        assert_eq!(expected("target maksimal Rp 4.500.000"), Some((4_500_000.0, true, "paling banyak Rp 4.500.000".into())));
        assert_eq!(expected("target dua balasan pekan ini"), Some((2.0, false, "dua balasan pekan ini".into())));
        assert_eq!(expected("target keluarga dari B2B"), None, "tanpa angka tidak ada prediksi yang dikarang");
        let plan = Plan::parse("target 20 room nights, hipotesis keluarga mencapai target lebih cepat, eksperimen Iklan keluarga, porsi ide baru", today);
        assert_eq!((plan.hypothesis.as_deref(), plan.experiment.as_deref(), plan.mix), (Some("keluarga mencapai target lebih cepat"), Some("Iklan keluarga"), Some(Mix::Fresh)));
        let nights = plan.expected.unwrap();
        assert_eq!([actual("dalam 3 hari, 22 room nights", &nights), actual("22", &nights), actual("naik dari 3 ke 9", &nights)], [Some(22.0), Some(22.0), None]);
    }

    #[test]
    fn a_result_is_measured_against_the_prediction_made_before_it() {
        let folder = tempfile::tempdir().unwrap();
        let (ledger, document) = (Ledger::new(folder.path()), report("2027-01-02"));
        let ask = |text: &str, when: &str| ledger.answer(&Ask::parse(text).unwrap(), Some(&document), None, at(when)).unwrap().0;
        let approved = ask("Setujui rekomendasi 1", "2027-01-04T09:00:00+08:00");
        assert!(approved.contains("Belum ada angka prediksi") && approved.contains("tidak diubah"), "{approved}");
        assert!(ask("R-2027-01-01 hasilnya 5 balasan", "2027-01-04T09:01:00+08:00").contains("belum punya angka prediksi"));
        let planned = ask("R-2027-01-01 target 4 balasan sampai 6 Januari 2027, hipotesis klien menunggu harga, eksperimen Email susulan, porsi terbukti", "2027-01-04T09:02:00+08:00");
        for part in ["- Hipotesis: klien menunggu harga", "- Prediksi: 4 balasan sampai 6 Januari 2027", "- Percobaan: Email susulan", "- Porsi: pola terbukti", "belum didukung hasil"] {
            assert!(planned.contains(part), "{part}: {planned}");
        }
        assert_eq!(ledger.marks(&document)[0].as_deref(), Some("Disetujui 4 Januari 2027 · R-2027-01-01 · target 4 balasan sampai 6 Januari 2027"));
        assert!(ask("Keputusan rekomendasi", "2027-01-07T09:00:00+08:00").contains("1 sudah lewat tenggat"));
        assert_eq!(ledger.accuracy(&document, at("2027-01-07T09:00:00+08:00")), None);

        let result = ask("R-2027-01-01 hasilnya 3 balasan", "2027-01-07T09:01:00+08:00");
        assert!(result.contains("· Gagal 7 Januari") && result.contains("Prediksi 4 balasan sampai 6 Januari 2027: tidak tercapai") && result.contains("Keyakinan B2B: dugaan, 1 gagal"), "{result}");
        assert!(ask("R-2027-01-01 target 2 balasan", "2027-01-07T09:02:00+08:00").contains("sudah dicatat, jadi rencananya tidak diubah"));
        // Putaran berikutnya punya prediksinya sendiri, dan hasil lama tetap memakai prediksi lama.
        assert!(ask("Setujui R-2027-01-01", "2027-01-08T09:00:00+08:00").contains("Belum ada angka prediksi"));
        ask("R-2027-01-01 target 2 balasan", "2027-01-08T09:01:00+08:00");
        assert!(ask("R-2027-01-01 berhasil, 2 balasan", "2027-01-09T09:00:00+08:00").contains("Prediksi 2 balasan: tercapai"));
        assert_eq!(ledger.accuracy(&document, at("2027-01-09T09:00:00+08:00")).as_deref(), Some("Tingkat tepat prediksi Januari 2027: 1 dari 2 (50%)."));
        assert_eq!(ledger.accuracy(&document, at("2027-02-01T09:00:00+08:00")), None, "bulan baru dimulai tanpa hasil");
        let list = ask("Keputusan rekomendasi", "2027-01-09T09:01:00+08:00");
        assert!(list.contains("pola terbukti 1 (acuan 70%), variasi 0 (acuan 20%), ide baru 0 (acuan 10%)") && list.contains("Prediksi tercapai"), "{list}");
        let shown = ask("Status R-2027-01-01", "2027-01-09T09:02:00+08:00");
        assert!(shown.contains("**Riwayat**") && shown.contains("Gagal 7 Januari 2027: hasilnya 3 balasan. Prediksi tidak tercapai"), "{shown}");
    }

    #[test]
    fn a_decision_keeps_its_code_history_and_sources() {
        let folder = tempfile::tempdir().unwrap();
        let (ledger, document) = (Ledger::new(folder.path()), report("2027-01-02"));
        let ask = |text: &str, document: Option<&Document>, when: &str| ledger.answer(&Ask::parse(text).unwrap(), document, None, at(when)).unwrap();

        assert!(ask("Keputusan rekomendasi", None, "2027-01-02T09:00:00+08:00").0.contains("Belum ada rekomendasi"));
        assert!(ask("Setujui rekomendasi 1", None, "2027-01-02T09:00:00+08:00").0.contains("Buka dulu laporannya"));
        assert!(ask("Setujui rekomendasi 9", Some(&document), "2027-01-02T09:00:00+08:00").0.contains("Sebut nomornya"));
        assert!(!folder.path().join("keputusan").exists(), "jawaban yang ditolak tidak menulis apa pun");

        let (text, sources) = ask("Setujui rekomendasi 2 target dua balasan", Some(&document), "2027-01-02T09:00:00+08:00");
        // 2 Januari 2027 masih minggu ISO ke-53 tahun 2026.
        assert!(text.contains("**R-2026-53-01** · Disetujui 2 Januari 2027 09:00 WITA") && text.contains(&document.recommendations[1]), "{text}");
        assert!(text.contains("Angka saat diusulkan: ") && text.contains("tidak diubah"), "{text}");
        assert_eq!(sources, document.sources, "kutipannya tetap dikenali sebagai data CRM");
        assert!(ask("Tolak rekomendasi 1", Some(&document), "2027-01-02T09:05:00+08:00").0.contains("R-2026-53-02"));
        assert!(ask("R-2026-53-02 berhasil", None, "2027-01-02T09:06:00+08:00").0.contains("belum disetujui"));
        // Rekomendasi yang sama di versi berikutnya memakai kode dan riwayat yang sama.
        assert!(ask("Tolak rekomendasi 2", Some(&document), "2027-01-02T09:07:00+08:00").0.contains("R-2026-53-01"));
        assert!(ask("Setujui R-2026-53-01", None, "2027-01-02T09:08:00+08:00").0.contains("Disetujui"));

        assert_eq!(ledger.marks(&document)[..2], [Some("Ditolak 2 Januari 2027 · R-2026-53-02".into()), Some("Disetujui 2 Januari 2027 · R-2026-53-01 · target dua balasan".into())]);
        let reopened = Ledger::new(folder.path());
        let list = reopened.list(at("2027-01-02T10:00:00+08:00")).unwrap();
        assert!(list.0.contains("1 rekomendasi sudah disetujui dan menunggu hasil") && list.1 == document.sources, "{}", list.0);
        assert_eq!(reopened.entries().unwrap().iter().find(|entry| entry.code == "R-2026-53-01").unwrap().marks.len(), 3, "riwayatnya bertambah, tidak ditimpa");
    }

    #[test]
    fn trust_follows_consecutive_results() {
        let entry = |verdicts: &[Verdict]| Entry {
            code: "R-2027-01-01".into(), function: "B2B".into(), property: String::new(), text: String::new(), report: String::new(), title: String::new(), figures: Vec::new(), sources: Vec::new(),
            hypothesis: None, expected: None, experiment: None, mix: None,
            marks: verdicts.iter().enumerate().map(|(hour, verdict)| Mark { verdict: *verdict, by: None, at: at(&format!("2027-01-02T{hour:02}:00:00+08:00")), note: None, expected: None, actual: None }).collect(),
        };
        use Verdict::*;
        let level = |verdicts: &[Verdict]| Trust::of(&[entry(verdicts)], "B2B").told("B2B");
        assert!(level(&[Approved]).contains("dugaan, belum ada hasil"));
        assert!(level(&[Worked, Worked]).contains("dugaan") && level(&[Failed, Worked, Worked, Worked]).contains("mungkin, 3 berhasil"));
        assert!(level(&[Worked; 6]).contains("terbukti, 6 berhasil") && level(&[Worked; 9]).contains("terbukti"));
        assert!(level(&[Worked, Worked, Worked, Failed]).contains("mungkin") && level(&[Worked, Worked, Worked, Failed, Failed]).contains("dugaan, 2 gagal"));
        assert!(Trust::of(&[entry(&[Worked])], "Operations").told("Operations").contains("belum ada hasil"), "fungsi lain tidak ikut dihitung");
    }
}
