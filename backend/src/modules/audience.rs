//! Website dan WhatsApp untuk Paid Media. Setiap funnel memakai satu sumber, satu periode, dan satu satuan hitung: sesi
//! untuk website, percakapan untuk WhatsApp. Keduanya tidak disambung ke booking VHP, karena belum ada kunci penghubung.
//! Kontraknya `contracts/web-funnel-v1.schema.json` dan `contracts/whatsapp-hourly-v1.schema.json`.

use crate::{
    consent::Source,
    reporting,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, shown},
    sales_scope::DateRange,
};
use anyhow::{Context, Result, ensure};
use chrono::{Days, NaiveDate};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) const WEB_UNAVAILABLE: &str = "Menunggu persetujuan sumber Google Analytics. Jumlah sesi sudah ada di database, tetapi role pembaca aplikasi belum diberi akses, dan tahap booking engine serta checkout belum dimuat.";
pub(super) const WHATSAPP_UNAVAILABLE: &str = "Menunggu persetujuan pemilik data WhatsApp. Jumlah percakapan per jam sudah ada di database, tetapi role pembaca aplikasi belum diberi akses.";

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct WebDay {
    business_date: NaiveDate,
    sessions: u64,
    paid_sessions: u64,
    engine_sessions: u64,
    checkout_sessions: u64,
    purchase_sessions: u64,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChatHour {
    business_date: NaiveDate,
    hour: u32,
    guest_chats: u64,
    room_enquiries: u64,
    confirmed_enquiries: u64,
}

pub(super) struct Web {
    source: String,
    days: Vec<WebDay>,
}

pub(super) struct WhatsApp {
    source: String,
    hours: Vec<ChatHour>,
}

#[derive(Deserialize)]
struct Fixture {
    source: String,
    web: Vec<[u64; 5]>,
    whatsapp: Vec<Vec<[u64; 3]>>,
}

fn sample() -> Result<Fixture> {
    let found: Fixture = serde_json::from_str(include_str!("../../fixtures/audience.json"))?;
    ensure!(found.source == "Fixture sintetis", "Fixture website dan WhatsApp harus berlabel sintetis.");
    Ok(found)
}

fn dated(length: usize, end: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    (end - Days::new(length as u64 - 1)).iter_days().take(length)
}

fn web(json: &str, asked: DateRange) -> Result<Vec<WebDay>> {
    let days: Vec<WebDay> = serde_json::from_str(json).context("Data website tidak sesuai kontraknya.")?;
    let mut dates = BTreeSet::new();
    for day in &days {
        ensure!((asked.start..=asked.end).contains(&day.business_date) && dates.insert(day.business_date), "Data website memuat tanggal ganda atau di luar permintaan.");
        let steps = [day.sessions, day.engine_sessions, day.checkout_sessions, day.purchase_sessions];
        ensure!(steps.is_sorted_by(|before, after| before >= after) && day.paid_sessions <= day.sessions, "Tahap website melebihi tahap sebelumnya, jadi sesinya tidak dihitung dari kelompok yang sama.");
    }
    Ok(days)
}

fn whatsapp(json: &str, asked: DateRange) -> Result<Vec<ChatHour>> {
    let hours: Vec<ChatHour> = serde_json::from_str(json).context("Data WhatsApp tidak sesuai kontraknya.")?;
    let mut seen = BTreeSet::new();
    for row in &hours {
        ensure!((asked.start..=asked.end).contains(&row.business_date) && row.hour < 24 && seen.insert((row.business_date, row.hour)), "Data WhatsApp memuat jam ganda atau di luar permintaan.");
        ensure!(row.confirmed_enquiries <= row.room_enquiries && row.room_enquiries <= row.guest_chats, "Permintaan kamar melebihi percakapannya.");
    }
    Ok(hours)
}

/// Periode sepanjang itu, tepat sebelumnya.
fn earlier(range: DateRange) -> DateRange {
    let length = Days::new(range.dates().count() as u64);
    DateRange { start: range.start - length, end: range.end - length }
}

/// Jumlah satu periode. Kosong bila satu tanggal saja belum tersedia.
fn total<const N: usize>(range: DateRange, of: impl Fn(NaiveDate) -> Option<[u64; N]>) -> Option<[u64; N]> {
    range.dates().map(of).try_fold([0; N], |sum, day| day.map(|day| std::array::from_fn(|at| sum[at] + day[at])))
}

fn share(part: u64, whole: u64) -> Option<f64> {
    (whole > 0).then(|| part as f64 / whole as f64 * 100.0)
}

fn change(now: u64, before: u64) -> Option<f64> {
    (before > 0).then(|| (now as f64 / before as f64 - 1.0) * 100.0)
}

fn say(value: Value, unit: Unit) -> String {
    shown(&value, unit).unwrap_or_default()
}

/// Tahap yang dibaca dari kelompok hitungan yang sama.
struct Funnel<'a> {
    unit: &'a str,
    steps: Vec<&'a str>,
    now: Option<Vec<u64>>,
    before: Option<Vec<u64>>,
    /// Keterangan tambahan di bawah tabel tahap.
    note: String,
}

