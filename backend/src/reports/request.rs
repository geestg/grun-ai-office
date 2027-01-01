//! Membaca permintaan laporan: jenis, properti, periode, dan format. Bagian yang kurang ditanyakan,
//! tidak ditebak.

use super::{Document, Kind, span};
use crate::sales_scope::{DateRange, MONTHS, Property};
use chrono::{DateTime, Datelike, Days, FixedOffset, NaiveDate};

pub(crate) const COMMAND: &str = "/laporan";
const MAX_DAYS: i64 = 92;

/// Permintaan yang mungkin belum lengkap.
#[derive(Clone, Default)]
pub(crate) struct Request {
    kind: Option<Kind>,
    property: Option<Property>,
    several: bool,
    range: Option<Result<DateRange, &'static str>>,
    formats: Vec<&'static str>,
    /// Format lain yang diminta, misalnya Excel.
    other_format: bool,
}

/// Permintaan yang siap dikerjakan.
pub(crate) struct Order {
    pub(crate) kind: Kind,
    pub(crate) property: Option<Property>,
    pub(crate) range: DateRange,
    /// Tanggalnya disebut manajer, bukan bawaan jenis laporan.
    pub(crate) dated: bool,
    pub(crate) formats: Vec<&'static str>,
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_owned).collect()
}

pub(super) fn kind(text: &str, words: &[&str]) -> Option<Kind> {
    let has = |terms: &[&str]| terms.iter().any(|term| words.contains(term));
    let says = |phrases: &[&str]| phrases.iter().any(|phrase| text.contains(phrase));
    Some(if says(&["morning board"]) || has(&["briefing"]) {
        Kind::MorningBoard
    // LinkedIn adalah kanal Social Media, jadi permintaannya menghasilkan laporan Social Media.
    } else if has(&["linkedin"]) || says(&["social media", "media sosial"]) {
        Kind::SocialMedia
    } else if says(&["repeat guest", "tamu berulang", "tamu repeater"]) {
        Kind::RepeatGuest
    } else if says(&["hotel pembanding", "harga pembanding", "kompetitor", "compset"]) {
        Kind::Compset
    } else if says(&["peringkat ota", "rank ota", "ota rank", "ranking ota"]) {
        Kind::OtaRank
    } else if says(&["kotak masuk", "antrean email"]) {
        Kind::Mailbox
    } else if has(&["pricing", "yielding", "yield"]) {
        Kind::Pricing
    } else if has(&["b2b", "crm", "pipeline"]) {
        Kind::B2b
    } else if has(&["otb"]) || says(&["on the books"]) {
        Kind::OnTheBooks
    } else if says(&crate::sales_blocks::ROOM_PRODUCTION_NAMES) {
        Kind::RoomProduction
    } else if says(&["hour by hour", "per jam", "live now", "strength of the day"]) {
        Kind::Hours
    } else if says(&["guest happiness", "kepuasan tamu"]) || has(&["insiden", "ulasan", "operations", "operasional"]) {
        Kind::GuestHappiness
    } else if says(&["price check", "rate parity"]) || has(&["harga", "paritas"]) {
        Kind::Prices
    } else if has(&["pickup"]) || says(&["pick up", "pick-up", "day by day"]) {
        Kind::PickUp
    } else if has(&["channel", "channels", "kanal", "mom", "yoy"]) {
        Kind::Channels
    } else if has(&["iklan", "ads"]) {
        Kind::Ads
    } else if has(&["whatsapp", "analytics", "website"]) {
        Kind::Audience
    } else if has(&["sales", "penjualan", "produksi", "revenue"]) {
        Kind::SalesProduction
    } else {
        return None;
    })
}

