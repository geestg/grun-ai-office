//! Pertanyaan tentang laporan yang sedang dibuka manajer, dijawab dari isi laporan itu. Tidak ada angka baru, dan isinya
//! tidak dikirim ke Luna. `None` berarti pertanyaannya bukan tentang laporan ini, jadi mengikuti jalur biasa.

use super::{Document, Kind, Section, Unit, request, shown, span};
use crate::{briefing::day, sales_scope::Property};
use chrono::{DateTime, FixedOffset};
use std::fmt::Write as _;

const ASKS: [&str; 20] = [
    "apa", "apakah", "berapa", "kenapa", "mengapa", "penyebab", "bagaimana", "mana", "siapa", "kapan", "jelaskan", "ringkas",
    "ringkasan", "ringkaskan", "rangkum", "rincian", "rinci", "tampilkan", "sebutkan", "sumber",
];
/// Permintaan membuat tulisan, menugaskan agen, atau meminta strategi. Itu pekerjaan, bukan pertanyaan tentang isi laporan.
const TASKS: [&str; 18] = [
    "buat", "buatkan", "tulis", "tuliskan", "susun", "caption", "email", "draf", "kirim", "kirimkan", "delegasikan", "tugaskan", "terbitkan",
    "jadwalkan", "terjemahkan", "strategi", "ide", "tips",
];
const WHY: [&str; 3] = ["kenapa", "mengapa", "penyebab"];
const WHOLE: [&str; 7] = ["ringkas", "ringkasan", "ringkaskan", "rangkum", "temuan", "rekomendasi", "isi"];
/// Kata yang ada di hampir semua laporan, jadi tidak menunjuk satu bagian.
const COMMON: [&str; 40] = [
    "yang", "dan", "atau", "ini", "itu", "dari", "untuk", "pada", "dengan", "ada", "laporan", "data", "angka", "hari", "per", "total", "paling",
    "tertinggi", "terendah", "terbesar", "terkecil", "terbanyak", "tersedikit", "terbaik", "terburuk", "tertinggal", "puncak", "naik", "turun", "lebih", "sudah", "belum", "berapa", "grün", "periode", "tanggal", "jumlah",
    "kita", "kami", "resorts",
];
const LISTED: usize = 12;
const HIGHEST: [&str; 5] = ["tertinggi", "terbesar", "terbanyak", "terbaik", "puncak"];
const LOWEST: [&str; 5] = ["terendah", "terkecil", "tersedikit", "terburuk", "tertinggal"];

/// Tanggal ISO di tabel ditulis seperti di kalimat.
fn cell(value: &serde_json::Value, unit: Unit) -> String {
    match value.as_str().and_then(|text| text.parse::<chrono::NaiveDate>().ok()) {
        Some(date) => day(date),
        None => shown(value, unit).unwrap_or_else(|| "belum tersedia".into()),
    }
}

/// Kata tanpa akhiran "-nya", jadi "tayangannya" menunjuk ukuran yang sama dengan "tayangan".
fn words(text: &str) -> Vec<String> {
    let stem = |word: &str| word.strip_suffix("nya").filter(|stem| stem.chars().count() > 2).unwrap_or(word).to_owned();
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(stem).collect()
}

/// Kalimat yang bertanya tentang apa yang sedang tampil, bukan permintaan pekerjaan.
fn asks(text: &str) -> bool {
    let list = words(text);
    let has = |terms: &[&str]| list.iter().any(|word| terms.contains(&word.as_str()));
    !text.trim_start().starts_with('/') && !has(&TASKS) && (has(&ASKS) || text.trim_end().ends_with('?'))
}

/// Pertanyaan tentang tampilan yang belum punya data. Menyebut laporan atau properti lain berarti pokok bahasannya lain.
pub(crate) fn asks_here(text: &str) -> bool {
    let list = words(text);
    let list: Vec<_> = list.iter().map(String::as_str).collect();
    asks(text) && request::kind(&text.to_lowercase(), &list).is_none() && Property::mentioned(&list).next().is_none()
}