impl Funnel<'_> {
    fn sections(&self, title: &str, purpose: &str, out: &mut Document) {
        let Some(now) = &self.now else { return };
        let first = now[0];
        let rows = self.steps.iter().enumerate().map(|(at, step)| vec![
            json!(step), json!(now[at]), json!((at > 0).then(|| share(now[at], now[at - 1])).flatten()), json!(share(now[at], first)),
        ]).collect();
        out.sections.push(Section::new(title, Table::new(&[("Tahap", Unit::Text), (self.unit, Unit::Count), ("Lanjut dari tahap sebelumnya", Unit::Percent), ("Porsi dari tahap pertama", Unit::Percent)], rows))
            .chart(ChartSpec::ranking(&format!("{} per tahap", self.unit), purpose, &[1, 2]).ordered())
            .note(format!("Semua tahap dihitung dari kelompok, sumber, dan periode yang sama.{}", self.note)));
        if let Some(before) = &self.before {
            let rows: Vec<_> = self.steps.iter().enumerate().map(|(at, step)| vec![json!(step), json!(change(now[at], before[at])), json!(now[at]), json!(before[at])]).collect();
            if rows.iter().any(|row| row[1].is_number()) {
                out.sections.push(Section::new("Perubahan per tahap", Table::new(&[("Tahap", Unit::Text), ("Perubahan", Unit::Change), ("Periode ini", Unit::Count), ("Periode sebelumnya", Unit::Count)], rows))
                    .chart(ChartSpec::diverging("Perubahan terhadap periode sebelumnya", "Tahap mana yang naik atau turun?", &[1], "Periode sebelumnya").ordered()));
            }
        }
        // Tahap yang paling banyak ditinggalkan, menurut porsi yang lanjut.
        if let Some((at, kept)) = (1..now.len()).filter_map(|at| Some((at, share(now[at], now[at - 1])?))).min_by(|a, b| a.1.total_cmp(&b.1)) {
            out.findings.push(format!("Paling banyak berhenti sebelum “{}”: hanya {} yang lanjut dari “{}”.", self.steps[at], say(json!(kept), Unit::Percent), self.steps[at - 1]));
            out.recommendations.push(format!("Periksa langkah dari “{}” ke “{}” lebih dulu.", self.steps[at - 1], self.steps[at]));
        }
    }
}

impl Web {
    pub(super) fn fixture(end: NaiveDate) -> Result<Self> {
        let found = sample()?;
        let rows: Vec<_> = dated(found.web.len(), end).zip(&found.web).map(|(date, [sessions, paid, engine, checkout, purchase])| json!({
            "business_date": date, "sessions": sessions, "paid_sessions": paid, "engine_sessions": engine, "checkout_sessions": checkout, "purchase_sessions": purchase,
        })).collect();
        let asked = DateRange { start: end - Days::new(rows.len() as u64 - 1), end };
        Ok(Self { source: found.source, days: web(&json!(rows).to_string(), asked)? })
    }

