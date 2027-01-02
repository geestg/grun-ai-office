//! Pertanyaan yang menyilang beberapa fungsi, misalnya penurunan booking atau pengaruh harga terhadap pickup. Setiap agen
//! membaca laporannya sendiri, lalu Koordinator menyusun hasilnya berdampingan. Tidak ada kalimat dari model di sini: yang
//! tertulis hanya isi laporan yang lolos pemeriksaan, dan fungsi yang belum punya data disebut beserta alasannya.

use crate::{
    consent::{self, Source},
    modules::{self, Query},
    reports::Document,
    sales_scope::Property,
    sources::Sources,
};
use chrono::{DateTime, FixedOffset};
use std::fmt::Write as _;

/// Tindakan pekanan menurut Brief: tiga sampai lima.
const ACTIONS: usize = 5;
const TOLD: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Topic {
    Decline,
    Marketing,
    Price,
    B2b,
    Happiness,
    Weekly,
}

/// Satu agen dan laporan yang dibacanya.
pub(crate) struct Part {
    pub(crate) agent: &'static str,
    /// Yang diminta Koordinator, tampil di riwayat tugasnya.
    pub(crate) brief: &'static str,
    reads: Vec<(&'static str, Query)>,
}

/// Hasil satu agen: laporan yang tersedia, dan alasan untuk yang belum.
#[derive(Default)]
pub(crate) struct Found {
    documents: Vec<Document>,
    missing: Vec<String>,
}

pub(crate) struct Study {
    topic: Topic,
    property: Option<Property>,
}

fn query(pairs: &[(&str, &str)]) -> Query {
    pairs.iter().map(|(name, value)| ((*name).into(), (*value).into())).collect()
}

/// Nama properti seperti di pilihan filternya.
fn slug(property: Property) -> &'static str {
    match property {
        Property::Uluwatu => "uluwatu",
        Property::Canggu => "canggu",
        Property::Ubud => "ubud",
    }
}

impl Study {
    /// `None` berarti pertanyaannya milik satu fungsi atau percakapan biasa.
    pub(crate) fn asked(text: &str) -> Option<Self> {
        // Keputusan atas rekomendasi lebih dulu: “Setujui rekomendasi 2, target dua balasan pekan ini” bukan permintaan kajian.
        if text.trim_start().starts_with('/') || crate::decisions::Ask::parse(text).is_some() {
            return None;
        }
        let text = text.to_lowercase();
        let words: Vec<_> = text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
        let has = |terms: &[&str]| words.iter().any(|word| terms.contains(word) || word.strip_suffix("nya").is_some_and(|stem| terms.contains(&stem)));
        let says = |phrases: &[&str]| phrases.iter().any(|phrase| text.contains(phrase));
        // Membuat dokumen, menulis, atau mengirim adalah pekerjaan lain.
        if has(&["buat", "buatkan", "tulis", "tuliskan", "kirim", "kirimkan", "draf", "caption", "email", "delegasikan", "tugaskan", "jadwalkan"]) {
            return None;
        }
        let analyses = has(&["analisis", "analisa", "evaluasi", "kenapa", "mengapa", "penyebab", "identifikasi", "telusuri"]);
        let links = has(&["terhadap", "dampak", "berdampak", "pengaruh", "berpengaruh", "memengaruhi", "mempengaruhi", "hubungan", "kontribusi", "berkontribusi", "efek"]);
        let booking = has(&["booking", "reservasi", "pickup", "penjualan", "sales", "produksi", "revenue"]) || says(&["pick up", "room nights"]);
        let topic = if has(&["rekomendasi", "tindakan", "prioritas"]) && (has(&["mingguan", "pekanan"]) || says(&["minggu ini", "pekan ini", "minggu depan", "pekan depan"])) {
            Topic::Weekly
        } else if (says(&["guest happiness", "kepuasan tamu"])) && analyses {
            Topic::Happiness
        } else if has(&["b2b", "korporat", "corporate"]) && has(&["peluang", "potensi", "prospek"]) && analyses {
            Topic::B2b
        } else if has(&["harga", "tarif", "pricing"]) && booking && (links || analyses) {
            Topic::Price
        } else if (has(&["pemasaran", "marketing", "iklan", "kampanye", "konten", "linkedin"]) || says(&["social media", "media sosial"])) && booking && links {
            Topic::Marketing
        } else if booking && has(&["turun", "menurun", "penurunan", "melemah", "lemah", "sepi", "anjlok"]) && analyses {
            Topic::Decline
        } else {
            return None;
        };
        Some(Self { topic, property: Property::mentioned(&words).next() })
    }

