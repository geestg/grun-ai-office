//! Penulis PDF kecil untuk laporan: A4, Helvetica bawaan pembaca PDF, teks tetap dapat disalin dan dicari.

use super::{Document, Section, chart::{self, Anchor, Ink, Shape, Tip}, shown};
use std::fmt::Write as _;

const WIDTH: f64 = 595.0;
const HEIGHT: f64 = 842.0;
const EDGE: f64 = 48.0;
const FOOT: f64 = 56.0;
const ROOM: f64 = WIDTH - 2.0 * EDGE;

const INK: &str = "0.12 0.21 0.18";
const DEEP: &str = "0.09 0.24 0.2";
const MUTED: &str = "0.34 0.4 0.37";
const ACCENT: &str = "0.208 0.396 0.314";
const LINE: &str = "0.9 0.92 0.9";
const RULE: &str = "0.62 0.69 0.65";
const PALE: &str = "0.925 0.933 0.914";

/// "#2c5a47" menjadi tiga angka 0 sampai 1.
fn rgb(hex: &str) -> String {
    let part = |at: usize| f64::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or(0)) / 255.0;
    format!("{:.3} {:.3} {:.3}", part(1), part(3), part(5))
}

/// Lebar huruf Helvetica untuk ASCII 32 sampai 126, per seribu.
const REGULAR: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556,
    556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556,
    556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
const BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556,
    556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611,
    611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

/// Byte WinAnsi. Karakter di luar pengodean menjadi padanan terdekat atau tanda tanya.
fn encode(c: char) -> u8 {
    match c {
        ' '..='~' | '\u{a1}'..='\u{ff}' => c as u32 as u8,
        '–' | '−' | '‑' => 0x96,
        '—' => 0x97,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '…' => 0x85,
        '€' => 0x80,
        '\u{a0}' | '\n' | '\t' | '\u{202f}' => b' ',
        _ => b'?',
    }
}

pub(super) fn text_width(text: &str, size: f64, bold: bool) -> f64 {
    let table = if bold { &BOLD } else { &REGULAR };
    let total: u32 = text
        .chars()
        .map(|c| match encode(c) {
            byte @ 32..=126 => u32::from(table[usize::from(byte - 32)]),
            0x85 | 0x97 => 1000,
            0xc0..=0xde => 722,
            0x91 | 0x92 => 278,
            0xb7 => 333,
            _ => 584,
        })
        .sum();
    f64::from(total) * size / 1000.0
}

fn wrap(text: &str, room: f64, size: f64, bold: bool) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let mut word = word.to_owned();
        loop {
            let line = lines.last_mut().expect("satu baris");
            let joined = if line.is_empty() { word.clone() } else { format!("{line} {word}") };
            if text_width(&joined, size, bold) <= room {
                *line = joined;
                break;
            }
            if !line.is_empty() {
                lines.push(String::new());
                continue;
            }
            // Kata yang lebih panjang dari kolomnya dipotong supaya tidak keluar halaman.
            let mut cut = word.clone();
            while cut.chars().count() > 1 && text_width(&cut, size, bold) > room {
                cut.pop();
            }
            *line = cut.clone();
            word = word[cut.len()..].to_owned();
            if word.is_empty() {
                break;
            }
            lines.push(String::new());
        }
    }
    lines
}

struct Pages {
    done: Vec<Vec<u8>>,
    page: Vec<u8>,
    /// Jarak dari tepi atas halaman.
    y: f64,
}

impl Pages {
    fn new() -> Self {
        Self { done: Vec::new(), page: Vec::new(), y: EDGE }
    }

    fn next(&mut self) {
        self.done.push(std::mem::take(&mut self.page));
        self.y = EDGE;
    }

    /// Pindah halaman bila tinggi berikutnya tidak muat. `true` bila baru pindah.
    fn room(&mut self, height: f64) -> bool {
        let full = self.y + height > HEIGHT - FOOT;
        if full {
            self.next();
        }
        full
    }

    fn op(&mut self, text: &str) {
        self.page.extend_from_slice(text.as_bytes());
    }