    pub(super) fn document(&self, range: DateRange) -> Document {
        let mut out = Document::new(Kind::Audience, "GRÜN Resorts", "tanggal sesi WITA", range.start, range.end);
        out.title = "Website dan funnel · GRÜN Resorts".into();
        out.synthetic = self.source == "Fixture sintetis";
        out.sources = vec![Source::Website];
        let day = |date: NaiveDate| self.days.iter().find(|day| day.business_date == date);
        let sum = |range| total(range, |date| day(date).map(|day| [day.sessions, day.engine_sessions, day.checkout_sessions, day.purchase_sessions, day.paid_sessions]));
        let (now, before) = (sum(range), sum(earlier(range)));
        let converted = |found: Option<[u64; 5]>| found.and_then(|found| share(found[3], found[0]));
        for (label, unit, value) in [
            ("Sesi website", Unit::Count, json!(now.map(|found| found[0]))),
            ("Porsi sesi berbayar", Unit::Percent, json!(now.and_then(|found| share(found[4], found[0])))),
            ("Transaksi menurut Google Analytics", Unit::Count, json!(now.map(|found| found[3]))),
            ("Booking conversion", Unit::Percent, json!(converted(now))),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        out.sections.push(Section::new("Sesi per hari", Table::new(&[("Tanggal", Unit::Text), ("Tidak berbayar", Unit::Count), ("Berbayar", Unit::Count)],
            range.dates().map(|date| vec![json!(date.to_string()), json!(day(date).map(|day| day.sessions - day.paid_sessions)), json!(day(date).map(|day| day.paid_sessions))]).collect()))
            .chart(ChartSpec::line("Sesi website per hari", "Apakah kunjungan website datang dari iklan?", &[1, 2])));
        let steps = |found: Option<[u64; 5]>| found.map(|found| found[..4].to_vec());
        Funnel { unit: "Sesi", steps: vec!["Sesi website", "Buka booking engine", "Mulai memesan", "Transaksi tercatat"], now: steps(now), before: steps(before),
            note: converted(before).map_or_else(String::new, |before| format!(" Booking conversion periode sebelumnya {}.", say(json!(before), Unit::Percent))) }
            .sections("Funnel website", "Di tahap mana pengunjung berhenti?", &mut out);
        if let (Some(now), Some(before)) = (converted(now), converted(before)) {
            out.findings.push(format!("Booking conversion {}, periode sebelumnya {}.", say(json!(now), Unit::Percent), say(json!(before), Unit::Percent)));
        }
        out.missing.push(Missing { title: "Revenue website".into(), reason: "Mata uang di Google Analytics belum dipastikan, jadi nilainya tidak ditampilkan.".into() });
        out.missing.push(Missing { title: "Hubungan dengan booking VHP".into(), reason: "Transaksi Google Analytics dan booking VHP belum punya kunci penghubung, jadi tidak dijumlahkan atau dibandingkan.".into() });
        finish(&mut out, &self.source, now.is_some(), "Sesi per tanggal dan tahap, tanpa data pengunjung");
        out
    }
}

/// [W4] Penandaan percakapan mati pada rentang ini, jadi tidak dipakai sebagai pembanding.
fn unmarked(range: DateRange) -> bool {
    let (start, end) = (NaiveDate::from_ymd_opt(2026, 11, 28).expect("tanggal tetap"), NaiveDate::from_ymd_opt(2026, 12, 5).expect("tanggal tetap"));
    range.start <= end && range.end >= start
}

impl WhatsApp {
    pub(super) fn fixture(end: NaiveDate) -> Result<Self> {
        let found = sample()?;
        let rows: Vec<_> = dated(found.whatsapp.len(), end).zip(&found.whatsapp).flat_map(|(date, hours)| hours.iter().enumerate().map(move |(hour, [chats, rooms, confirmed])| json!({
            "business_date": date, "hour": hour, "guest_chats": chats, "room_enquiries": rooms, "confirmed_enquiries": confirmed,
        }))).collect();
        let asked = DateRange { start: end - Days::new(found.whatsapp.len() as u64 - 1), end };
        Ok(Self { source: found.source, hours: whatsapp(&json!(rows).to_string(), asked)? })
    }

    fn day(&self, date: NaiveDate) -> Option<[u64; 3]> {
        // Hari tanpa satu baris pun belum dimuat. Jam yang kosong di hari yang ada berarti tidak ada percakapan.
        self.hours.iter().filter(|row| row.business_date == date).map(|row| [row.guest_chats, row.room_enquiries, row.confirmed_enquiries]).reduce(|sum, row| std::array::from_fn(|at| sum[at] + row[at]))
    }

