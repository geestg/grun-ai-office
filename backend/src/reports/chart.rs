//! Geometri grafik, dipakai bersama oleh HTML dan PDF. Satu seri, satu warna, nilai ditulis di ujungnya.

use super::{Section, pdf::text_width, shown};
use crate::{briefing::short_day, reports::Unit};
use chrono::NaiveDate;
use serde_json::json;

const LISTED: usize = 15;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tip {
    Right,
    Left,
    Top,
}

pub(super) enum Shape {
    Bar { x: f64, y: f64, w: f64, h: f64, tip: Tip, hint: String },
    /// Tanggal tanpa data: pita pucat setinggi bidang, bukan batang nol.
    Absent { x: f64, y: f64, w: f64, h: f64, hint: String },
    Rule { x1: f64, y1: f64, x2: f64, y2: f64, strong: bool },
    Text { x: f64, y: f64, text: String, anchor: Anchor, strong: bool },
}

pub(super) struct Drawing {
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) shapes: Vec<Shape>,
    pub(super) note: Option<String>,
}

pub(super) const SIZE: f64 = 9.0;

/// Memotong teks supaya muat, dengan elipsis.
fn fit(text: &str, room: f64) -> String {
    if text_width(text, SIZE, false) <= room {
        return text.to_owned();
    }
    let mut out = text.to_owned();
    while out.pop().is_some() && text_width(&format!("{out}…"), SIZE, false) > room {}
    format!("{}…", out.trim_end())
}

pub(super) fn draw(section: &Section, width: f64) -> Option<Drawing> {
    let chart = section.chart.as_ref()?;
    let unit = section.table.columns[chart.column].unit;
    let rows: Vec<_> = section
        .table
        .rows
        .iter()
        .map(|row| (row[0].as_str().unwrap_or_default().to_owned(), row[chart.column].as_f64()))
        .collect();
    Some(if chart.time { columns(&rows, unit, width) } else { bars(&rows, unit, width) })
}

fn label(value: Option<f64>, unit: Unit) -> String {
    value.and_then(|value| shown(&json!(value), unit)).unwrap_or_else(|| "belum tersedia".into())
}

fn bars(rows: &[(String, Option<f64>)], unit: Unit, width: f64) -> Drawing {
    const ROW: f64 = 20.0;
    const THICK: f64 = 12.0;
    let known = &rows[..rows.len().min(LISTED)];
    let widest = |texts: &mut dyn Iterator<Item = String>| texts.map(|text| text_width(&text, SIZE, false)).fold(0.0, f64::max);
    let names = widest(&mut known.iter().map(|row| row.0.clone())).min(width * 0.36) + 8.0;
    let values = widest(&mut known.iter().map(|row| label(row.1, unit))) + 8.0;
    let low = known.iter().filter_map(|row| row.1).fold(0.0, f64::min);
    let high = known.iter().filter_map(|row| row.1).fold(0.0, f64::max);
    let left = names + if low < 0.0 { values } else { 0.0 };
    let plot = (width - left - if high > 0.0 || low == 0.0 { values } else { 4.0 }).max(20.0);
    let scale = if high - low > 0.0 { plot / (high - low) } else { 0.0 };
    let zero = left - low * scale;
    let height = known.len() as f64 * ROW + 6.0;
    let mut shapes = Vec::new();
    for (index, (name, value)) in known.iter().enumerate() {
        let y = 3.0 + index as f64 * ROW;
        let base = y + ROW / 2.0 + SIZE * 0.35;
        shapes.push(Shape::Text { x: 0.0, y: base, text: fit(name, names - 8.0), anchor: Anchor::Start, strong: false });
        let text = label(*value, unit);
        let size = value.unwrap_or(0.0) * scale;
        if size.abs() > 0.0 {
            let (x, tip) = if size > 0.0 { (zero, Tip::Right) } else { (zero + size, Tip::Left) };
            shapes.push(Shape::Bar { x, y: y + (ROW - THICK) / 2.0, w: size.abs().max(1.0), h: THICK, tip, hint: format!("{name}: {text}") });
        }
        let (x, anchor) = if size < 0.0 { (zero + size - 5.0, Anchor::End) } else { (zero + size + 5.0, Anchor::Start) };
        shapes.push(Shape::Text { x, y: base, text, anchor, strong: value.is_some() });
    }
    shapes.push(Shape::Rule { x1: zero, y1: 0.0, x2: zero, y2: height, strong: true });
    let note = (rows.len() > LISTED).then(|| format!("Grafik memuat {LISTED} baris pertama. Seluruhnya ada di tabel."));
    Drawing { width, height, shapes, note }
}

