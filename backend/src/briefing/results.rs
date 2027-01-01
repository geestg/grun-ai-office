//! Hasil kerja terjadwal setiap agen, disusun dari versi briefing tersimpan. Sumber data tidak dibaca,
//! jadi halaman Koordinator dapat memperbaruinya sesering mungkin tanpa menambah beban jadwal.

use super::{Item, Stored, Topic, moment, notice::agent};
use crate::{
    google_hotels::PriceCheck,
    parity,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, linkedin_document, shown},
    sales_blocks::charts,
    sales_scope::DateRange,
};
use anyhow::{Result, ensure};
use chrono::{DateTime, FixedOffset};
use grun_ai_office::linkedin_report::PAGES;
use serde_json::{Map, Value, json};

pub(crate) const REVENUE: &str = "revenue-yield";
pub(crate) const SOCIAL: &str = "social-media";
/// Agen yang bekerja mengikuti jadwal briefing. Agen lain hanya bekerja bila diminta.
const SCHEDULED: [&str; 3] = [REVENUE, parity::AGENT, SOCIAL];

/// Satu hasil yang pertama kali terbit pada satu versi briefing.
pub(crate) struct Outcome {
    pub(crate) agent: &'static str,
    pub(crate) document: Document,
    /// Pemeriksaan terakhir yang masih menghasilkan isi yang sama.
    pub(crate) checked_at: DateTime<FixedOffset>,
}

impl Stored {
    /// Hasil satu agen pada versi ini. `None` bila sumbernya tidak memberi angka.
    fn result(&self, by: &str) -> Option<Document> {
        let document = match by {
            REVENUE => self.pick_up_result()?,
            parity::AGENT => PriceCheck::stored(self.prices.as_ref()?)?.document(None, self.briefing.date)?,
            SOCIAL => self.linkedin_result()?,
            _ => return None,
        };
        let id = format!("{}.{by}", self.briefing.id);
        let document = document.scheduled(id, self.briefing.created_at, self.briefing.synthetic);
        // Aturan yang sama dengan laporan yang diminta: angka di kalimat harus ada di tabelnya.
        document
            .validate()
            .inspect_err(|error| eprintln!("Hasil {by} versi {}: {error:#}", self.briefing.id))
            .is_ok()
            .then_some(document)
    }

    fn board(&self) -> Document {
        self.document().scheduled(self.briefing.id.clone(), self.briefing.created_at, self.briefing.synthetic)
    }

    fn items(&self, by: &'static str) -> impl Iterator<Item = &Item> {
        self.briefing.items.iter().filter(move |item| agent(item.topic) == by)
    }