    pub(super) fn document(&self, range: DateRange) -> Document {
        let mut out = Document::new(Kind::Audience, "GRÜN Resorts", "pesan pertama WITA", range.start, range.end);
        out.title = "WhatsApp enquiries · GRÜN Resorts".into();
        out.synthetic = self.source == "Fixture sintetis";
        out.sources = vec![Source::Whatsapp];
        let last = earlier(range);
        let now = total(range, |date| self.day(date));
        let before = total(last, |date| self.day(date)).filter(|_| !unmarked(last));
        for (label, unit, value) in [
            ("Chat tamu", Unit::Count, json!(now.map(|found| found[0]))),
            ("Permintaan kamar", Unit::Count, json!(now.map(|found| found[1]))),
            ("Terkonfirmasi di chat", Unit::Count, json!(now.map(|found| found[2]))),
            ("Permintaan yang terkonfirmasi", Unit::Percent, json!(now.and_then(|found| share(found[2], found[1])))),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        out.sections.push(Section::new("Percakapan per hari", Table::new(&[("Tanggal", Unit::Text), ("Chat tamu", Unit::Count), ("Permintaan kamar", Unit::Count)],
            range.dates().map(|date| { let day = self.day(date); vec![json!(date.to_string()), json!(day.map(|day| day[0])), json!(day.map(|day| day[1]))] }).collect()))
            .chart(ChartSpec::line("Percakapan baru per hari", "Hari mana yang paling banyak permintaan kamar?", &[1, 2])));
        Funnel { unit: "Percakapan", steps: vec!["Chat tamu", "Tanya kamar", "Terkonfirmasi"], now: now.map(Vec::from), before: before.map(Vec::from), note: String::new() }
            .sections("Tahap percakapan", "Berapa percakapan yang sampai terkonfirmasi?", &mut out);
        if now.is_some() {
            let blocks: Vec<_> = (0..8).map(|block| {
                let rows = self.hours.iter().filter(|row| (range.start..=range.end).contains(&row.business_date) && row.hour / 3 == block);
                let (chats, rooms) = rows.fold((0, 0), |sum, row| (sum.0 + row.guest_chats, sum.1 + row.room_enquiries));
                (format!("{:02}.00–{:02}.59", block * 3, block * 3 + 2), chats, rooms)
            }).collect();
            out.sections.push(Section::new("Menurut jam", Table::new(&[("Jam WITA", Unit::Text), ("Permintaan kamar", Unit::Count), ("Chat tamu", Unit::Count)],
                blocks.iter().map(|(label, chats, rooms)| vec![json!(label), json!(rooms), json!(chats)]).collect()))
                .chart(ChartSpec::ranking("Permintaan kamar menurut jam", "Jam berapa tim perlu siap menjawab?", &[1, 2]).ordered()));
            if let Some((label, _, rooms)) = blocks.iter().max_by_key(|(_, _, rooms)| *rooms).filter(|(_, _, rooms)| *rooms > 0) {
                out.findings.push(format!("Permintaan kamar terbanyak pukul {label}: {} percakapan.", say(json!(rooms), Unit::Count)));
                out.recommendations.push(format!("Pastikan petugas tersedia pukul {label}."));
            }
        }
        if before.is_none() {
            out.missing.push(Missing { title: "Perbandingan periode".into(), reason: if unmarked(last) { "Penandaan percakapan mati pada 28 November sampai 5 Desember 2026, jadi periode sebelumnya tidak dipakai sebagai pembanding." } else { "Periode sebelumnya belum dimuat seluruhnya." }.into() });
        }
        out.missing.push(Missing { title: "Hubungan dengan booking VHP".into(), reason: "“Terkonfirmasi di chat” berasal dari penandaan percakapan. Angkanya tidak dijumlahkan dengan booking VHP.".into() });
        finish(&mut out, &self.source, now.is_some(), "Jumlah percakapan per jam, tanpa nomor telepon, nama, atau isi pesan");
        out
    }
}

fn finish(out: &mut Document, source: &str, complete: bool, scope: &str) {
    if out.findings.is_empty() {
        out.findings.push("Sebagian tanggal belum tersedia, jadi total dan tahapnya ditahan.".into());
    }
    if out.recommendations.is_empty() {
        out.recommendations.push("Lengkapi tanggal yang belum tersedia sebelum membandingkan periode.".into());
    }
    out.origins.push(Origin { name: source.into(), agent: reporting::DESK.into(), time: None, status: if complete { COMPLETE } else { PARTIAL }.into(), scope: scope.into() });
    out.settle();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(start: &str, end: &str) -> DateRange {
        DateRange { start: start.parse().unwrap(), end: end.parse().unwrap() }
    }

    fn section(out: &Document, title: &str) -> Option<Value> {
        out.public()["sections"].as_array().unwrap().iter().find(|section| section["title"] == title).cloned()
    }

    #[test]
    fn every_website_step_comes_from_the_same_sessions() {
        let asked = range("2026-12-26", "2027-01-01");
        let out = Web::fixture(asked.end).unwrap().document(asked);
        out.validate().unwrap();
        let funnel = section(&out, "Funnel website").unwrap();
        let steps: Vec<f64> = funnel["chart"]["measures"][0]["series"][0]["values"].as_array().unwrap().iter().map(|value| value.as_f64().unwrap()).collect();
        assert!(steps.len() == 4 && steps.is_sorted_by(|a, b| a >= b), "{steps:?}");
        assert_eq!(out.kpis[3].value.as_f64().unwrap(), steps[3] / steps[0] * 100.0);
        // Tahap yang lebih besar daripada tahap sebelumnya berarti populasinya berbeda.
        let row = |engine: u64| json!([{"business_date": "2026-12-26", "sessions": 10, "paid_sessions": 2, "engine_sessions": engine, "checkout_sessions": 1, "purchase_sessions": 0}]).to_string();
        assert!(web(&row(5), asked).is_ok() && web(&row(11), asked).is_err());
        assert!(web(&row(5).replace("\"sessions\"", "\"email\":\"x\",\"sessions\""), asked).is_err());
    }

    #[test]
    fn a_missing_day_withholds_the_funnel() {
        let asked = range("2026-12-26", "2027-01-01");
        let mut found = Web::fixture(asked.end).unwrap();
        found.days.retain(|day| day.business_date != asked.end);
        let out = found.document(asked);
        out.validate().unwrap();
        assert!(out.kpis.iter().all(|kpi| kpi.value.is_null()) && section(&out, "Funnel website").is_none());
    }

    #[test]
    fn chats_are_not_compared_with_the_days_without_labels() {
        // 7 hari terakhir dibanding 19–25 Desember: boleh. 30 hari terakhir dibanding 3 November–2 Desember: tidak.
        let week = range("2026-12-26", "2027-01-01");
        let month = range("2026-12-03", "2027-01-01");
        let found = WhatsApp::fixture(week.end).unwrap();
        let (short, long) = (found.document(week), found.document(month));
        short.validate().unwrap();
        long.validate().unwrap();
        assert!(section(&short, "Perubahan per tahap").is_some());
        assert!(section(&long, "Perubahan per tahap").is_none());
        assert!(long.missing.iter().any(|gap| gap.title == "Perbandingan periode" && gap.reason.contains("28 November")));
        // Jumlah menurut jam sama dengan jumlah menurut hari.
        let hours = section(&short, "Menurut jam").unwrap();
        let rooms: f64 = hours["chart"]["measures"][0]["series"][0]["values"].as_array().unwrap().iter().map(|value| value.as_f64().unwrap()).sum();
        assert_eq!(rooms, short.kpis[1].value.as_f64().unwrap());
    }

    #[test]
    fn personal_data_in_chats_is_refused() {
        let asked = range("2026-12-26", "2026-12-26");
        let row = |more: &str| format!(r#"[{{"business_date":"2026-12-26","hour":9,"guest_chats":3,"room_enquiries":2,"confirmed_enquiries":1{more}}}]"#);
        assert!(whatsapp(&row(""), asked).is_ok());
        for more in [r#","phone":"x""#, r#","message":"x""#, r#","name":"x""#] {
            assert!(whatsapp(&row(more), asked).is_err(), "{more}");
        }
        assert!(whatsapp(&row("").replace("\"room_enquiries\":2", "\"room_enquiries\":4"), asked).is_err());
    }
}
