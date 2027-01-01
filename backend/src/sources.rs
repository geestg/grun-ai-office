//! Sumber baca-saja per agen. Backend membaca, memvalidasi, dan merender angka.
//! Luna hanya merangkum hasil dari sumber yang disetujui, dan ringkasannya diperiksa terhadap angka yang sama.

use crate::{
    b2b::{self, Pipeline},
    company_drive::CompanyDrive,
    consent::Source,
    coordinator_report::ReportQuestion,
    google_hotels, parity, reporting,
    sales_scope::{DateRange, Property, Selection},
    supabase_sales::SalesSource,
};
use anyhow::{Context, Result};
use chrono::{DateTime, Days, Utc};
use grun_ai_office::{ads::Platform, linkedin, linkedin_report::PAGES};
use serde_json::Value;
use std::{
    fmt::Write,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const LINKEDIN_KEEP: Duration = Duration::from_secs(600);
const UNAVAILABLE: &str = "data belum tersedia";
const SOCIAL: &str = "social-media";
const B2B: &str = "revenue-yield";

pub(crate) const OTA_RANK_UNCONNECTED: &str = "Belum ada sumber pengamatan peringkat OTA. Snapshot Google Hotels berisi harga penjual, bukan posisi hasil pencarian.";
pub(crate) const COMPSET_UNCONNECTED: &str = "Daftar hotel pembanding per properti belum disahkan Revenue, dan kuota pengambilan harganya belum disetujui.";
pub(crate) const MAIL_UNCONNECTED: &str = "Kotak masuk belum terhubung karena izin baca Gmail belum diberikan.";

pub enum Lookup {
    /// Sumber terbaca dan berisi angka.
    Read(String, Vec<Source>),
    /// Permintaan dikenali, tetapi datanya tidak ada atau di luar cakupan.
    Missing(String),
    /// Agen tidak punya sumber terhubung untuk permintaan ini.
    Unconnected(String),
}

pub struct Sources {
    pub sales: Option<Arc<SalesSource>>,
    pub hotels: Option<PathBuf>,
    pub forecast: Option<PathBuf>,
    pub crm: Option<String>,
}

fn words(request: &str) -> Vec<String> {
    request
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn asks_price(words: &[&str]) -> bool {
    (words.contains(&"harga") || words.windows(2).any(|pair| pair == ["price", "check"]))
        && Property::mentioned(words).next().is_some()
        && words
            .iter()
            .any(|word| matches!(*word, "tampil" | "penjual" | "ota" | "google" | "paritas" | "resmi" | "price"))
}

/// Price check ketiga properti: istilahnya jelas dan tidak ada satu properti yang disebut.
fn asks_price_check(words: &[&str]) -> bool {
    let pair = |a: &str, b: &str| words.windows(2).any(|pair| pair == [a, b]);
    Property::mentioned(words).count() != 1
        && (pair("price", "check") || (pair("google", "hotels") && words.contains(&"harga")))
}

fn asks_linkedin(words: &[&str]) -> bool {
    words.contains(&"linkedin")
        && words.iter().any(|word| {
            matches!(
                *word,
                "tayangan" | "impresi" | "berapa" | "tampilkan" | "ringkas" | "rangkum" | "performa"
                    | "kinerja" | "data" | "bandingkan"
            )
        })
}

/// Spesialis yang memegang sumber untuk pertanyaan data kepada Koordinator.
pub fn owner(request: &str) -> Option<&'static str> {
    if let Some(command) = request.trim_start().strip_prefix('/') {
        return command.starts_with("harga-tampil").then_some(parity::AGENT);
    }
    let list = words(request);
    let list: Vec<_> = list.iter().map(String::as_str).collect();
    if list
        .first()
        .is_some_and(|word| matches!(*word, "delegasikan" | "tugaskan" | "kirim" | "terbitkan"))
    {
        None
    } else if asks_linkedin(&list) {
        Some(SOCIAL)
    } else if asks_price(&list) || asks_price_check(&list) {
        Some(parity::AGENT)
    } else if b2b::Question::parse(request).is_some() {
        Some(B2B)
    } else {
        ReportQuestion::parse(request).map(|_| reporting::DESK)
    }
}

/// Pesan kepada Koordinator, dipecah menurut pemilik sumbernya. Dipecah hanya bila dua bagian pesan punya pemilik yang
/// berbeda, dan setiap bagian membawa tanggal serta propertinya sendiri.
pub fn parts(request: &str) -> Vec<(&'static str, String)> {
    let Some(whole) = owner(request) else { return Vec::new() };
    let mut clauses: Vec<String> = vec![String::new()];
    for word in request.split_whitespace() {
        if matches!(word.to_lowercase().as_str(), "dan" | "serta" | "&") {
            clauses.push(String::new());
            continue;
        }
        let clause = clauses.last_mut().expect("selalu ada bagian");
        if !clause.is_empty() {
            clause.push(' ');
        }
        clause.push_str(word.trim_end_matches([',', ';']));
        if word.ends_with([',', ';']) {
            clauses.push(String::new());
        }
    }
    let mut found: Vec<(Option<&'static str>, String)> = Vec::new();
    for clause in clauses.into_iter().filter(|clause| !clause.is_empty()) {
        let holder = owner(&clause);
        // Bagian tanpa pemilik, misalnya properti kedua, melengkapi bagian sebelumnya.
        let same = |known: &(Option<&'static str>, String)| known.0 == holder;
        match if holder.is_none() { found.len().checked_sub(1) } else { found.iter().position(same) } {
            Some(at) => found[at].1 = format!("{} dan {clause}", found[at].1),
            None => found.push((holder, clause)),
        }
    }
    if found.len() < 2 || found.iter().any(|(holder, _)| holder.is_none()) {
        return vec![(whole, request.to_owned())];
    }
    found.into_iter().filter_map(|(holder, clause)| Some((holder?, clause))).collect()
}

impl Sources {
    /// Memanggil konektor, jadi jalankan di thread blocking.
    pub fn lookup(&self, agent: &str, request: &str) -> Option<Lookup> {
        let list = words(request);
        let list: Vec<_> = list.iter().map(String::as_str).collect();
        match agent {
            reporting::DESK => ReportQuestion::parse(request).map(|question| self.sales(question)),
            B2B if b2b::Question::parse(request).is_some() => b2b::Question::parse(request).map(|question| self.b2b(&question)),
            B2B => Some(
                match ReportQuestion::parse(request).filter(ReportQuestion::scoped) {
                    Some(question) => self.sales(question),
                    None => {
                        let mut note = String::new();
                        crate::supabase_sales::pilot_coverage(&mut note);
                        Lookup::Unconnected(format!(
                            "{} OTB, okupansi, dan pace belum terhubung.",
                            note.trim()
                        ))
                    }
                },
            ),
            SOCIAL => Some(if asks_linkedin(&list) {
                linkedin_answer(&list)
            } else {
                Lookup::Unconnected(
                    "Sumber sosial yang terhubung hanya tayangan organik LinkedIn untuk GRÜN Resorts dan Stilt Studios.".into(),
                )
            }),
            parity::AGENT => {
                if request.trim_start().starts_with("/harga-tampil") {
                    // JSON sintetis tetap diputar ulang oleh parity.
                    (!request.contains('{')).then(|| self.price(request))
                } else if asks_price_check(&list) {
                    let today = Utc::now().with_timezone(&google_hotels::wita()).date_naive();
                    Some(match DateRange::mentioned(&list, today).unwrap_or(Ok(DateRange::day(today))) {
                        Ok(range) if range.start == range.end => self.price(&format!("/harga-tampil semua {}", range.start)),
                        _ => Lookup::Missing("Sebut satu tanggal inap untuk price check Google Hotels.".into()),
                    })
                } else if asks_price(&list) {
                    Some(match Selection::parse(&list, true) {
                        Some(Ok(selection)) => match selection.range(Utc::now().fixed_offset()) {
                            Some(range) if range.start == range.end => self.price(&format!(
                                "/harga-tampil {} {}",
                                selection.property.label().trim_start_matches("GRÜN "),
                                range.start
                            )),
                            _ => Lookup::Missing("Sebut satu tanggal inap untuk membaca harga tampil.".into()),
                        },
                        _ => Lookup::Missing(
                            "Sebut satu properti (Uluwatu, Canggu, Ubud) dan satu tanggal inap untuk membaca harga tampil.".into(),
                        ),
                    })
                } else {
                    None
                }
            }
            "google-ads" => Some(ads(Platform::Google)),
            "meta-ads" => Some(ads(Platform::Meta)),
            "ota-rank" => Some(Lookup::Unconnected(
                OTA_RANK_UNCONNECTED.into(),
            )),
            "grun-mail" => Some(Lookup::Unconnected(
                format!("{MAIL_UNCONNECTED} Tempel isi email untuk diringkas."),
            )),
            _ => None,
        }
    }

    /// `None` berarti Sales CRM belum diizinkan. Fixture hanya dibaca dalam mode fixture.
    pub fn pipeline(&self, today: chrono::NaiveDate) -> Option<Result<Pipeline>> {
        if crate::hermes::fixture_enabled() {
            return Some(Pipeline::fixture(today));
        }
        let id = self.crm.as_deref()?;
        Some((|| {
            let drive = CompanyDrive::connect(&reporting::credential_path()?)?;
            let (modified, [events, agents]) = drive.sheet(id, [b2b::EVENTS, b2b::AGENTS])?;
            Pipeline::read(b2b::SOURCE, modified, &events, &agents)
        })())
    }

    fn b2b(&self, question: &b2b::Question) -> Lookup {
        let today = Utc::now().with_timezone(&google_hotels::wita()).date_naive();
        match self.pipeline(today) {
            Some(Ok(pipeline)) => Lookup::Read(pipeline.answer(question, today), vec![Source::SalesCrm]),
            Some(Err(error)) => {
                eprintln!("Sales CRM: {error:#}");
                Lookup::Missing("Sales CRM gagal dibaca. Coba lagi sebentar.".into())
            }
            None => Lookup::Missing(format!("Pipeline B2B: {UNAVAILABLE}. {}", b2b::UNAVAILABLE)),
        }
    }

    fn sales(&self, question: ReportQuestion) -> Lookup {
        let sources = question.sources();
        classify(question.answer(self.sales.as_deref()), sources)
    }

    fn price(&self, request: &str) -> Lookup {
        let today = Utc::now().with_timezone(&google_hotels::wita()).date_naive();
        let mut text = google_hotels::coordinator(request, self.hotels.as_deref(), today);
        if let Some(points) = price_points(&text) {
            text.push_str(&points);
        }
        classify(text, vec![Source::GoogleHotels])
    }
}

/// Pokok tabel harga yang dihitung backend, supaya model tidak membandingkan puluhan baris sendiri.
fn price_points(table: &str) -> Option<String> {
    let rows: Vec<_> = table
        .lines()
        .filter(|line| line.starts_with("| ") && line.contains(" IDR "))
        .map(cells_of)
        .filter(|row| row.len() == 5)
        .collect();
    let amount = |row: &Vec<String>| row[1].trim_start_matches("IDR ").parse::<f64>().ok();
    let sellers = || rows.iter().filter(|row| !row[0].contains("(Situs Resmi)") && amount(row).is_some());
    let by_price = |a: &&Vec<String>, b: &&Vec<String>| amount(a).partial_cmp(&amount(b)).unwrap();
    let (low, high) = (sellers().min_by(by_price)?, sellers().max_by(by_price)?);
    let mut out = String::from("\n\n");
    if let Some(official) = rows.iter().find(|row| row[0].contains("(Situs Resmi)")) {
        writeln!(out, "- Harga Situs Resmi: {}", official[1]).unwrap();
    }
    let count = |status: &str| sellers().filter(|row| row[4] == status).count();
    writeln!(out, "- Harga tampil terendah: {} {}", low[0], low[1]).unwrap();
    writeln!(out, "- Harga tampil tertinggi: {} {}", high[0], high[1]).unwrap();
    writeln!(out, "- Penawaran di bawah Situs Resmi lebih dari 2% (Undercut): {}", count("Undercut")).unwrap();
    writeln!(out, "- Penawaran dalam rentang 2% (Parity): {}", count("Parity")).unwrap();
    writeln!(out, "- Penawaran di atas Situs Resmi lebih dari 2%: {}", count("Website unggul")).unwrap();
    Some(out)
}

fn classify(text: String, sources: Vec<Source>) -> Lookup {
    if Facts::parse(&text).metrics().next().is_some() {
        Lookup::Read(text, sources)
    } else {
        Lookup::Missing(text)
    }
}

fn ads(platform: Platform) -> Lookup {
    let name = platform.name();
    let yesterday = Utc::now().date_naive() - Days::new(1);
    Lookup::Unconnected(match linkedin::connected_accounts(platform.connector(), yesterday) {
        Ok(accounts) if accounts.is_empty() => format!(
            "Akun {name} belum dipilih di Windsor.ai, jadi angka kampanye belum dapat dibaca."
        ),
        Ok(_) => format!(
            "Akun {name} di Windsor.ai belum dipetakan ke merek, jadi angkanya belum ditampilkan."
        ),
        Err(error) => format!("Akun {name} tidak dapat diperiksa. {error}"),
    })
}

/// Beberapa periode disimpan karena briefing membandingkan dua pekan.
static LINKEDIN: Mutex<Vec<(DateRange, Instant, Value)>> = Mutex::new(Vec::new());

/// Tujuh tanggal UTC lengkap terakhir, sama untuk panel dan chat.
pub fn linkedin_week(now: DateTime<Utc>) -> DateRange {
    let end = now.date_naive() - Days::new(1);
    DateRange {
        start: end - Days::new(6),
        end,
    }
}

/// Snapshot Windsor untuk kedua halaman merek. Identitas akun sudah dicocokkan.
pub fn linkedin_snapshot(range: DateRange) -> Result<Value> {
    let mut kept = LINKEDIN.lock().expect("mutex LinkedIn");
    kept.retain(|(_, at, _)| at.elapsed() < LINKEDIN_KEEP);
    if let Some((_, _, snapshot)) = kept.iter().find(|(period, _, _)| *period == range) {
        return Ok(snapshot.clone());
    }
    let ids = PAGES.map(|page| page.0).join(",");
    let snapshot = linkedin::run(&range.start.to_string(), &range.end.to_string(), &ids)?;
    kept.push((range, Instant::now(), snapshot.clone()));
    Ok(snapshot)
}

fn linkedin_answer(list: &[&str]) -> Lookup {
    let today = Utc::now().date_naive();
    let range = match DateRange::mentioned(list, today) {
        None => linkedin_week(Utc::now()),
        Some(Ok(range)) => range,
        Some(Err(message)) => return Lookup::Missing(message.into()),
    };
    let brands: Vec<_> = PAGES
        .iter()
        .filter(|(_, _, slug)| {
            let named = |slug: &str| match slug {
                "stilt-studios" => list.contains(&"stilt"),
                _ => list.iter().any(|word| matches!(*word, "grün" | "grun")),
            };
            named(slug) || !PAGES.iter().any(|page| named(page.2))
        })
        .collect();
    let period = format!("{} sampai {} UTC", range.start, range.end);
    if range.end >= today {
        return Lookup::Missing(format!("LinkedIn organik · {period} · {UNAVAILABLE}."));
    }
    let rendered = linkedin_snapshot(range)
        .and_then(|snapshot| render_linkedin(&snapshot, &brands, &period));
    match rendered {
        Ok(text) => classify(text, vec![Source::Linkedin]),
        Err(error) => {
            Lookup::Missing(format!("LinkedIn organik · {period} · {UNAVAILABLE}.\n\n{error}"))
        }
    }
}

fn render_linkedin(
    snapshot: &Value,
    brands: &[&(&str, &str, &str)],
    period: &str,
) -> Result<String> {
    let retrieved = DateTime::parse_from_rfc3339(
        snapshot["retrieved_at_utc"]
            .as_str()
            .context("Waktu pengambilan Windsor tidak tersedia.")?,
    )?
    .with_timezone(&google_hotels::wita())
    .format("%Y-%m-%d %H:%M:%S WITA");
    let mut out = format!(
        "## Tayangan organik LinkedIn\n\nPeriode {period}. Sumber Windsor.ai · LinkedIn Organic · diambil {retrieved}.\n\n"
    );
    let accounts = brands
        .iter()
        .map(|(id, name, _)| {
            let account = snapshot["accounts"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|account| account["account_id"] == *id && account["account_name"].is_string())
                .with_context(|| format!("Identitas akun {name} belum terverifikasi."))?;
            Ok((*id, *name, account))
        })
        .collect::<Result<Vec<_>>>()?;
    out.push_str("| Merek | Akun | Tayangan organik | Kelengkapan |\n| --- | --- | --- | --- |\n");
    for (id, name, account) in &accounts {
        let days = account["daily"].as_array().map_or(0, Vec::len);
        let missing = account["missing_days"].as_u64().unwrap_or_default();
        let empty = account["null_days"].as_u64().unwrap_or_default();
        let (total, status) = match account["total_impressions"].as_u64() {
            Some(total) => (total.to_string(), format!("lengkap, {days} hari")),
            None => (
                UNAVAILABLE.to_owned(),
                format!("parsial, {} hari tanpa nilai", missing + empty),
            ),
        };
        writeln!(out, "| {name} | ID {id} | {total} | {status} |")?;
    }
    if let [(_, _, account)] = accounts.as_slice() {
        out.push_str("\n| Tanggal UTC | Tayangan organik |\n| --- | --- |\n");
        for day in account["daily"].as_array().into_iter().flatten() {
            let count = day["impressions"]
                .as_u64()
                .map_or_else(|| UNAVAILABLE.to_owned(), |count| count.to_string());
            writeln!(out, "| {} | {count} |", day["date"].as_str().unwrap_or("-"))?;
        }
    }
    Ok(out)
}

// ---------- fakta dan pemeriksaan ringkasan ----------

struct Cell {
    /// Kata pembeda baris tabel, misalnya nama kanal atau merek. Kosong untuk keterangan umum.
    row: Vec<String>,
    label: String,
    value: String,
    metric: bool,
}

pub struct Facts {
    lines: Vec<Line>,
    cells: Vec<Cell>,
}

struct Line {
    text: String,
    row: bool,
    point: bool,
}

/// Satu angka dalam teks: bentuk tanpa pemisah, posisi awal, dan posisi akhir (byte).
fn numbers(text: &str) -> Vec<(String, usize, usize)> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if !bytes[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        // "v3" atau "Q4" adalah nama, bukan angka.
        let before = text[..at].to_lowercase();
        let named = before.ends_with(|c: char| c.is_ascii_alphabetic())
            && !before.ends_with("rp")
            && !before.ends_with("idr");
        let start = at;
        while at < bytes.len()
            && (bytes[at].is_ascii_digit()
                || (matches!(bytes[at], b'.' | b',')
                    && bytes.get(at + 1).is_some_and(u8::is_ascii_digit)))
        {
            at += 1;
        }
        if named {
            continue;
        }
        let token = &text[start..at];
        let whole = [".00", ",00"]
            .iter()
            .find_map(|zero| token.strip_suffix(zero))
            .unwrap_or(token);
        let digits: String = whole.chars().filter(char::is_ascii_digit).collect();
        let digits = digits.trim_start_matches('0');
        found.push((if digits.is_empty() { "0" } else { digits }.into(), start, at));
    }
    found
}

pub fn figures(text: &str) -> Vec<String> {
    numbers(text).into_iter().map(|(value, ..)| value).collect()
}

fn cells_of(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .replace("\\|", "\u{1}")
        .split('|')
        .map(|cell| cell.trim().replace('\u{1}', "|"))
        .collect()
}

/// Satuan yang ditulis di sebelah angka, dalam bentuk kunci label kolom.
fn unit(text: &str, start: usize, end: usize) -> Option<&'static str> {
    let after = text[end..].trim_start().to_lowercase();
    if after.starts_with('%') || after.starts_with("persen") {
        return Some("%");
    }
    if let Some(key) = [
        ("booking", "booking"),
        ("room night", "room nights"),
        ("malam", "room nights"),
        ("kamar", "room nights"),
        ("tayangan", "tayangan"),
        ("impresi", "tayangan"),
    ]
    .iter()
    .find_map(|(word, key)| after.starts_with(word).then_some(*key))
    {
        return Some(key);
    }
    let before = text[..start].trim_end().to_lowercase();
    (before.ends_with("rp") || before.ends_with("idr")).then_some("idr")
}

fn scaled(text: &str, end: usize) -> bool {
    let after = text[end..].trim_start().to_lowercase();
    ["ribu", "juta", "miliar", "jt"]
        .iter()
        .any(|word| after.starts_with(word))
}

impl Facts {
    pub fn parse(text: &str) -> Self {
        let mut facts = Self {
            lines: Vec::new(),
            cells: Vec::new(),
        };
        let mut header: Vec<String> = Vec::new();
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
            if !line.starts_with('|') {
                header.clear();
                let plain = line.trim_start_matches(['#', '-', ' ']);
                let bullet = line.starts_with("- ") && plain.contains(": ");
                for (value, start, end) in numbers(plain) {
                    let percent = if plain[end..].starts_with('%') { "%" } else { "" };
                    facts.cells.push(Cell {
                        row: Vec::new(),
                        label: plain[..start].to_lowercase() + percent,
                        value,
                        metric: bullet && !plain[..start].to_lowercase().contains("waktu"),
                    });
                }
                facts.lines.push(Line { text: plain.to_owned(), row: false, point: bullet });
                continue;
            }
            let columns = cells_of(line);
            if columns.iter().all(|cell| cell.chars().all(|c| matches!(c, '-' | ':'))) {
                continue;
            }
            if header.is_empty() {
                header = columns;
                continue;
            }
            let name = columns.first().cloned().unwrap_or_default();
            let row: Vec<_> = words(&name);
            let mut parts = Vec::new();
            let mut group = String::new();
            for (label, value) in header.iter().zip(&columns).skip(1) {
                if value.is_empty() {
                    continue;
                }
                if label.starts_with("Grup") {
                    if !value.eq_ignore_ascii_case(&name) {
                        group = format!(" ({value})");
                    }
                    continue;
                }
                parts.push(format!("{label} {value}"));
                for (number, start, end) in numbers(value) {
                    let percent = if value[end..].starts_with('%') { "%" } else { "" };
                    // "ID 123" adalah identitas, bukan metrik.
                    let metric = !value.starts_with("ID ") && value[..start].trim().len() <= 4;
                    facts.cells.push(Cell {
                        row: row.clone(),
                        label: format!("{label} {}{percent}", &value[..start]).to_lowercase(),
                        value: number,
                        metric,
                    });
                }
            }
            for (number, _, _) in numbers(&name) {
                facts.cells.push(Cell {
                    row: Vec::new(),
                    label: String::new(),
                    value: number,
                    metric: false,
                });
            }
            facts.lines.push(Line {
                text: format!("{name}{group}: {}", parts.join("; ")),
                row: true,
                point: false,
            });
        }
        facts
    }

    pub fn metrics(&self) -> impl Iterator<Item = &str> {
        self.cells.iter().filter(|cell| cell.metric).map(|cell| cell.value.as_str())
    }

    /// Fakta untuk Luna, dengan panjang terbatas.
    /// Tabel panjang diwakili pokok yang sudah dihitung backend.
    pub fn prompt(&self, limit: usize) -> String {
        let rows = self.lines.iter().filter(|line| line.row).count();
        let points_only = rows > 14 && self.lines.iter().any(|line| line.point);
        let mut out = String::new();
        for line in self.lines.iter().filter(|line| !(points_only && line.row)) {
            if out.chars().count() + line.text.chars().count() > limit {
                out.push_str("(Baris lain ada di tabel.)\n");
                break;
            }
            writeln!(out, "{}", line.text).unwrap();
        }
        out
    }

    /// Setiap angka dalam ringkasan harus ada pada baris dan satuan yang disebut kalimatnya.
    pub fn supports(&self, summary: &str) -> bool {
        summary
            .to_lowercase()
            .split_inclusive(['\n', ';'])
            .flat_map(|line| line.split(". "))
            .all(|sentence| self.supports_sentence(sentence))
    }

    fn supports_sentence(&self, sentence: &str) -> bool {
        let known = |key: &str| self.cells.iter().any(|cell| cell.label.contains(key));
        // Letak nama baris (kanal, merek, penjual) dalam kalimat.
        let mut names: Vec<(usize, &Vec<String>)> = Vec::new();
        for (at, word) in positions(sentence) {
            if word.len() < 3 || matches!(word, "booking" | "com") {
                continue;
            }
            for cell in &self.cells {
                if cell.row.iter().any(|name| name == word) && !names.contains(&(at, &cell.row)) {
                    names.push((at, &cell.row));
                }
            }
        }
        numbers(sentence).into_iter().all(|(value, start, end)| {
            if scaled(sentence, end) {
                return false;
            }
            let unit = unit(sentence, start, end).filter(|key| *key == "%" || known(key));
            // Nama terakhir sebelum angka, atau nama sesudahnya dalam klausa yang sama
            // ("4 booking dari WhatsApp"). Sebelum ada nama, kalimat membicarakan totalnya.
            let clause = clause_end(sentence, end);
            let last = names.iter().map(|(at, _)| *at).filter(|at| *at < start).max();
            let next = names.iter().map(|(at, _)| *at).filter(|at| (end..clause).contains(at)).min();
            let total = last.is_none() || sentence[clause_start(sentence, start)..clause].contains("total");
            self.cells.iter().any(|cell| {
                let row = if cell.row.is_empty() {
                    total || matches!(unit, None | Some("%"))
                } else {
                    names.is_empty()
                        || (total && cell.row.iter().any(|word| word == "total"))
                        || names.iter().any(|(at, row)| {
                            (Some(*at) == last || Some(*at) == next) && **row == cell.row
                        })
                };
                cell.value == value && row && unit.is_none_or(|key| cell.label.contains(key))
            })
        })
    }
}

