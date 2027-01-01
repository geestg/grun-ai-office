//! Pipeline B2B dari Sales CRM: siapa yang menunggu balasan, apa yang harus ditutup, dan siapa yang diam.
//! Aturannya mengikuti acuan Sales Priorities. Kolom telepon, email, ringkasan, dan LOG tidak dibaca.

use crate::{
    briefing::{day, number, rupiah, short_day},
    sales_production::WITA,
    sales_scope::Property,
};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, Days, FixedOffset, NaiveDate};
use serde::{Deserialize, Serialize};
use std::{cmp::Reverse, collections::BTreeMap, fmt::Write};

pub const UNAVAILABLE: &str = "Sales CRM di Google Sheets belum diizinkan untuk dibaca aplikasi.";
pub const SOURCE: &str = "Sales CRM, Google Sheets";
/// Tab dan kolom yang diminta dari Google. Kolom setelahnya memuat ringkasan dan kontak pribadi.
pub const EVENTS: (u32, &str) = (101, "A1:Q2000");
pub const AGENTS: (u32, &str) = (102, "A1:L2000");

const QUIET_DAYS: i64 = 14;
const SOON_DAYS: i64 = 30;
const LISTED: usize = 8;
const UNKNOWN: &str = "belum tercatat";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum Stage {
    Open,
    Closing,
    Won,
    Lost,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum Ball {
    Us,
    Them,
    Unclear,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Deal {
    pub name: String,
    kind: String,
    agent: bool,
    property: Option<String>,
    stage: Stage,
    stage_label: String,
    /// `None` berarti belum tercatat, bukan nol.
    value: Option<u64>,
    arrival: Option<NaiveDate>,
    departure: Option<NaiveDate>,
    pub owner: Option<String>,
    last_contact: Option<NaiveDate>,
    last_reply: Option<NaiveDate>,
    ball: Ball,
    next: String,
    /// Hanya terisi bila langkah berikutnya menulis batas waktu, misalnya "by 5 Jan".
    due: Option<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Pipeline {
    pub source: String,
    pub modified: DateTime<FixedOffset>,
    pub deals: Vec<Deal>,
    /// Isian yang tidak dikenali. Tidak ditebak dan tidak dihitung.
    pub unread: usize,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Reason {
    Overdue,
    Reply,
    Closing,
    Quiet,
}

fn csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => cell.push(chars.next().unwrap()),
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// "9 Nov", "12 Jan 2027", atau "2027-01-12". Tahun yang tidak ditulis mengikuti tanggal acuan.
fn date(text: &str, near: NaiveDate, past: bool) -> Option<NaiveDate> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    const LOCAL: [(&str, u32); 4] = [("mei", 5), ("agu", 8), ("okt", 10), ("des", 12)];
    if let Ok(date) = text.trim().parse() {
        return Some(date);
    }
    let mut parts = text.split_whitespace();
    let number: u32 = parts.next()?.parse().ok()?;
    let name: String = parts.next()?.to_lowercase().chars().take(3).collect();
    let month = MONTHS.iter().position(|month| *month == name).map(|at| at as u32 + 1)
        .or_else(|| LOCAL.iter().find(|month| month.0 == name).map(|month| month.1))?;
    let year = parts.next();
    if parts.next().is_some() {
        return None;
    }
    if let Some(year) = year {
        return NaiveDate::from_ymd_opt(year.parse().ok().filter(|year| *year > 2000)?, month, number);
    }
    let years = (near.year() - 1..=near.year() + 1).filter_map(|year| NaiveDate::from_ymd_opt(year, month, number));
    if past { years.filter(|date| *date <= near).max() } else { years.min_by_key(|date| (*date - near).num_days().abs()) }
}

/// Batas waktu yang memang ditulis sebagai batas waktu. Tanggal lain di kalimat bisa berarti apa saja.
fn deadline(next: &str, near: NaiveDate) -> Option<NaiveDate> {
    const LIMITS: [&str; 7] = ["by", "due", "before", "until", "deadline", "tenggat", "sebelum"];
    let words: Vec<_> = next.split_whitespace().map(|word| word.trim_matches(|c: char| !c.is_alphanumeric())).collect();
    words.iter().enumerate().filter(|(_, word)| LIMITS.contains(&word.to_lowercase().as_str())).find_map(|(at, _)| {
        let from = at + 1 + usize::from(words.get(at + 1).is_some_and(|word| word.eq_ignore_ascii_case("on")));
        let rest = words.get(from..)?;
        rest.first().and_then(|word| word.parse().ok()).or_else(|| {
            let year = rest.get(2).filter(|word| word.len() == 4 && word.starts_with("20") && word.parse::<u32>().is_ok());
            date(&rest.get(..if year.is_some() { 3 } else { 2 })?.join(" "), near, false)
        })
    })
}

/// Satu baris tanpa tanda tabel. Nomor telepon dan alamat email disembunyikan.
fn tidy(text: &str) -> String {
    let clean = text.split_whitespace().filter(|word| !word.contains('@')).collect::<Vec<_>>().join(" ").replace(['|', '*', '`'], " ");
    let (mut out, mut run) = (String::new(), String::new());
    for c in clean.chars().map(Some).chain([None]) {
        if let Some(c) = c.filter(|c| c.is_ascii_digit() || (matches!(c, '+' | '-' | ' ' | '(' | ')') && !(run.is_empty() && *c != '+'))) {
            run.push(c);
            continue;
        }
        let digits: String = run.chars().filter(char::is_ascii_digit).collect();
        if digits.len() >= 10 {
            write!(out, "nomor •{}", &digits[digits.len() - 4..]).unwrap();
            if run.ends_with(' ') { out.push(' '); }
        } else {
            out.push_str(&run);
        }
        run.clear();
        out.extend(c);
    }
    let out = out.trim();
    if out.chars().count() <= 160 { out.to_owned() } else { format!("{}…", out.chars().take(159).collect::<String>().trim_end()) }
}

fn sheet(text: &str, needed: &[&str]) -> Result<Vec<BTreeMap<String, String>>> {
    let mut rows = csv(text).into_iter();
    let head = rows.next().context("Tab CRM kosong.")?;
    let head: Vec<_> = head.iter().map(|name| name.trim()).collect();
    ensure!(needed.iter().all(|name| head.contains(name)), "Kolom CRM berubah dari bentuk yang diperiksa.");
    Ok(rows
        .map(|row| head.iter().zip(row).map(|(name, cell)| ((*name).to_owned(), cell.trim().to_owned())).collect())
        .collect())
}

impl Pipeline {
    pub fn read(source: &str, modified: DateTime<FixedOffset>, events: &str, agents: &str) -> Result<Self> {
        let modified = modified.with_timezone(&WITA);
        let near = modified.date_naive();
        let mut found = Self { source: source.into(), modified, deals: Vec::new(), unread: 0 };
        let events = sheet(events, &["Client", "Type", "Property", "Stage", "Potential (Rp)", "Arrival", "Departure", "Owner", "Last contact", "Last from them", "Ball with", "Next step"])?;
        let agents = sheet(agents, &["Agent", "Stage", "Last contact", "Last from them", "Ball with", "Next step + date"])?;
        for (row, agent) in events.iter().map(|row| (row, false)).chain(agents.iter().map(|row| (row, true))) {
            let cell = |name: &str| row.get(name).map(String::as_str).unwrap_or_default();
            let name = tidy(cell(if agent { "Agent" } else { "Client" }));
            if name.is_empty() {
                continue;
            }
            let stage_label = cell("Stage");
            let stage = match stage_label {
                "Inquiry" | "Offer sent" | "Contacted" | "Negotiating" => Stage::Open,
                "Tentative" | "Waiting signature" => Stage::Closing,
                "Confirmed" | "Signed" | "Producing" => Stage::Won,
                "Lost" => Stage::Lost,
                _ => {
                    found.unread += 1;
                    continue;
                }
            };
            let mut unread = 0;
            let mut when = |name: &str, past: bool| {
                let text = cell(name);
                let date = date(text, near, past);
                unread += usize::from(date.is_none() && !text.is_empty());
                date
            };
            let (arrival, departure) = (when("Arrival", false), when("Departure", false));
            let (last_contact, last_reply) = (when("Last contact", true), when("Last from them", true));
            let property = cell("Property");
            let known = Property::mentioned(&[property.to_lowercase().as_str()]).next();
            unread += usize::from(known.is_none() && !property.is_empty());
            let amount = cell("Potential (Rp)").trim_start_matches("Rp").trim().replace([',', '.'], "");
            let value = amount.parse().ok();
            unread += usize::from(value.is_none() && !amount.is_empty());
            found.unread += unread;
            let next = cell(if agent { "Next step + date" } else { "Next step" });
            found.deals.push(Deal {
                name,
                kind: if agent { "Travel agent".into() } else { tidy(cell("Type")) },
                agent,
                property: known.map(|property| property.label().into()),
                stage,
                stage_label: stage_label.into(),
                value: value.filter(|value| *value > 0),
                arrival,
                departure,
                owner: Some(tidy(cell("Owner"))).filter(|owner| !owner.is_empty()),
                last_contact,
                last_reply,
                ball: match cell("Ball with") {
                    "Us" => Ball::Us,
                    "Client" | "Them" => Ball::Them,
                    _ => Ball::Unclear,
                },
                due: deadline(next, near),
                next: tidy(next),
            });
        }
        ensure!(!found.deals.is_empty(), "Sales CRM tidak memuat klien atau agen.");
        Ok(found)
    }

    /// Fixture sintetis berbentuk sama dengan Sheet. `{+3}` menjadi tiga hari setelah tanggal briefing.
    pub fn fixture(today: NaiveDate) -> Result<Self> {
        #[derive(Deserialize)]
        struct Fixture {
            source: String,
            events: Vec<Vec<String>>,
            agents: Vec<Vec<String>>,
        }
        let mut text = include_str!("../fixtures/sales-crm.json").to_owned();
        while let Some(start) = text.find("{+").or_else(|| text.find("{-")) {
            let end = start + text[start..].find('}').context("Tanggal fixture CRM tidak ditutup.")?;
            let days: i64 = text[start + 1..end].parse()?;
            let date = (today + chrono::TimeDelta::days(days)).format("%-d %b %Y").to_string();
            text.replace_range(start..=end, &date);
        }
        let fixture: Fixture = serde_json::from_str(&text)?;
        ensure!(fixture.source == "Fixture sintetis", "Fixture CRM harus berlabel sintetis.");
        let lines = |rows: &[Vec<String>]| {
            rows.iter().map(|row| row.iter().map(|cell| format!("\"{}\"", cell.replace('"', "\"\""))).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\n")
        };
        let modified = today.and_hms_opt(7, 0, 0).unwrap().and_local_timezone(WITA).unwrap();
        Self::read(&fixture.source, modified, &lines(&fixture.events), &lines(&fixture.agents))
    }

    /// CRM diperbarui setiap hari. Lebih lama dari kemarin berarti usang.
    pub fn stale_days(&self, today: NaiveDate) -> Option<i64> {
        Some((today - self.modified.date_naive()).num_days()).filter(|days| *days > 1)
    }

    fn live(&self, today: NaiveDate) -> impl Iterator<Item = &Deal> {
        self.deals.iter().filter(move |deal| deal.stage != Stage::Lost && !deal.past(today))
    }

    /// Peluang yang belum pasti, tanpa agen.
    fn open(&self, today: NaiveDate) -> Vec<&Deal> {
        let mut open: Vec<_> = self.live(today).filter(|deal| !deal.agent && matches!(deal.stage, Stage::Open | Stage::Closing)).collect();
        open.sort_by_key(|deal| (Reverse(deal.value), deal.arrival.unwrap_or(NaiveDate::MAX)));
        open
    }

    /// Urutan Sales Priorities: kita yang berutang balasan, lalu closing, lalu yang diam. Di dalamnya,
    /// kedatangan dalam 30 hari lebih dulu, kemudian nilai terbesar, kemudian yang paling lama menunggu.
    pub fn priorities(&self, today: NaiveDate) -> Vec<(&Deal, Reason)> {
        let mut found: Vec<_> = self.live(today).filter_map(|deal| Some((deal, deal.reason(today)?))).collect();
        found.sort_by_key(|(deal, reason)| {
            ((*reason).max(Reason::Reply), !deal.soon(today), Reverse(deal.value), deal.last_reply.or(deal.last_contact).unwrap_or(NaiveDate::MAX))
        });
        found
    }

    pub fn count(&self, today: NaiveDate, reasons: &[Reason]) -> usize {
        self.priorities(today).iter().filter(|found| reasons.contains(&found.1)).count()
    }

    pub fn properties(&self) -> String {
        let mut names: Vec<_> = self.deals.iter().filter_map(|deal| deal.property.as_deref()).collect();
        names.sort_unstable();
        names.dedup();
        if names.is_empty() { "Properti belum tercatat".into() } else { names.join(", ") }
    }

    pub fn figures(&self, today: NaiveDate) -> Vec<(&'static str, String)> {
        let open = self.open(today);
        let unknown = open.iter().filter(|deal| deal.value.is_none()).count();
        let late = self.deals.iter().filter(|deal| !deal.agent && matches!(deal.stage, Stage::Open | Stage::Closing) && deal.past(today)).count();
        let mut rows = vec![
            ("Menunggu tindakan kita", self.count(today, &[Reason::Overdue, Reason::Reply]).to_string()),
            ("Perlu ditutup", self.count(today, &[Reason::Closing]).to_string()),
            ("Diam 14 hari atau lebih", self.count(today, &[Reason::Quiet]).to_string()),
            ("Peluang terbuka", open.len().to_string()),
            ("Potensi tercatat", rupiah(open.iter().filter_map(|deal| deal.value).sum::<u64>() as f64)),
            ("Peluang tanpa nilai", unknown.to_string()),
            ("Peluang tanpa pemilik", open.iter().filter(|deal| deal.owner.is_none()).count().to_string()),
            ("Peluang tanpa tenggat", open.iter().filter(|deal| deal.due.is_none()).count().to_string()),
        ];
        if late > 0 {
            rows.push(("Tanggalnya lewat, status belum ditutup", late.to_string()));
        }
        rows
    }

    /// Peluang yang masih hidup menurut tahapnya di CRM, dari pertanyaan masuk sampai pasti. Tahap tanpa peluang tidak dicantumkan.
    pub fn stages(&self, today: NaiveDate) -> Vec<(String, usize, u64)> {
        const ORDER: [&str; 9] = ["Inquiry", "Contacted", "Offer sent", "Negotiating", "Tentative", "Waiting signature", "Confirmed", "Signed", "Producing"];
        let mut found: BTreeMap<(usize, &str), (usize, u64)> = BTreeMap::new();
        for deal in self.live(today).filter(|deal| !deal.agent) {
            let at = ORDER.iter().position(|known| *known == deal.stage_label).unwrap_or(ORDER.len());
            let entry = found.entry((at, deal.stage_label.as_str())).or_default();
            *entry = (entry.0 + 1, entry.1 + deal.value.unwrap_or(0));
        }
        found.into_iter().map(|((_, name), (deals, value))| (name.to_owned(), deals, value)).collect()
    }

    /// Akun yang masih hidup menurut jenisnya: kontak, yang perlu ditindaklanjuti, dan nilai yang tercatat.
    pub fn accounts(&self, today: NaiveDate) -> Vec<(String, usize, usize, u64)> {
        let mut found: BTreeMap<&str, (usize, usize, u64)> = BTreeMap::new();
        for deal in self.live(today) {
            let entry = found.entry(if deal.kind.is_empty() { UNKNOWN } else { &deal.kind }).or_default();
            *entry = (entry.0 + 1, entry.1 + usize::from(deal.reason(today).is_some()), entry.2 + deal.value.unwrap_or(0));
        }
        let mut found: Vec<_> = found.into_iter().map(|(kind, (deals, waiting, value))| (capital(kind), deals, waiting, value)).collect();
        found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        found
    }

    /// Travel agent menurut tahap kerja samanya di CRM.
    pub fn partners(&self, today: NaiveDate) -> Vec<(String, usize)> {
        let mut found: BTreeMap<&str, usize> = BTreeMap::new();
        for deal in self.live(today).filter(|deal| deal.agent) {
            *found.entry(&deal.stage_label).or_default() += 1;
        }
        found.into_iter().map(|(stage, count)| (stage.to_owned(), count)).collect()
    }

    /// Langkah yang belum selesai menurut tenggatnya: langkah yang tercatat, tenggat yang tertulis, atau giliran kita.
    /// Yang sudah pasti hanya dihitung bila masih ada yang harus kita kerjakan.
    pub fn outstanding(&self, today: NaiveDate) -> [(&'static str, usize); 4] {
        let mut found = [("Sudah tiba", 0), ("1–7 hari lagi", 0), ("Setelah 7 hari", 0), ("Tanpa tenggat", 0)];
        for deal in self.live(today).filter(|deal| deal.ball == Ball::Us || deal.due.is_some() || (deal.stage != Stage::Won && !deal.next.is_empty())) {
            let at = match deal.due.map(|date| (date - today).num_days()) {
                None => 3,
                Some(days) if days <= 0 => 0,
                Some(days) if days <= 7 => 1,
                Some(_) => 2,
            };
            found[at].1 += 1;
        }
        found
    }

    /// Peluang terbuka dan yang perlu ditindaklanjuti per pemilik. Tab agen tidak punya kolom pemilik, jadi tidak ikut.
    pub fn owners(&self, today: NaiveDate) -> Vec<(String, usize, usize)> {
        let mut found: BTreeMap<Option<&str>, (usize, usize)> = BTreeMap::new();
        for deal in self.open(today) {
            let entry = found.entry(deal.owner.as_deref()).or_default();
            *entry = (entry.0 + 1, entry.1 + usize::from(deal.reason(today).is_some()));
        }
        let mut found: Vec<_> = found.into_iter().map(|(owner, (deals, waiting))| (owner.unwrap_or("Tanpa pemilik").to_owned(), deals, waiting)).collect();
        found.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.cmp(&a.1)).then_with(|| a.0.cmp(&b.0)));
        found
    }

    pub fn note(&self) -> Option<String> {
        (self.unread > 0).then(|| format!("{} isian CRM tidak terbaca dan tidak dihitung.", self.unread))
    }

    fn evidence(&self, today: NaiveDate) -> String {
        let at = self.modified;
        let stale = self.stale_days(today).map_or_else(String::new, |days| format!(" Data usang {days} hari, jadi balasan setelah itu belum terhitung."));
        let unread = self.note().map_or_else(String::new, |note| format!(" {note}"));
        format!("{}, terakhir diubah {} {} WITA.{stale}{unread}", self.source, day(at.date_naive()), at.format("%H:%M"))
    }

    /// Jawaban lengkap untuk satu pertanyaan, dihitung dari catatan yang sama dengan briefing.
    pub fn answer(&self, question: &Question, today: NaiveDate) -> String {
        if let Some(deal) = self.named(&question.text) {
            return format!("### {}\n\n{}\n\n{}", deal.name, deal.detail(today), self.evidence(today));
        }
        let owner = self.deals.iter().filter_map(|deal| deal.owner.as_deref()).find(|owner| question.names(owner));
        let keep = |deal: &Deal| {
            question.property.is_none_or(|property| deal.property.as_deref() == Some(property.label()))
                && owner.is_none_or(|owner| deal.owner.as_deref() == Some(owner))
        };
        let part = Self { deals: self.deals.iter().filter(|deal| keep(deal)).cloned().collect(), ..self.clone() };
        let scope = [question.property.map(Property::label), owner].into_iter().flatten().map(|name| format!(" · {name}")).collect::<String>();
        let (title, body) = part.view(question.view, today);
        format!("### {title}{scope}\n\n{body}\n{}", self.evidence(today))
    }

    /// Klien yang namanya disebut utuh.
    pub fn named(&self, text: &str) -> Option<&Deal> {
        let text = plain(text);
        self.deals.iter().filter(|deal| {
            let name = plain(&deal.name);
            name.len() >= 8 && text.contains(&name)
        }).max_by_key(|deal| deal.name.len())
    }

    fn view(&self, view: View, today: NaiveDate) -> (&'static str, String) {
        fn list(rows: Vec<String>, none: &str) -> String {
            if rows.is_empty() {
                return format!("{none}\n");
            }
            let more = rows.len().saturating_sub(LISTED);
            let mut out: String = rows.into_iter().take(LISTED).map(|row| format!("- {row}\n")).collect();
            if more > 0 {
                writeln!(out, "\n{more} lainnya tidak ditampilkan.").unwrap();
            }
            out
        }
        let actions = || self.priorities(today).into_iter().map(|(deal, reason)| deal.line(reason, today)).collect::<Vec<_>>();
        match view {
            View::Overview => {
                let figures: String = self.figures(today).iter().map(|(label, value)| format!("- {label}: {value}\n")).collect();
                ("Pipeline B2B", format!("{figures}\n**Tindak lanjut lebih dulu**\n\n{}", list(actions(), "Tidak ada tindak lanjut yang mendesak.")))
            }
            View::FollowUp => ("Tindak lanjut B2B", list(actions(), "Tidak ada tindak lanjut yang mendesak.")),
            View::Opportunity => {
                let rows = self.open(today).iter().map(|deal| deal.summary(today)).collect();
                ("Peluang terbuka, nilai terbesar lebih dulu", list(rows, "Tidak ada peluang terbuka."))
            }
            View::Due => {
                let mut due: Vec<_> = self.live(today).filter(|deal| deal.due.is_some()).collect();
                due.sort_by_key(|deal| deal.due);
                let rows = due.iter().map(|deal| {
                    let date = deal.due.unwrap();
                    let state = if date < today { "lewat " } else { "" };
                    format!("{state}{}: **{}**, {}, pemilik {}. {}", short_day(date, today), deal.name, deal.stage_label, deal.owner(), deal.step())
                }).collect();
                let missing = self.open(today).iter().filter(|deal| deal.due.is_none()).count();
                ("Tenggat B2B", format!("{}\n{missing} peluang terbuka belum punya tenggat tertulis.\n", list(rows, "Tidak ada tenggat tertulis di CRM.")))
            }
            View::Owner => {
                let urgent = self.priorities(today);
                let mut owners: BTreeMap<String, (usize, usize, u64)> = BTreeMap::new();
                for deal in self.open(today) {
                    let entry = owners.entry(deal.owner()).or_default();
                    entry.0 += 1;
                    entry.2 += deal.value.unwrap_or(0);
                }
                for (deal, _) in urgent.iter().filter(|(deal, _)| !deal.agent) {
                    owners.entry(deal.owner()).or_default().1 += 1;
                }
                let mut out = String::from("| Pemilik | Peluang terbuka | Perlu tindak lanjut | Potensi tercatat |\n| --- | --- | --- | --- |\n");
                let mut rows: Vec<_> = owners.into_iter().collect();
                rows.sort_by_key(|(name, row)| (name == UNKNOWN, Reverse(row.1)));
                for (name, (open, need, value)) in rows {
                    let value = if value == 0 { UNKNOWN.into() } else { rupiah(value as f64) };
                    writeln!(out, "| {name} | {open} | {need} | {value} |").unwrap();
                }
                let agents = urgent.iter().filter(|(deal, _)| deal.agent).count();
                if agents > 0 {
                    writeln!(out, "\n{agents} travel agent juga perlu ditindaklanjuti. CRM tidak mencatat pemiliknya.").unwrap();
                }
                ("Penanggung jawab B2B", out)
            }
        }
    }
}

impl Deal {
    fn past(&self, today: NaiveDate) -> bool {
        self.departure.or(self.arrival).is_some_and(|date| date < today)
    }

    pub fn soon(&self, today: NaiveDate) -> bool {
        self.arrival.is_some_and(|date| today <= date && date <= today + Days::new(SOON_DAYS as u64))
    }

    fn quiet(&self, today: NaiveDate) -> Option<i64> {
        self.last_contact.max(self.last_reply).map(|date| (today - date).num_days())
    }

    fn reason(&self, today: NaiveDate) -> Option<Reason> {
        if self.due.is_some_and(|date| date <= today) {
            Some(Reason::Overdue)
        } else if self.ball == Ball::Us {
            Some(Reason::Reply)
        } else if self.stage == Stage::Closing {
            Some(Reason::Closing)
        } else {
            (self.stage == Stage::Open && self.quiet(today).is_none_or(|days| days >= QUIET_DAYS)).then_some(Reason::Quiet)
        }
    }

    fn owner(&self) -> String {
        self.owner.clone().unwrap_or_else(|| UNKNOWN.into())
    }

    fn potential(&self) -> String {
        self.value.map_or_else(|| UNKNOWN.into(), |value| rupiah(value as f64))
    }

    fn step(&self) -> String {
        if self.next.is_empty() { "Langkah berikutnya belum tercatat.".into() } else { format!("Langkah tercatat: {}.", self.next.trim_end_matches('.')) }
    }

    /// Alasan yang bisa diperiksa di CRM.
    pub fn why(&self, reason: Reason, today: NaiveDate) -> String {
        let ago = |date: Option<NaiveDate>| date.map(|date| number((today - date).num_days().max(0) as f64));
        let mut parts = vec![match reason {
            Reason::Overdue if self.due == Some(today) => "tenggat hari ini".into(),
            Reason::Overdue => format!("lewat tenggat {}", self.due.map(|date| short_day(date, today)).unwrap_or_default()),
            Reason::Reply => ago(self.last_reply).map_or_else(|| "menunggu balasan kita".into(), |days| format!("menunggu kita {days} hari")),
            Reason::Closing => format!("tahap {}", self.stage_label),
            Reason::Quiet => self.quiet(today).map_or_else(|| "belum ada kontak tercatat".into(), |days| format!("diam {days} hari")),
        }];
        if let Some(date) = self.due.filter(|_| reason != Reason::Overdue) {
            parts.push(format!("tenggat {}", short_day(date, today)));
        }
        if let Some(date) = self.arrival.filter(|date| *date >= today) {
            parts.push(format!("tiba {}", short_day(date, today)));
        }
        parts.join(", ")
    }

    fn advice(reason: Reason) -> &'static str {
        match reason {
            Reason::Overdue => "Selesaikan hari ini",
            Reason::Reply => "Balas hari ini",
            Reason::Closing => "Minta kepastian",
            Reason::Quiet => "Hubungi lagi",
        }
    }

    /// Rekomendasi untuk manager: tindakan, langkah yang tercatat, dan isian yang masih kosong.
    pub fn action(&self, reason: Reason) -> String {
        let missing = match (self.owner.is_none(), self.due.is_none()) {
            (true, true) => " Tetapkan pemilik dan tenggat.",
            (true, false) => " Tetapkan pemilik.",
            (false, true) => " Tetapkan tenggat.",
            (false, false) => "",
        };
        format!("{}. {}{missing}", Self::advice(reason), self.step())
    }

    /// Isi satu baris papan: tindakan, alasan, nilai, dan pemilik.
    pub fn cell(&self, reason: Reason, today: NaiveDate) -> String {
        format!("{}. {}. Potensi {}, pemilik {}.", Self::advice(reason), capital(&self.why(reason, today)), self.potential(), self.owner())
    }

    fn line(&self, reason: Reason, today: NaiveDate) -> String {
        format!("**{}**: {} {}", self.name, self.cell(reason, today), self.step())
    }

    fn summary(&self, today: NaiveDate) -> String {
        let arrival = self.arrival.map_or_else(|| "tanggal belum tercatat".into(), |date| format!("tiba {}", short_day(date, today)));
        format!("**{}**: {}, {}, {arrival}. Potensi {}, pemilik {}.", self.name, self.kind, self.stage_label, self.potential(), self.owner())
    }

    fn detail(&self, today: NaiveDate) -> String {
        let date = |date: Option<NaiveDate>| date.map_or_else(|| UNKNOWN.into(), day);
        let ball = match self.ball {
            Ball::Us => "kita",
            Ball::Them => "klien atau agen",
            Ball::Unclear => "perlu diperiksa",
        };
        let mut out = String::new();
        for (label, value) in [
            ("Jenis", self.kind.clone()),
            ("Properti", self.property.clone().unwrap_or_else(|| UNKNOWN.into())),
            ("Tahap", self.stage_label.clone()),
            ("Potensi", self.potential()),
            ("Tiba", date(self.arrival)),
            ("Pemilik", self.owner()),
            ("Tenggat", date(self.due)),
            ("Giliran", ball.into()),
            ("Kontak terakhir", date(self.last_contact)),
            ("Balasan terakhir", date(self.last_reply)),
        ] {
            writeln!(out, "- {label}: {value}").unwrap();
        }
        let advice = self.reason(today).filter(|_| self.stage != Stage::Lost && !self.past(today))
            .map_or_else(|| self.step(), |reason| self.action(reason));
        format!("{out}\n{advice}")
    }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn plain(text: &str) -> String {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum View {
    Overview,
    FollowUp,
    Opportunity,
    Due,
    Owner,
}

/// Pertanyaan tentang pipeline. Permintaan menulis tetap ke jalur percakapan.
pub struct Question {
    view: View,
    property: Option<Property>,
    text: String,
}

impl Question {
    pub fn parse(request: &str) -> Option<Self> {
        /// Topik yang memiliki sumbernya sendiri.
        const OTHERS: [&str; 18] = [
            "pick", "pickup", "kanal", "booking", "nights", "adr", "otb", "linkedin", "tayangan", "harga", "iklan",
            "ads", "meta", "tamu", "guest", "insiden", "production", "revenue",
        ];
        const DEALS: [&str; 12] = [
            "klien", "client", "deal", "deals", "grup", "retreat", "wedding", "corporate", "closing", "peluang", "penawaran", "agent",
        ];
        const ASKS: [&str; 22] = [
            "tenggat", "deadline", "pemilik", "penanggung", "pic", "siapa", "balas", "balasan", "dibalas", "menunggu", "status",
            "hubungi", "dihubungi", "terbesar", "potensi", "prioritas", "terbuka", "penjualan", "diam", "ditutup", "tentative", "nilai",
        ];
        let text = plain(request);
        let words: Vec<_> = text.split(' ').collect();
        let has = |terms: &[&str]| words.iter().any(|word| terms.contains(word));
        if request.trim_start().starts_with('/') || writes(&words) || has(&OTHERS) {
            return None;
        }
        let follow = has(&["followup", "tindaklanjut", "ditindaklanjuti"]) || text.contains("follow up") || text.contains("tindak lanjut");
        if !(follow || has(&["b2b", "pipeline", "crm", "prospek"]) || (has(&DEALS) && has(&ASKS))) {
            return None;
        }
        let view = if has(&["tenggat", "deadline", "terlambat"]) {
            View::Due
        } else if has(&["pemilik", "penanggung", "pic", "siapa"]) && !has(&["menunggu", "balasan", "dibalas", "dihubungi", "hubungi"]) {
            View::Owner
        } else if follow || has(&["balas", "balasan", "dibalas", "menunggu", "hubungi", "dihubungi", "prioritas", "diam", "saran", "tindakan"]) {
            View::FollowUp
        } else if has(&["peluang", "prospek", "terbesar", "potensi", "nilai"]) {
            View::Opportunity
        } else {
            View::Overview
        };
        let property = Property::mentioned(&words).next();
        Some(Self { view, property, text })
    }

    /// Pertanyaan yang menyebut nama klien dari versi yang sedang dibahas.
    pub fn about(request: &str, pipeline: &Pipeline) -> Option<Self> {
        let text = plain(request);
        let words: Vec<_> = text.split(' ').collect();
        (!writes(&words) && pipeline.named(&text).is_some()).then_some(Self { view: View::Overview, property: None, text })
    }

    fn names(&self, owner: &str) -> bool {
        self.text.split(' ').any(|word| word == owner.to_lowercase())
    }
}

/// Permintaan membuat atau mengirim sesuatu, bukan bertanya.
fn writes(words: &[&str]) -> bool {
    const WRITES: [&str; 14] = [
        "buat", "buatkan", "membuat", "susun", "menyusun", "tulis", "tuliskan", "kirim", "kirimkan", "draf", "terjemahkan",
        "delegasikan", "tugaskan", "terbitkan",
    ];
    words.iter().any(|word| WRITES.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVENTS: &str = "Client,Type,Property,Stage,Potential (Rp),Arrival,Departure,Rooms,Nights,Pax,Via agent,Owner,Last contact,Last from them,Days quiet,Ball with,Next step";
    const AGENTS: &str = "Agent,Tier,Market,Stage,Contract,Signed,Est. RN / yr,Bookings,Last contact,Last from them,Ball with,Next step + date";

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn read(events: &[&str], agents: &[&str]) -> Pipeline {
        let sheet = |head: &str, rows: &[&str]| [&[head], rows].concat().join("\r\n");
        Pipeline::read(SOURCE, "2026-12-29T01:00:00Z".parse().unwrap(), &sheet(EVENTS, events), &sheet(AGENTS, agents)).unwrap()
    }

    #[test]
    fn we_owe_a_reply_comes_first_then_soon_then_value() {
        let today = day("2026-12-30");
        let found = read(
            &[
                "Diam Besar,Retreat,Uluwatu,Offer sent,\"900,000,000\",1 Jun 2027,5 Jun 2027,,,,,Rani,1 Dec,1 Dec,29,Client,",
                "Balas Besar,Wedding,Uluwatu,Inquiry,\"500,000,000\",1 Jul 2027,3 Jul 2027,,,,,Rani,20 Dec,20 Dec,10,Us,Send offer",
                "Balas Dekat,Dinner,Canggu,Confirmed,0,8 Jan 2027,8 Jan 2027,,,,,,20 Dec,22 Dec,10,Us,Call the client",
                "Baru Saja,Retreat,,Inquiry,,,,,,,,Rani,28 Dec,28 Dec,2,Client,Waiting",
                "Tutup,Corporate,Uluwatu,Tentative,\"10,000,000\",1 Mar 2027,2 Mar 2027,,,,,Bayu,28 Dec,28 Dec,2,Client,Deposit due 5 Jan",
                "Lewat Tenggat,Other,Uluwatu,Offer sent,,1 Aug 2027,2 Aug 2027,,,,,Bayu,28 Dec,28 Dec,2,Client,Reply by 27 Dec",
                "Sudah Pergi,Retreat,Uluwatu,Inquiry,\"1,000,000\",1 Dec 2026,3 Dec 2026,,,,,Rani,1 Nov,1 Nov,59,Us,",
                "Batal,Retreat,Uluwatu,Lost,\"1,000,000\",1 Mar 2027,3 Mar 2027,,,,,Rani,1 Nov,1 Nov,59,Us,",
                "Aneh,Retreat,Bukit,Mungkin,abc,besok,,,,,,Rani,,,,Us,",
            ],
            &["Agen Contoh,A,DE,Negotiating,,,,,2 Nov,1 Nov,Us,Send contract before 2027-01-04"],
        );
        let order: Vec<_> = found.priorities(today).iter().map(|(deal, reason)| (deal.name.clone(), *reason)).collect();
        assert_eq!(order, [
            ("Balas Dekat".into(), Reason::Reply), ("Balas Besar".into(), Reason::Reply), ("Agen Contoh".into(), Reason::Reply),
            ("Lewat Tenggat".into(), Reason::Overdue), ("Tutup".into(), Reason::Closing), ("Diam Besar".into(), Reason::Quiet)]);
        assert_eq!(found.unread, 1, "tahap yang tidak dikenal dilewati utuh");
        let deal = |name: &str| found.deals.iter().find(|deal| deal.name == name).unwrap();
        assert_eq!((deal("Balas Dekat").value, deal("Balas Dekat").owner.is_none()), (None, true), "nol berarti belum tercatat");
        assert_eq!((deal("Tutup").due, deal("Agen Contoh").due), (Some(day("2027-01-05")), Some(day("2027-01-04"))));
        assert_eq!(deal("Balas Dekat").why(Reason::Reply, today), "menunggu kita 8 hari, tiba 8 Jan 2027");
        assert_eq!(deal("Balas Dekat").action(Reason::Reply), "Balas hari ini. Langkah tercatat: Call the client. Tetapkan pemilik dan tenggat.");
        let figures = found.figures(today);
        assert_eq!(figures[3..7].iter().map(|row| row.1.as_str()).collect::<Vec<_>>(), ["5", "Rp1.410.000.000", "2", "0"]);
        assert_eq!(figures.last().unwrap(), &("Tanggalnya lewat, status belum ditutup", "1".into()));
        assert_eq!((found.stale_days(today), found.stale_days(day("2027-01-05"))), (None, Some(7)));
        // Yang batal, sudah lewat, atau tidak terbaca tidak ikut dihitung di tabel mana pun.
        let accounts = found.accounts(today);
        assert_eq!(accounts[0], ("Retreat".into(), 2, 1, 900_000_000));
        assert_eq!((accounts.len(), accounts.iter().map(|row| row.1).sum::<usize>()), (6, 7));
        assert_eq!(accounts.iter().map(|row| row.2).sum::<usize>(), found.priorities(today).len());
        assert_eq!(found.outstanding(today).map(|row| row.1), [1, 2, 0, 3], "acara yang sudah pasti tetap dihitung bila menunggu kita");
        assert_eq!(found.partners(today), [("Negotiating".into(), 1)]);
        assert_eq!(found.owners(today), [("Rani".into(), 3, 2), ("Bayu".into(), 2, 2)]);
    }

    #[test]
    fn dates_need_a_written_meaning_and_contacts_stay_hidden() {
        let near = day("2026-12-17");
        assert_eq!(date("9 Nov", near, true), Some(day("2026-11-09")));
        assert_eq!(date("20 Dec", near, true), Some(day("2025-12-20")), "kontak tidak mungkin di masa depan");
        assert_eq!(date("5 Jan", near, false), Some(day("2027-01-05")));
        for text in ["", "besok", "31 Feb", "1 Jan 27", "Jan 2027"] {
            assert_eq!(date(text, near, false), None, "{text}");
        }
        assert_eq!(deadline("Offer sent 9 Dec, reply due on 20 Dec", near), Some(day("2026-12-20")));
        assert_eq!(deadline("Offer sent 9 Dec", near), None);
        assert_eq!(tidy("+62 812-3456-7890 | Ayu a@b.co"), "nomor •7890   Ayu".replace("   ", " "));
        assert_eq!(tidy("Kontrak 2026-2028, 12 Jan 2027, 30 pax"), "Kontrak 2026-2028, 12 Jan 2027, 30 pax");
        assert_eq!(csv("a,\"b, \"\"c\"\"\nd\"\r\ne,\n"), [vec!["a", "b, \"c\"\nd"], vec!["e", ""]]);
        let moved = EVENTS.replace("Next step", "Summary");
        assert!(Pipeline::read(SOURCE, "2026-12-29T01:00:00Z".parse().unwrap(), &moved, AGENTS).is_err());
        assert!(Pipeline::read(SOURCE, "2026-12-29T01:00:00Z".parse().unwrap(), EVENTS, AGENTS).is_err(), "kosong bukan nol prospek");
        assert!(Pipeline::read(SOURCE, "2026-12-29T01:00:00Z".parse().unwrap(), "<html>login</html>", AGENTS).is_err());
    }

    #[test]
    fn questions_pick_a_view_and_leave_other_topics_alone() {
        for (request, view) in [
            ("Bagaimana pipeline B2B hari ini?", View::Overview),
            ("Prospek mana yang perlu follow-up?", View::FollowUp),
            ("Klien mana yang menunggu balasan?", View::FollowUp),
            ("Apa saran tindakan untuk prioritas B2B?", View::FollowUp),
            ("Siapa penanggung jawab prospek Uluwatu?", View::Owner),
            ("Tenggat B2B yang sudah lewat?", View::Due),
            ("Peluang penjualan terbesar?", View::Opportunity),
        ] {
            assert_eq!(Question::parse(request).map(|question| question.view), Some(view), "{request}");
        }
        for request in [
            "Tampilkan Pick Up Uluwatu rinci per kanal B2B 22 Desember 2026.", "Buat email follow-up untuk klien", "/tim follow up klien",
            "Apa tindak lanjut tamu unhappy?", "Susun agenda rapat", "Rangkum prioritas Sales & Marketing hari ini", "Berapa tayangan LinkedIn?", "Tampilkan Sales Production lengkap Uluwatu 22 Desember 2026.",
        ] {
            assert!(Question::parse(request).is_none(), "{request}");
        }
    }

    #[test]
    fn answers_follow_owner_property_and_client() {
        let today = day("2026-12-30");
        let found = Pipeline::fixture(today).unwrap();
        assert_eq!((found.source.as_str(), found.unread, found.stale_days(today)), ("Fixture sintetis", 0, None));
        let ask = |text: &str| found.answer(&Question::parse(text).unwrap(), today);
        let all = ask("Prospek mana yang perlu follow-up?");
        assert!(all.contains("Balas hari ini") && all.contains("Hubungi lagi") && all.contains("Langkah tercatat"), "{all}");
        let canggu = ask("Prospek Canggu mana yang perlu follow-up?");
        assert!(canggu.contains("GRÜN Canggu") && canggu.len() < all.len(), "{canggu}");
        assert!(ask("Siapa penanggung jawab pipeline?").contains("| belum tercatat |"));
        let bayu = ask("Peluang terbesar B2B milik Bayu?");
        assert!(bayu.contains("· Bayu") && bayu.contains("Contoh Retret Yoga") && !bayu.contains("pemilik Rani"), "{bayu}");
        let name = &found.priorities(today)[0].0.name;
        let detail = found.answer(&Question::about(&format!("Bagaimana dengan {name}?"), &found).unwrap(), today);
        assert!(detail.starts_with(&format!("### {name}")) && detail.contains("- Tenggat: ") && detail.contains("- Giliran: kita"), "{detail}");
        assert!(Question::about(&format!("Tulis email ke {name}"), &found).is_none());
    }
}
