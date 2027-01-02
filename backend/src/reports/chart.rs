//! Geometri grafik, dipakai bersama oleh HTML dan PDF. Angka, urutan, dan acuannya dari ChartSpec.

use super::{Section, Table, Unit, pdf::text_width, shown, spec::{Baseline, ChartSpec, Form, Plot, hour, month}};
use crate::{briefing::short_day, sales_scope::MONTHS};
use chrono::{Datelike, NaiveDate};
use serde_json::json;

const LISTED: usize = 15;
/// Satu seri memakai hijau hutan GRÜN. Urutan beberapa seri sudah divalidasi untuk buta warna.
const SINGLE: &str = "#2c5a47";
const SERIES: [&str; 3] = ["#1f7a55", "#c2851f", "#3a72c4"];
const ABOVE: &str = "#1f7a55";
const BELOW: &str = "#cc7a29";
const EQUAL: &str = "#8d9992";
/// Lima tingkat satu warna, terang ke gelap. Dua yang tergelap memakai teks putih.
const LEVELS: [&str; 5] = ["#e7efe8", "#c5d9ca", "#9dc0aa", "#3f7d61", "#1f5c42"];

/// Kelas kotak kalender harga, dari yang paling jauh di bawah acuan sampai yang paling jauh di atasnya. Diuji untuk buta
/// warna; yang di bawah acuan juga bergaris gelap, jadi warnanya bukan satu-satunya penanda.
pub(super) const CLASSES: [(&str, &str); 5] = [
    ("Undercut 10% atau lebih", "#9c4a10"), ("Undercut", "#d98f4b"), ("Parity", "#d3d9d4"), ("Website unggul", "#7fb89a"), ("Website unggul 10% atau lebih", "#1f6b4a"),
];
/// Cara tabel peringkat menyebut OTA yang dapat dibooking tetapi tidak menampilkan kita.
pub(crate) fn hidden(ota: &str) -> String {
    format!("{ota} tersembunyi")
}
/// Zona posisi di hasil pencarian OTA menurut Brief, memakai warna yang sama.
const ZONES: [&str; 5] = ["Tersembunyi", "", "Posisi 61 ke bawah", "Posisi 16–60", "Posisi 1–15"];
/// Kelas sampai nomor ini berada di bawah acuannya.
const UNDER: usize = 1;
const EDGE: &str = "#1f352d";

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
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Ink {
    Muted,
    Strong,
    White,
}