/// Dua tanggal, "1 sampai 7 Desember 2026", nama bulan, atau periode yang juga dikenal chat.
pub(super) fn range(words: &[&str], today: NaiveDate) -> Option<Result<DateRange, &'static str>> {
    const INVALID: &str = "Tanggalnya tidak valid.";
    let month = |word: &str| MONTHS.iter().position(|name| *name == word).map(|at| at as u32 + 1);
    let year = |word: &str| word.parse::<i32>().ok().filter(|year| word.len() == 4 && (2020..2100).contains(year));
    let number = |word: &str| word.parse::<u32>().ok().filter(|_| word.len() <= 2);
    let mut dates = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let rest = &words[at..];
        let long = match rest {
            [y, m, d, ..] if year(y).is_some() && number(m).is_some() && number(d).is_some() => {
                Some((NaiveDate::from_ymd_opt(year(y)?, number(m)?, number(d)?), 3))
            }
            [d, m, y, ..] if number(d).is_some() && month(m).is_some() && year(y).is_some() => {
                Some((NaiveDate::from_ymd_opt(year(y)?, month(m)?, number(d)?), 3))
            }
            _ => None,
        };
        match long {
            Some((None, _)) => return Some(Err(INVALID)),
            Some((Some(date), used)) => {
                dates.push((at, date));
                at += used;
            }
            None => at += 1,
        }
    }
    let ordered = |start: Option<NaiveDate>, end: NaiveDate| match start {
        Some(start) if start <= end => Ok(DateRange { start, end }),
        _ => Err("Tanggal awal harus sebelum tanggal akhir."),
    };
    match dates.as_slice() {
        [(_, start), (_, end)] => return Some(ordered(Some(*start), *end)),
        [(at, end)] => {
            // "1 sampai 7 Desember 2026" dan "28 November sampai 4 Desember 2026" berbagi tahun atau bulan.
            let before: Vec<_> = words[..*at].iter().rev().copied().collect();
            let joined = |word: &str| matches!(word, "sampai" | "hingga" | "d" | "sd");
            let mut before = before.as_slice();
            let mut linked = false;
            while let [word, rest @ ..] = before && (joined(word) || (linked && *word == "s")) {
                linked = true;
                before = rest;
            }
            return Some(match before {
                [day, ..] if number(day).is_some() => ordered(NaiveDate::from_ymd_opt(end.year(), end.month(), number(day)?), *end),
                [name, day, ..] if linked && month(name).is_some() && number(day).is_some() => {
                    ordered(NaiveDate::from_ymd_opt(end.year(), month(name)?, number(day)?), *end)
                }
                _ if linked => Err("Sebut kedua tanggalnya, misalnya 1 sampai 7 Desember 2026."),
                _ => Ok(DateRange::day(*end)),
            });
        }
        [] => {}
        _ => return Some(Err("Sebut paling banyak dua tanggal.")),
    }
    let yesterday = today - Days::new(1);
    if let Some(at) = words.windows(2).position(|pair| month(pair[0]).is_some() && year(pair[1]).is_some()) {
        let start = NaiveDate::from_ymd_opt(year(words[at + 1])?, month(words[at])?, 1)?;
        let end = start + chrono::Months::new(1) - Days::new(1);
        // Bulan berjalan berhenti kemarin, karena hari ini belum satu hari penuh.
        return Some(ordered(Some(start), end.min(yesterday)).map_err(|_| "Bulan itu belum berjalan."));
    }
    if words.windows(2).any(|pair| pair == ["bulan", "ini"]) {
        return Some(ordered(today.with_day(1), yesterday).map_err(|_| "Bulan ini belum punya hari yang selesai."));
    }
    DateRange::mentioned(words, today)
}

