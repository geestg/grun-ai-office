//! Ringkasan satu fungsi bisnis untuk daftar di halaman Koordinator: satu angka utama dan satu grafik kecil. Keduanya
//! diambil dari tabel laporan yang sudah lolos pemeriksaan, jadi tidak ada angka baru di sini. Aturan pemilihannya ada di
//! `contracts/visualization.md`.

use super::{ChartSpec, Document, Kind, Section, Table, Unit, shown, spec::Form};
use serde_json::{Value, json};

/// Fungsi bisnis, namanya, dan jenis laporannya. Urutannya sama dengan `src/functions.js`.
const FUNCTIONS: [(&str, &str, &[Kind]); 7] = [
    ("sales-pick-up", "Sales & Pick Up", &[Kind::PickUp, Kind::SalesProduction, Kind::Channels, Kind::RoomProduction, Kind::Hours]),
    ("pricing-yielding", "Pricing & Yielding", &[Kind::Prices, Kind::Pricing, Kind::OnTheBooks, Kind::Compset, Kind::OtaRank]),
    ("social-media", "Social Media", &[Kind::SocialMedia, Kind::Linkedin]),
    ("paid-media", "Paid Media", &[Kind::Ads, Kind::Audience]),
    ("repeat-guest", "Guest Analytics", &[Kind::RepeatGuest]),
    ("operations", "Operations", &[Kind::GuestHappiness]),
    ("b2b-mail", "B2B", &[Kind::B2b, Kind::Mailbox]),
];
/// Tren penjualan boleh berasal dari laporan sebelumnya, selama periodenya masih sepekan dari yang terbaru.
const SALES: &str = "sales-pick-up";
const LOOK_BACK: usize = 12;
const LOOK_BACK_DAYS: i64 = 7;

/// Seberapa cocok grafiknya untuk daftar ini.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Fit {
    /// Sudah tampil besar di laporan utama.
    Repeated,
    /// Menjawab pertanyaan lain dari laporan yang sama.
    Other,
    /// Pertanyaan utama fungsinya.
    Lead,
}

struct Glance {
    fit: Fit,
    chart: Value,
    kpi: Value,
}

fn short(property: &str) -> &str {
    property.trim_start_matches("GRÜN ")
}