/// Fungsi yang disebut dengan namanya. Menyebut fungsi lain berarti manajer berpindah pokok bahasan.
fn family(kind: Kind) -> u8 {
    match kind {
        Kind::SalesProduction | Kind::PickUp | Kind::Channels | Kind::RoomProduction | Kind::Hours => 1,
        Kind::Pricing | Kind::Prices | Kind::OnTheBooks | Kind::Compset | Kind::OtaRank => 2,
        Kind::SocialMedia | Kind::Linkedin => 3,
        Kind::Ads | Kind::Audience => 4,
        Kind::RepeatGuest => 5,
        Kind::GuestHappiness => 6,
        Kind::B2b | Kind::Mailbox => 7,
        Kind::MorningBoard => 8,
    }
}

impl Document {
    /// Judul, periode, dan versinya: konteks yang ikut bersama pertanyaan manajer.
    pub(crate) fn subject(&self) -> String {
        format!("{}, {}, {}", self.title, span(self.start, self.end), self.edition())
    }

    fn edition(&self) -> String {
        if self.id.starts_with("20") && self.id.contains('.') {
            return format!("versi briefing {}", self.id.splitn(3, '.').take(2).collect::<Vec<_>>().join("."));
        }
        format!("dibaca {}", self.created())
    }

    pub(crate) fn is_briefing(&self) -> bool {
        self.kind == Kind::MorningBoard
    }