    pub(crate) fn names_property(&self) -> bool {
        self.property.is_some()
    }

    pub(crate) fn weekly(&self) -> bool {
        self.topic == Topic::Weekly
    }

    fn title(&self) -> String {
        let name = match self.topic {
            Topic::Decline => "Penurunan booking",
            Topic::Marketing => "Pemasaran terhadap penjualan",
            Topic::Price => "Harga terhadap pickup",
            Topic::B2b => "Peluang B2B",
            Topic::Happiness => "Guest Happiness",
            Topic::Weekly => "Rekomendasi pekan ini",
        };
        self.property.map_or_else(|| name.into(), |property| format!("{name}, {}", property.label()))
    }

    /// Pembagian kerjanya. Setiap laporan dibaca pemilik sumbernya.
    pub(crate) fn parts(&self) -> Vec<Part> {
        let places: Vec<_> = self.property.map_or_else(|| Property::ALL.to_vec(), |property| vec![property]);
        let place = slug(self.property.unwrap_or(Property::Uluwatu));
        let sales = |kind: &'static str| Part {
            agent: "revenue-yield",
            brief: "Baca produksi tujuh hari dan pembandingnya.",
            reads: places.iter().map(|property| ("sales-pick-up", query(&[("laporan", kind), ("properti", slug(*property)), ("periode", "7-hari")]))).collect(),
        };
        let prices = Part { agent: "rate-parity", brief: "Baca kamar terisi dan harga tampil.", reads: vec![("pricing-yielding", query(&[("properti", place)]))] };
        let social = Part { agent: "social-media", brief: "Baca performa organik tujuh hari.", reads: vec![("social-media", Query::new())] };
        let google = Part { agent: "google-ads", brief: "Baca hasil Google Ads dan kunjungan situs.", reads: vec![("paid-media", query(&[("platform", "google-ads"), ("laporan", "hasil")])), ("paid-media", query(&[("platform", "website")]))] };
        let meta = Part { agent: "meta-ads", brief: "Baca hasil Meta Ads dan enquiry WhatsApp.", reads: vec![("paid-media", query(&[("platform", "meta-ads"), ("laporan", "hasil")])), ("paid-media", query(&[("platform", "whatsapp")]))] };
        let b2b = Part { agent: "grun-mail", brief: "Baca prioritas B2B dan antrean balasannya.", reads: vec![("b2b-mail", Query::new())] };
        let happiness = || ("repeat-guest", query(&[("laporan", "guest-happiness")]));
        let rooms = |reads| Part { agent: "reporting-desk", brief: "Baca Guest Happiness dan kesiapan kamar.", reads };
        match self.topic {
            Topic::Decline => vec![sales("sales-production"), prices, social, google, meta],
            Topic::Marketing => vec![social, google, meta, sales("sales-production")],
            Topic::Price => vec![prices, sales("pick-up")],
            Topic::B2b => vec![b2b, sales("sales-production")],
            Topic::Happiness => vec![rooms(vec![happiness(), ("operations", Query::new())])],
            // Tamu yang sedang menginap dan klien yang menunggu balasan lebih dulu, karena keduanya paling cepat basi.
            Topic::Weekly => vec![rooms(vec![("operations", Query::new()), happiness()]), b2b, sales("sales-production"), prices, social, google, meta],
        }
    }

    /// Hasil semua agen, berurutan seperti pembagiannya. `codes` berisi kode usulan untuk `actions`, sesuai urutannya.
    pub(crate) fn answer(&self, found: &[(&str, Found)], codes: &[String]) -> String {
        let mut out = format!("## {}\n", self.title());
        let documents = || found.iter().flat_map(|(name, found)| found.documents.iter().map(move |document| (*name, document)));
        if self.weekly() {
            let actions = self.actions(found);
            if actions.is_empty() {
                out.push_str("\nTidak ada laporan tersedia yang memuat rekomendasi pekan ini.\n");
            }
            for (at, (agent, document, text)) in actions.iter().enumerate() {
                let code = codes.get(at).map_or_else(String::new, |code| format!(" **{code}**"));
                writeln!(out, "\n{}.{code} {text}\n   - Diusulkan {agent} dari {}, {}", at + 1, document.title, document.period()).unwrap();
                let figures = document.figures(2);
                if !figures.is_empty() {
                    writeln!(out, "   - Angka sekarang: {}", figures.join(", ")).unwrap();
                }
            }
            if let Some(code) = codes.first().and_then(|code| code.split(' ').next()) {
                writeln!(out, "\nBelum ada yang dijalankan. Tetapkan angkanya saat menyetujui, misalnya “Setujui {code} target 20 room nights sampai 16 Januari 2027”, atau tulis “Tolak {code} karena …”.").unwrap();
            }
        } else {
            let moved: Vec<_> = documents().flat_map(|(_, document)| moves(document)).collect();
            if !moved.is_empty() {
                write!(out, "\n### Yang berubah\n\n{}\n", moved.iter().map(|text| format!("- {text}")).collect::<Vec<_>>().join("\n")).unwrap();
            } else if self.topic != Topic::Happiness && self.topic != Topic::B2b {
                out.push_str("\nBelum ada laporan yang dapat dibandingkan dengan periode sebelumnya, jadi naik atau turunnya belum dapat dipastikan.\n");
            }
            for (agent, document) in documents() {
                writeln!(out, "\n### {agent}: {}\n", document.title).unwrap();
                let figures = document.figures(4);
                if !figures.is_empty() {
                    writeln!(out, "- {}", figures.join(", ")).unwrap();
                }
                for text in document.findings.iter().filter(|text| !compares(text)).take(TOLD) {
                    writeln!(out, "- {text}").unwrap();
                }
                writeln!(out, "- Dasar: {}", document.evidence()).unwrap();
            }
            let actions = self.actions(found);
            if !actions.is_empty() {
                out.push_str("\n### Yang dapat dilakukan\n\n");
                for (agent, _, text) in actions {
                    writeln!(out, "- {text} ({agent})").unwrap();
                }
            }
        }
        out.push_str("\n### Batas jawaban ini\n\n");
        if !self.weekly() && documents().count() > 1 {
            out.push_str("- Angka di atas dibaca berdampingan. Tidak ada sumber yang mencatat penyebabnya, jadi hubungan antarfungsi belum terbukti.\n");
        }
        for (agent, found) in found {
            for reason in &found.missing {
                writeln!(out, "- {agent}: {reason}").unwrap();
            }
        }
        if documents().any(|(_, document)| document.synthetic) {
            out.push_str("- Ini data contoh, bukan hasil live.\n");
        }
        out.trim_end().trim_end_matches("### Batas jawaban ini").trim_end().into()
    }

    /// Satu tindakan dari setiap agen lebih dulu, lalu yang kedua, sampai lima. Teks yang sama hanya sekali, dan saran untuk
    /// tetap menunggu bukan tindakan.
    pub(crate) fn actions<'a>(&self, found: &'a [(&'a str, Found)]) -> Vec<(&'a str, &'a Document, &'a String)> {
        let mut out: Vec<(&str, &Document, &String)> = Vec::new();
        for _ in 0..TOLD {
            for (agent, found) in found {
                let mut offered = (0..TOLD).flat_map(|at| found.documents.iter().filter_map(move |document| Some((document, document.recommendations.get(at)?))));
                let fresh = offered.find(|(_, text)| !["Pertahankan", "Tunggu"].iter().any(|idle| text.starts_with(idle)) && !out.iter().any(|(_, _, known)| known == text));
                out.extend(fresh.map(|(document, text)| (*agent, document, text)));
            }
        }
        out.truncate(ACTIONS);
        out
    }
}