impl Document {
    fn function(&self) -> Option<&'static str> {
        FUNCTIONS.iter().find(|(_, _, kinds)| kinds.contains(&self.kind)).map(|known| known.0)
    }

    /// Nama fungsi bisnisnya, misalnya untuk mengelompokkan keputusan manager.
    pub(crate) fn function_name(&self) -> &'static str {
        FUNCTIONS.iter().find(|(_, _, kinds)| kinds.contains(&self.kind)).map_or_else(|| self.kind.label(), |known| known.1)
    }

    fn lead(&self) -> Option<&ChartSpec> {
        self.sections.iter().find_map(|section| section.chart.as_ref())
    }

    /// Isi yang sama untuk cakupan yang sama, walaupun versinya berbeda.
    fn repeats(&self, other: &Document) -> bool {
        self.id == other.id || (self.kind, &self.property, self.start, self.end) == (other.kind, &other.property, other.start, other.end)
    }

    /// Bagian dengan ukuran pertamanya saja. `series` membatasi banyaknya seri; perbandingan tetap punya pembandingnya.
    fn small(&self, section: &Section, series: usize) -> Option<Section> {
        let mut spec = section.chart.clone()?;
        spec.first_measure(if spec.form == Form::Grouped { series.max(2) } else { series });
        spec.details.clear();
        Some(Section::new(&section.title, section.table.clone()).chart(spec))
    }

    fn formed(&self, form: Form, series: usize) -> Option<Section> {
        self.small(self.sections.iter().find(|section| section.chart.as_ref().is_some_and(|chart| chart.form == form))?, series)
    }

    fn metric(&self, starts: &str) -> Option<(String, String, Option<String>)> {
        let kpi = self.kpis.iter().find(|kpi| kpi.label.starts_with(starts) && !kpi.value.is_null())?;
        Some((kpi.label.clone(), shown(&kpi.value, kpi.unit)?, Some(kpi.label.clone())))
    }

    /// Selisih harga terendah setiap properti terhadap situs resminya.
    fn lowest_prices(&self) -> Option<(Section, (String, String, Option<String>))> {
        // Laporan yang tersimpan sebelum 2 Januari 2027 menamai kolom penjualnya "Platform".
        let nightly = |section: &&Section| matches!(section.table.columns[0].label.as_str(), "Penjual" | "Platform");
        let rows: Vec<_> = self.sections.iter().filter(nightly).filter_map(|section| {
            let at = section.table.columns.iter().position(|column| column.unit == Unit::Change)?;
            let gap = section.table.rows.iter().filter(|row| row[0] != "Situs Resmi").filter_map(|row| Some((row[at].as_f64()?, row[0].clone()))).min_by(|a, b| a.0.total_cmp(&b.0))?;
            Some((section.title.clone(), gap))
        }).collect();
        let (place, (gap, _)) = rows.iter().min_by(|a, b| a.1.0.total_cmp(&b.1.0))?;
        let kpi = (format!("Selisih terendah, {place}"), shown(&json!(gap), Unit::Change)?, None);
        if rows.len() < 2 {
            return Some((self.small(self.sections.iter().filter(nightly).find(|section| section.charted())?, 1)?, kpi));
        }
        let table = Table::new(&[("Properti", Unit::Text), ("Selisih terendah", Unit::Change), ("Penjual", Unit::Text)],
            rows.iter().map(|(place, (gap, seller))| vec![json!(place), json!(gap), seller.clone()]).collect());
        Some((Section::new("Selisih harga terendah", table).chart(
            ChartSpec::diverging("Harga tampil terendah terhadap Situs Resmi", "Properti mana yang paling jauh di bawah situs resminya?", &[1], "Situs Resmi").neutral(2.0),
        ), kpi))
    }

    /// Tayangan harian kedua akun LinkedIn pada satu sumbu.
    fn daily_views(&self) -> Option<Section> {
        let days: Vec<_> = self.sections.iter().filter(|section| section.chart.as_ref().is_some_and(|chart| chart.form == Form::Line)).collect();
        let first = days.first()?;
        let same = days.iter().all(|section| section.table.rows.len() == first.table.rows.len());
        if days.len() < 2 || !same {
            return self.small(first, 1);
        }
        let mut columns = vec![("Tanggal UTC", Unit::Text)];
        columns.extend(days.iter().map(|section| (section.title.as_str(), Unit::Count)));
        let rows = (0..first.table.rows.len()).map(|at| std::iter::once(first.table.rows[at][0].clone()).chain(days.iter().map(|section| section.table.rows[at][1].clone())).collect()).collect();
        Some(Section::new("Tayangan per hari", Table::new(&columns, rows))
            .chart(ChartSpec::line("Tayangan organik per hari", "Hari mana yang tayangannya naik atau turun?", &(1..=days.len()).collect::<Vec<_>>())))
    }

    /// `main` adalah laporan yang tampil besar di halaman yang sama; grafiknya tidak diulang.
    fn glance(&self, main: Option<&Document>) -> Option<Glance> {
        let place = short(&self.property);
        let first = || self.kpis.first().and_then(|kpi| self.metric(&kpi.label));
        let named = |found: Option<(String, String, Option<String>)>, name: &str| found.map(|(_, value, of)| (format!("{name}, {place}"), value, of));
        let (lead, kpi) = match self.kind {
            Kind::PickUp | Kind::SalesProduction | Kind::Channels | Kind::RoomProduction => (self.formed(Form::Line, 1), named(self.metric("Room nights"), "Room nights")),
            Kind::Prices => self.lowest_prices().map_or((None, None), |(section, kpi)| (Some(section), Some(kpi))),
            Kind::Pricing => (self.formed(Form::Diverging, 1).or_else(|| self.formed(Form::Line, 3)), first()),
            Kind::Linkedin => (self.daily_views(), first()),
            Kind::GuestHappiness => (self.formed(Form::Line, 1), self.metric("Out of order").map_or_else(first, |found| named(Some(found), "Out of order"))),
            _ => (self.formed(Form::Line, 3), first()),
        };
        let taken = main.filter(|main| self.repeats(main)).and_then(Document::lead).map(|chart| chart.title.as_str());
        let title = |section: &Section| section.chart.as_ref().map(|chart| chart.title.clone());
        let free = |section: &Section| title(section).as_deref() != taken;
        // Selisih dan peringkat tetap terbaca pada ukuran kecil; peta panas dan perbandingan tiga seri tidak.
        let other = || self.sections.iter().filter_map(|section| self.small(section, 1)).filter(|section| section.chart.as_ref().is_some_and(|chart| matches!(chart.form, Form::Ranking | Form::Diverging)) && free(section)).map(|section| (Fit::Other, section)).next();
        let (fit, section) = match lead {
            Some(section) if free(&section) => (Fit::Lead, section),
            Some(section) => other().unwrap_or((Fit::Repeated, section)),
            None => other().or_else(|| Some((Fit::Repeated, self.small(self.sections.iter().find(|section| section.charted())?, 1)?)))?,
        };
        let (label, value, of) = kpi?;
        Some(Glance { fit, chart: section.chart_for(&self.chart_context())?, kpi: json!({"label": label, "value": value, "of": of}) })
    }
}

