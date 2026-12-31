//! Laporan sebagai satu berkas HTML tanpa skrip dan tanpa sumber luar, siap dibuka atau dicetak.

use super::{Document, Section, chart::{self, Anchor, Ink, Shape, Tip}, shown};
use std::fmt::Write as _;

pub(super) fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const STYLE: &str = "\
*{box-sizing:border-box}body{margin:0;background:#f7f6f1;color:#1f352d;font:15px/1.55 'Segoe UI',system-ui,-apple-system,Arial,sans-serif}\
main{max-width:860px;margin:0 auto;padding:40px 32px 56px;background:#fff}\
h1{font-size:26px;line-height:1.25;margin:0 0 8px;color:#173c32}h2{font-size:18px;margin:36px 0 10px;color:#173c32}\
p{margin:0 0 10px}.meta{color:#56665f}.mark{display:inline-block;margin:10px 8px 0 0;padding:3px 10px;border-radius:6px;background:#e8eee9;color:#173c32;font-size:13px;font-weight:600}\
.mark.warn{background:#f6ead2;color:#5f4410}dl{display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:14px 20px;margin:26px 0 0;padding:18px 0;border-block:1px solid #dfe5df}\
dl div{min-width:0}dt{color:#56665f;font-size:13px}dd{margin:2px 0 0;font-size:19px;font-weight:600;color:#173c32;overflow-wrap:anywhere}\
ul{margin:0;padding-left:20px}li{margin:0 0 6px}figure{margin:0 0 14px}figcaption{color:#56665f;font-size:13px;margin:0 0 6px}svg{display:block;width:100%;height:auto}\
.scroll{overflow-x:auto}table{border-collapse:collapse;width:100%;font-size:13.5px}th,td{padding:7px 10px 7px 0;text-align:left;vertical-align:top;border-bottom:1px solid #e6eae5}\
th{color:#56665f;font-weight:600;border-bottom-color:#b9c6be}.n{text-align:right;font-variant-numeric:tabular-nums;white-space:nowrap}tfoot td{font-weight:600;border-bottom:0;border-top:1px solid #b9c6be}\
figure input{position:absolute;opacity:0;width:0;height:0}figure label{display:inline-block;margin:0 6px 10px 0;padding:3px 10px;border:1px solid #c9d3cb;border-radius:6px;font-size:13px;cursor:pointer}\
input:checked+label{background:#173c32;border-color:#173c32;color:#fff}input:focus-visible+label{outline:2px solid #2c5a47;outline-offset:2px}.measure{display:none}\
input:nth-of-type(1):checked~.measure:nth-of-type(1),input:nth-of-type(2):checked~.measure:nth-of-type(2),input:nth-of-type(3):checked~.measure:nth-of-type(3),input:nth-of-type(4):checked~.measure:nth-of-type(4){display:block}\
.hit{outline:0}.hit rect{fill:#173c32;fill-opacity:0}.hit text{visibility:hidden;fill:#173c32;font-weight:600}.hit:hover rect,.hit:focus rect{fill-opacity:.09}.hit:hover text,.hit:focus text{visibility:visible}svg:has(.hit:hover) .hit:focus:not(:hover) text{visibility:hidden}\
tr:target td{background:#e3ebe0}.legend{display:flex;flex-wrap:wrap;gap:4px 16px;margin:6px 0 0;color:#56665f;font-size:13px}.legend i{display:inline-block;width:10px;height:10px;margin-right:6px;border-radius:2px}\
.none{color:#6b7a73}.note{color:#56665f;font-size:13px;margin-top:8px}footer{margin-top:40px;padding-top:14px;border-top:1px solid #dfe5df;color:#56665f;font-size:13px}\
@media(max-width:600px){main{padding:24px 16px 40px}h1{font-size:22px}}\
@media print{figure label{display:none}figure input:checked+label{display:inline-block}body,main{background:#fff}main{max-width:none;padding:0}h2{break-after:avoid}figure,tr{break-inside:avoid}}@page{margin:16mm}";