    fn pick_up_result(&self) -> Option<Document> {
        let sales = self.sales.as_ref()?;
        let totals = sales["totals"].as_object()?;
        let main = self.items(REVENUE).find(|item| item.topic == Topic::Penjualan)?;
        let mut out = Document::new(Kind::PickUp, main.property.clone(), "tanggal booking WITA", main.period_start, main.period_end);
        for (label, unit, key) in [
            ("Booking", Unit::Count, "bookings"), ("Room nights", Unit::Count, "room_nights"),
            ("Revenue booked", Unit::Idr, "revenue_idr"), ("ADR", Unit::Idr, "adr_idr"),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value: charts::amount(&totals[key]) });
        }
        let rows = |key: &str| sales[key].as_array().map(Vec::as_slice).unwrap_or_default();
        // Satu tanggal bukan tren.
        out.sections.extend(charts::days(sales).filter(Section::charted));
        match charts::channels(sales) {
            Some(channels) => out.sections.push(channels),
            None => out.sections.push(Section::new("Produksi", Table::new(
                &[("Ukuran", Unit::Text), ("Jumlah", Unit::Count)],
                vec![vec![json!("Booking"), totals["bookings"].clone()], vec![json!("Room nights"), totals["room_nights"].clone()]],
            )).chart(ChartSpec::ranking("Booking dan room nights", "Berapa produksi hari itu?", &[1]))),
        }
        out.sections.extend(charts::groups(sales));
        out.sections.extend(charts::comparisons(sales));
        for item in self.items(REVENUE) {
            self.add(&mut out, item);
        }
        // Baru setelah semua topik terbaca: temuan berikutnya bisa membawa tindakannya sendiri.
        if out.recommendations.is_empty() {
            out.recommendations.push("Tidak ada tindakan mendesak dari sumber yang terbaca.".into());
        }
        // Setelah kalimat utama: kanal penyumbang terbesar, dari tabel Channels di atas.
        if let Some(top) = rows("channels").first().filter(|row| rows("channels").len() > 1 && row["revenue_idr"].as_f64().is_some_and(|revenue| revenue > 0.0))
            && let (Some(label), Some(revenue), Some(share)) = (top["label"].as_str(), shown(&top["revenue_idr"], Unit::Idr), shown(&top["share"], Unit::Percent))
        {
            out.findings.insert(out.findings.len().min(1), format!("Kanal terbesar {label}: revenue {revenue}, {share} dari total."));
        }
        for gap in rows("gaps") {
            let (Some(title), Some(reason)) = (gap["block"].as_str(), gap["needs"].as_str()) else { continue };
            // Kekosongan yang mengenai Pick Up saja; daftar lengkapnya ada di Morning Board.
            if title.starts_with("Pembanding") {
                out.missing.push(Missing { title: title.into(), reason: reason.into() });
            }
        }
        out.settle();
        Some(out)
    }

    /// Sales Production lengkap dari angka yang tersimpan bersama versi ini.
    pub(crate) fn sales_document(&self) -> Option<Document> {
        let sales = self.sales.as_ref()?;
        let mut out = self.pick_up_result()?;
        out.sections.extend(charts::matrix(sales));
        out.sections.extend(charts::by_channel(sales));
        out.sections.extend(charts::fill(sales));
        out.sections.extend(charts::nights(sales));
        for gap in sales["gaps"].as_array().into_iter().flatten() {
            let (Some(title), Some(reason)) = (gap["block"].as_str(), gap["needs"].as_str()) else { continue };
            if !out.missing.iter().any(|known| known.title == title) {
                out.missing.push(Missing { title: title.into(), reason: reason.into() });
            }
        }
        out.settle();
        Some(out)
    }

    /// Temuan, tindakan, angka, dan sumber satu topik. Kalimatnya sama dengan Morning Board.
    fn add(&self, out: &mut Document, item: &Item) {
        out.findings.push(item.finding.clone());
        if let Some(action) = &item.action {
            out.recommendations.push(action.clone());
        }
        for source in &item.sources {
            if !out.sources.contains(source) {
                out.sources.push(*source);
            }
        }
        if !item.figures.is_empty() {
            let mut rows: Vec<_> = item.figures.iter().map(|figure| vec![json!(figure.label), json!(figure.value)]).collect();
            // Angka utama bisa berupa jumlah yang tidak ditulis pada rinciannya.
            if let Some(lead) = item.lead.as_ref().filter(|lead| item.figures.iter().all(|figure| figure.value != lead.value)) {
                rows.insert(0, vec![json!(lead.unit), json!(lead.value)]);
            }
            out.sections.push(Section::new(&item.title, Table::new(&[("Ukuran", Unit::Text), ("Nilai", Unit::Text)], rows)).note(item.evidence()));
        }
        if let Some(table) = item.table.as_ref().filter(|_| item.topic != Topic::Penjualan) {
            let columns: Vec<_> = table.head.iter().map(|head| (head.as_str(), Unit::Text)).collect();
            out.sections.push(Section::new(&format!("Rincian {}", item.title), Table::new(&columns, table.rows.iter().map(|row| row.iter().map(|cell| json!(cell)).collect()).collect())));
        }
        if let Some(days) = item.stale_days {
            out.missing.push(Missing { title: format!("Kesegaran {}", item.title), reason: format!("Datanya usang {days} hari untuk tanggal briefing ini.") });
        }
        if item.completeness != COMPLETE {
            out.missing.push(Missing { title: item.title.clone(), reason: format!("Sumber menandai data ini {}, jadi angkanya masih bisa berubah.", item.completeness) });
        }
        out.origins.push(Origin {
            name: item.source.clone(),
            agent: "Revenue & Yield".into(),
            time: item.source_time.as_ref().map(|time| format!("{} {time}", item.time_label)),
            status: if item.completeness == COMPLETE && item.stale_days.is_none() { COMPLETE } else { PARTIAL }.into(),
            scope: format!("{}, {}", item.title, item.basis),
        });
    }

    fn linkedin_result(&self) -> Option<Document> {
        let item = self.items(SOCIAL).next()?;
        let range = DateRange { start: item.period_start, end: item.period_end };
        let mut out = linkedin_document(self.linkedin.as_ref()?, range).ok()?;
        // Perbandingan pekan lalu tidak ada di tabel harian, jadi angkanya disertakan sebagai tabel dan grafik sendiri.
        let weeks: Vec<_> = PAGES.iter().filter_map(|(_, name, _)| {
            let count = |label: String| item.figures.iter().find(|figure| figure.label == label)?.value.replace('.', "").parse::<u64>().ok();
            let (now, before) = (count(format!("Tayangan {name}, 7 hari"))?, count(format!("Tayangan {name}, 7 hari sebelumnya"))?);
            let change = (before > 0).then(|| (now as f64 - before as f64) / before as f64 * 100.0);
            Some(vec![json!(name), json!(now), json!(before), json!(change)])
        }).collect();
        out.sections.insert(0, if weeks.is_empty() {
            let rows = item.figures.iter().map(|figure| vec![json!(figure.label), json!(figure.value)]).collect();
            Section::new(WEEKS, Table::new(&[("Ukuran", Unit::Text), ("Nilai", Unit::Text)], rows))
        } else {
            Section::new(WEEKS, Table::new(&[("Akun", Unit::Text), ("7 hari ini", Unit::Count), ("7 hari sebelumnya", Unit::Count), ("Perubahan", Unit::Change)], weeks))
                .chart(ChartSpec::grouped("Tayangan organik, 7 hari ini dan 7 hari sebelumnya", "Apakah tayangan naik atau turun dari pekan lalu?", &[1, 2]))
        }.note(item.headline.clone()));
        out.findings.insert(0, item.finding.clone());
        if let Some(action) = &item.action {
            out.recommendations.insert(0, action.clone());
        }
        Some(out)
    }
}