/// Ringkasan setiap fungsi yang punya hasil. `documents` urut dari yang terbaru; `local` hasil yang tidak punya berkas laporan.
pub(crate) fn functions(documents: &[&Document], local: &[(&'static str, &Document, Value)], reasons: &Value) -> Vec<Value> {
    let main = documents.iter().copied().find(|document| document.kind != Kind::MorningBoard);
    FUNCTIONS.iter().map(|(id, _, _)| {
        let mine: Vec<_> = documents.iter().copied().filter(|document| document.function() == Some(id)).take(if *id == SALES { LOOK_BACK } else { 1 }).collect();
        let near = |document: &&Document| mine.first().is_some_and(|newest| (newest.end - document.end).num_days().abs() <= LOOK_BACK_DAYS);
        let mut best: Option<(&Document, Glance)> = None;
        for document in mine.iter().copied().filter(near) {
            if let Some(found) = document.glance(main).filter(|found| best.as_ref().is_none_or(|(_, known)| found.fit > known.fit)) {
                best = Some((document, found));
            }
        }
        if let Some((document, found)) = best {
            return json!({"id": id, "brief": {"report": document.id, "kpi": found.kpi, "chart": found.chart}});
        }
        if let Some((_, document, entry)) = local.iter().find(|known| known.0 == *id)
            && let Some(found) = document.glance(main)
        {
            return json!({"id": id, "brief": {"entry": entry, "kpi": found.kpi, "chart": found.chart}});
        }
        let reason = reasons.as_array().into_iter().flatten().find(|known| known["id"] == *id).map(|known| known["reason"].clone());
        json!({"id": id, "reason": reason})
    }).collect()
}

/// Banyaknya versi per kategori di arsip. Ini jumlah dokumen, bukan hasil bisnis. `ids` sejajar dengan baris grafiknya.
pub(crate) fn archive(documents: &[&Document]) -> Value {
    let mut counts: Vec<(String, &str, u64)> = Vec::new();
    for document in documents {
        let (id, name) = FUNCTIONS.iter().find(|(id, _, _)| document.function() == Some(id)).map_or_else(
            || (json!(document.kind).as_str().unwrap_or_default().to_owned(), document.kind.label()), |known| (known.0.to_owned(), known.1));
        match counts.iter_mut().find(|known| known.0 == id) {
            Some(known) => known.2 += 1,
            None => counts.push((id, name, 1)),
        }
    }
    let section = Section::new("Arsip laporan", Table::new(&[("Kategori", Unit::Text), ("Versi tersimpan", Unit::Count)], counts.iter().map(|(_, name, count)| vec![json!(name), json!(count)]).collect()))
        .chart(ChartSpec::ranking("Jumlah versi tersimpan", "Kategori mana yang paling banyak menyimpan versi laporan?", &[1]));
    let context = json!({"property": "", "period": "", "source": "Arsip laporan", "status": "jumlah dokumen, bukan hasil bisnis", "stale": false, "retrieved": null});
    json!({"ids": counts.iter().map(|known| &known.0).collect::<Vec<_>>(), "chart": if counts.is_empty() { None } else { section.chart_for(&context) }})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reports::Kpi;

    fn report(id: &str, kind: Kind, property: &str, end: &str, sections: Vec<Section>) -> Document {
        let end = end.parse().unwrap();
        let mut out = Document::new(kind, property, "tanggal booking WITA", end, end);
        out.id = id.into();
        out.kpis = vec![Kpi { label: "Booking".into(), unit: Unit::Count, value: json!(14) }, Kpi { label: "Room nights".into(), unit: Unit::Count, value: json!(34) }];
        out.sections = sections;
        out
    }
    fn days() -> Section {
        Section::new("Day by Day", Table::new(&[("Tanggal booking", Unit::Text), ("Room nights", Unit::Count)], vec![vec![json!("2026-12-29"), json!(12)], vec![json!("2026-12-30"), json!(34)]]))
            .chart(ChartSpec::line("Room nights per tanggal booking", "Lajunya?", &[1]))
    }
    fn channels() -> Section {
        Section::new("Channels", Table::new(&[("Kanal", Unit::Text), ("Revenue", Unit::Idr), ("Booking", Unit::Count)], vec![vec![json!("OTA"), json!(80_000_000), json!(9)], vec![json!("Direct"), json!(40_000_000), json!(5)]]))
            .chart(ChartSpec::ranking("Produksi per kanal", "Kanal mana?", &[1, 2]))
    }
    fn prices(gaps: &[(&str, f64)]) -> Document {
        let sections = gaps.iter().map(|(place, gap)| Section::new(place, Table::new(
            &[("Platform", Unit::Text), ("Harga tampil", Unit::Idr), ("Selisih", Unit::Change), ("Status", Unit::Text)],
            vec![vec![json!("Situs Resmi"), json!(2_000_000), json!(0), json!("acuan")], vec![json!("Agoda"), json!(1_900_000), json!(gap), json!("setara")], vec![json!("Lain"), json!(2_300_000), json!(15), json!("di atas Situs Resmi")]],
        )).chart(ChartSpec::diverging("Selisih harga tampil", "Penjual mana?", &[2], "Situs Resmi").skip("Situs Resmi"))).collect();
        report("harga", Kind::Prices, "GRÜN Uluwatu, Canggu, dan Ubud", "2026-12-31", sections)
    }
    fn one<'a>(found: &'a [Value], id: &str) -> &'a Value {
        found.iter().find(|known| known["id"] == id).unwrap()
    }

    #[test]
    fn every_kind_of_report_belongs_to_at_most_one_function() {
        for (_, _, kinds) in FUNCTIONS {
            for kind in kinds {
                assert_eq!(FUNCTIONS.iter().filter(|(_, _, others)| others.contains(kind)).count(), 1, "{kind:?}");
            }
        }
        assert!(report("papan", Kind::MorningBoard, "GRÜN Resorts", "2026-12-31", vec![]).function().is_none());
    }

    #[test]
    fn the_sales_row_shows_a_trend_that_is_not_already_the_main_chart() {
        let newest = report("a", Kind::PickUp, "GRÜN Uluwatu", "2026-12-30", vec![days(), channels()]);
        let other = report("b", Kind::PickUp, "GRÜN Canggu", "2026-12-29", vec![days()]);
        let old = report("c", Kind::PickUp, "GRÜN Ubud", "2026-12-01", vec![days()]);
        let none = json!([{"id": "b2b-mail", "reason": "Menunggu."}]);
        let found = functions(&[&newest, &other], &[], &none);
        let brief = &one(&found, "sales-pick-up")["brief"];
        assert_eq!((brief["report"].as_str(), brief["chart"]["form"].as_str()), (Some("b"), Some("line")));
        assert_eq!(brief["kpi"], json!({"label": "Room nights, Canggu", "value": "34", "of": "Room nights"}));
        // Tanpa laporan lain yang masih baru, grafik lain dari laporan yang sama dipakai.
        let found = functions(&[&newest, &old], &[], &none);
        let brief = &one(&found, "sales-pick-up")["brief"];
        assert_eq!((brief["report"].as_str(), brief["chart"]["title"].as_str()), (Some("a"), Some("Produksi per kanal")));
        assert_eq!(brief["chart"]["measures"].as_array().unwrap().len(), 1, "grafik kecil tidak punya pilihan ukuran");
        // Laporan yang hanya punya satu grafik tetap menampilkannya.
        let found = functions(&[&other], &[], &none);
        assert_eq!(one(&found, "sales-pick-up")["brief"]["chart"]["form"], "line");
        assert_eq!(one(&found, "b2b-mail"), &json!({"id": "b2b-mail", "reason": "Menunggu."}));
        assert_eq!(one(&found, "paid-media"), &json!({"id": "paid-media", "reason": null}), "fungsi tanpa data tidak diberi grafik");
    }

    #[test]
    fn the_price_row_compares_the_lowest_gap_of_each_property() {
        let all = prices(&[("Uluwatu", -4.0), ("Canggu", -12.0), ("Ubud", 3.0)]);
        let found = functions(&[&all], &[], &json!([]));
        let brief = &one(&found, "pricing-yielding")["brief"];
        assert_eq!(brief["kpi"], json!({"label": "Selisih terendah, Canggu", "value": "−12%", "of": null}));
        assert_eq!((brief["chart"]["form"].as_str(), &brief["chart"]["labels"]), (Some("diverging"), &json!(["Uluwatu", "Canggu", "Ubud"])));
        assert_eq!(brief["chart"]["measures"][0]["order"], json!([1, 0, 2]));
        assert_eq!((brief["chart"]["baseline"]["label"].as_str(), brief["chart"]["neutral"].as_f64()), (Some("Situs Resmi"), Some(2.0)));
        // Satu properti: penjualnya yang dibandingkan.
        let found = functions(&[&prices(&[("Canggu", -12.0)])], &[], &json!([]));
        assert_eq!(one(&found, "pricing-yielding")["brief"]["chart"]["labels"], json!(["Situs Resmi", "Agoda", "Lain"]));
    }

    #[test]
    fn both_linkedin_pages_share_one_axis_and_keep_their_gaps() {
        let page = |name: &str, last: Value| Section::new(name, Table::new(&[("Tanggal UTC", Unit::Text), ("Tayangan organik", Unit::Count)], vec![vec![json!("2026-12-29"), json!(40)], vec![json!("2026-12-30"), last]]))
            .chart(ChartSpec::line("Tayangan organik per hari", "Naik?", &[1]));
        let mut document = report("sosial", Kind::Linkedin, "GRÜN Resorts dan Stilt Studios", "2026-12-30", vec![page("GRÜN Resorts", json!(55)), page("Stilt Studios", Value::Null)]);
        document.kpis = vec![Kpi { label: "Tayangan GRÜN Resorts".into(), unit: Unit::Count, value: json!(95) }];
        let found = functions(&[&document], &[], &json!([]));
        let brief = &one(&found, "social-media")["brief"];
        let series = brief["chart"]["measures"][0]["series"].as_array().unwrap();
        assert_eq!(series.iter().map(|one| one["label"].as_str().unwrap()).collect::<Vec<_>>(), ["GRÜN Resorts", "Stilt Studios"]);
        assert_eq!(series[1]["values"], json!([40.0, null]));
        assert_eq!(brief["kpi"]["value"], "95");
    }

    #[test]
    fn a_result_without_a_stored_report_carries_its_own_entry() {
        let rooms = report("operations", Kind::GuestHappiness, "GRÜN Uluwatu", "2026-12-31", vec![days()]);
        let found = functions(&[], &[("operations", &rooms, json!({"id": "operations"}))], &json!([{"id": "operations", "reason": "Menunggu."}]));
        let row = one(&found, "operations");
        assert_eq!((row["brief"]["entry"]["id"].as_str(), row.get("reason")), (Some("operations"), None));
    }

    #[test]
    fn a_comparison_keeps_both_series() {
        let scores = Section::new("Kepuasan tamu", Table::new(&[("Penilaian", Unit::Text), ("Kasus", Unit::Count), ("Masih menginap", Unit::Count)], vec![vec![json!("Happy"), json!(4), json!(2)], vec![json!("Unhappy"), json!(3), json!(1)]]))
            .chart(ChartSpec::grouped("Kasus menurut penilaian tamu", "Siapa yang belum puas?", &[1, 2]));
        let found = functions(&[], &[("operations", &report("operations", Kind::GuestHappiness, "GRÜN Uluwatu", "2026-12-31", vec![scores]), json!({"id": "operations"}))], &json!([]));
        assert_eq!(one(&found, "operations")["brief"]["chart"]["measures"][0]["series"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn the_archive_chart_counts_every_version_once() {
        let documents = [report("a", Kind::PickUp, "GRÜN Uluwatu", "2026-12-30", vec![]), report("b", Kind::MorningBoard, "GRÜN Resorts", "2026-12-30", vec![]),
            report("c", Kind::Channels, "GRÜN Ubud", "2026-12-30", vec![]), report("d", Kind::MorningBoard, "GRÜN Resorts", "2026-12-29", vec![]), report("e", Kind::RoomProduction, "GRÜN Uluwatu", "2026-12-30", vec![])];
        let found = archive(&documents.iter().collect::<Vec<_>>());
        assert_eq!(found["ids"], json!(["sales-pick-up", "morning-board"]));
        assert_eq!(found["chart"]["measures"][0]["series"][0]["values"], json!([3.0, 2.0]));
        assert_eq!((found["chart"]["form"].as_str(), found["chart"]["measures"][0]["order"].clone()), (Some("ranking"), json!([0, 1])));
        assert_eq!(archive(&[])["chart"], Value::Null);
    }
}
