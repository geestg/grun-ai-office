//! Keputusan manager atas rekomendasi, diberikan lewat Koordinator. Satu berkas per rekomendasi yang pernah diputuskan,
//! dan isinya hanya bertambah. Mencatat keputusan tidak menjalankan apa pun: tarif, booking, email, dan CRM tidak disentuh.

use crate::{
    briefing::day,
    consent::{self, Source},
    reports::Document,
    sales_production::WITA,
    snapshots::write_json,
};
use anyhow::{Context, Result};
use chrono::{DateTime, Datelike, FixedOffset};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs::{self, File},
    path::{Path, PathBuf},
    sync::Mutex,
};

const NOTHING_RUN: &str = "Keputusan ini hanya dicatat. Tarif, booking, email, dan CRM tidak diubah.";
/// Dari Brief AI Office: keyakinan naik setelah tiga hasil baik berturut-turut dan turun setelah dua yang gagal.
const RISES_AFTER: usize = 3;
const FALLS_AFTER: usize = 2;
const LISTED: usize = 12;
const NOTE: usize = 300;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Verdict {
    Approved,
    Rejected,
    Worked,
    Failed,
}

impl Verdict {
    fn label(self) -> &'static str {
        match self {
            Self::Approved => "Disetujui",
            Self::Rejected => "Ditolak",
            Self::Worked => "Berhasil",
            Self::Failed => "Gagal",
        }
    }

    fn outcome(self) -> bool {
        matches!(self, Self::Worked | Self::Failed)
    }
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
    marks: Vec<Mark>,
}

impl Mark {
    /// Status, tanggal, dan nama orangnya bila tercatat.
    fn told(&self) -> String {
        let by = self.by.as_ref().map_or_else(String::new, |name| format!(" oleh {name}"));
        format!("{} {}{by}", self.verdict.label(), day(self.at.date_naive()))
    }
}

impl Entry {
    fn last(&self) -> &Mark {
        self.marks.last().expect("rekomendasi dicatat bersama keputusannya")
    }

    fn proposed_in(&self, document: &Document) -> bool {
        self.function == document.function_name() && self.property == document.property
    }
}