/// Temuan yang membandingkan dengan periode lain. Hanya ini yang boleh menyebut naik atau turun.
fn compares(text: &str) -> bool {
    let text = text.to_lowercase();
    ["periode sebelumnya", "tahun lalu:", " mom"].iter().any(|phrase| text.contains(phrase))
}

fn moves(document: &Document) -> Vec<String> {
    let site = Property::ALL.iter().any(|property| property.label() == document.property);
    let place = if site { document.property.as_str() } else { document.title.split(" · ").next().unwrap_or_default() };
    let mut out: Vec<_> = document.findings.iter().filter(|text| compares(text)).map(|text| format!("{place}. {text}")).collect();
    if let Some((channel, change)) = document.steepest("Sales by Channels, MoM dan YoY", "MoM revenue") {
        out.push(format!("{}. Kanal yang turun paling besar bulan berjalan: {channel}, revenue {change} MoM.", document.property));
    }
    out
}

impl Part {
    /// Memanggil konektor, jadi jalankan di thread blocking.
    pub(crate) fn read(&self, sources: &Sources, now: DateTime<FixedOffset>) -> Found {
        let mut out = Found::default();
        for (module, query) in &self.reads {
            match modules::read(sources, module, query, now) {
                Ok(Some(found)) => match (found.document(), found.reason()) {
                    (Some(document), _) => out.documents.push(document.clone()),
                    (None, reason) => out.missing.extend(reason.map(str::to_owned).filter(|reason| !out.missing.contains(reason))),
                },
                Ok(None) => {}
                Err(error) => {
                    eprintln!("{module}: {error:#}");
                    out.missing.push("Sumbernya gagal dibaca. Coba lagi sebentar.".into());
                }
            }
        }
        out
    }
}