/// Bagian perbandingan LinkedIn, juga dipakai papan.
const WEEKS: &str = "Dibanding pekan sebelumnya";

impl Stored {
    /// Grafik ringkas setiap temuan di papan, menurut topiknya. Angkanya dari versi yang tersimpan.
    pub(super) fn charts(&self) -> Map<String, Value> {
        let mut out = Map::new();
        let mut put = |topic: Topic, chart: Option<Value>| {
            if let (Some(chart), Value::String(topic)) = (chart, json!(topic)) {
                out.insert(topic, chart);
            }
        };
        put(Topic::Penjualan, self.pick_up_result().and_then(|document| ["Day by Day", "Pick Up Report"].into_iter().find_map(|title| document.chart_named(title))));
        put(Topic::Sosial, self.linkedin_result().and_then(|document| document.chart_named(WEEKS)));
        if let Some(item) = self.items(parity::AGENT).find(|item| item.topic == Topic::Yielding) {
            let prices = self.prices.as_ref().and_then(PriceCheck::stored).and_then(|check| check.document(None, self.briefing.date));
            put(Topic::Yielding, prices.and_then(|document| document.chart_named(item.property.trim_start_matches("GRÜN "))));
        }
        out
    }
}

/// Isi yang menentukan apakah sebuah hasil benar-benar baru. Pembacaan ulang dengan angka yang sama
/// hanya memajukan waktu pemeriksaannya.
fn content(document: &Document) -> [Value; 5] {
    let mut public = document.public();
    // Catatan bagian memuat waktu pemuatan sumber.
    for section in public["sections"].as_array_mut().into_iter().flatten() {
        section["note"] = Value::Null;
        if section["chart"].is_object() {
            section["chart"]["context"] = Value::Null;
        }
    }
    ["kpis", "findings", "recommendations", "sections", "gaps"].map(|key| public[key].clone())
}

/// Morning Board dan hasil setiap agen dari versi tersimpan, urut terbaru lebih dulu.
pub(crate) fn outcomes(recent: &[Stored]) -> Vec<Outcome> {
    let mut found: Vec<Outcome> = Vec::new();
    for by in SCHEDULED {
        let mut last: Option<[Value; 5]> = None;
        let mut mine: Vec<Outcome> = Vec::new();
        // Dari yang terlama, supaya waktu terbitnya adalah saat isinya pertama kali muncul.
        for stored in recent.iter().rev() {
            let Some(document) = stored.result(by) else { continue };
            let now = content(&document);
            if last.as_ref() == Some(&now) {
                mine.last_mut().expect("isi yang sama sudah terbit").checked_at = stored.checked_at;
                continue;
            }
            last = Some(now);
            mine.push(Outcome { agent: by, document, checked_at: stored.checked_at });
        }
        found.extend(mine);
    }
    found.extend(recent.iter().map(|stored| Outcome { agent: "coordinator", document: stored.board(), checked_at: stored.checked_at }));
    found.sort_by_key(|outcome| std::cmp::Reverse(outcome.document.created_at()));
    found
}