impl Request {
    /// `None` bila pesannya bukan permintaan membuat laporan.
    pub(crate) fn parse(text: &str, now: DateTime<FixedOffset>) -> Option<Self> {
        let lower = text.trim().to_lowercase();
        let list = words(&lower);
        let list: Vec<_> = list.iter().map(String::as_str).collect();
        let command = lower.split_whitespace().next() == Some(COMMAND);
        let has = |terms: &[&str]| terms.iter().any(|term| list.contains(term));
        if !command {
            let makes = has(&["buat", "buatkan", "bikin", "bikinkan", "susun", "susunkan", "siapkan", "hasilkan", "cetak", "unduh", "ekspor", "export", "generate"]);
            let file = has(&["pdf", "html"]);
            // Meminta bentuk laporan, tulisan, atau menugaskan agen tetap mengikuti alur percakapan.
            let other = has(&["kerangka", "template", "templat", "contoh", "draf", "cara", "caption", "email", "outline"])
                || lower.contains("format laporan")
                || list.first().is_some_and(|word| matches!(*word, "delegasikan" | "tugaskan" | "kirim" | "terbitkan" | "jelaskan"));
            if lower.starts_with('/') || other || !(has(&["laporan", "report"]) && (makes || file) || makes && file) {
                return None;
            }
        }
        let found = Self::read(&lower, now);
        (command || found.kind.is_some() || has(&["pdf", "html"])).then_some(found)
    }

    fn read(text: &str, now: DateTime<FixedOffset>) -> Self {
        let list = words(text);
        let list: Vec<_> = list.iter().map(String::as_str).collect();
        let properties: Vec<_> = Property::mentioned(&list).collect();
        Self {
            kind: kind(&text.to_lowercase(), &list),
            property: properties.first().copied().filter(|_| properties.len() == 1),
            several: properties.len() > 1,
            range: range(&list, now.with_timezone(&crate::sales_production::WITA).date_naive()),
            formats: ["pdf", "html"].into_iter().filter(|format| list.contains(format)).collect(),
            other_format: ["excel", "xlsx", "word", "docx", "powerpoint", "pptx", "csv"].iter().any(|format| list.contains(format)),
        }
    }

    /// Jawaban lanjutan melengkapi permintaan. `false` bila pesannya tidak menambah apa pun.
    pub(crate) fn fill(&mut self, text: &str, now: DateTime<FixedOffset>) -> bool {
        let next = Self::read(text, now);
        let useful = next.kind.is_some() || next.property.is_some() || next.several || next.range.is_some() || !next.formats.is_empty();
        self.kind = next.kind.or(self.kind);
        if next.property.is_some() || next.several {
            (self.property, self.several) = (next.property, next.several);
        }
        self.range = next.range.or(self.range);
        if !next.formats.is_empty() {
            self.formats = next.formats;
        }
        self.other_format = next.other_format || (self.other_format && self.formats.is_empty());
        useful
    }

    /// Revisi atas laporan yang sedang dibaca, ditulis sebagai permintaan lengkap. Jenis, properti, dan periode
    /// yang tidak disebut mengikuti laporan itu. `None` bila pesannya bertanya, bukan meminta laporan baru.
    pub(crate) fn revision(document: &Document, text: &str, now: DateTime<FixedOffset>) -> Option<String> {
        let change = text.split_once(": ").filter(|(about, _)| about.starts_with("Tentang laporan ")).map_or(text, |(_, change)| change);
        let list = words(change);
        let list: Vec<_> = list.iter().map(String::as_str).collect();
        let has = |terms: &[&str]| terms.iter().any(|term| list.contains(term));
        let asks = has(&["apa", "apakah", "kenapa", "mengapa", "bagaimana", "berapa", "jelaskan", "email", "caption", "draf"]) || change.contains('?');
        let changes = has(&["ubah", "ganti", "revisi", "jadikan", "pakai", "gunakan", "buat", "buatkan", "susun", "perbarui", "ulangi", "unduh", "cetak", "pdf", "html"])
            || list.first() == Some(&"untuk");
        let mut request = Self::default();
        if asks || !changes || !(request.fill(change, now) || request.other_format || has(&["perbarui", "ulangi"])) {
            return None;
        }
        let sales = |kind| matches!(kind, Kind::SalesProduction | Kind::PickUp | Kind::Channels);
        let kind = request.kind.unwrap_or(document.kind);
        let mut out = format!("Buat laporan {}", kind.label());
        let scope = words(&document.property);
        let scope: Vec<_> = scope.iter().map(String::as_str).collect();
        let mut known = Property::mentioned(&scope);
        let property = match (known.next(), known.next()) {
            _ if request.property.is_some() || request.several => request.property,
            (Some(one), None) => Some(one),
            _ => None,
        };
        if let Some(property) = property.filter(|_| sales(kind) || matches!(kind, Kind::Prices | Kind::RoomProduction | Kind::Pricing)) {
            out += &format!(" {}", property.label());
        }
        // Periode hanya diteruskan ke laporan dengan dasar tanggal yang sama. Yang tidak jelas ditanyakan.
        let range = match request.range {
            Some(range) => range.ok(),
            None => (kind == document.kind || sales(kind) && sales(document.kind)).then_some(DateRange { start: document.start, end: document.end }),
        };
        if let Some(range) = range {
            out += &format!(" {}", span(range.start, range.end));
        }
        if request.formats.is_empty() && request.other_format {
            out += " dalam Excel";
        } else if !request.formats.is_empty() {
            out += &format!(" dalam {}", request.formats.join(" dan "));
        }
        Some(out)
    }