/// Yang diminta manager.
#[derive(Debug, PartialEq)]
pub(crate) enum Ask {
    Decide { target: Target, verdict: Word, note: Option<String> },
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
        let plain: Vec<_> = words.iter().map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).collect();
        let first = plain.first()?.as_str();
        let coded = words.iter().position(|word| code(word).is_some());
        let named = plain.iter().position(|word| word == "rekomendasi");
        let outcome = |word: &str| match word {
            "berhasil" => Some(Verdict::Worked),
            "gagal" => Some(Verdict::Failed),
            _ => None,
        };
        let verdict = match first {
            "setujui" | "setuju" => Some((0, Verdict::Approved)),
            "tolak" => Some((0, Verdict::Rejected)),
            _ if coded.is_some() => plain.iter().enumerate().find_map(|(at, word)| Some((at, outcome(word)?))),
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
        const ABOUT: [&str; 6] = ["keputusan", "disetujui", "ditolak", "diputuskan", "kode", "hasilnya"];
        (named.is_some() && plain.iter().any(|word| ABOUT.contains(&word.as_str()))).then_some(Self::List)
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
                found.push(serde_json::from_reader(File::open(&path)?).with_context(|| format!("Keputusan tersimpan tidak valid: {}", path.display()))?);
            }
        }
        found.sort_by(|a, b| b.last().at.cmp(&a.last().at).then_with(|| b.code.cmp(&a.code)));
        Ok(found)
    }

    /// Jawaban Koordinator beserta sumber angka di dalamnya.
    pub(crate) fn answer(&self, ask: &Ask, document: Option<&Document>, by: Option<String>, now: DateTime<FixedOffset>) -> Result<(String, Vec<Source>)> {
        match ask {
            Ask::List => self.list(),
            Ask::Decide { target, verdict, note } => self.decide(target, verdict.0, note.clone(), document, by, now.with_timezone(&WITA)),
        }
    }

    fn decide(&self, target: &Target, verdict: Verdict, note: Option<String>, document: Option<&Document>, by: Option<String>, now: DateTime<FixedOffset>) -> Result<(String, Vec<Source>)> {
        let _writing = self.writing.lock().expect("mutex keputusan");
        let known = self.entries()?;
        let say = |text: String| Ok((text, Vec::new()));
        let mut entry = match target {
            Target::Code(code) => match known.iter().find(|entry| entry.code == *code) {
                Some(entry) => entry.clone(),
                None => return say(format!("Tidak ada rekomendasi dengan kode {code}. Tulis “Keputusan rekomendasi” untuk melihat daftarnya.")),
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
                known.iter().find(|entry| entry.proposed_in(document) && entry.text == *text).cloned().unwrap_or_else(|| Entry {
                    code: next_code(&known, now),
                    function: document.function_name().into(),
                    property: document.property.clone(),
                    text: text.clone(),
                    report: document.id().into(),
                    title: document.title.clone(),
                    figures: document.figures(3),
                    sources: document.sources.clone(),
                    marks: Vec::new(),
                })
            }
        };
        let decided = entry.marks.iter().rev().find(|mark| !mark.verdict.outcome()).map(|mark| mark.verdict);
        if verdict.outcome() && decided != Some(Verdict::Approved) {
            return say(format!("{} belum disetujui, jadi hasilnya belum dapat dicatat.", entry.code));
        }
        entry.marks.push(Mark { verdict, at: now, by: by.clone(), note: note.clone() });
        fs::create_dir_all(&self.folder)?;
        write_json(&self.folder, &format!("{}.json", entry.code), &entry)?;

        let mut out = format!("**{}** · {} {} {} WITA{}\n\n{}\n", entry.code, verdict.label(), day(now.date_naive()), now.format("%H:%M"), by.map_or_else(String::new, |name| format!(", {name}")), entry.text);
        if let Some(note) = note {
            writeln!(out, "\nCatatan: {note}").unwrap();
        }
        if !entry.figures.is_empty() {
            writeln!(out, "\nAngka saat diusulkan: {}.", entry.figures.join(", ")).unwrap();
        }
        match verdict {
            Verdict::Approved => write!(out, "\n{NOTHING_RUN} Setelah dikerjakan, catat hasilnya dengan “{} berhasil” atau “{} gagal”.", entry.code, entry.code).unwrap(),
            Verdict::Rejected => write!(out, "\n{NOTHING_RUN}").unwrap(),
            Verdict::Worked | Verdict::Failed => {
                let mut all: Vec<_> = known.into_iter().filter(|known| known.code != entry.code).collect();
                all.push(entry.clone());
                write!(out, "\n{}", trust(&all, &entry.function)).unwrap();
            }
        }
        Ok((out, entry.sources))
    }

    fn list(&self) -> Result<(String, Vec<Source>)> {
        let all = self.entries()?;
        if all.is_empty() {
            return Ok(("Belum ada rekomendasi yang diputuskan. Buka satu laporan, lalu tulis “Setujui rekomendasi 1” atau “Tolak rekomendasi 1 karena …”.".into(), Vec::new()));
        }
        let mut out = String::from("### Keputusan rekomendasi\n\n| Kode | Fungsi | Rekomendasi | Status | Catatan |\n| --- | --- | --- | --- | --- |\n");
        let (mut sources, mut functions) = (Vec::new(), BTreeMap::new());
        for entry in &all {
            functions.insert(entry.function.clone(), ());
        }
        for entry in all.iter().take(LISTED) {
            let (cell, last) = (|text: &str| text.replace('|', "\\|").replace('\n', " "), entry.last());
            writeln!(out, "| {} | {} | {} | {} | {} |", entry.code, entry.function, cell(&entry.text), last.told(), last.note.as_deref().map_or_else(|| "—".into(), cell)).unwrap();
            consent::add(&mut sources, &entry.sources);
        }
        if all.len() > LISTED {
            writeln!(out, "\n{} keputusan yang lebih lama tidak ditampilkan.", all.len() - LISTED).unwrap();
        }
        let waiting = all.iter().filter(|entry| entry.last().verdict == Verdict::Approved).count();
        writeln!(out, "\n{waiting} rekomendasi sudah disetujui dan menunggu hasil.").unwrap();
        for function in functions.keys() {
            writeln!(out, "- {}", trust(&all, function)).unwrap();
        }
        Ok((out.trim_end().into(), sources))
    }

    /// Status terakhir untuk setiap rekomendasi di dokumen ini, sesuai urutannya.
    pub(crate) fn marks(&self, document: &Document) -> Vec<Option<String>> {
        let known = self.entries().inspect_err(|error| eprintln!("Keputusan: {error:#}")).unwrap_or_default();
        document.recommendations.iter().map(|text| {
            let entry = known.iter().find(|entry| entry.proposed_in(document) && entry.text == *text)?;
            Some(format!("{} · {}", entry.last().told(), entry.code))
        }).collect()
    }
}

