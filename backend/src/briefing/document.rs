//! Morning Board sebagai laporan. Isinya versi tersimpan, jadi sama dengan yang dibaca manajer di papan.

use super::{Stored, moment};
use crate::reports::{COMPLETE, ChartSpec, Document, Kind, Missing, Origin, PARTIAL, Section, Table, Unit};
use serde_json::json;

impl Stored {
    pub(crate) fn document(&self) -> Document {
        let briefing = &self.briefing;
        let mut out = Document::new(Kind::MorningBoard, "GRÜN Resorts", "tanggal briefing WITA", briefing.date, briefing.date);
        out.synthetic = briefing.synthetic;
        out.sources = briefing.sources();
        let failed = briefing.gaps.iter().filter(|gap| gap.failed.is_some()).count();
        out.sections.push(
            Section::new("Cakupan Morning Board", Table::new(
                &[("Status topik", Unit::Text), ("Jumlah", Unit::Count)],
                vec![
                    vec![json!("Perlu perhatian"), json!(briefing.items.iter().filter(|item| item.weight > 0).count())],
                    vec![json!("Dipantau"), json!(briefing.items.iter().filter(|item| item.weight <= 0).count())],
                    vec![json!("Belum tersedia"), json!(briefing.gaps.len() - failed)],
                    vec![json!("Gagal dibaca"), json!(failed)],
                ],
            )).chart(ChartSpec::ranking("Jumlah topik menurut status", "Berapa topik yang perlu perhatian?", &[1])),
        );
        let channels = self.sales.as_ref().and_then(|sales| sales["channels"].as_array()).filter(|rows| !rows.is_empty());
        if let Some(rows) = channels {
            out.sections.push(
                Section::new("Pick Up per kanal", Table::new(
                    &[("Kanal VHP", Unit::Text), ("Room nights", Unit::Count), ("Revenue booked", Unit::Idr), ("Porsi revenue", Unit::Percent)],
                    rows.iter().map(|row| vec![row["label"].clone(), row["room_nights"].clone(), row["revenue_idr"].clone(), row["share"].clone()]).collect(),
                )).chart(ChartSpec::ranking("Pick Up per kanal", "Kanal mana yang membawa Pick Up terbesar?", &[1, 2])),
            );
        }
        if !briefing.items.is_empty() {
            out.sections.push(Section::new("Temuan per topik", Table::new(
                &[("Topik", Unit::Text), ("Temuan", Unit::Text), ("Tindakan", Unit::Text), ("Sumber", Unit::Text)],
                briefing.items.iter().map(|item| vec![json!(item.title), json!(item.finding), json!(item.action.as_deref().unwrap_or("Dipantau")), json!(item.evidence())]).collect(),
            )));
        }
        for item in &briefing.items {
            // Kanal sudah punya tabelnya sendiri di atas.
            if let Some(table) = item.table.as_ref().filter(|_| !(channels.is_some() && item.topic == super::Topic::Penjualan)) {
                let columns: Vec<_> = table.head.iter().map(|head| (head.as_str(), Unit::Text)).collect();
                out.sections.push(Section::new(&item.title, Table::new(&columns, table.rows.iter().map(|row| row.iter().map(|cell| json!(cell)).collect()).collect())));
            }
        }
        let main: Vec<_> = briefing.items.iter().filter(|item| item.weight > 0).collect();
        out.findings = main.iter().map(|item| item.headline.clone()).collect();
        if out.findings.is_empty() {
            out.findings.push(briefing.headline.clone());
        }
        out.recommendations = main.iter().filter_map(|item| Some(format!("{}: {}", item.title, item.action.as_deref()?))).collect();
        if out.recommendations.is_empty() {
            out.recommendations.push("Tidak ada tindakan mendesak dari sumber yang terbaca.".into());
        }
        for gap in &briefing.gaps {
            out.missing.push(Missing { title: gap.title.clone(), reason: gap.reason.clone() });
        }
        for item in &briefing.items {
            if let Some(days) = item.stale_days {
                out.missing.push(Missing { title: item.title.clone(), reason: format!("Datanya usang {days} hari untuk tanggal briefing ini.") });
            }
            out.origins.push(Origin {
                name: item.source.clone(),
                agent: "Coordinator".into(),
                time: item.source_time.as_ref().map(|time| format!("{} {time}", item.time_label)),
                status: if item.completeness == COMPLETE && item.stale_days.is_none() { COMPLETE } else { PARTIAL }.into(),
                scope: item.title.clone(),
            });
        }
        out.origins.push(Origin {
            name: format!("Morning Board versi {}", briefing.id),
            agent: "Coordinator".into(),
            time: Some(format!("diperiksa {}", moment(self.checked_at))),
            status: if briefing.gaps.is_empty() { COMPLETE } else { PARTIAL }.into(),
            scope: "Versi tersimpan, sama dengan yang tampil di papan".into(),
        });
        out.settle();
        out
    }
}