    /// Pesanan lengkap, atau satu pertanyaan untuk semua bagian yang kurang.
    pub(crate) fn order(&self, now: DateTime<FixedOffset>) -> Result<Order, String> {
        let today = now.with_timezone(&crate::sales_production::WITA).date_naive();
        let mut asks = Vec::new();
        if self.other_format && self.formats.is_empty() {
            asks.push("Format yang tersedia PDF dan HTML. Mana yang dipakai?".to_owned());
        }
        let Some(kind) = self.kind else {
            asks.insert(0, "Laporan apa yang dibutuhkan? Yang tersedia: Sales Production, Pick Up, Channels, harga tampil, Prioritas B2B, Social Media, Pricing & Yielding, atau Morning Board.".into());
            return Err(asks.join(" "));
        };
        let sales = matches!(kind, Kind::SalesProduction | Kind::PickUp | Kind::Channels);
        if self.several && kind != Kind::Prices {
            asks.push("Satu laporan memuat satu properti. Uluwatu, Canggu, atau Ubud?".into());
        } else if (sales || kind == Kind::RoomProduction) && self.property.is_none() {
            asks.push("Untuk properti mana: Uluwatu, Canggu, atau Ubud?".into());
        }
        const EXAMPLE: &str = "Contohnya kemarin, 7 hari, bulan lalu, atau 1 sampai 7 Desember 2026.";
        let default = match kind {
            Kind::SocialMedia => Some(crate::sources::linkedin_week(now.to_utc())),
            Kind::SalesProduction | Kind::PickUp | Kind::Channels | Kind::Prices => None,
            // Malam terakhir yang sudah lewat.
            Kind::RoomProduction => Some(DateRange::day(today - Days::new(1))),
            _ => Some(DateRange::day(today)),
        };
        let range = match self.range {
            Some(Ok(range)) if (range.end - range.start).num_days() >= MAX_DAYS => Err(format!("Satu laporan paling panjang {MAX_DAYS} hari.")),
            Some(Ok(range)) if kind == Kind::Prices && range.start != range.end => Err("Harga tampil memakai satu tanggal inap. Tanggal berapa?".into()),
            Some(Ok(range)) if range.end > today && sales => Err("Periode itu belum berjalan. Pilih tanggal sampai hari ini.".into()),
            Some(Ok(range)) if range.end >= now.to_utc().date_naive() && kind == Kind::SocialMedia => Err("Data Social Media tersedia sampai kemarin. Periode mana?".into()),
            Some(Ok(range)) => Ok(range),
            Some(Err(message)) => Err(format!("{message} {EXAMPLE}")),
            None => default.ok_or_else(|| if kind == Kind::Prices { "Untuk tanggal inap berapa?".into() } else { format!("Untuk periode apa? {EXAMPLE}") }),
        };
        let range = range.map_err(|ask| asks.push(ask));
        match range {
            Ok(range) if asks.is_empty() => Ok(Order {
                kind,
                property: self.property,
                range,
                dated: self.range.is_some(),
                formats: if self.formats.is_empty() { vec!["pdf", "html"] } else { self.formats.clone() },
            }),
            _ => Err(asks.join(" ")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339("2026-12-30T04:00:00Z").unwrap()
    }

    fn order(text: &str) -> Result<Order, String> {
        Request::parse(text, now()).expect(text).order(now())
    }

    #[test]
    fn a_request_names_kind_property_period_and_format() {
        for (text, kind, property, start, end, formats) in [
            ("Buat laporan Pick Up Uluwatu kemarin dalam PDF", Kind::PickUp, Some(Property::Uluwatu), "2026-12-29", "2026-12-29", &["pdf"][..]),
            ("Tolong susun laporan sales production Canggu bulan lalu", Kind::SalesProduction, Some(Property::Canggu), "2026-11-01", "2026-11-30", &["pdf", "html"]),
            ("/laporan channels Ubud 1 sampai 7 Desember 2026 html", Kind::Channels, Some(Property::Ubud), "2026-12-01", "2026-12-07", &["html"]),
            ("buatkan laporan pick up uluwatu 28 november s/d 4 desember 2026", Kind::PickUp, Some(Property::Uluwatu), "2026-11-28", "2026-12-04", &["pdf", "html"]),
            ("buatkan laporan pick up uluwatu 2026-12-01 sampai 2026-12-22", Kind::PickUp, Some(Property::Uluwatu), "2026-12-01", "2026-12-22", &["pdf", "html"]),
            ("Buat laporan kanal Uluwatu bulan ini", Kind::Channels, Some(Property::Uluwatu), "2026-12-01", "2026-12-29", &["pdf", "html"]),
            ("Buat laporan pick up Uluwatu 22–28 Desember 2026", Kind::PickUp, Some(Property::Uluwatu), "2026-12-22", "2026-12-28", &["pdf", "html"]),
            ("Buat laporan penjualan Uluwatu Desember 2026", Kind::SalesProduction, Some(Property::Uluwatu), "2026-12-01", "2026-12-29", &["pdf", "html"]),
            ("unduh morning board pdf", Kind::MorningBoard, None, "2026-12-30", "2026-12-30", &["pdf"]),
            ("Buat laporan prioritas B2B", Kind::B2b, None, "2026-12-30", "2026-12-30", &["pdf", "html"]),
            ("Buat laporan harga tampil hari ini", Kind::Prices, None, "2026-12-30", "2026-12-30", &["pdf", "html"]),
        ] {
            let found = order(text).unwrap_or_else(|ask| panic!("{text}: {ask}"));
            assert_eq!((found.kind, found.property), (kind, property), "{text}");
            assert_eq!((found.range.start.to_string(), found.range.end.to_string()), (start.into(), end.into()), "{text}");
            assert_eq!(found.formats, formats, "{text}");
        }
    }

    #[test]
    fn missing_parts_are_asked_and_filled_by_the_reply() {
        let mut request = Request::parse("Buat laporan Pick Up", now()).unwrap();
        let ask = request.order(now()).err().unwrap();
        assert!(ask.contains("properti") && ask.contains("periode"), "{ask}");
        assert!(!request.fill("siapa yang bertugas?", now()));
        assert!(request.fill("Uluwatu, 7 hari", now()));
        let found = request.order(now()).ok().unwrap();
        assert_eq!(found.range.start.to_string(), "2026-12-23");
        assert!(order("Buat laporan pick up uluwatu dan canggu kemarin").err().unwrap().contains("satu properti"));
        assert!(order("Buat laporan pick up uluwatu 1 sampai 40 desember 2026").is_err());
        assert!(order("Buat laporan pick up uluwatu 2 januari 2027").err().unwrap().contains("belum berjalan"));
        assert!(order("Buat laporan pick up uluwatu kemarin dalam excel").err().unwrap().contains("PDF dan HTML"));
    }

    #[test]
    fn a_revision_keeps_what_the_manager_does_not_change() {
        let date = |text: &str| text.parse().unwrap();
        let open = Document::new(Kind::PickUp, "GRÜN Uluwatu", "", date("2026-12-22"), date("2026-12-22"));
        let revise = |text: &str| Request::revision(&open, &format!("Tentang laporan Pick Up GRÜN Uluwatu, 22 Desember 2026: {text}"), now());
        for (text, kind, property, start, end, formats) in [
            ("buat untuk 21 Desember 2026", Kind::PickUp, Property::Uluwatu, "2026-12-21", "2026-12-21", &["pdf", "html"][..]),
            ("ganti ke Canggu", Kind::PickUp, Property::Canggu, "2026-12-22", "2026-12-22", &["pdf", "html"]),
            ("ubah periodenya jadi 7 hari dalam PDF", Kind::PickUp, Property::Uluwatu, "2026-12-23", "2026-12-29", &["pdf"]),
            ("jadikan laporan Channels", Kind::Channels, Property::Uluwatu, "2026-12-22", "2026-12-22", &["pdf", "html"]),
            ("untuk 1 sampai 7 Desember 2026", Kind::PickUp, Property::Uluwatu, "2026-12-01", "2026-12-07", &["pdf", "html"]),
            ("perbarui", Kind::PickUp, Property::Uluwatu, "2026-12-22", "2026-12-22", &["pdf", "html"]),
        ] {
            let found = order(&revise(text).expect(text)).unwrap_or_else(|ask| panic!("{text}: {ask}"));
            assert_eq!((found.kind, found.property), (kind, Some(property)), "{text}");
            assert_eq!((found.range.start.to_string(), found.range.end.to_string()), (start.into(), end.into()), "{text}");
            assert_eq!(found.formats, formats, "{text}");
        }
        for (text, asked) in [("ganti ke Canggu dan Ubud", "properti"), ("buat untuk 40 Desember 2026", "periode"), ("jadikan excel", "PDF dan HTML"), ("ganti ke harga tampil", "tanggal inap")] {
            assert!(order(&revise(text).expect(text)).err().expect(text).contains(asked), "{text}");
        }
        for text in ["kenapa room nights kemarin turun?", "berapa ADR Canggu", "buat lebih ringkas", "terima kasih", ""] {
            assert!(revise(text).is_none(), "{text}");
        }
        // Setiap nama jenis terbaca kembali sebagai jenis yang sama.
        for kind in [Kind::SalesProduction, Kind::PickUp, Kind::Channels, Kind::Prices, Kind::B2b, Kind::SocialMedia, Kind::Pricing, Kind::RepeatGuest, Kind::MorningBoard, Kind::OnTheBooks,
            Kind::RoomProduction, Kind::Hours, Kind::GuestHappiness, Kind::Audience, Kind::Ads, Kind::Compset, Kind::OtaRank, Kind::Mailbox] {
            assert_eq!(Request::parse(&format!("Buat laporan {}", kind.label()), now()).unwrap().kind, Some(kind));
        }
        // Revisi laporan LinkedIn yang lama terbit sebagai Social Media.
        assert_eq!(Request::parse(&format!("Buat laporan {}", Kind::Linkedin.label()), now()).unwrap().kind, Some(Kind::SocialMedia));
    }

    #[test]
    fn other_requests_keep_their_own_path() {
        for text in [
            "Tampilkan Pick Up Uluwatu kemarin", "/laporan-perusahaan 2026-12-01 2026-12-03", "Buat kerangka laporan sales mingguan",
            "Buat format laporan yang memuat metrik utama", "Buat caption untuk Uluwatu", "Apa isi laporan sales hari ini?",
            "Buat laporan kebersihan kolam", "Tulis email laporan sales untuk owner dalam pdf",
        ] {
            assert!(Request::parse(text, now()).is_none(), "{text}");
        }
    }
}