fn next_code(known: &[Entry], now: DateTime<FixedOffset>) -> String {
    let week = now.date_naive().iso_week();
    let prefix = format!("R-{}-{:02}-", week.year(), week.week());
    let last = known.iter().filter_map(|entry| entry.code.strip_prefix(&prefix)?.parse::<u32>().ok()).max().unwrap_or(0);
    format!("{prefix}{:02}", last + 1)
}

/// Keyakinan satu fungsi dari hasil rekomendasi yang disetujui, dihitung dari urutan waktunya.
fn trust(all: &[Entry], function: &str) -> String {
    let mut results: Vec<_> = all.iter().filter(|entry| entry.function == function).flat_map(|entry| &entry.marks).filter(|mark| mark.verdict.outcome()).collect();
    results.sort_by_key(|mark| mark.at);
    let Some(last) = results.last().map(|mark| mark.verdict) else { return format!("Keyakinan {function}: belum ada hasil yang dicatat.") };
    let run = results.iter().rev().take_while(|mark| mark.verdict == last).count();
    let level = match last {
        Verdict::Worked if run >= RISES_AFTER => "naik",
        Verdict::Failed if run >= FALLS_AFTER => "turun",
        _ => "tetap",
    };
    format!("Keyakinan {function}: {level}, {run} {} berturut-turut dari {} hasil.", last.label().to_lowercase(), results.len())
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
        for text in ["Apa rekomendasinya?", "Apa rekomendasi laporan ini?", "Setujui", "Setuju, lanjutkan", "Kenapa Pick Up gagal dibaca?", "Tampilkan Pick Up Uluwatu", "Apa itu R-2027?"] {
            assert_eq!(Ask::parse(text), None, "{text}");
        }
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

        assert_eq!(ledger.marks(&document)[..2], [Some("Ditolak 2 Januari 2027 · R-2026-53-02".into()), Some("Disetujui 2 Januari 2027 · R-2026-53-01".into())]);
        let reopened = Ledger::new(folder.path());
        let list = reopened.list().unwrap();
        assert!(list.0.contains("1 rekomendasi sudah disetujui dan menunggu hasil") && list.1 == document.sources, "{}", list.0);
        assert_eq!(reopened.entries().unwrap().iter().find(|entry| entry.code == "R-2026-53-01").unwrap().marks.len(), 3, "riwayatnya bertambah, tidak ditimpa");
    }

    #[test]
    fn trust_follows_consecutive_results() {
        let entry = |verdicts: &[Verdict]| Entry {
            code: "R-2027-01-01".into(), function: "B2B".into(), property: String::new(), text: String::new(), report: String::new(), title: String::new(), figures: Vec::new(), sources: Vec::new(),
            marks: verdicts.iter().enumerate().map(|(hour, verdict)| Mark { verdict: *verdict, by: None, at: at(&format!("2027-01-02T{hour:02}:00:00+08:00")), note: None }).collect(),
        };
        use Verdict::*;
        let level = |verdicts: &[Verdict]| trust(&[entry(verdicts)], "B2B");
        assert!(level(&[Approved]).contains("belum ada hasil"));
        assert!(level(&[Worked, Worked]).contains("tetap") && level(&[Failed, Worked, Worked, Worked]).contains("naik, 3 berhasil"));
        assert!(level(&[Worked, Failed]).contains("tetap") && level(&[Worked, Failed, Failed]).contains("turun, 2 gagal"));
        assert!(trust(&[entry(&[Worked])], "Operations").contains("belum ada hasil"), "fungsi lain tidak ikut dihitung");
    }
}