    fn text(&mut self, x: f64, y: f64, text: &str, size: f64, bold: bool, color: &str) {
        self.op(&format!("BT /{} {size} Tf {color} rg {x:.2} {:.2} Td (", if bold { "B" } else { "R" }, HEIGHT - y));
        for byte in text.chars().map(encode) {
            if matches!(byte, b'(' | b')' | b'\\') {
                self.page.push(b'\\');
            }
            self.page.push(byte);
        }
        self.op(") Tj ET\n");
    }

    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, color: &str) {
        self.op(&format!("{color} RG 0.7 w {x1:.2} {:.2} m {x2:.2} {:.2} l S\n", HEIGHT - y1, HEIGHT - y2));
    }

    fn fill(&mut self, x: f64, y: f64, w: f64, h: f64, color: &str) {
        self.op(&format!("{color} rg {x:.2} {:.2} {w:.2} {h:.2} re f\n", HEIGHT - y - h));
    }

    /// Batang dengan ujung nilai membulat dan pangkal rata.
    fn bar(&mut self, x: f64, y: f64, w: f64, h: f64, tip: Tip, color: &str) {
        let r = 3f64.min(w / 2.0).min(h / 2.0);
        let k = r * 0.4477;
        let (x2, top, low) = (x + w, HEIGHT - y, HEIGHT - y - h);
        let path = match tip {
            Tip::Right => format!("{x:.2} {low:.2} m {:.2} {low:.2} l {:.2} {low:.2} {x2:.2} {:.2} {x2:.2} {:.2} c {x2:.2} {:.2} l {x2:.2} {:.2} {:.2} {top:.2} {:.2} {top:.2} c {x:.2} {top:.2} l",
                x2 - r, x2 - k, low + k, low + r, top - r, top - k, x2 - k, x2 - r),
            Tip::Left => format!("{x2:.2} {low:.2} m {:.2} {low:.2} l {:.2} {low:.2} {x:.2} {:.2} {x:.2} {:.2} c {x:.2} {:.2} l {x:.2} {:.2} {:.2} {top:.2} {:.2} {top:.2} c {x2:.2} {top:.2} l",
                x + r, x + k, low + k, low + r, top - r, top - k, x + k, x + r),
        };
        self.op(&format!("{color} rg {path} h f\n"));
    }

    fn paragraph(&mut self, text: &str, size: f64, bold: bool, color: &str, indent: f64) {
        for line in wrap(text, ROOM - indent, size, bold) {
            self.room(size * 1.45);
            self.y += size * 1.45;
            self.text(EDGE + indent, self.y - size * 0.35, &line, size, bold, color);
        }
    }

    fn heading(&mut self, text: &str, keep: f64) {
        // Judul tidak ditinggal sendirian di dasar halaman.
        self.room(34.0 + keep);
        self.y += 16.0;
        self.paragraph(text, 13.0, true, DEEP, 0.0);
        self.y += 4.0;
    }

    fn list(&mut self, items: impl Iterator<Item = String>) {
        for item in items {
            self.room(28.0);
            let y = self.y + 9.5;
            self.text(EDGE + 2.0, y, "•", 9.5, false, ACCENT);
            self.paragraph(&item, 9.5, false, INK, 14.0);
            self.y += 3.0;
        }
    }

    /// Garis bersambung atau putus-putus dengan ujung membulat.
    fn path(&mut self, points: &[(f64, f64)], width: f64, dash: &str, color: &str) {
        let mut path = String::new();
        for (at, (x, y)) in points.iter().enumerate() {
            write!(path, "{x:.2} {:.2} {} ", HEIGHT - y, if at == 0 { "m" } else { "l" }).unwrap();
        }
        self.op(&format!("q 1 J 1 j [{dash}] 0 d {color} RG {width} w {path}S Q\n"));
    }

    fn dot(&mut self, x: f64, y: f64, r: f64, fill: &str, edge: &str) {
        let (y, k) = (HEIGHT - y, r * 0.5523);
        self.op(&format!("{fill} rg {edge} RG 1.2 w {:.2} {y:.2} m {:.2} {:.2} {:.2} {:.2} {x:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {y:.2} c {:.2} {:.2} {:.2} {:.2} {x:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {y:.2} c B\n",
            x + r, x + r, y + k, x + k, y + r, y + r, x - k, y + r, x - r, y + k, x - r, x - r, y - k, x - k, y - r, y - r, x + k, y - r, x + r, y - k, x + r));
    }

    fn chart(&mut self, section: &Section) {
        const WHITE: &str = "1 1 1";
        let Some((spec, drawing)) = section.chart.as_ref().zip(chart::draw(section, 0, ROOM)) else { return };
        self.room(drawing.height + 48.0);
        let measures = spec.plots(&section.table);
        // Dengan beberapa ukuran, PDF memakai yang pertama dan menyebut namanya.
        let title = if measures.len() > 1 { format!("{} · {}", spec.title, measures[0].series[0].label) } else { spec.title.clone() };
        self.paragraph(&title, 8.5, false, MUTED, 0.0);
        self.y += 4.0;
        let top = self.y;
        for shape in &drawing.shapes {
            match shape {
                Shape::Bar { x, y, w, h, tip, color } => self.bar(EDGE + x, top + y, *w, *h, *tip, &rgb(color)),
                Shape::Cell { x, y, w, h, color } => self.fill(EDGE + x, top + y, *w, *h, &rgb(color)),
                Shape::Absent { x, y, w, h } => self.fill(EDGE + x, top + y, *w, *h, PALE),
                Shape::Rule { x1, y1, x2, y2, strong } => self.line(EDGE + x1, top + y1, EDGE + x2, top + y2, if *strong { RULE } else { LINE }),
                Shape::Mark { x1, y1, x2, y2 } => self.path(&[(EDGE + x1, top + y1), (EDGE + x2, top + y2)], 1.2, "3 3", MUTED),
                Shape::Path { points, color, dash } => {
                    let points: Vec<_> = points.iter().map(|(x, y)| (EDGE + x, top + y)).collect();
                    self.path(&points, 1.6, if *dash { "2 4" } else { "" }, &rgb(color));
                }
                Shape::Dot { x, y, r, color, hollow } => {
                    let color = rgb(color);
                    self.dot(EDGE + x, top + y, *r, if *hollow { WHITE } else { &color }, if *hollow { &color } else { WHITE });
                }
                Shape::Text { x, y, text, anchor, ink } => {
                    let wide = text_width(text, chart::SIZE, false);
                    let x = EDGE + x - match anchor { Anchor::Start => 0.0, Anchor::Middle => wide / 2.0, Anchor::End => wide };
                    self.text(x, top + y, text, chart::SIZE, false, match ink { Ink::Strong => INK, Ink::Muted => MUTED, Ink::White => WHITE });
                }
                Shape::Hit { .. } => {}
            }
        }
        self.y += drawing.height + 4.0;
        if !drawing.legend.is_empty() {
            let mut x = EDGE;
            for (color, name) in &drawing.legend {
                if x > EDGE && x + 11.0 + text_width(name, 8.5, false) > EDGE + ROOM {
                    x = EDGE;
                    self.y += 12.0;
                }
                self.fill(x, self.y + 3.0, 7.0, 7.0, &rgb(color));
                self.text(x + 11.0, self.y + 9.5, name, 8.5, false, MUTED);
                x += text_width(name, 8.5, false) + 28.0;
            }
            self.y += 14.0;
        }
        if let Some(note) = &drawing.note {
            self.paragraph(note, 8.0, false, MUTED, 0.0);
        }
        self.y += 6.0;
    }

    fn table(&mut self, section: &Section) {
        let table = &section.table;
        const SIZE: f64 = 8.5;
        const PAD: f64 = 8.0;
        let count = table.columns.len();
        let cells = |row: &Vec<serde_json::Value>| -> Vec<String> {
            row.iter().zip(&table.columns).map(|(value, column)| shown(value, column.unit).unwrap_or_else(|| "belum tersedia".into())).collect()
        };
        let head: Vec<_> = table.columns.iter().map(|column| column.label.clone()).collect();
        let body: Vec<_> = section.written().map(|(_, row)| cells(row)).collect();
        let total = table.total.as_ref().map(cells);
        // Kolom angka memakai lebar isinya; judulnya boleh turun baris. Kolom teks berbagi sisanya.
        let natural: Vec<f64> = (0..count)
            .map(|at| {
                let widest = body.iter().chain(&total).map(|row| text_width(&row[at], SIZE, total.is_some())).fold(0.0, f64::max);
                let title = head[at].split_whitespace().map(|word| text_width(word, SIZE, true)).fold(0.0, f64::max);
                widest.max(if table.numeric(at) { title } else { text_width(&head[at], SIZE, true) }) + PAD
            })
            .collect();
        let fixed: f64 = (0..count).filter(|at| table.numeric(*at)).map(|at| natural[at]).sum();
        let flexible: f64 = natural.iter().sum::<f64>() - fixed;
        let left = (ROOM - fixed).max(60.0);
        let mut widths: Vec<f64> = (0..count).map(|at| if table.numeric(at) || flexible <= left { natural[at] } else { natural[at] * left / flexible }).collect();
        let used: f64 = widths.iter().sum();
        if used < ROOM {
            // Sisa ruang dibagi rata supaya tabel selebar halaman.
            widths.iter_mut().for_each(|width| *width += (ROOM - used) / count as f64);
        } else {
            widths.iter_mut().for_each(|width| *width *= ROOM / used);
        }
        let draw = |pages: &mut Self, row: &[String], bold: bool, color: &str, rule: &str| {
            let lines: Vec<_> = row.iter().zip(&widths).map(|(text, width)| wrap(text, width - PAD + 0.5, SIZE, bold)).collect();
            let height = lines.iter().map(Vec::len).max().unwrap_or(1) as f64 * 11.0 + 7.0;
            let mut x = EDGE;
            for (at, lines) in lines.iter().enumerate() {
                for (index, line) in lines.iter().enumerate() {
                    let start = if table.numeric(at) { x + widths[at] - PAD - text_width(line, SIZE, bold) } else { x };
                    pages.text(start, pages.y + 11.0 + index as f64 * 11.0, line, SIZE, bold, color);
                }
                x += widths[at];
            }
            pages.y += height;
            pages.line(EDGE, pages.y - 1.0, WIDTH - EDGE, pages.y - 1.0, rule);
        };
        self.room(50.0);
        draw(self, &head, true, MUTED, RULE);
        for row in &body {
            let lines = row.iter().zip(&widths).map(|(text, width)| wrap(text, width - PAD + 0.5, SIZE, false).len()).max().unwrap_or(1);
            if self.room(lines as f64 * 11.0 + 7.0) {
                draw(self, &head, true, MUTED, RULE);
            }
            draw(self, row, false, INK, LINE);
        }
        if let Some(total) = &total {
            self.room(18.0);
            draw(self, total, true, INK, RULE);
        }
        self.y += 6.0;
    }
}