    pub(crate) fn answer(&self, text: &str, now: DateTime<FixedOffset>) -> Option<String> {
        let list = words(text);
        let list: Vec<_> = list.iter().map(String::as_str).collect();
        let has = |terms: &[&str]| list.iter().any(|word| terms.contains(word));
        if !asks(text) || !self.covers(text, &list, now) {
            return None;
        }
        let asked: Vec<_> = list.iter().copied().filter(|word| word.chars().count() > 1 && !ASKS.contains(word) && !COMMON.contains(word) && word.parse::<u32>().is_err()).collect();
        let score = |label: &str| { let label = words(label); asked.iter().filter(|word| label.iter().any(|known| known == *word)).count() };

        let mut out = String::new();
        let best = |scores: Vec<usize>| scores.into_iter().max().filter(|top| *top > 0);
        // "Tertinggi" atau "terendah" menunjuk satu baris, di ukuran yang disebut.
        let edge = [(true, &HIGHEST[..]), (false, &LOWEST[..])].into_iter().find(|(_, terms)| has(terms)).map(|(highest, _)| highest);
        let top = best(self.kpis.iter().map(|kpi| score(&kpi.label)).collect());
        let kpis: Vec<_> = self.kpis.iter().filter(|kpi| Some(score(&kpi.label)) == top).collect();
        // Satu bagian menjawab bila judul, kolom, atau barisnya disebut. Baris yang disebut tampil sendiri.
        let rows = |section: &Section| -> Vec<usize> {
            let scores: Vec<_> = section.table.rows.iter().map(|row| row.first().and_then(|cell| cell.as_str()).map_or(0, score)).collect();
            let top = best(scores.clone());
            scores.iter().enumerate().filter(|(_, found)| Some(**found) == top).map(|(at, _)| at).collect()
        };
        let weigh = |section: &Section| {
            let columns = section.table.columns.iter().skip(1).map(|column| score(&column.label)).max().unwrap_or(0);
            // Kolom pertama menyebut apa yang dirinci, misalnya "Asal tamu", jadi lebih tepat daripada kata yang kebetulan ada di satu baris.
            let listed = section.table.columns.first().filter(|column| !column.label.starts_with("Tanggal")).map_or(0, |column| score(&column.label));
            2 * (2 * score(&section.title) + columns + 2 * usize::from(!rows(section).is_empty())) + 3 * listed
        };
        let sections: Vec<_> = self.sections.iter().map(|section| (weigh(section), section)).collect();
        let heaviest = best(sections.iter().map(|(weight, _)| *weight).collect());
        let section = sections.iter().find(|(weight, _)| Some(*weight) == heaviest).map(|(_, section)| *section);
        let gaps: Vec<_> = self.missing.iter().filter(|gap| score(&gap.title) > 0).collect();
        let whole = has(&WHOLE) || asked.is_empty();
        if !whole && kpis.is_empty() && section.is_none() && gaps.is_empty() {
            return None;
        }

        writeln!(out, "### {}\n", self.title).unwrap();
        if whole {
            for text in self.findings.iter().take(3) {
                writeln!(out, "- {text}").unwrap();
            }
            for text in self.recommendations.iter().take(3).filter(|_| !has(&WHY)) {
                writeln!(out, "- Saran: {text}").unwrap();
            }
        }
        for kpi in &kpis {
            writeln!(out, "- {}: {}", kpi.label, shown(&kpi.value, kpi.unit).unwrap_or_else(|| "belum tersedia".into())).unwrap();
        }
        // Angka utama yang sudah menjawab semua kata yang ditanyakan tidak disusul tabel yang mengulangnya.
        let told = edge.is_none() && top == Some(asked.len()) && !section.is_some_and(|section| !rows(section).is_empty());
        if let Some(section) = section.filter(|_| !whole && !told) {
            let table = &section.table;
            let named = match edge.and_then(|highest| {
                let columns = table.columns.iter().enumerate().skip(1).filter(|(_, column)| column.unit != Unit::Text);
                // Tanpa ukuran yang disebut, yang dipakai ukuran utama grafiknya.
                let main = section.chart.as_ref().and_then(|chart| chart.main());
                let (at, _) = columns.max_by_key(|(at, column)| (score(&column.label), Some(*at) == main, std::cmp::Reverse(*at)))?;
                let values = table.rows.iter().enumerate().filter_map(|(row, cells)| Some((row, cells[at].as_f64()?)));
                values.max_by(|a, b| { let order = a.1.total_cmp(&b.1); if highest { order } else { order.reverse() }.then(b.0.cmp(&a.0)) })
            }) {
                Some((row, _)) => vec![row],
                None => rows(section),
            };
            let picked: Vec<_> = if named.is_empty() { table.rows.iter().take(LISTED).collect() } else { named.iter().take(LISTED).map(|at| &table.rows[*at]).collect() };
            writeln!(out, "\n**{}**\n\n| {} |\n|{}", section.title, table.columns.iter().map(|column| column.label.as_str()).collect::<Vec<_>>().join(" | "), " --- |".repeat(table.columns.len())).unwrap();
            for row in picked.into_iter().chain(table.total.as_ref().filter(|_| named.is_empty())) {
                let cells = row.iter().zip(&table.columns).map(|(value, column)| cell(value, column.unit).replace('|', "\\|"));
                writeln!(out, "| {} |", cells.collect::<Vec<_>>().join(" | ")).unwrap();
            }
            if named.is_empty() && table.rows.len() > LISTED {
                writeln!(out, "\n{LISTED} dari {} baris. Selebihnya ada di PDF dan HTML.", table.rows.len()).unwrap();
            }
            if let Some(note) = &section.note {
                writeln!(out, "\n{note}").unwrap();
            }
        }
        for gap in gaps {
            writeln!(out, "\nBelum tersedia: {}. {}", gap.title, gap.reason).unwrap();
        }
        if has(&WHY) {
            out.push_str("\nSumber ini tidak mencatat penyebabnya.\n");
        }
        let label = if self.synthetic { " Data contoh, bukan hasil live." } else { "" };
        write!(out, "\nMengacu {}. Status data {}.{label}", self.subject(), self.status).unwrap();
        Some(out)
    }

    /// Properti, periode, dan fungsi yang disebut harus sama dengan laporannya. Yang lain dijawab dari sumbernya sendiri.
    fn covers(&self, text: &str, list: &[&str], now: DateTime<FixedOffset>) -> bool {
        let own = words(&self.property);
        let own: Vec<_> = own.iter().map(String::as_str).collect();
        let place = Property::mentioned(list).all(|property| Property::mentioned(&own).any(|known| known == property));
        let period = match request::range(list, now.with_timezone(&crate::sales_production::WITA).date_naive()) {
            Some(Ok(range)) => (range.start, range.end) == (self.start, self.end),
            Some(Err(_)) => false,
            None => true,
        };
        let topic = match request::kind(&text.to_lowercase(), list) {
            Some(kind @ (Kind::MorningBoard | Kind::SocialMedia | Kind::RepeatGuest | Kind::Pricing | Kind::B2b | Kind::GuestHappiness | Kind::Ads | Kind::Audience)) => family(kind) == family(self.kind),
            _ => true,
        };
        place && period && topic
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reports::{COMPLETE, ChartSpec, Kpi, Missing, Origin, Table, Unit};
    use serde_json::json;

    fn now() -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339("2026-12-31T04:00:00Z").unwrap()
    }