/// Alasan agen terjadwal belum punya hasil pada versi terbaru, dengan kalimat yang sama seperti di papan.
pub(crate) fn unavailable(recent: &[Stored], by: &str) -> Option<String> {
    let titles: &[&str] = match by {
        REVENUE => &["Pick Up"],
        parity::AGENT => &["Yielding"],
        SOCIAL => &["Social Media"],
        _ => return None,
    };
    let gap = recent.first().and_then(|stored| stored.briefing.gaps.iter().find(|gap| titles.contains(&gap.title.as_str())));
    Some(gap.map_or_else(|| "Belum ada hasil pada versi yang tersimpan.".into(), |gap| gap.reason.clone()))
}

/// `2026-12-30.7` adalah Morning Board versi itu; `2026-12-30.7.rate-parity` hasil satu agen di dalamnya.
pub(crate) fn split(id: &str) -> Result<(&str, Option<&'static str>)> {
    let (version, by) = match id.match_indices('.').nth(1) {
        Some((at, _)) => {
            let by = SCHEDULED.into_iter().find(|by| *by == &id[at + 1..]);
            ensure!(by.is_some(), "Agen pada ID hasil tidak dikenal.");
            (&id[..at], by)
        }
        None => (id, None),
    };
    super::ensure_id(version)?;
    Ok((version, by))
}

impl super::Briefings {
    /// Dokumen hasil terjadwal menurut ID-nya. `None` bila versinya sudah tidak tersimpan.
    pub(crate) fn document(&self, id: &str) -> Result<Option<Document>> {
        let Ok((version, by)) = split(id) else { return Ok(None) };
        Ok(self.get(version)?.and_then(|stored| match by {
            Some(by) => stored.result(by),
            None => Some(stored.board()),
        }).map(|mut document| {
            document.step("Coordinator", format!("membuka versi tersimpan {version}, terbit {}", moment(document.created_at())));
            document
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_id_names_one_version_and_one_scheduled_agent() {
        assert_eq!(split("2026-12-30.7").unwrap(), ("2026-12-30.7", None));
        assert_eq!(split("2026-12-30.7.rate-parity").unwrap(), ("2026-12-30.7", Some(parity::AGENT)));
        for id in ["2026-12-30", "2026-12-30.7.grun-mail", "2026-12-30.0", "../2026-12-30.7", "2026-12-30.7.rate-parity.x", ""] {
            assert!(split(id).is_err(), "{id}");
        }
    }

    #[test]
    fn a_stored_price_check_reads_back_unchanged() {
        let value = json!({
            "check_in": "2026-12-30", "check_out": "2026-12-31",
            "properties": [
                {"property": "Uluwatu", "checked_at": null, "official": null, "lowest": null, "offers": 0},
                {"property": "Canggu", "checked_at": "2026-12-30 13:05:00 WITA", "official": 1400000.0, "lowest": ["Agoda", -5.0], "offers": 2},
            ],
            "platforms": [{"name": "Agoda", "prices": [null, {"amount": 1330000.0, "difference_idr": -70000.0, "difference_pct": -5.0}], "average_pct": -5.0}],
        });
        let check = PriceCheck::stored(&value).unwrap();
        assert_eq!(serde_json::to_value(&check).unwrap(), value);
        assert!(PriceCheck::stored(&json!({"check_in": "2026-12-30"})).is_none());
        let document = check.document(None, "2026-12-30".parse().unwrap()).unwrap()
            .scheduled("2026-12-30.7.rate-parity".into(), "2026-12-30T13:13:00+08:00".parse().unwrap(), false);
        document.validate().unwrap();
        let entry = document.entry(parity::AGENT, Some("2026-12-30T13:38:00+08:00".parse().unwrap()));
        assert_eq!((entry["scheduled"].as_bool(), entry["source"].as_str(), entry["status"].as_str()), (Some(true), Some("Google Hotels via SerpApi"), Some(PARTIAL)));
    }
}