pub(crate) fn render(document: &Document) -> Vec<u8> {
    let mut pages = Pages::new();
    pages.paragraph(&document.title, 19.0, true, DEEP, 0.0);
    pages.y += 4.0;
    pages.paragraph(&document.period(), 10.0, false, MUTED, 0.0);
    pages.paragraph(&format!("Dibuat {}", document.created()), 10.0, false, MUTED, 0.0);
    pages.y += 6.0;
    if document.synthetic {
        pages.paragraph("Data contoh, bukan hasil live.", 10.0, true, INK, 0.0);
    }
    pages.paragraph(&format!("Status data: {}", document.status), 10.0, true, INK, 0.0);
    if !document.kpis.is_empty() {
        pages.y += 10.0;
        for row in document.kpis.chunks(4) {
            let cell = ROOM / 4.0;
            let labels: Vec<_> = row.iter().map(|kpi| wrap(&kpi.label, cell - 10.0, 8.5, false)).collect();
            let values: Vec<_> = row.iter().map(|kpi| {
                wrap(&shown(&kpi.value, kpi.unit).unwrap_or_else(|| "belum tersedia".into()), cell - 10.0, 13.0, true)
            }).collect();
            let label_height = labels.iter().map(Vec::len).max().unwrap_or(1) as f64 * 11.0;
            let height = label_height + values.iter().map(Vec::len).max().unwrap_or(1) as f64 * 16.0 + 14.0;
            pages.room(height);
            pages.line(EDGE, pages.y, WIDTH - EDGE, pages.y, LINE);
            for (at, (label, value)) in labels.iter().zip(&values).enumerate() {
                let x = EDGE + cell * at as f64;
                for (index, line) in label.iter().enumerate() {
                    pages.text(x, pages.y + 14.0 + index as f64 * 11.0, line, 8.5, false, MUTED);
                }
                for (index, line) in value.iter().enumerate() {
                    pages.text(x, pages.y + 18.0 + label_height + index as f64 * 16.0, line, 13.0, true, DEEP);
                }
            }
            pages.y += height;
        }
    }
    pages.heading("Temuan utama", 20.0);
    pages.list(document.findings.iter().cloned());
    pages.heading("Rekomendasi", 20.0);
    pages.list(document.recommendations.iter().cloned());
    for section in &document.sections {
        let keep = chart::draw(section, 0, ROOM).map_or(50.0, |drawing| drawing.height + 48.0);
        pages.heading(&section.title, keep);
        pages.chart(section);
        pages.table(section);
        if let Some(note) = &section.note {
            pages.paragraph(note, 8.5, false, MUTED, 0.0);
        }
    }
    pages.heading("Kelengkapan data", 20.0);
    if document.missing.is_empty() {
        pages.paragraph("Semua sumber laporan ini menyatakan periodenya lengkap.", 9.5, false, INK, 0.0);
    }
    pages.list(document.missing.iter().map(|gap| format!("{}. {}", gap.title, gap.reason)));
    pages.heading("Sumber", 20.0);
    pages.list(document.origins.iter().map(|origin| {
        format!("{}, {}. {}. Dibaca {}. Status {}.", origin.name, origin.time.as_deref().unwrap_or("waktu belum tersedia"), origin.scope, origin.agent, origin.status)
    }));
    pages.y += 8.0;
    pages.paragraph("Angka dihitung dan diperiksa backend. Temuan dan rekomendasi disusun dari aturan tetap, tanpa model bahasa.", 8.5, false, MUTED, 0.0);
    pages.next();
    assemble(document, pages.done)
}