impl Found {
    pub(crate) fn sources(&self) -> Vec<Source> {
        let mut out = Vec::new();
        for document in &self.documents {
            consent::add(&mut out, &document.sources);
        }
        out
    }

    pub(crate) fn complete(&self) -> bool {
        self.missing.is_empty() && !self.documents.is_empty()
    }

    /// Catatan tugas agen itu sendiri.
    pub(crate) fn told(&self) -> String {
        let mut lines: Vec<_> = self.documents.iter().map(|document| {
            format!("{}: {}. {}", document.title, document.figures(4).join(", "), document.findings.iter().take(TOLD).cloned().collect::<Vec<_>>().join(" "))
        }).collect();
        lines.extend(self.missing.iter().cloned());
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_questions_that_cross_functions_become_a_study() {
        let topic = |text: &str| Study::asked(text).map(|study| study.topic);
        for (text, expected) in [
            ("Kenapa booking turun pekan ini?", Topic::Decline), ("Analisis penurunan booking Uluwatu", Topic::Decline),
            ("Bagaimana pengaruh pemasaran terhadap penjualan?", Topic::Marketing), ("Evaluasi dampak iklan ke booking", Topic::Marketing),
            ("Analisis harga terhadap pickup Canggu", Topic::Price), ("Identifikasi peluang B2B", Topic::B2b),
            ("Analisis Guest Happiness", Topic::Happiness), ("Kenapa kepuasan tamu turun?", Topic::Happiness),
            ("Susun rekomendasi mingguan", Topic::Weekly), ("Apa prioritas pekan ini?", Topic::Weekly),
        ] {
            assert_eq!(topic(text), Some(expected), "{text}");
        }
        for text in ["Tampilkan Pick Up Uluwatu kemarin", "Berapa revenue Canggu?", "Buat laporan sales production uluwatu 7 hari", "Peluang B2B mana yang paling besar?", "Tampilkan Guest Happiness",
            "Ringkas laporan Sales & Marketing", "Harga Uluwatu malam ini?", "Buat caption tentang harga kamar untuk penjualan", "/tim kenapa booking turun", "Apa rekomendasinya?", "Keputusan rekomendasi",
            "Setujui rekomendasi 2, target dua balasan pekan ini", "Rekomendasi apa yang disetujui minggu ini?"] {
            assert_eq!(topic(text), None, "{text}");
        }
        assert_eq!(Study::asked("Kenapa booking Canggu turun?").unwrap().property, Some(Property::Canggu));
    }

    #[test]
    fn every_part_belongs_to_a_known_agent_and_reads_a_known_function() {
        for topic in [Topic::Decline, Topic::Marketing, Topic::Price, Topic::B2b, Topic::Happiness, Topic::Weekly] {
            for part in (Study { topic, property: None }).parts() {
                assert!(crate::roster::find(part.agent).is_some(), "{}", part.agent);
                assert!(!part.reads.is_empty());
            }
        }
    }
}