const BREAKS: [&str; 5] = [", ", " serta ", " sedangkan ", " dan ", ". "];

fn clause_end(text: &str, from: usize) -> usize {
    BREAKS
        .iter()
        .filter_map(|mark| text[from..].find(mark).map(|at| from + at))
        .min()
        .unwrap_or(text.len())
}

fn clause_start(text: &str, to: usize) -> usize {
    BREAKS
        .iter()
        .filter_map(|mark| text[..to].rfind(mark))
        .max()
        .unwrap_or(0)
}

/// Kata beserta letaknya (byte).
fn positions(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(move |word| (word.as_ptr() as usize - text.as_ptr() as usize, word))
}

/// Angka yang terbaca sebagai metrik bisnis: persentase, rupiah, atau tiga digit ke atas selain tahun.
pub fn unsourced_metric(line: &str, request: &str) -> bool {
    let allowed = figures(request);
    // Pengguna menempelkan datanya sendiri; perhitungan atas data itu boleh tampil.
    if allowed.len() >= 4 {
        return false;
    }
    numbers(line).into_iter().any(|(value, start, end)| {
        let year = value.len() == 4 && value.starts_with("20");
        let metric = matches!(unit(line, start, end), Some("%" | "idr"))
            || scaled(line, end)
            || value.len() >= 3;
        metric && !year && value != "100" && !allowed.contains(&value)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PICK_UP: &str = "## Sales Production · GRÜN Uluwatu\n\nTanggal bisnis 2026-12-22 WITA.\n\nStatus: parsial (kelengkapan belum terverifikasi).\n\n- Booking: 5\n- Room nights: 17\n- Revenue booked: IDR 2510000\n- ADR: IDR 147647.06\n- Waktu pemuatan terakhir: 2026-12-22 09:00:00 WITA\n\n### Pick Up Report\n\n| Kanal VHP | Grup v3 | Booking | Room nights | Revenue booked IDR |\n| --- | --- | --- | --- | --- |\n| RSV BY WHATSAPP | Direct | 1 | 2 | 350000 |\n| OTA | OTA | 4 | 15 | 2160000 |\n| Total | | 5 | 17 | 2510000 |\n";

    #[test]
    fn summary_numbers_must_match_their_channel_and_unit() {
        let facts = Facts::parse(PICK_UP);
        for supported in [
            "Pada 22 Desember 2026 WITA ada 5 booking dan 17 room nights dengan revenue Rp2.510.000.",
            "OTA mencatat 4 booking, 15 room nights, dan IDR 2.160.000, sedangkan WhatsApp 1 booking.",
            "Uluwatu mencatat 5 booking, terutama OTA dengan 4 booking.",
            "Tercatat parsial dengan total 5 booking, 17 room nights, dan revenue IDR 2510000 dari kanal OTA Grup v3 OTA yang menyumbang 4 booking, 15 room nights, dan revenue IDR 2160000 serta kanal RSV BY WHATSAPP yang menyumbang 1 booking, 2 room nights, dan revenue IDR 350000.",
            "Ada 1 booking dari WhatsApp dan 4 booking dari OTA.",
            "Pemuatan terakhir pukul 09:00:00 WITA. Data masih parsial.",
        ] {
            assert!(facts.supports(supported), "{supported}");
        }
        for wrong in [
            "OTA mencatat 15 booking.",
            "WhatsApp menghasilkan 4 booking.",
            "OTA menghasilkan 5 booking.",
            "OTA mencatat 4 booking, 17 room nights.",
            "Revenue mencapai Rp2,5 juta.",
            "OTA menyumbang 86% revenue.",
            "Ada 6 booking.",
        ] {
            assert!(!facts.supports(wrong), "{wrong}");
        }
    }

    #[test]
    fn percentages_in_tables_must_match_their_row() {
        let facts = Facts::parse("Target delapan puluh persen.\n\n| Properti | Terjual | Capaian |\n| --- | --- | --- |\n| GRÜN Uluwatu | 31 | 58% |\n\n| Kanal | Porsi revenue |\n| --- | --- |\n| OTA | 64.3% |\n");
        assert!(facts.supports("Uluwatu mencapai 58%, OTA menyumbang 64.3% revenue."));
        for wrong in ["Uluwatu mencapai 80%.", "OTA menyumbang 80% revenue.", "Uluwatu mencapai 31%.", "OTA menyumbang 58% revenue."] {
            assert!(!facts.supports(wrong), "{wrong}");
        }
    }

    #[test]
    fn long_price_tables_are_reduced_to_backend_points() {
        let mut table = String::from("## Harga\n\n| Penjual | Harga tampil | Selisih Rp | Selisih % | Status |\n| --- | --- | --- | --- | --- |\n| Hotel (Situs Resmi) | IDR 1000.00 |  |  |  |\n");
        for n in 0..15 {
            table.push_str(&format!("| Toko{n} | IDR {}.00 | -100.00 | -10.00% | Undercut |\n", 900 + n));
        }
        table.push_str(&price_points(&table).unwrap());
        let facts = Facts::parse(&table);
        let prompt = facts.prompt(5000);
        assert!(prompt.contains("Harga tampil terendah: Toko0 IDR 900.00"));
        assert!(prompt.contains("tertinggi: Toko14 IDR 914.00"));
        assert!(prompt.contains("(Undercut): 15"));
        assert!(!prompt.contains("Toko7"));
        assert!(facts.supports("Penawaran di bawah harga situs resmi lebih dari 2% tercatat sebanyak 15, dalam rentang 2% sebanyak 0."));
        assert!(facts.supports("Ada 15 penawaran lebih dari 2% di bawah Situs Resmi."));
        assert!(facts.supports("Harga terendah Toko0 sebesar IDR 900, di bawah Situs Resmi IDR 1.000."));
    }

    #[test]
    fn coverage_text_without_metrics_is_missing_data() {
        assert!(matches!(
            classify("## Sales Production · GRÜN Canggu\n\nPeriode pembuatan booking 2026-12-22–2026-12-22 WITA.\n\nSales Production: data belum tersedia.\nCakupan sumber live VHP via Supabase: GRÜN Uluwatu · 2026-12-22 WITA.\n".into(), vec![Source::Vhp]),
            Lookup::Missing(_)
        ));
        assert!(matches!(classify(PICK_UP.into(), vec![Source::Vhp]), Lookup::Read(..)));
    }

    #[test]
    fn linkedin_periods_keep_their_length_and_end_on_a_complete_day() {
        let day = |text: &str| text.parse::<chrono::NaiveDate>().unwrap();
        let today = day("2026-12-29");
        let period = |words: &[&str]| {
            let range = DateRange::mentioned(words, today).unwrap().unwrap();
            (range.start.to_string(), range.end.to_string())
        };
        assert_eq!(period(&["7", "hari"]), ("2026-12-22".into(), "2026-12-28".into()));
        assert_eq!(period(&["kemarin"]), ("2026-12-28".into(), "2026-12-28".into()));
    }

    #[test]
    fn linkedin_needs_a_verified_account_name() {
        let mut snapshot = serde_json::json!({"retrieved_at_utc": "2026-12-08T01:00:00Z", "accounts": [
            {"account_id": "89683553", "account_name": "Grün Resorts", "total_impressions": 41,
             "missing_days": 0, "null_days": 0, "daily": [{"date": "2026-12-07", "impressions": 41}]}]});
        let brand = [&PAGES[1]];
        let text = render_linkedin(&snapshot, &brand, "2026-12-07 sampai 2026-12-07 UTC").unwrap();
        assert!(text.contains("| GRÜN Resorts | ID 89683553 | 41 | lengkap, 1 hari |"));
        assert!(text.contains("diambil 2026-12-08 09:00:00 WITA"));
        assert!(Facts::parse(&text).supports("GRÜN Resorts mencatat 41 tayangan."));
        snapshot["accounts"][0]["account_name"] = Value::Null;
        assert!(render_linkedin(&snapshot, &brand, "x").is_err());
    }

    #[test]
    fn questions_reach_the_specialist_that_owns_the_source() {
        for (request, agent) in [
            ("Tampilkan Pick Up Uluwatu untuk 22 Desember 2026 WITA, rinci per kanal.", Some("reporting-desk")),
            ("Berapa tayangan LinkedIn Stilt Studios 7 hari terakhir?", Some("social-media")),
            ("Bandingkan harga tampil penjual Uluwatu 30 Desember 2026", Some("rate-parity")),
            ("/harga-tampil Uluwatu 2026-12-30", Some("rate-parity")),
            ("Tampilkan price check Google Hotels", Some("rate-parity")),
            ("Jelaskan cara kerja Google Hotels", None),
            ("Prospek B2B mana yang perlu follow-up?", Some("revenue-yield")),
            ("/tim Susun pemeriksaan rank OTA", None),
            ("Susun agenda rapat minggu depan", None),
        ] {
            assert_eq!(owner(request), agent, "{request}");
        }
    }

    #[test]
    fn two_topics_go_to_their_own_specialists_with_their_own_dates() {
        let split = |request: &str| parts(request).into_iter().map(|(agent, part)| format!("{agent}: {part}")).collect::<Vec<_>>();
        assert_eq!(split("Tampilkan Pick Up Uluwatu 22 Desember 2026 dan berapa tayangan LinkedIn bulan lalu?"),
            ["reporting-desk: Tampilkan Pick Up Uluwatu 22 Desember 2026", "social-media: berapa tayangan LinkedIn bulan lalu?"]);
        assert_eq!(split("Berapa tayangan LinkedIn 7 hari terakhir, serta prospek B2B mana yang perlu follow-up?"),
            ["social-media: Berapa tayangan LinkedIn 7 hari terakhir", "revenue-yield: prospek B2B mana yang perlu follow-up?"]);
        // Satu topik tetap utuh, juga bila menyebut dua properti atau dua brand.
        for request in ["Berapa tayangan LinkedIn GRÜN Resorts dan Stilt Studios?", "Tampilkan Pick Up Uluwatu dan Canggu 22 Desember 2026", "/harga-tampil Uluwatu 2026-12-30"] {
            assert_eq!(parts(request).into_iter().map(|part| part.1).collect::<Vec<_>>(), [request]);
        }
        for request in ["Kirim email tentang Pick Up Uluwatu dan tayangan LinkedIn", "Susun agenda rapat dan notulen"] {
            assert!(parts(request).is_empty(), "{request}");
        }
    }

    #[test]
    fn invented_metrics_are_held_unless_the_user_supplied_data() {
        let request = "Bagaimana memeriksa konversi Google Ads?";
        assert!(unsourced_metric("CTR rata-rata 3,5%.", request));
        assert!(unsourced_metric("Belanja Rp 1.500.000 per hari.", request));
        assert!(!unsourced_metric("Periksa 3 hal pada 2026.", request));
        assert!(!unsourced_metric("CTR 5%.", "klik 50, impresi 1000, biaya 200000, purchase 2"));
    }
}