    fn report() -> Document {
        let day = "2026-12-30".parse().unwrap();
        let mut out = Document::new(Kind::PickUp, "GRÜN Uluwatu", "tanggal booking WITA", day, day);
        out.kpis = vec![Kpi { label: "Room nights".into(), unit: Unit::Count, value: json!(280) }, Kpi { label: "ADR".into(), unit: Unit::Idr, value: json!(3450000) }];
        out.sections.push(Section::new("Channels", Table::new(&[("Kanal", Unit::Text), ("Room nights", Unit::Count), ("Revenue booked", Unit::Idr)],
            vec![vec![json!("OTA"), json!(24), json!(58200000)], vec![json!("Event"), json!(240), json!(864000000)]])).chart(ChartSpec::ranking("Room nights", "Kanal mana yang terbesar?", &[1])));
        out.findings.push("Event membawa 240 room nights.".into());
        out.recommendations.push("Pastikan booking Event tercatat benar.".into());
        out.missing.push(Missing { title: "Hour by Hour".into(), reason: "Waktu booking belum ada di sumber.".into() });
        out.origins.push(Origin { name: "VHP".into(), agent: "Revenue & Yield".into(), time: None, status: COMPLETE.into(), scope: "Produksi".into() });
        out.settle();
        out.scheduled("2026-12-31.2.revenue-yield".into(), now(), false)
    }

    #[test]
    fn a_question_is_answered_from_the_open_report_with_its_version() {
        assert!(report().answer("Berapa ADR-nya?", now()).unwrap().contains("3.450.000"));
        let adr = report().answer("Berapa ADR?", now()).unwrap();
        assert!(adr.contains("- ADR: Rp3.450.000") && adr.contains("versi briefing 2026-12-31.2") && !adr.contains("- Room nights"), "{adr}");
        let nights = report().answer("Berapa room nightsnya?", now()).unwrap();
        assert!(nights.contains("- Room nights: 280") && !nights.contains("| OTA"), "{nights}");
        let row = report().answer("Berapa revenue Event?", now()).unwrap();
        assert!(row.contains("| Event | 240 | Rp864.000.000 |") && !row.contains("| OTA"), "{row}");
        let highest = report().answer("Kanal mana dengan room nights tertinggi?", now()).unwrap();
        assert!(highest.contains("| Event | 240 |") && !highest.contains("| OTA"), "{highest}");
        let lowest = report().answer("Kanal mana dengan revenue terendah?", now()).unwrap();
        assert!(lowest.contains("| OTA | 24 |") && !lowest.contains("| Event"), "{lowest}");
        // Yang disebut hanya apa yang dirinci. Ukurannya mengikuti grafik, dan jawabannya satu baris.
        let channel = report().answer("Kanal mana yang terbesar?", now()).unwrap();
        assert!(channel.contains("| Event | 240 |") && !channel.contains("| OTA"), "{channel}");
        assert!(report().answer("Kenapa room nights naik?", now()).unwrap().contains("tidak mencatat penyebabnya"));
        assert!(report().answer("Ringkas laporan ini", now()).unwrap().contains("Event membawa 240"));
        assert!(report().answer("Mana hour by hour?", now()).unwrap().contains("Waktu booking belum ada"));
    }

    #[test]
    fn another_scope_or_a_task_keeps_its_own_path() {
        for text in ["Berapa room nights Canggu?", "Berapa room nights 7 hari?", "Berapa tayangan LinkedIn?", "Buat caption tentang room nights", "Halo Koordinator", "/harga-tampil Uluwatu", "Berapa okupansi?"] {
            assert!(report().answer(text, now()).is_none(), "{text}");
        }
        assert!(report().answer("Berapa room nights Uluwatu 30 Desember 2026?", now()).is_some(), "cakupan yang sama tetap dijawab");
    }
}