fn drawing(drawing: &chart::Drawing, title: &str, at: usize) -> String {
    // Satu baris di atas bidang grafik disisakan untuk angka yang sedang ditunjuk.
    let mut out = format!(
        "<svg viewBox=\"0 -14 {} {:.1}\" role=\"group\" aria-label=\"{}\" font-family=\"Arial,Helvetica,sans-serif\" font-size=\"{}\">",
        drawing.width, drawing.height + 14.0, escape(title), chart::SIZE
    );
    for shape in &drawing.shapes {
        match shape {
            Shape::Bar { x, y, w, h, tip, color } => {
                // Ujung nilai membulat, pangkalnya rata pada garis nol.
                let r = 4f64.min(w / 2.0).min(h / 2.0);
                let path = match tip {
                    Tip::Right => format!("M{x:.2} {y:.2}h{:.2}q{r:.2} 0 {r:.2} {r:.2}v{:.2}q0 {r:.2} -{r:.2} {r:.2}h-{:.2}z", w - r, h - 2.0 * r, w - r),
                    Tip::Left => format!("M{:.2} {y:.2}h-{:.2}q-{r:.2} 0 -{r:.2} {r:.2}v{:.2}q0 {r:.2} {r:.2} {r:.2}h{:.2}z", x + w, w - r, h - 2.0 * r, w - r),
                };
                write!(out, "<path fill=\"{color}\" d=\"{path}\"/>").unwrap();
            }
            Shape::Cell { x, y, w, h, color } => write!(out, "<rect fill=\"{color}\" x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" rx=\"3\"/>").unwrap(),
            Shape::Absent { x, y, w, h } => write!(out, "<rect fill=\"#eceee9\" x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\"/>").unwrap(),
            Shape::Rule { x1, y1, x2, y2, strong } => {
                write!(out, "<line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"{}\"/>", if *strong { "#9fb0a6" } else { "#e6eae5" }).unwrap();
            }
            Shape::Mark { x1, y1, x2, y2 } => write!(out, "<line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"#56665f\" stroke-width=\"1.5\" stroke-dasharray=\"4 3\"/>").unwrap(),
            Shape::Path { points, color, dash } => {
                let points = points.iter().map(|(x, y)| format!("{x:.2},{y:.2}")).collect::<Vec<_>>().join(" ");
                write!(out, "<polyline points=\"{points}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2\" stroke-linejoin=\"round\" stroke-linecap=\"round\"{}/>", if *dash { " stroke-dasharray=\"3 4\"" } else { "" }).unwrap();
            }
            Shape::Dot { x, y, r, color, hollow } => {
                write!(out, "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"{r}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.5\"/>", if *hollow { "#fff" } else { color }, if *hollow { color } else { "#fff" }).unwrap();
            }
            Shape::Text { x, y, text, anchor, ink } => {
                let anchor = match anchor { Anchor::Start => "start", Anchor::Middle => "middle", Anchor::End => "end" };
                let color = match ink { Ink::Strong => "#1f352d", Ink::Muted => "#56665f", Ink::White => "#fff" };
                write!(out, "<text x=\"{x:.2}\" y=\"{y:.2}\" text-anchor=\"{anchor}\" fill=\"{color}\">{}</text>", escape(text)).unwrap();
            }
            // Tautan ke baris tabelnya, jadi angka di balik setiap elemen dapat diperiksa tanpa skrip.
            Shape::Hit { x, y, w, h, row, hint } => {
                write!(out, "<a class=\"hit\" href=\"#s{at}r{row}\" aria-label=\"{0}\"><rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" rx=\"3\"/><text x=\"{1}\" y=\"-5\" text-anchor=\"end\">{0}</text></a>",
                    escape(hint), drawing.width).unwrap();
            }
        }
    }
    out.push_str("</svg>");
    if !drawing.legend.is_empty() {
        out.push_str("<p class=\"legend\">");
        for (color, name) in &drawing.legend {
            write!(out, "<span><i style=\"background:{color}\"></i>{}</span>", escape(name)).unwrap();
        }
        out.push_str("</p>");
    }
    if let Some(note) = &drawing.note {
        write!(out, "<p class=\"note\">{}</p>", escape(note)).unwrap();
    }
    out
}

/// Grafik dengan pilihan ukuran memakai tombol radio dan CSS, jadi tetap bekerja tanpa skrip dan tanpa jaringan.
fn figure(section: &Section, at: usize) -> Option<String> {
    let spec = section.chart.as_ref()?;
    let drawn: Vec<_> = spec.plots(&section.table).iter().enumerate()
        .filter_map(|(measure, plot)| Some((plot.series[0].label.clone(), chart::draw(section, measure, 560.0)?))).collect();
    let mut out = format!("<figure><figcaption>{}</figcaption>", escape(&spec.title));
    if let [(_, only)] = drawn.as_slice() {
        out.push_str(&drawing(only, &spec.title, at));
    } else {
        for (measure, (name, _)) in drawn.iter().enumerate() {
            write!(out, "<input type=\"radio\" name=\"s{at}\" id=\"s{at}m{measure}\"{}><label for=\"s{at}m{measure}\">{}</label>", if measure == 0 { " checked" } else { "" }, escape(name)).unwrap();
        }
        for (name, one) in &drawn {
            write!(out, "<div class=\"measure\">{}</div>", drawing(one, &format!("{}, {name}", spec.title), at)).unwrap();
        }
    }
    out.push_str("</figure>");
    Some(out)
}

fn table(section: &Section, at: usize) -> String {
    let table = &section.table;
    let class = |at: usize| if table.numeric(at) { " class=\"n\"" } else { "" };
    let mut out = String::from("<div class=\"scroll\"><table><thead><tr>");
    for (at, column) in table.columns.iter().enumerate() {
        write!(out, "<th scope=\"col\"{}>{}</th>", class(at), escape(&column.label)).unwrap();
    }
    out.push_str("</tr></thead>");
    let row = |out: &mut String, id: String, row: &Vec<serde_json::Value>| {
        write!(out, "<tr{id}>").unwrap();
        for (at, value) in row.iter().enumerate() {
            let cell = shown(value, table.columns[at].unit).map_or_else(|| "<span class=\"none\">belum tersedia</span>".into(), |text| escape(&text));
            write!(out, "<td{}>{cell}</td>", class(at)).unwrap();
        }
        out.push_str("</tr>");
    };
    out.push_str("<tbody>");
    table.rows.iter().enumerate().for_each(|(index, cells)| row(&mut out, format!(" id=\"s{at}r{index}\""), cells));
    out.push_str("</tbody>");
    if let Some(total) = &table.total {
        out.push_str("<tfoot>");
        row(&mut out, String::new(), total);
        out.push_str("</tfoot>");
    }
    out.push_str("</table></div>");
    out
}

pub(crate) fn render(document: &Document) -> String {
    let mut out = format!(
        "<!doctype html>\n<html lang=\"id\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\"><title>{0}</title><style>{STYLE}</style></head><body><main>\
         <h1>{0}</h1><p class=\"meta\">{1}<br>Dibuat {2}</p>",
        escape(&document.title), escape(&document.period()), document.created()
    );
    if document.synthetic {
        out.push_str("<span class=\"mark warn\">Data contoh, bukan hasil live</span>");
    }
    let complete = document.status == super::COMPLETE;
    write!(out, "<span class=\"mark{}\">Data {}</span>", if complete { "" } else { " warn" }, document.status).unwrap();
    if !document.kpis.is_empty() {
        out.push_str("<dl>");
        for kpi in &document.kpis {
            write!(out, "<div><dt>{}</dt><dd>{}</dd></div>", escape(&kpi.label), escape(&shown(&kpi.value, kpi.unit).unwrap_or_else(|| "belum tersedia".into()))).unwrap();
        }
        out.push_str("</dl>");
    }
    for (title, items) in [("Temuan utama", &document.findings), ("Rekomendasi", &document.recommendations)] {
        write!(out, "<h2>{title}</h2><ul>").unwrap();
        for item in items {
            write!(out, "<li>{}</li>", escape(item)).unwrap();
        }
        out.push_str("</ul>");
    }
    for (at, section) in document.sections.iter().enumerate() {
        write!(out, "<h2>{}</h2>{}{}", escape(&section.title), figure(section, at).unwrap_or_default(), table(section, at)).unwrap();
        if let Some(note) = &section.note {
            write!(out, "<p class=\"note\">{}</p>", escape(note)).unwrap();
        }
    }
    out.push_str("<h2>Kelengkapan data</h2>");
    if document.missing.is_empty() {
        out.push_str("<p>Semua sumber laporan ini menyatakan periodenya lengkap.</p>");
    } else {
        out.push_str("<ul>");
        for gap in &document.missing {
            write!(out, "<li><strong>{}</strong>. {}</li>", escape(&gap.title), escape(&gap.reason)).unwrap();
        }
        out.push_str("</ul>");
    }
    out.push_str("<h2>Sumber</h2><ul>");
    for origin in &document.origins {
        write!(out, "<li><strong>{}</strong>, {}. {}. Dibaca {}. Status {}.</li>", escape(&origin.name),
            escape(origin.time.as_deref().unwrap_or("waktu belum tersedia")), escape(&origin.scope), escape(&origin.agent), escape(&origin.status)).unwrap();
    }
    write!(out, "</ul><footer>GRÜN AI Office. Angka dihitung dan diperiksa backend. Temuan dan rekomendasi disusun dari aturan tetap, tanpa model bahasa. ID laporan {}.</footer></main></body></html>\n", document.id).unwrap();
    out
}
