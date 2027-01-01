//! Antrean kotak masuk GRÜN Mail: berapa email masuk, dibalas, dan masih menunggu. Hanya jumlah per kategori, tanpa
//! pengirim, subjek, atau isi. Kotak masuknya menunggu izin (C3). Kontraknya `contracts/mail-queue-v1.schema.json`.

use crate::{
    briefing::day,
    consent::Source,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, shown},
    sales_production::WITA,
    sales_scope::DateRange,
};
use anyhow::{Result, ensure};
use chrono::{DateTime, Days, FixedOffset, NaiveDate};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeSet;

const CATEGORIES: [(&str, &str); 5] = [("booking", "Booking"), ("event", "Event dan grup"), ("travel-agent", "Travel agent"), ("complaint", "Keluhan"), ("other", "Lainnya")];
const AGES: [(&str, &str); 4] = [("under-4h", "0–4 jam"), ("4-24h", "4–24 jam"), ("1-3d", "1–3 hari"), ("over-3d", "> 3 hari")];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Day {
    business_date: NaiveDate,
    category: String,
    received: u64,
    answered: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Waiting {
    category: String,
    age: String,
    messages: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Queue {
    as_of: DateTime<FixedOffset>,
    days: Vec<Day>,
    waiting: Vec<Waiting>,
}

pub(super) struct Mail {
    source: String,
    queue: Queue,
}

fn queue(text: &str) -> Result<Queue> {
    let found: Queue = serde_json::from_str(text)?;
    let known = |name: &str| CATEGORIES.iter().any(|(id, _)| *id == name);
    let (mut days, mut ages) = (BTreeSet::new(), BTreeSet::new());
    for row in &found.days {
        ensure!(known(&row.category) && days.insert((row.business_date, &row.category)), "Kategori email tidak dikenal atau barisnya ganda.");
        ensure!(row.answered <= row.received, "Email yang dibalas melebihi email yang masuk.");
    }
    for row in &found.waiting {
        ensure!(known(&row.category) && AGES.iter().any(|(id, _)| *id == row.age) && ages.insert((&row.category, &row.age)), "Umur antrean email tidak dikenal atau barisnya ganda.");
    }
    Ok(found)
}

impl Mail {
    pub(super) fn fixture(today: NaiveDate) -> Result<Self> {
        #[derive(Deserialize)]
        struct Fixture {
            source: String,
            categories: Vec<String>,
            days: Vec<Vec<[u64; 2]>>,
            waiting: Vec<Vec<u64>>,
        }
        let found: Fixture = serde_json::from_str(include_str!("../../fixtures/mail-queue.json"))?;
        ensure!(found.source == "Fixture sintetis", "Fixture kotak masuk harus berlabel sintetis.");
        let start = today - Days::new(found.days.len() as u64);
        let days: Vec<_> = found.days.iter().enumerate().flat_map(|(at, row)| found.categories.iter().zip(row).map(move |(category, [received, answered])| json!({
            "business_date": start + Days::new(at as u64), "category": category, "received": received, "answered": answered,
        }))).collect();
        let waiting: Vec<_> = found.categories.iter().zip(&found.waiting).flat_map(|(category, row)| AGES.iter().zip(row).map(move |((age, _), messages)| json!({"category": category, "age": age, "messages": messages}))).collect();
        Ok(Self { source: found.source, queue: queue(&json!({"as_of": format!("{today}T08:00:00+08:00"), "days": days, "waiting": waiting}).to_string())? })
    }

    pub(super) fn document(&self, today: NaiveDate) -> Document {
        let range = DateRange { start: today - Days::new(14), end: today - Days::new(1) };
        let mut out = Document::new(Kind::Mailbox, "GRÜN Resorts", "tanggal email masuk WITA", range.start, range.end);
        out.synthetic = self.source == "Fixture sintetis";
        out.sources = vec![Source::Mail];
        let old = |age: &str| ["1-3d", "over-3d"].contains(&age);
        let count = |keep: &dyn Fn(&Waiting) -> bool| self.queue.waiting.iter().filter(|row| keep(row)).map(|row| row.messages).sum::<u64>();
        let within = |row: &&Day| (range.start..=range.end).contains(&row.business_date);
        let (received, answered) = self.queue.days.iter().filter(within).fold((0, 0), |sum, row| (sum.0 + row.received, sum.1 + row.answered));
        let complete = range.dates().all(|date| self.queue.days.iter().any(|row| row.business_date == date));
        for (label, unit, value) in [
            ("Menunggu balasan", Unit::Count, json!(count(&|_| true))), ("Lebih dari 24 jam", Unit::Count, json!(count(&|row| old(&row.age)))),
            ("Email masuk", Unit::Count, json!(complete.then_some(received))), ("Sudah dibalas", Unit::Percent, json!((complete && received > 0).then(|| answered as f64 / received as f64 * 100.0))),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        out.sections.push(Section::new("Antrean menurut umur", Table::new(&[("Umur", Unit::Text), ("Menunggu", Unit::Count), ("Keluhan", Unit::Count)],
            AGES.iter().map(|(id, label)| vec![json!(label), json!(count(&|row| row.age == *id)), json!(count(&|row| row.age == *id && row.category == "complaint"))]).collect()))
            .chart(ChartSpec::ranking("Email yang menunggu balasan", "Berapa email yang sudah menunggu terlalu lama?", &[1, 2]).ordered()));
        let mut kinds: Vec<_> = CATEGORIES.iter().map(|(id, label)| (*label, count(&|row| row.category == *id && old(&row.age)), count(&|row| row.category == *id))).collect();
        kinds.sort_by_key(|row| std::cmp::Reverse((row.1, row.2)));
        out.sections.push(Section::new("Antrean menurut jenis", Table::new(&[("Jenis", Unit::Text), ("Lebih dari 24 jam", Unit::Count), ("Menunggu", Unit::Count)],
            kinds.iter().map(|(label, late, all)| vec![json!(label), json!(late), json!(all)]).collect()))
            .chart(ChartSpec::ranking("Email yang menunggu menurut jenis", "Jenis email mana yang harus dibalas lebih dulu?", &[1, 2])));
        out.sections.push(Section::new("Masuk dan dibalas per hari", Table::new(&[("Tanggal", Unit::Text), ("Masuk", Unit::Count), ("Dibalas", Unit::Count)],
            range.dates().map(|date| {
                let rows: Vec<_> = self.queue.days.iter().filter(|row| row.business_date == date).collect();
                let sum = |of: fn(&Day) -> u64| (!rows.is_empty()).then(|| rows.iter().map(|row| of(row)).sum::<u64>());
                vec![json!(date.to_string()), json!(sum(|row| row.received)), json!(sum(|row| row.answered))]
            }).collect())).chart(ChartSpec::line("Email masuk dan dibalas per hari", "Hari mana yang balasannya tertinggal?", &[1, 2])));
        let late = count(&|row| old(&row.age));
        let complaints = count(&|row| old(&row.age) && row.category == "complaint");
        out.findings.push(if late > 0 { format!("{} email menunggu lebih dari 24 jam.", shown(&json!(late), Unit::Count).unwrap_or_default()) } else { "Tidak ada email yang menunggu lebih dari 24 jam.".into() });
        if complaints > 0 {
            out.findings.push(format!("{complaints} di antaranya keluhan."));
            out.recommendations.push("Balas keluhan yang menunggu lebih dari 24 jam lebih dulu.".into());
        }
        if let Some((label, _, _)) = kinds.first().filter(|row| row.1 > 0) {
            out.recommendations.push(format!("Tunjuk petugas untuk email {} yang sudah lewat 24 jam.", label.to_lowercase()));
        }
        if out.recommendations.is_empty() {
            out.recommendations.push("Pertahankan balasan di bawah 24 jam.".into());
        }
        if !complete {
            out.missing.push(Missing { title: "Email masuk".into(), reason: "Sebagian tanggal belum dimuat, jadi totalnya ditahan.".into() });
        }
        out.missing.push(Missing { title: "Isi email".into(), reason: "Pengirim, subjek, dan isi tidak dibaca. Aplikasi tidak membalas email.".into() });
        let at = self.queue.as_of.with_timezone(&WITA);
        out.origins.push(Origin { name: self.source.clone(), agent: Kind::Mailbox.reader().into(), time: Some(format!("dibaca {} {} WITA", day(at.date_naive()), at.format("%H:%M"))), status: if complete { COMPLETE } else { PARTIAL }.into(), scope: "Jumlah email per jenis dan umur antrean".into() });
        out.settle();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_queue_counts_messages_and_refuses_their_content() {
        let today = "2027-01-02".parse().unwrap();
        let out = Mail::fixture(today).unwrap().document(today);
        out.validate().unwrap();
        // Fixture per jenis: 6 + 6 + 2 + 2 + 3 menunggu; 4 berumur 1–3 hari (1 keluhan) dan 1 lebih dari 3 hari.
        assert_eq!(out.kpis[..2].iter().map(|kpi| kpi.value.clone()).collect::<Vec<_>>(), [json!(19), json!(5)]);
        assert_eq!(out.findings[1], "1 di antaranya keluhan.");
        let row = |extra: &str| format!(r#"{{"as_of":"2027-01-02T08:00:00+08:00","days":[{{"business_date":"2027-01-01","category":"booking","received":2,"answered":1{extra}}}],"waiting":[]}}"#);
        assert!(queue(&row("")).is_ok());
        for bad in [",\"subject\":\"x\"", ",\"from\":\"a@b.co\""] {
            assert!(queue(&row(bad)).is_err(), "{bad}");
        }
        assert!(queue(&row("").replace("\"answered\":1", "\"answered\":3")).is_err());
        assert!(queue(&row("").replace("booking", "gaji")).is_err());
    }
}