fn assemble(document: &Document, pages: Vec<Vec<u8>>) -> Vec<u8> {
    let count = pages.len();
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R /Lang (id-ID) >>".to_vec(),
        format!("<< /Type /Pages /Count {count} /Kids [{}] >>", (0..count).map(|at| format!("{} 0 R", 6 + at * 2)).collect::<Vec<_>>().join(" ")).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec(),
    ];
    // Judul dokumen dalam UTF-16, supaya huruf Ü terbaca di bilah pembaca PDF.
    let mut info = String::from("<< /Producer (GRUN AI Office) /Title <FEFF");
    for unit in document.title.encode_utf16() {
        write!(info, "{unit:04X}").unwrap();
    }
    write!(info, "> /CreationDate (D:{}) >>", document.created_at.format("%Y%m%d%H%M%S+08'00'")).unwrap();
    objects.push(info.into_bytes());
    for (at, page) in pages.into_iter().enumerate() {
        let mut footer = Pages::new();
        footer.line(EDGE, HEIGHT - 42.0, WIDTH - EDGE, HEIGHT - 42.0, LINE);
        footer.text(EDGE, HEIGHT - 28.0, &format!("GRÜN AI Office · {}", document.title), 8.0, false, MUTED);
        let number = format!("Halaman {} dari {count}", at + 1);
        footer.text(WIDTH - EDGE - text_width(&number, 8.0, false), HEIGHT - 28.0, &number, 8.0, false, MUTED);
        let content = [page, footer.page].concat();
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {WIDTH} {HEIGHT}] /Resources << /Font << /R 3 0 R /B 4 0 R >> >> /Contents {} 0 R >>",
            7 + at * 2
        ).into_bytes());
        let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
        stream.extend(content);
        stream.extend(b"\nendstream");
        objects.push(stream);
    }
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (at, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", at + 1).into_bytes());
        out.extend(object);
        out.extend(b"\nendobj\n");
    }
    let start = out.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        writeln!(tail, "{offset:010} 00000 n ").unwrap();
    }
    write!(tail, "trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{start}\n%%EOF\n", objects.len() + 1).unwrap();
    out.extend(tail.into_bytes());
    out
}