pub(super) enum Shape {
    Bar { x: f64, y: f64, w: f64, h: f64, tip: Tip, color: &'static str },
    Cell { x: f64, y: f64, w: f64, h: f64, color: &'static str },
    /// Data yang belum tersedia: bidang pucat, bukan batang atau titik nol.
    Absent { x: f64, y: f64, w: f64, h: f64 },
    Rule { x1: f64, y1: f64, x2: f64, y2: f64, strong: bool },
    /// Titik acuan, selalu putus-putus dan bernama.
    Mark { x1: f64, y1: f64, x2: f64, y2: f64 },
    /// Potongan garis; `dash` menuju titik yang masih parsial.
    Path { points: Vec<(f64, f64)>, color: &'static str, dash: bool },
    /// Titik kosong berarti nilainya masih parsial.
    Dot { x: f64, y: f64, r: f64, color: &'static str, hollow: bool },
    Text { x: f64, y: f64, text: String, anchor: Anchor, ink: Ink },
    /// Bidang sentuh untuk HTML. PDF melewatinya.
    Hit { x: f64, y: f64, w: f64, h: f64, row: usize, hint: String },
}

pub(super) struct Drawing {
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) shapes: Vec<Shape>,
    pub(super) legend: Vec<(&'static str, String)>,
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

fn label(value: Option<f64>, unit: Unit) -> String {
    value.and_then(|value| shown(&json!(value), unit)).unwrap_or_else(|| "belum tersedia".into())
}

fn color(plot: &Plot, series: usize) -> &'static str {
    if plot.series.len() == 1 { SINGLE } else { SERIES[series % SERIES.len()] }
}

/// Tingkat warna heatmap dari nilai terhadap yang terbesar.
pub(super) fn level(value: f64, high: f64) -> usize {
    if high <= 0.0 { 0 } else { ((value / high * 5.0).ceil() as usize).clamp(1, 5) - 1 }
}

/// Tingkat warna setiap sel. Persentase dibaca dari nilai terendahnya, karena okupansi 70% dan 95% harus terbedakan.
pub(super) fn levels(plot: &Plot) -> Vec<Option<usize>> {
    let values = || plot.order.iter().filter_map(|at| plot.series[0].values[*at]);
    let high = values().fold(0.0, f64::max);
    let low = if plot.unit == Unit::Percent { values().fold(high, f64::min) } else { 0.0 };
    plot.series[0].values.iter().map(|value| value.map(|value| level(value - low, high - low))).collect()
}

/// Kelas setiap kotak kalender, per seri.
pub(super) fn classes(table: &Table, spec: &ChartSpec, plot: &Plot) -> Vec<Vec<Option<usize>>> {
    let gap = |value: f64| match value.abs() {
        size if size <= spec.neutral => 2,
        size if value < 0.0 => usize::from(size < 10.0),
        size => 3 + usize::from(size >= 10.0),
    };
    let zone = |position: f64| if position <= 15.0 { 4 } else if position <= 60.0 { 3 } else { 2 };
    plot.series.iter().map(|series| series.values.iter().enumerate().map(|(row, value)| match value {
        Some(value) => Some(if spec.zones { zone(*value) } else { gap(*value) }),
        // Tersembunyi tidak punya posisi, tetapi itulah temuan terpentingnya.
        None => (spec.zones && table.rows[row][spec.details[0]].as_str().is_some_and(|text| text.split(", ").any(|known| known == hidden(&series.label)))).then_some(0),
    }).collect()).collect()
}

/// Nama setiap kelas warna kalender dan cara membacanya. Nama kosong berarti kelas itu tidak dipakai.
pub(super) fn reading(spec: &ChartSpec) -> ([&'static str; 5], &'static str) {
    if spec.zones {
        (ZONES, "Garis gelap menandai check-in yang dapat dibooking tetapi tidak ada di 400 hasil teratas. Kotak pucat: habis terjual atau belum dibaca.")
    } else {
        (CLASSES.map(|class| class.0), "Garis gelap menandai Undercut. Kotak pucat: harganya belum diambil, atau tidak ada harga resmi yang sebanding.")
    }
}

/// Satu ukuran dari grafik sebuah bagian. PDF memakai ukuran pertama.
pub(super) fn draw(section: &Section, measure: usize, width: f64) -> Option<Drawing> {
    let spec = section.chart.as_ref()?;
    let plot = spec.plots(&section.table).into_iter().nth(measure)?;
    Some(match spec.form {
        Form::Line => line(section, spec, &plot, width),
        Form::Heatmap => heatmap(section, spec, &plot, width),
        Form::Calendar => calendar(section, spec, &plot, width),
        _ => bars(section, spec, &plot, width),
    })
}

fn text(x: f64, y: f64, text: String, anchor: Anchor, ink: Ink) -> Shape {
    Shape::Text { x, y, text, anchor, ink }
}

fn legend(plot: &Plot) -> Vec<(&'static str, String)> {
    if plot.series.len() < 2 { return Vec::new() }
    plot.series.iter().enumerate().map(|(at, series)| (color(plot, at), series.label.clone())).collect()
}

/// Peringkat, perbandingan periode, selisih, dan capaian: batang mendatar yang berpangkal di nol.
fn bars(section: &Section, spec: &ChartSpec, plot: &Plot, width: f64) -> Drawing {
    let table = &section.table;
    let bullet = spec.form == Form::Bullet;
    let drawn = if bullet { 1 } else { plot.series.len() };
    let (thick, gap) = if drawn > 1 { (8.0, 1.5) } else { (12.0, 0.0) };
    let row = drawn as f64 * (thick + gap) + 8.0;
    // Batang yang membawa rincian memuat seluruh barisnya, misalnya setiap penjual pada satu malam.
    let listed = if spec.details.is_empty() { LISTED } else { usize::MAX };
    let order = &plot.order[..plot.order.len().min(listed)];
    let widest = |texts: &mut dyn Iterator<Item = String>| texts.map(|text| text_width(&text, SIZE, false)).fold(0.0, f64::max);
    let all = || order.iter().flat_map(|at| plot.series.iter().map(|series| series.values[*at]));
    let names = widest(&mut order.iter().map(|at| spec.name(table, *at).to_owned())).min(width * 0.36) + 8.0;
    let values = widest(&mut all().map(|value| label(value, plot.unit))) + 8.0;
    let low = all().flatten().fold(0.0, f64::min);
    let high = all().flatten().fold(0.0, f64::max);
    let left = names + if low < 0.0 { values } else { 0.0 };
    let space = (width - left - if high > 0.0 || low == 0.0 { values } else { 4.0 }).max(20.0);
    let scale = if high - low > 0.0 { space / (high - low) } else { 0.0 };
    let zero = left - low * scale;
    // Nama acuan di atas garisnya.
    let top = if spec.form == Form::Diverging || bullet { 14.0 } else { 0.0 };
    let height = top + order.len() as f64 * row + 4.0;
    let mut shapes = Vec::new();
    for (index, at) in order.iter().enumerate() {
        let (y, name) = (top + 2.0 + index as f64 * row, spec.name(table, *at));
        shapes.push(text(0.0, y + row / 2.0 + SIZE * 0.35 - 1.0, fit(name, names - 8.0), Anchor::Start, Ink::Strong));
        for (series, found) in plot.series.iter().enumerate().take(drawn) {
            let value = found.values[*at];
            let (size, y) = (value.unwrap_or(0.0) * scale, y + 3.0 + series as f64 * (thick + gap));
            let color = match spec.form {
                Form::Diverging if value.unwrap_or(0.0).abs() <= spec.neutral => EQUAL,
                Form::Diverging if size < 0.0 => BELOW,
                Form::Diverging => ABOVE,
                _ if bullet => SINGLE,
                _ => color(plot, series),
            };
            if size.abs() > 0.0 {
                let (x, tip) = if size > 0.0 { (zero, Tip::Right) } else { (zero + size, Tip::Left) };
                shapes.push(Shape::Bar { x, y, w: size.abs().max(1.0), h: thick, tip, color });
            }
            let (x, anchor) = if size < 0.0 { (zero + size - 5.0, Anchor::End) } else { (zero + size + 5.0, Anchor::Start) };
            // Nilai capaian ditulis di luar garis targetnya.
            let target = plot.series.get(1).filter(|_| bullet).and_then(|series| series.values[*at]).map_or(0.0, |target| zero + target * scale);
            let x = if target > x - 5.0 && target < x + text_width(&label(value, plot.unit), SIZE, false) + 3.0 { target + 5.0 } else { x };
            shapes.push(text(x, y + thick / 2.0 + SIZE * 0.35, label(value, plot.unit), anchor, if value.is_some() { Ink::Strong } else { Ink::Muted }));
        }
        if let Some(target) = plot.series.get(1).filter(|_| bullet).and_then(|series| series.values[*at]) {
            let x = zero + target * scale;
            shapes.push(Shape::Mark { x1: x, y1: y, x2: x, y2: y + row - 3.0 });
        }
        let detail = plot.series.iter().map(|series| format!("{} {}", series.label, label(series.values[*at], plot.unit))).collect::<Vec<_>>().join(", ");
        shapes.push(Shape::Hit { x: 0.0, y: y - 1.0, w: width, h: row, row: *at, hint: format!("{name}: {detail}") });
    }
    shapes.push(Shape::Rule { x1: zero, y1: top, x2: zero, y2: height, strong: true });
    if let Some(baseline) = spec.baseline.as_ref().filter(|_| spec.form == Form::Diverging) {
        let half = text_width(&baseline.label, SIZE, false) / 2.0;
        shapes.push(text(zero.clamp(half, (width - half).max(half)), 9.0, baseline.label.clone(), Anchor::Middle, Ink::Muted));
    }
    if bullet {
        shapes.push(text(width, 9.0, format!("Garis putus-putus: {}", plot.series[1].label.to_lowercase()), Anchor::End, Ink::Muted));
    }
    let note = (plot.order.len() > listed).then(|| format!("Grafik memuat {LISTED} dari {} baris. Seluruhnya ada di tabel.", plot.order.len()));
    Drawing { width, height, shapes, legend: if bullet { Vec::new() } else { legend(plot) }, note }
}

/// Batas sumbu yang bulat: 1, 2, 2,5, atau 5 kali pangkat sepuluh.
fn step(high: f64) -> f64 {
    let raw = (high / 3.0).max(1.0);
    let power = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().map(|times| times * power).find(|step| *step >= raw && step.fract() == 0.0).unwrap_or(raw.ceil())
}

/// Garis bantu sumbu dari nol sampai di atas nilai terbesar dan acuannya. Selisih negatif memperpanjangnya ke bawah nol.
pub(super) fn ticks(plot: &Plot, baseline: Option<&Baseline>, top: Option<f64>) -> Vec<f64> {
    let high = plot.series.iter().flat_map(|series| series.values.iter().flatten().copied()).chain(baseline.map(|baseline| baseline.value)).chain(top).fold(0.0, f64::max);
    let low = plot.series.iter().flat_map(|series| series.values.iter().flatten().copied()).fold(0.0, f64::min);
    let step = step(high - low);
    let least = if low < 0.0 { 0.0 } else { 1.0 };
    ((low / step).floor() as i64..=(high / step).ceil().max(least) as i64).map(|tick| tick as f64 * step).collect()
}

/// Potongan yang bersambung. Tanggal tanpa data memutus garisnya.
pub(super) fn runs(values: &[Option<f64>]) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for at in (0..values.len()).filter(|at| values[*at].is_some()) {
        match out.last_mut() {
            Some(run) if run.end == at => run.end = at + 1,
            _ => out.push(at..at + 1),
        }
    }
    out
}

fn line(section: &Section, spec: &ChartSpec, plot: &Plot, width: f64) -> Drawing {
    const PLOT: f64 = 130.0;
    const TOP: f64 = 18.0;
    let table = &section.table;
    let count = table.rows.len().max(1);
    let baseline = spec.baseline.as_ref();
    let ticks = ticks(plot, baseline, spec.top);
    let (low, high) = (ticks[0], *ticks.last().expect("sumbu punya nol dan puncak"));
    let left = ticks.iter().map(|tick| text_width(&label(Some(*tick), plot.unit), SIZE, false)).fold(0.0, f64::max) + 10.0;
    let slot = (width - left) / count as f64;
    let floor = TOP + PLOT;
    let (across, up) = (|at: usize| left + slot * (at as f64 + 0.5), |value: f64| floor - PLOT * (value - low) / (high - low));
    let mut shapes = Vec::new();
    for tick in ticks {
        let y = up(tick);
        shapes.push(text(left - 6.0, y + SIZE * 0.35, label(Some(tick), plot.unit), Anchor::End, Ink::Muted));
        if tick > low {
            shapes.push(Shape::Rule { x1: left, y1: y, x2: width, y2: y, strong: false });
        }
    }
    let last = spec.name(table, count - 1).parse::<NaiveDate>().ok();
    let day = |at: usize| match (spec.name(table, at).parse::<NaiveDate>(), last) {
        (Ok(date), Some(last)) => short_day(date, last),
        _ => month(spec.name(table, at)).map_or_else(|| spec.name(table, at).to_owned(), |first| {
            let name = MONTHS[first.month0() as usize];
            format!("{}{} {}", name[..1].to_uppercase(), &name[1..3], first.year())
        }),
    };
    let empty = |at: usize| plot.series.iter().all(|series| series.values[at].is_none());
    let absent = (0..count).filter(|at| empty(*at)).count();
    let broken = (0..count).any(|at| !empty(at) && plot.series.iter().any(|series| series.values[at].is_none()));
    for at in (0..count).filter(|at| empty(*at)) {
        shapes.push(Shape::Absent { x: across(at) - slot / 2.0 + 0.5, y: TOP, w: (slot - 1.0).max(1.0), h: PLOT });
    }
    if let Some(baseline) = baseline {
        let y = up(baseline.value);
        shapes.push(Shape::Mark { x1: left, y1: y, x2: width, y2: y });
        let words = format!("{} {}", baseline.label, label(Some(baseline.value), if baseline.value.fract() == 0.0 { plot.unit } else { Unit::Decimal }));
        let wide = text_width(&words, SIZE, false);
        // Namanya ditulis di ruang yang paling lengang di sepanjang garisnya. Bila sama lengang, tepi kiri di atas garis.
        let crowd = |x: f64, y: f64| (0..=12).map(|step| x + wide * f64::from(step) / 12.0).map(|x| plot.series.iter().filter(|series| {
            let at = ((x - left) / slot - 0.5).clamp(0.0, (count - 1) as f64);
            let (from, to) = (series.values[at.floor() as usize], series.values[at.ceil() as usize]);
            from.zip(to).is_some_and(|(from, to)| { let line = up(from + (to - from) * at.fract()); line > y - SIZE - 1.0 && line < y + 3.0 })
        }).count()).sum::<usize>();
        let room = (width - left - wide - 8.0).max(0.0);
        let (_, at, beside) = [0.0, 1.0, 0.25, 0.5, 0.75].into_iter().flat_map(|part| [(left + 4.0 + room * part, y - 4.0), (left + 4.0 + room * part, y + SIZE + 3.0)])
            .filter(|(_, y)| *y < floor).map(|(x, y)| (crowd(x, y), x, y)).min_by_key(|found| found.0).expect("selalu ada tempat di atas garis");
        shapes.push(text(at, beside, words, Anchor::Start, Ink::Muted));
    }
    for (series, found) in plot.series.iter().enumerate() {
        let color = color(plot, series);
        let point = |at: usize| (across(at), up(found.values[at].unwrap_or(0.0)));
        let runs = runs(&found.values);
        for run in &runs {
            let solid: Vec<_> = run.clone().filter(|at| !spec.partial(table, *at)).map(point).collect();
            if solid.len() > 1 {
                shapes.push(Shape::Path { points: solid, color, dash: false });
            }
            for at in run.clone().skip(1).filter(|at| spec.partial(table, *at)) {
                shapes.push(Shape::Path { points: vec![point(at - 1), point(at)], color, dash: true });
            }
        }
        // Hanya seri pertama yang puncaknya ditandai, karena hanya angkanya yang ditulis. Sama dengan di layar.
        let peak = plot.peak(series).filter(|_| series == 0);
        for run in &runs {
            for at in run.clone() {
                let (x, y) = point(at);
                let marked = plot.outliers.contains(&at) || peak == Some(at);
                if count <= 16 || run.len() == 1 || marked || spec.partial(table, at) {
                    shapes.push(Shape::Dot { x, y, r: if marked { 3.5 } else { 2.5 }, color, hollow: spec.partial(table, at) });
                }
            }
        }
        // Nilai tertinggi ditulis; sisanya ada di tabel.
        if let Some(at) = peak {
            let (x, y) = point(at);
            let words = format!("{}{}", label(found.values[at], plot.unit), if plot.outliers.contains(&at) { ", pencilan" } else { "" });
            let half = text_width(&words, SIZE, false) / 2.0;
            // Titik terendah ditulis di bawah garisnya, selama tidak menimpa tanggal.
            let beside = if plot.signed && y < floor - 14.0 { y + 13.0 } else { y - 6.0 };
            shapes.push(text(x.clamp(left + half, width - half), beside, words, Anchor::Middle, Ink::Strong));
        }
    }
    let every = ((46.0 / slot).ceil() as usize).max(1);
    for at in 0..count {
        // Label dihitung dari tanggal terakhir, supaya ujung periode selalu terbaca.
        if (count - 1 - at).is_multiple_of(every) {
            let anchor = if at + 1 == count && slot < 40.0 { Anchor::End } else { Anchor::Middle };
            shapes.push(text(if anchor == Anchor::End { width } else { across(at) }, floor + 13.0, day(at), anchor, Ink::Muted));
        }
        let detail = plot.series.iter().map(|series| format!("{} {}", series.label, label(series.values[at], plot.unit))).collect::<Vec<_>>().join(", ");
        let state = if spec.partial(table, at) { ", masih parsial" } else if plot.outliers.contains(&at) { ", pencilan" } else { "" };
        shapes.push(Shape::Hit { x: across(at) - slot / 2.0, y: TOP, w: slot, h: PLOT, row: at, hint: format!("{}: {detail}{state}", day(at)) });
    }
    shapes.push(Shape::Rule { x1: left, y1: floor, x2: width, y2: floor, strong: low == 0.0 });
    let partial = (0..count).any(|at| spec.partial(table, at));
    let step = if hour(spec.name(table, 0)).is_some() { "jam" } else { "tanggal" };
    let note = [
        (absent > 0).then(|| format!("Bidang pucat: {absent} dari {count} {step} belum tersedia, jadi garisnya terputus.")),
        broken.then(|| format!("Garis terputus di {step} yang datanya belum tersedia.")),
        partial.then(|| "Titik kosong: nilainya masih parsial.".to_owned()),
        (!plot.outliers.is_empty()).then(|| "Pencilan: jauh di atas hari lain pada periode ini.".to_owned()),
    ].into_iter().flatten().collect::<Vec<_>>().join(" ");
    Drawing { width, height: floor + 18.0, shapes, legend: legend(plot), note: (!note.is_empty()).then_some(note) }
}

fn heatmap(section: &Section, spec: &ChartSpec, plot: &Plot, width: f64) -> Drawing {
    const ROW: f64 = 22.0;
    const TOP: f64 = 16.0;
    let grid = spec.grid(&section.table).unwrap_or_default();
    let values = &plot.series[0].values;
    let levels = levels(plot);
    let last = grid.rows.last().and_then(|name| name.parse::<NaiveDate>().ok());
    let named = |name: &str| name.parse::<NaiveDate>().ok().zip(last).map_or_else(|| name.to_owned(), |(date, last)| short_day(date, last));
    let names = grid.rows.iter().map(|name| named(name)).map(|name| text_width(&name, SIZE, false)).fold(0.0, f64::max).min(width * 0.36) + 8.0;
    let wide = (width - names) / grid.columns.len().max(1) as f64;
    let mut shapes: Vec<_> = grid.columns.iter().enumerate()
        .map(|(at, name)| text(names + wide * (at as f64 + 0.5), 9.0, fit(name, wide - 4.0), Anchor::Middle, Ink::Muted)).collect();
    for (index, row) in grid.rows.iter().enumerate() {
        let y = TOP + index as f64 * ROW;
        shapes.push(text(0.0, y + ROW / 2.0 + SIZE * 0.35 - 1.0, fit(&named(row), names - 8.0), Anchor::Start, Ink::Strong));
        for (at, column) in grid.columns.iter().enumerate() {
            let (x, w, h) = (names + wide * at as f64, wide - 2.0, ROW - 2.0);
            let found = grid.at(row, column);
            let value = found.and_then(|at| values[at]);
            let depth = found.and_then(|at| levels[at]);
            shapes.push(match depth {
                Some(depth) => Shape::Cell { x, y, w, h, color: LEVELS[depth] },
                None => Shape::Absent { x, y, w, h },
            });
            shapes.push(text(x + w / 2.0, y + h / 2.0 + SIZE * 0.35, value.map_or_else(|| "—".into(), |value| label(Some(value), plot.unit)), Anchor::Middle,
                match depth { None => Ink::Muted, Some(3..) => Ink::White, Some(_) => Ink::Strong }));
            if let Some(found) = found {
                shapes.push(Shape::Hit { x, y, w, h, row: found, hint: format!("{row}, {column}: {} {}", plot.series[0].label, label(value, plot.unit)) });
            }
        }
    }
    let note = "Makin gelap, makin besar. Tanda — berarti tidak tercatat di sumber.".to_owned();
    Drawing { width, height: TOP + grid.rows.len() as f64 * ROW, shapes, legend: Vec::new(), note: Some(note) }
}

/// Selisih per tanggal. Di halaman selebar ini, tanggalnya dibagi per 30 malam dengan baris yang sama di setiap potongannya.
fn calendar(section: &Section, spec: &ChartSpec, plot: &Plot, width: f64) -> Drawing {
    const BAND: usize = 30;
    const ROW: f64 = 18.0;
    const TOP: f64 = 14.0;
    const GAP: f64 = 8.0;
    let table = &section.table;
    let count = table.rows.len();
    let classes = classes(table, spec, plot);
    let (legend, note) = reading(spec);
    let last = count.checked_sub(1).and_then(|at| spec.name(table, at).parse::<NaiveDate>().ok());
    let day = |at: usize| spec.name(table, at).parse::<NaiveDate>().ok().zip(last).map_or_else(String::new, |(date, last)| short_day(date, last));
    let names = plot.series.iter().map(|series| text_width(&series.label, SIZE, false)).fold(0.0, f64::max).min(width * 0.25) + 8.0;
    let wide = (width - names) / BAND as f64;
    let tall = TOP + plot.series.len() as f64 * ROW + GAP;
    let mut shapes = Vec::new();
    for from in (0..count).step_by(BAND) {
        let top = (from / BAND) as f64 * tall;
        let band = from..(from + BAND).min(count);
        for at in band.clone().filter(|at| (at - from).is_multiple_of(5)) {
            shapes.push(text(names + wide * (at - from) as f64, top + 9.0, day(at), Anchor::Start, Ink::Muted));
        }
        for (index, series) in plot.series.iter().enumerate() {
            let y = top + TOP + index as f64 * ROW;
            shapes.push(text(0.0, y + ROW / 2.0 + SIZE * 0.35 - 1.0, fit(&series.label, names - 8.0), Anchor::Start, Ink::Strong));
            for at in band.clone() {
                let (x, w, h) = (names + wide * (at - from) as f64, wide - 1.5, ROW - 2.0);
                // Kotak tanpa isi tidak punya baris di tabel, jadi juga tidak menautkan ke sana.
                let Some(class) = classes[index][at] else {
                    shapes.push(Shape::Absent { x, y, w, h });
                    continue;
                };
                shapes.push(Shape::Cell { x, y, w, h, color: CLASSES[class].1 });
                if class <= UNDER {
                    shapes.push(Shape::Cell { x, y: y + h - 2.5, w, h: 2.5, color: EDGE });
                }
                let detail = if spec.zones { legend[class] } else { spec.details.get(index).and_then(|column| table.rows[at][*column].as_str()).unwrap_or_default() };
                let value = series.values[at].map_or_else(String::new, |value| format!("{}, ", label(Some(value), plot.unit)));
                shapes.push(Shape::Hit { x, y, w, h, row: at, hint: format!("{}, {}: {value}{detail}", series.label, day(at)) });
            }
        }
    }
    let used: Vec<_> = (0..CLASSES.len()).filter(|class| classes.iter().flatten().flatten().any(|found| found == class)).collect();
    Drawing { width, height: count.div_ceil(BAND) as f64 * tall - GAP, shapes, legend: used.into_iter().map(|class| (CLASSES[class].1, legend[class].to_owned())).collect(), note: Some(note.to_owned()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_calendar_reads_two_percent_as_parity_on_both_sides() {
        let read = |values: Vec<Option<f64>>, spec: &ChartSpec, states: &[&str]| {
            let table = Table::new(&[("Tanggal", Unit::Text), ("A", Unit::Decimal), ("Status", Unit::Text)], values.iter().enumerate().map(|(row, value)| vec![json!("2027-01-01"), json!(value), json!(states.get(row).copied().unwrap_or("—"))]).collect());
            classes(&table, spec, &spec.plots(&table)[0]).remove(0)
        };
        let gaps = ChartSpec::calendar("Selisih", "Malam mana?", &[1], "Acuan").neutral(2.0);
        assert_eq!(read([-12.0, -10.0, -9.9, -2.01, -2.0, 0.0, 2.0, 2.01, 9.9, 10.0].into_iter().map(Some).chain([None]).collect(), &gaps, &[]),
            [Some(0), Some(0), Some(1), Some(1), Some(2), Some(2), Some(2), Some(3), Some(3), Some(4), None]);
        // Posisi memakai zona Brief, dan hanya yang tersembunyi yang mendapat warna tanpa angka.
        let zones = ChartSpec::zones("Posisi", "Jumat mana?", &[1], 2);
        assert_eq!(read([Some(1.0), Some(15.0), Some(16.0), Some(60.0), Some(61.0), Some(400.0), None, None].into(), &zones, &["", "", "", "", "", "", "B tersembunyi, A tersembunyi", "A habis terjual"]),
            [Some(4), Some(4), Some(3), Some(3), Some(2), Some(2), Some(0), None]);
    }

    #[test]
    fn a_missing_day_breaks_the_line() {
        assert_eq!(runs(&[Some(1.0), Some(2.0), None, Some(0.0), None, Some(4.0), Some(5.0)]), [0..2, 3..4, 5..7]);
        assert!(runs(&[None, None]).is_empty());
    }

    #[test]
    fn the_largest_value_gets_the_darkest_cell() {
        assert_eq!([level(0.0, 10.0), level(1.0, 10.0), level(6.1, 10.0), level(10.0, 10.0), level(0.0, 0.0)], [0, 0, 3, 4, 0]);
    }
}