/// Batas sumbu yang bulat: 1, 2, 2,5, atau 5 kali pangkat sepuluh.
fn step(high: f64) -> f64 {
    let raw = (high / 3.0).max(1.0);
    let power = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().map(|times| times * power).find(|step| *step >= raw && step.fract() == 0.0).unwrap_or(raw.ceil())
}

fn columns(rows: &[(String, Option<f64>)], unit: Unit, width: f64) -> Drawing {
    const PLOT: f64 = 120.0;
    const TOP: f64 = 16.0;
    let high = rows.iter().filter_map(|row| row.1).fold(0.0, f64::max);
    let step = step(high);
    let ticks = (high / step).ceil().max(1.0);
    let left = text_width(&label(Some(ticks * step), unit), SIZE, false) + 8.0;
    let slot = (width - left) / rows.len().max(1) as f64;
    let bar = (slot - 2.0).clamp(1.0, 24.0);
    let floor = TOP + PLOT;
    let mut shapes = Vec::new();
    for tick in 0..=ticks as usize {
        let value = tick as f64 * step;
        let y = floor - PLOT * value / (ticks * step);
        shapes.push(Shape::Text { x: left - 6.0, y: y + SIZE * 0.35, text: label(Some(value), unit), anchor: Anchor::End, strong: false });
        if tick > 0 {
            shapes.push(Shape::Rule { x1: left, y1: y, x2: width, y2: y, strong: false });
        }
    }
    let last_date = rows.last().and_then(|row| row.0.parse::<NaiveDate>().ok());
    let day = |text: &str| match (text.parse::<NaiveDate>(), last_date) {
        (Ok(date), Some(last)) => short_day(date, last),
        _ => text.to_owned(),
    };
    let every = ((46.0 / slot).ceil() as usize).max(1);
    let peak = rows.iter().enumerate().filter_map(|(at, row)| Some((at, row.1?))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|found| found.0);
    let mut absent = false;
    for (index, (name, value)) in rows.iter().enumerate() {
        let middle = left + slot * (index as f64 + 0.5);
        let hint = format!("{}: {}", day(name), label(*value, unit));
        match value {
            Some(value) if *value > 0.0 => {
                let h = (PLOT * value / (ticks * step)).max(1.0);
                shapes.push(Shape::Bar { x: middle - bar / 2.0, y: floor - h, w: bar, h, tip: Tip::Top, hint });
                if peak == Some(index) {
                    let anchor = if middle > width - 30.0 { Anchor::End } else { Anchor::Middle };
                    let x = if anchor == Anchor::End { middle + bar / 2.0 } else { middle };
                    shapes.push(Shape::Text { x, y: floor - h - 4.0, text: label(Some(*value), unit), anchor, strong: true });
                }
            }
            Some(_) => {}
            None => {
                absent = true;
                shapes.push(Shape::Absent { x: middle - slot / 2.0 + 1.0, y: TOP, w: (slot - 2.0).max(1.0), h: PLOT, hint });
            }
        }
        // Label dihitung dari tanggal terakhir, supaya ujung periode selalu terbaca.
        if (rows.len() - 1 - index).is_multiple_of(every) {
            let anchor = if index + 1 == rows.len() && slot < 40.0 { Anchor::End } else { Anchor::Middle };
            let x = if anchor == Anchor::End { width } else { middle };
            shapes.push(Shape::Text { x, y: floor + 13.0, text: day(name), anchor, strong: false });
        }
    }
    shapes.push(Shape::Rule { x1: left, y1: floor, x2: width, y2: floor, strong: true });
    Drawing { width, height: floor + 18.0, shapes, note: absent.then(|| "Pita pucat menandai tanggal yang datanya belum tersedia.".into()) }
}
