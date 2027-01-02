//! ChartSpec: kontrak grafik GRÜN AI Office. Grafik hanya menunjuk kolom tabel di bagian yang sama, jadi keduanya
//! tidak bisa berbeda. Urutan, titik acuan, pencilan, dan teks angkanya ditentukan di sini; dashboard, HTML, dan PDF
//! hanya menggambarnya. Aturan pemilihannya ada di `contracts/visualization.md`.

use super::{Document, Section, Table, Unit, shown};
use anyhow::{Result, ensure};
use chrono::{Days, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Form {
    /// Peringkat: batang mendatar dari nol, terbesar di atas.
    Ranking,
    /// Dua atau tiga periode untuk kategori yang sama.
    Grouped,
    /// Selisih terhadap satu titik acuan.
    Diverging,
    /// Seri harian tanpa menyambung tanggal yang hilang.
    Line,
    /// Dua dimensi kategori, satu ukuran.
    Heatmap,
    /// Selisih terhadap satu titik acuan untuk banyak tanggal: satu baris per seri, satu kotak per tanggal.
    Calendar,
    /// Capaian terhadap target resmi: kolom pertama nilai, kolom kedua target.
    Bullet,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Baseline {
    pub(super) label: String,
    pub(super) value: f64,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(from = "Stored")]
pub(crate) struct ChartSpec {
    pub(super) form: Form,
    pub(super) title: String,
    /// Pertanyaan bisnis yang dijawab grafik ini.
    purpose: String,
    /// Kolom dimensi.
    label: usize,
    /// Dimensi kedua, hanya untuk heatmap.
    #[serde(skip_serializing_if = "Option::is_none")]
    across: Option<usize>,
    /// Pilihan ukuran. Setiap pilihan memuat kolom seri yang satuannya sama; PDF memakai yang pertama.
    measures: Vec<Vec<usize>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) baseline: Option<Baseline>,
    /// Selisih sekecil ini dibaca setara dengan acuannya.
    #[serde(default)]
    pub(super) neutral: f64,
    /// Kolom teks yang bernilai "parsial" untuk baris yang masih bisa berubah.
    #[serde(skip_serializing_if = "Option::is_none")]
    state: Option<usize>,
    /// Baris jumlah, dikenali dari awal namanya, tidak ikut digambar bersama bagiannya.
    #[serde(skip_serializing_if = "Option::is_none")]
    skip: Option<String>,
    /// Kategorinya punya urutan sendiri, misalnya pekan atau jumlah kunjungan, jadi tidak diurutkan menurut nilai.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    ordered: bool,
    /// Puncak sumbu yang sama untuk beberapa grafik garis yang dibaca berdampingan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) top: Option<f64>,
    /// Kolom lain di tabel yang sama, ditulis di samping setiap batang. Kalender memakai satu kolom per serinya.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) details: Vec<usize>,
    /// Kalender posisi di hasil pencarian OTA, dibaca menurut zonanya. Selain itu kalender berisi selisih harga.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(super) zones: bool,
}

/// Bentuk di berkas. Laporan lama hanya menyimpan judul, satu kolom, dan penanda waktu.
#[derive(Deserialize)]
struct Stored {
    title: String,
    #[serde(default)]
    column: Option<usize>,
    #[serde(default)]
    time: bool,
    #[serde(default)]
    form: Option<Form>,
    #[serde(default)]
    purpose: String,
    #[serde(default)]
    label: usize,
    #[serde(default)]
    across: Option<usize>,
    #[serde(default)]
    measures: Vec<Vec<usize>>,
    #[serde(default)]
    baseline: Option<Baseline>,
    #[serde(default)]
    neutral: f64,
    #[serde(default)]
    state: Option<usize>,
    #[serde(default)]
    skip: Option<String>,
    #[serde(default)]
    ordered: bool,
    #[serde(default)]
    top: Option<f64>,
    #[serde(default)]
    details: Vec<usize>,
    #[serde(default)]
    zones: bool,
}

impl From<Stored> for ChartSpec {
    fn from(old: Stored) -> Self {
        Self {
            form: old.form.unwrap_or(if old.time { Form::Line } else { Form::Ranking }),
            title: old.title,
            purpose: old.purpose,
            label: old.label,
            across: old.across,
            measures: if old.measures.is_empty() { old.column.map(|column| vec![column]).into_iter().collect() } else { old.measures },
            baseline: old.baseline,
            neutral: old.neutral,
            state: old.state,
            skip: old.skip,
            ordered: old.ordered,
            top: old.top,
            details: old.details,
            zones: old.zones,
        }
    }
}

/// Bulan `YYYY-MM` sebagai tanggal pertamanya.
pub(super) fn month(text: &str) -> Option<NaiveDate> {
    (text.len() == 7).then(|| format!("{text}-01").parse().ok())?
}

/// Jam pada sumbu garis, ditulis `07.00`.
pub(super) fn hour(text: &str) -> Option<u32> {
    text.strip_suffix(".00").filter(|hour| hour.len() == 2)?.parse().ok().filter(|hour| *hour < 24)
}

impl ChartSpec {
    fn new(form: Form, title: &str, purpose: &str, measures: Vec<Vec<usize>>) -> Self {
        Self { form, title: title.into(), purpose: purpose.into(), label: 0, across: None, measures, baseline: None, neutral: 0.0, state: None, skip: None, ordered: false, top: None, details: Vec::new(), zones: false }
    }

    /// Kolom pertama digambar lebih dulu; kolom lain menjadi pilihan ukuran.
    /// Kolom yang digambar pertama kali.
    pub(super) fn main(&self) -> Option<usize> {
        self.measures.first()?.first().copied()
    }

    pub(crate) fn ranking(title: &str, purpose: &str, columns: &[usize]) -> Self {
        Self::new(Form::Ranking, title, purpose, columns.iter().map(|column| vec![*column]).collect())
    }

    pub(crate) fn grouped(title: &str, purpose: &str, series: &[usize]) -> Self {
        Self::new(Form::Grouped, title, purpose, vec![series.to_vec()])
    }

    /// Selisih persen terhadap `baseline`, yang berada di nol.
    pub(crate) fn diverging(title: &str, purpose: &str, columns: &[usize], baseline: &str) -> Self {
        Self::new(Form::Diverging, title, purpose, columns.iter().map(|column| vec![*column]).collect()).against(baseline, 0.0)
    }

    pub(crate) fn line(title: &str, purpose: &str, series: &[usize]) -> Self {
        Self::new(Form::Line, title, purpose, vec![series.to_vec()])
    }

    pub(crate) fn heatmap(title: &str, purpose: &str, rows: usize, across: usize, value: usize) -> Self {
        Self { label: rows, across: Some(across), ..Self::new(Form::Heatmap, title, purpose, vec![vec![value]]) }
    }

    /// Satu kotak per tanggal untuk setiap seri, dibaca terhadap `baseline` di nol.
    pub(crate) fn calendar(title: &str, purpose: &str, series: &[usize], baseline: &str) -> Self {
        Self::new(Form::Calendar, title, purpose, vec![series.to_vec()]).against(baseline, 0.0)
    }

    pub(crate) fn bullet(title: &str, purpose: &str, value: usize, target: usize) -> Self {
        Self::new(Form::Bullet, title, purpose, vec![vec![value, target]])
    }

    pub(crate) fn against(mut self, label: &str, value: f64) -> Self {
        self.baseline = Some(Baseline { label: label.into(), value });
        self
    }

    pub(crate) fn neutral(mut self, within: f64) -> Self {
        self.neutral = within;
        self
    }

    pub(crate) fn state(mut self, column: usize) -> Self {
        self.state = Some(column);
        self
    }

    pub(crate) fn skip(mut self, label: &str) -> Self {
        self.skip = Some(label.into());
        self
    }

    pub(crate) fn ordered(mut self) -> Self {
        self.ordered = true;
        self
    }

    pub(super) fn dated(&self) -> bool {
        self.form == Form::Calendar
    }

    /// Satu kotak per tanggal check-in untuk setiap OTA. `absent` adalah kolom yang menyebut OTA tanpa posisi beserta sebabnya.
    pub(crate) fn zones(title: &str, purpose: &str, series: &[usize], absent: usize) -> Self {
        let mut spec = Self::new(Form::Calendar, title, purpose, vec![series.to_vec()]).details(&[absent]);
        spec.zones = true;
        spec
    }

    pub(crate) fn details(mut self, columns: &[usize]) -> Self {
        self.details = columns.to_vec();
        self
    }

    /// Small multiples: setiap grafik garis di kelompoknya memakai puncak sumbu yang sama.
    pub(crate) fn top(mut self, value: f64) -> Self {
        self.top = Some(value);
        self
    }

    /// Untuk grafik kecil di daftar: ukuran pertama saja, dengan paling banyak `series` seri.
    pub(super) fn first_measure(&mut self, series: usize) {
        self.measures.truncate(1);
        self.measures[0].truncate(series);
    }

    /// Dijalankan sebelum laporan terbit.
    pub(super) fn validate(&self, table: &Table) -> Result<()> {
        let title = &self.title;
        let text = |column: usize| table.columns.get(column).is_some_and(|column| column.unit == Unit::Text);
        ensure!(!title.is_empty() && !self.purpose.is_empty(), "Grafik {title} belum menyebut judul dan tujuannya.");
        ensure!(text(self.label) && self.across.is_none_or(text) && self.state.is_none_or(text), "Dimensi grafik {title} bukan kolom teks.");
        ensure!(self.across.is_some() == (self.form == Form::Heatmap), "Hanya heatmap yang memakai dua dimensi.");
        ensure!(!self.measures.is_empty(), "Grafik {title} belum punya ukuran.");
        ensure!(!matches!(self.form, Form::Diverging | Form::Calendar) || self.zones || self.baseline.is_some(), "Grafik selisih {title} belum menyebut titik acuannya.");
        ensure!(self.baseline.as_ref().is_none_or(|baseline| baseline.value.is_finite() && !baseline.label.is_empty()), "Titik acuan {title} tidak sah.");
        ensure!(self.details.iter().all(|at| *at < table.columns.len()), "Rincian grafik {title} tidak menunjuk kolom tabelnya.");
        ensure!(self.form != Form::Calendar || self.details.is_empty() || self.details.len() == if self.zones { 1 } else { self.measures[0].len() }, "Kalender {title} memerlukan satu rincian per seri.");
        for series in &self.measures {
            let units: Vec<_> = series.iter().filter_map(|at| table.columns.get(*at)).map(|column| column.unit).collect();
            ensure!(units.len() == series.len() && units.iter().all(|unit| *unit != Unit::Text), "Grafik {title} tidak menunjuk kolom angka.");
            // Dua satuan pada satu sumbu akan terbaca sebagai perbandingan yang tidak ada.
            ensure!(units.windows(2).all(|pair| pair[0] == pair[1]), "Seri grafik {title} memakai satuan yang berbeda.");
            ensure!(match self.form {
                Form::Grouped => (2..=3).contains(&series.len()),
                Form::Bullet => series.len() == 2,
                Form::Calendar => (1..=4).contains(&series.len()),
                Form::Line => (1..=3).contains(&series.len()),
                _ => series.len() == 1,
            }, "Jumlah seri grafik {title} tidak sesuai bentuknya.");
            let drawn = self.rows(table);
            let values = || drawn.iter().flat_map(|row| series.iter().filter_map(|at| table.rows[*row][*at].as_f64()));
            ensure!(values().next().is_some(), "Grafik {title} tidak punya angka.");
            // Garis selisih boleh turun di bawah nol, asal nolnya bernama.
            let signed = matches!(self.form, Form::Diverging | Form::Calendar) || (self.form == Form::Line && self.baseline.as_ref().is_some_and(|baseline| baseline.value == 0.0));
            ensure!(signed || values().all(|value| value >= 0.0), "Grafik {title} memuat nilai negatif pada sumbu yang mulai dari nol.");
            ensure!(self.top.is_none_or(|top| self.form == Form::Line && values().all(|value| value <= top)), "Puncak sumbu {title} tidak memuat semua nilainya.");
            ensure!(self.form != Form::Bullet || drawn.iter().any(|row| table.rows[*row][series[1]].is_number()), "Grafik {title} belum punya target.");
        }
        if matches!(self.form, Form::Line | Form::Calendar) {
            // Tanggal atau bulan yang hilang harus menjadi baris kosong, supaya garisnya terputus di sana.
            let steady = |read: fn(&str) -> Option<NaiveDate>, next: fn(NaiveDate) -> NaiveDate| {
                let dates: Option<Vec<_>> = table.rows.iter().map(|row| read(row[self.label].as_str()?)).collect();
                dates.is_some_and(|dates| dates.windows(2).all(|pair| next(pair[0]) == pair[1]))
            };
            let hours: Option<Vec<_>> = table.rows.iter().map(|row| hour(row[self.label].as_str()?)).collect();
            let hourly = hours.is_some_and(|hours| hours.windows(2).all(|pair| pair[0] + 1 == pair[1]));
            let daily = steady(|text| text.parse().ok(), |date| date + Days::new(1));
            let weekly = self.zones && steady(|text| text.parse().ok(), |date| date + Days::new(7));
            ensure!(daily || weekly || self.form == Form::Line && (hourly || steady(month, |date| date + Months::new(1))), "Sumbu waktu grafik {title} tidak berurutan setiap jam, hari, atau bulan.");
        }
        if let Some(across) = self.across {
            let mut pairs = std::collections::HashSet::new();
            ensure!(table.rows.iter().all(|row| pairs.insert((row[self.label].to_string(), row[across].to_string()))), "Heatmap {title} memuat pasangan ganda.");
        }
        Ok(())
    }

    /// Baris tabel yang digambar, menurut urutan tabel.
    fn rows(&self, table: &Table) -> Vec<usize> {
        (0..table.rows.len()).filter(|at| self.skip.as_deref().is_none_or(|skip| !self.name(table, *at).starts_with(skip))).collect()
    }

    pub(super) fn plots(&self, table: &Table) -> Vec<Plot> {
        self.measures.iter().map(|columns| {
            let series: Vec<_> = columns.iter().map(|at| Series {
                label: table.columns[*at].label.clone(),
                values: table.rows.iter().map(|row| row[*at].as_f64()).collect(),
            }).collect();
            let mut order = self.rows(table);
            let first = |at: usize| series.first().and_then(|series| series.values[at]);
            match self.form {
                Form::Ranking | Form::Grouped if self.ordered => {}
                Form::Ranking | Form::Grouped => order.sort_by(|a, b| first(*b).unwrap_or(-1.0).total_cmp(&first(*a).unwrap_or(-1.0))),
                // Tanpa pembanding tidak punya selisih, jadi tidak ikut digambar. Barisnya tetap ada di tabel.
                Form::Diverging => {
                    order.retain(|at| first(*at).is_some());
                    if !self.ordered {
                        order.sort_by(|a, b| first(*a).unwrap_or(0.0).total_cmp(&first(*b).unwrap_or(0.0)));
                    }
                }
                _ => {}
            }
            let outliers = if self.form == Form::Line && series.len() == 1 && self.top.is_none() && table.rows.iter().all(|row| row[self.label].as_str().is_none_or(|label| month(label).is_none())) { outliers(&series[0].values) } else { Vec::new() };
            // Hanya garis: batang selisih sudah berangkat dari titik acuannya.
            let signed = self.form == Form::Line && series.iter().flat_map(|series: &Series| series.values.iter().flatten()).any(|value| *value < 0.0);
            Plot { unit: table.columns[columns[0]].unit, series, order, outliers, signed }
        }).collect()
    }

    pub(super) fn name<'a>(&self, table: &'a Table, row: usize) -> &'a str {
        table.rows[row][self.label].as_str().unwrap_or_default()
    }

    pub(super) fn partial(&self, table: &Table, row: usize) -> bool {
        self.state.is_some_and(|at| table.rows[row][at] == super::PARTIAL)
    }

    /// Baris dan kolom heatmap menurut kemunculannya, beserta baris tabel untuk setiap sel.
    pub(super) fn grid(&self, table: &Table) -> Option<Grid> {
        let across = self.across?;
        let mut grid = Grid::default();
        for at in self.rows(table) {
            let (row, column) = (self.name(table, at).to_owned(), table.rows[at][across].as_str().unwrap_or_default().to_owned());
            for (list, name) in [(&mut grid.rows, &row), (&mut grid.columns, &column)] {
                if !list.contains(name) {
                    list.push(name.clone());
                }
            }
            grid.cells.push((row, column, at));
        }
        Some(grid)
    }

    /// Grafik siap gambar untuk browser: urutan, angka, dan teksnya sudah ditentukan.
    fn public(&self, table: &Table, context: &Value) -> Value {
        let plots = self.plots(table);
        let unit = plots.first().map_or(Unit::Text, |plot| plot.unit);
        let exact = |value: f64| shown(&json!(value), if value.fract() == 0.0 || unit != Unit::Count { unit } else { Unit::Decimal });
        let mut out = json!({
            "form": self.form, "title": self.title, "purpose": self.purpose, "neutral": self.neutral, "context": context, "shared": self.top.is_some(),
            "labels": (0..table.rows.len()).map(|at| self.name(table, at)).collect::<Vec<_>>(),
            "partial": (0..table.rows.len()).filter(|at| self.partial(table, *at)).collect::<Vec<_>>(),
            "baseline": self.baseline.as_ref().map(|baseline| json!({"label": baseline.label, "value": baseline.value, "shown": exact(baseline.value)})),
            "grid": self.grid(table).map(|grid| json!({
                "rows": grid.rows, "columns": grid.columns,
                "cells": grid.rows.iter().map(|row| grid.columns.iter().map(|column| grid.at(row, column)).collect::<Vec<_>>()).collect::<Vec<_>>(),
                // Tingkat warna setiap baris tabel, sama dengan HTML dan PDF.
                "levels": plots.first().map(super::chart::levels),
            })),
            "measures": plots.iter().map(|plot| json!({
                "label": plot.series[0].label, "unit": plot.unit, "order": plot.order, "outliers": plot.outliers,
                "ticks": (self.form == Form::Line).then(|| super::chart::ticks(plot, self.baseline.as_ref(), self.top).into_iter().map(|value| json!({"value": value, "shown": shown(&json!(value), plot.unit)})).collect::<Vec<_>>()),
                "peak": plot.peak(0),
                "series": plot.series.iter().map(|series| json!({
                    "label": series.label, "values": series.values,
                    "shown": series.values.iter().map(|value| shown(&json!(value), plot.unit)).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        });
        // Hanya ada pada grafik yang memakainya.
        if let Some(plot) = plots.first().filter(|_| self.form == Form::Calendar) {
            let (legend, note) = super::chart::reading(self);
            out["calendar"] = json!({"levels": super::chart::classes(table, self, plot), "legend": legend, "note": note});
        }
        if !self.details.is_empty() && !self.zones {
            out["details"] = self.details.iter().map(|at| json!({
                "label": table.columns[*at].label,
                "shown": table.rows.iter().map(|row| shown(&row[*at], table.columns[*at].unit)).collect::<Vec<_>>(),
            })).collect();
        }
        out
    }
}

pub(super) struct Series {
    pub(super) label: String,
    pub(super) values: Vec<Option<f64>>,
}

/// Satu ukuran yang siap digambar. `order` berisi nomor baris tabel.
pub(super) struct Plot {
    pub(super) unit: Unit,
    pub(super) series: Vec<Series>,
    pub(super) order: Vec<usize>,
    pub(super) outliers: Vec<usize>,
    /// Garis selisih yang turun di bawah nol.
    pub(super) signed: bool,
}

impl Plot {
    /// Baris dengan nilai terbesar, yang terakhir bila sama besar. Pada selisih yang turun di bawah nol, yang disebut titik
    /// terendahnya.
    pub(super) fn peak(&self, series: usize) -> Option<usize> {
        let values = &self.series[series].values;
        let known = self.order.iter().copied().filter(|at| values[*at].is_some());
        let order = |a: &usize, b: &usize| values[*a].partial_cmp(&values[*b]).unwrap();
        if self.signed { known.min_by(order) } else { known.max_by(order) }
    }
}

#[derive(Default)]
pub(super) struct Grid {
    pub(super) rows: Vec<String>,
    pub(super) columns: Vec<String>,
    cells: Vec<(String, String, usize)>,
}

impl Grid {
    pub(super) fn at(&self, row: &str, column: &str) -> Option<usize> {
        self.cells.iter().find(|cell| cell.0 == row && cell.1 == column).map(|cell| cell.2)
    }
}

/// Aturan Tukey: di atas kuartil ketiga ditambah 1,5 kali jarak antarkuartil, dengan paling sedikit delapan nilai.
pub(crate) fn outliers(values: &[Option<f64>]) -> Vec<usize> {
    let mut known: Vec<_> = values.iter().flatten().copied().collect();
    if known.len() < 8 {
        return Vec::new();
    }
    known.sort_by(f64::total_cmp);
    let quartile = |part: f64| {
        let at = part * (known.len() - 1) as f64;
        let low = known[at.floor() as usize];
        low + (known[at.ceil() as usize] - low) * at.fract()
    };
    let (first, third) = (quartile(0.25), quartile(0.75));
    let limit = third + 1.5 * (third - first);
    if third <= first {
        return Vec::new();
    }
    (0..values.len()).filter(|at| values[*at].is_some_and(|value| value > limit)).collect()
}

impl Section {
    pub(super) fn public_chart(&self, context: &Value) -> Option<Value> {
        self.chart.as_ref().map(|chart| chart.public(&self.table, context))
    }

    /// Grafik satu bagian di luar laporan, misalnya di panel Sales Production.
    pub(crate) fn chart_for(&self, context: &Value) -> Option<Value> {
        self.chart.as_ref()?.validate(&self.table).inspect_err(|error| eprintln!("Grafik: {error:#}")).ok()?;
        self.public_chart(context)
    }
}

impl Document {
    /// Konteks yang menyertai setiap grafik: cakupan, sumber, kelengkapan, dan waktu pengambilannya.
    pub(super) fn chart_context(&self) -> Value {
        let mut names: Vec<&str> = Vec::new();
        for origin in &self.origins {
            if !names.contains(&origin.name.as_str()) {
                names.push(&origin.name);
            }
        }
        json!({
            "property": self.property, "period": self.period(), "source": names.join(", "), "status": self.status,
            // Pada laporan dengan beberapa sumber, sumber yang usang disebut di daftar kelengkapan, bukan di setiap grafik.
            "stale": self.missing.iter().any(|gap| gap.title.starts_with("Kesegaran")) && self.origins.iter().all(|origin| origin.name == self.origins[0].name),
            "retrieved": self.origins.iter().find_map(|origin| origin.time.as_deref()),
        })
    }

    /// Grafik bagian pertama yang judulnya cocok.
    pub(crate) fn chart_named(&self, title: &str) -> Option<Value> {
        self.sections.iter().find(|section| section.title == title)?.public_chart(&self.chart_context())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: Vec<Vec<Value>>) -> Table {
        Table::new(&[("Tanggal", Unit::Text), ("Kamar", Unit::Count), ("Revenue", Unit::Idr), ("Selisih", Unit::Change), ("Status", Unit::Text)], rows)
    }
    fn days() -> Table {
        table(vec![
            vec![json!("2026-12-01"), json!(3), json!(300), json!(-4), json!("lengkap")],
            vec![json!("2026-12-02"), json!(null), json!(null), json!(null), json!("lengkap")],
            vec![json!("2026-12-03"), json!(0), json!(0), json!(9), json!("parsial")],
        ])
    }

    #[test]
    fn a_chart_from_an_older_report_still_opens() {
        let read = |value: Value| serde_json::from_value::<ChartSpec>(value).unwrap();
        let bars = read(json!({"title": "Revenue booked per kanal", "column": 4, "time": false}));
        assert_eq!((bars.form, bars.measures), (Form::Ranking, vec![vec![4]]));
        let days = read(json!({"title": "Tayangan", "column": 1, "time": true}));
        assert_eq!((days.form, days.measures), (Form::Line, vec![vec![1]]));
        let new = ChartSpec::diverging("Selisih", "Mana yang turun?", &[3], "Tahun lalu").neutral(2.0);
        let again = read(serde_json::to_value(&new).unwrap());
        assert_eq!(serde_json::to_value(again).unwrap(), serde_json::to_value(new).unwrap());
    }

    #[test]
    fn a_chart_that_would_mislead_is_refused() {
        let ok = |spec: ChartSpec| spec.validate(&days()).is_ok();
        assert!(ok(ChartSpec::line("Kamar", "Trennya?", &[1])));
        assert!(!ok(ChartSpec::line("Kamar", "", &[1])), "tujuan kosong");
        assert!(!ok(ChartSpec::line("Kamar", "Trennya?", &[1, 2])), "dua satuan pada satu sumbu");
        assert!(!ok(ChartSpec::line("Kamar", "Trennya?", &[4])), "kolom teks");
        assert!(!ok(ChartSpec::line("Kamar", "Trennya?", &[9])), "kolom tidak ada");
        assert!(!ok(ChartSpec::ranking("Selisih", "Terbesar?", &[3])), "negatif pada sumbu nol");
        assert!(!ok(ChartSpec { baseline: None, ..ChartSpec::diverging("Selisih", "Turun?", &[3], "Acuan") }), "tanpa acuan");
        assert!(!ok(ChartSpec::grouped("Kamar", "Berubah?", &[1])), "satu seri bukan perbandingan");
        let mut broken = days();
        broken.rows.remove(1);
        assert!(ChartSpec::line("Kamar", "Trennya?", &[1]).validate(&broken).is_err(), "tanggal hilang harus menjadi baris kosong");
        let mut empty = days();
        empty.rows.iter_mut().for_each(|row| row[1] = json!(null));
        assert!(ChartSpec::line("Kamar", "Trennya?", &[1]).validate(&empty).is_err(), "tanpa angka");
    }

    #[test]
    fn the_browser_gets_the_order_the_text_and_the_gaps() {
        let table = days();
        let chart = ChartSpec::line("Kamar", "Trennya?", &[1]).state(4).public(&table, &json!({}));
        assert_eq!(chart["measures"][0]["series"][0]["values"], json!([3.0, null, 0.0]));
        assert_eq!(chart["measures"][0]["series"][0]["shown"], json!(["3", null, "0"]));
        assert_eq!(chart["partial"], json!([2]));
        let changes = ChartSpec::diverging("Selisih", "Turun?", &[3], "Acuan").public(&table, &json!({}));
        assert_eq!(changes["measures"][0]["order"], json!([0, 2]));
        assert_eq!(changes["measures"][0]["series"][0]["shown"], json!(["−4%", null, "+9%"]));
        let ranked = ChartSpec::ranking("Kamar", "Terbesar?", &[2, 1]).public(&table, &json!({}));
        assert_eq!(ranked["measures"][0]["order"], json!([0, 2, 1]));
        assert_eq!(ranked["measures"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn months_weeks_and_small_multiples_keep_their_scale_and_order() {
        let months = |labels: [&str; 3]| table(labels.iter().zip([5, 9, 2]).map(|(label, rooms)| vec![json!(label), json!(rooms), json!(rooms), json!(rooms - 5), json!("lengkap")]).collect());
        let year = months(["2026-11", "2026-12", "2027-01"]);
        ChartSpec::line("Kamar", "Trennya?", &[1]).validate(&year).unwrap();
        assert!(ChartSpec::line("Kamar", "Trennya?", &[1]).validate(&months(["2026-11", "2027-01", "2027-02"])).is_err(), "bulan hilang");
        ChartSpec::line("Kamar", "Trennya?", &[1]).validate(&months(["07.00", "08.00", "09.00"])).unwrap();
        for hours in [["07.00", "09.00", "10.00"], ["22.00", "23.00", "24.00"], ["07.00", "08.30", "09.00"]] {
            assert!(ChartSpec::line("Kamar", "Trennya?", &[1]).validate(&months(hours)).is_err(), "jam hilang atau tidak sah: {hours:?}");
        }
        assert!(ChartSpec::line("Kamar", "Trennya?", &[1]).top(8.0).validate(&year).is_err(), "nilai di atas puncak bersama");
        let shared = ChartSpec::line("Kamar", "Trennya?", &[1]).top(100.0).public(&year, &json!({}));
        assert_eq!((shared["measures"][0]["ticks"].as_array().unwrap().last().unwrap()["value"].as_f64(), shared["shared"].as_bool()), (Some(100.0), Some(true)));
        for spec in [ChartSpec::ranking("Kamar", "Mana?", &[1]).ordered(), ChartSpec::diverging("Selisih", "Mana?", &[3], "Acuan").ordered()] {
            assert_eq!(spec.public(&year, &json!({}))["measures"][0]["order"], json!([0, 1, 2]));
        }
    }

    #[test]
    fn only_a_clear_jump_in_enough_days_is_an_outlier() {
        let days = |values: &[f64]| outliers(&values.iter().map(|value| Some(*value)).collect::<Vec<_>>());
        assert_eq!(days(&[10.0, 12.0, 9.0, 11.0, 13.0, 10.0, 12.0, 95.0]), [7]);
        assert!(days(&[10.0, 12.0, 95.0]).is_empty());
        assert!(days(&[4.0; 9]).is_empty());
    }
}
