//! Search term dan headline Google Ads menurut Brief AI Office: kata yang layak dikecualikan, search term yang layak
//! ditambahkan, dan tema headline yang menang. Hanya usulan untuk diperiksa; akun iklan tidak pernah diubah. Sasaran biaya
//! dan ROAS datang dari Marketing bersama datanya. Kontraknya `contracts/google-ads-terms-v1.schema.json`.

use super::market::median;
use crate::{
    consent::Source,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, Section, Table, Unit, shown},
    sales_scope::DateRange,
};
use anyhow::{Result, ensure};
use chrono::{Days, NaiveDate};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const DAYS: u64 = 30;
/// Headline dinilai setelah seribu tayangan, dan hanya bila ad group-nya punya sedikitnya tiga pembanding.
const SEEN: u64 = 1000;
const PEERS: usize = 3;
const LISTED: usize = 10;
/// Saran bid hanya untuk bagian dengan sedikitnya 20 konversi, seperti saran lain di Paid Media.
const ENOUGH: f64 = 20.0;
/// Kata sambung tidak menunjukkan maksud pencarian, jadi tidak diusulkan bila berdiri sendiri.
const LINKING: [&str; 20] = ["for", "with", "near", "the", "and", "from", "best", "top", "what", "where", "how", "dan", "yang", "untuk", "dengan", "dekat", "dari", "atau", "terbaik", "apa"];
/// Kata kunci tema, diperiksa berurutan. Headline masuk ke tema pertama yang cocok.
const THEMES: [(&str, &[&str]); 5] = [
    ("Harga", &["price", "harga", "deal", "offer", "promo", "discount", "diskon", "save", "hemat", "pay", "free", "gratis"]),
    ("Treehouse", &["treehouse", "treehouses", "pohon"]),
    ("Romantis", &["romantic", "romantis", "honeymoon", "couple", "couples", "pasangan"]),
    ("Alam", &["nature", "jungle", "ocean", "view", "views", "alam", "hutan", "laut", "cliff", "forest", "sunset"]),
    ("Lokasi", &["uluwatu", "canggu", "ubud", "bali", "near", "dekat", "minutes", "menit"]),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Term {
    term: String,
    /// Sudah menjadi keyword di akun.
    keyword: bool,
    cost_idr: u64,
    clicks: u64,
    conversions: f64,
    conversion_value_idr: u64,
}

impl Term {
    fn roas(&self) -> Option<f64> {
        (self.cost_idr > 0).then(|| self.conversion_value_idr as f64 / self.cost_idr as f64)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Headline {
    ad_group: String,
    text: String,
    impressions: u64,
    clicks: u64,
    conversions: f64,
}

impl Headline {
    fn ctr(&self) -> f64 {
        self.clicks as f64 / self.impressions as f64 * 100.0
    }

    fn theme(&self) -> &'static str {
        let words = words(&self.text);
        THEMES.iter().find(|(_, known)| words.iter().any(|word| known.contains(&word.as_str()))).map_or("Lainnya", |(name, _)| name)
    }
}

/// Hasil menurut negara, perangkat, atau jam iklan.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Segment {
    by: By,
    name: String,
    cost_idr: u64,
    conversions: f64,
    conversion_value_idr: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
enum By {
    Country,
    Device,
    Hours,
}

impl By {
    fn words(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Country => ("negara", "Negara", "Negara mana yang iklannya paling efisien?"),
            Self::Device => ("perangkat", "Perangkat", "Perangkat mana yang iklannya paling efisien?"),
            Self::Hours => ("jam tayang", "Jam", "Jam berapa iklannya paling efisien?"),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feed {
    target_cpa_idr: Option<u64>,
    target_roas: Option<f64>,
    terms: Vec<Term>,
    headlines: Vec<Headline>,
    segments: Vec<Segment>,
}

pub(super) struct Keywords {
    source: String,
    feed: Feed,
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_owned).collect()
}

/// Orang kadang mengetik email atau nomor telepon di kolom pencarian. Yang seperti itu tidak boleh masuk laporan.
fn personal(text: &str) -> bool {
    text.contains('@') || text.chars().filter(char::is_ascii_digit).count() >= 7
}

fn parse(text: &str) -> Result<Feed> {
    let feed: Feed = serde_json::from_str(text)?;
    let mut seen = BTreeSet::new();
    for row in &feed.terms {
        ensure!(!words(&row.term).is_empty() && seen.insert(row.term.to_lowercase()), "Search term kosong atau ganda.");
        ensure!(!personal(&row.term), "Search term memuat email atau nomor telepon.");
        ensure!(row.conversions.is_finite() && row.conversions >= 0.0, "Konversi search term tidak wajar.");
    }
    let mut seen = BTreeSet::new();
    for row in &feed.headlines {
        ensure!(seen.insert((&row.ad_group, &row.text)) && !personal(&row.text), "Headline ganda atau memuat data pribadi.");
        ensure!(row.clicks <= row.impressions && row.conversions.is_finite() && row.conversions >= 0.0, "Angka headline tidak wajar.");
    }
    let mut seen = BTreeSet::new();
    for row in &feed.segments {
        ensure!(seen.insert((row.by, &row.name)) && row.cost_idr > 0 && row.conversions.is_finite() && row.conversions >= 0.0, "Bagian iklan ganda atau angkanya tidak wajar.");
    }
    ensure!(feed.target_cpa_idr != Some(0) && feed.target_roas.is_none_or(|target| target.is_finite() && target > 0.0), "Sasaran iklan tidak wajar.");
    Ok(feed)
}

struct Waste {
    words: String,
    cost: u64,
    clicks: u64,
    terms: usize,
}

impl Feed {
    /// Rangkaian satu sampai tiga kata yang biayanya sudah mencapai sasaran biaya per konversi tanpa satu pun konversi.
    /// Rangkaian yang memuat kata yang sudah terdaftar tidak diulang.
    fn waste(&self, target: u64) -> Vec<Waste> {
        let mut groups = BTreeMap::<Vec<String>, Vec<&Term>>::new();
        for term in &self.terms {
            let words = words(&term.term);
            let pieces: BTreeSet<_> = (1..=3).flat_map(|size| words.windows(size).map(<[String]>::to_vec).collect::<Vec<_>>()).collect();
            for piece in pieces.into_iter().filter(|piece| piece.iter().any(|word| word.chars().count() > 2 && !LINKING.contains(&word.as_str()))) {
                groups.entry(piece).or_default().push(term);
            }
        }
        let mut found: Vec<(Vec<String>, Waste)> = Vec::new();
        let mut order: Vec<_> = groups.into_iter().collect();
        order.sort_by_key(|(piece, _)| piece.len());
        for (piece, terms) in order {
            let cost: u64 = terms.iter().map(|term| term.cost_idr).sum();
            let covered = found.iter().any(|(known, _)| piece.windows(known.len()).any(|part| part == known.as_slice()));
            if cost >= target && terms.iter().all(|term| term.conversions == 0.0) && !covered {
                let waste = Waste { words: piece.join(" "), cost, clicks: terms.iter().map(|term| term.clicks).sum(), terms: terms.len() };
                found.push((piece, waste));
            }
        }
        let mut found: Vec<_> = found.into_iter().map(|(_, waste)| waste).collect();
        found.sort_by(|a, b| b.cost.cmp(&a.cost).then_with(|| a.words.cmp(&b.words)));
        found
    }

    /// Headline yang dinilai, dan apakah CTR serta konversinya di atas median ad group-nya.
    fn judged(&self) -> Vec<(&Headline, bool)> {
        let mut groups = BTreeMap::<&str, Vec<&Headline>>::new();
        for row in self.headlines.iter().filter(|row| row.impressions >= SEEN) {
            groups.entry(&row.ad_group).or_default().push(row);
        }
        groups.into_values().filter(|group| group.len() >= PEERS).flat_map(|group| {
            let (ctr, conversions) = (median(group.iter().map(|row| row.ctr()).collect()), median(group.iter().map(|row| row.conversions).collect()));
            group.into_iter().map(move |row| (row, ctr.is_some_and(|middle| row.ctr() > middle) && conversions.is_some_and(|middle| row.conversions > middle))).collect::<Vec<_>>()
        }).collect()
    }
}

impl Keywords {
    pub(super) fn fixture() -> Result<Self> {
        #[derive(Deserialize)]
        struct Fixture {
            source: String,
            feed: Value,
        }
        let found: Fixture = serde_json::from_str(include_str!("../../fixtures/google-ads-terms.json"))?;
        ensure!(found.source == "Fixture sintetis", "Fixture search term harus berlabel sintetis.");
        Ok(Self { source: found.source, feed: parse(&found.feed.to_string())? })
    }

    pub(super) fn document(&self, end: NaiveDate) -> Document {
        let range = DateRange { start: end - Days::new(DAYS - 1), end };
        let feed = &self.feed;
        let mut out = Document::new(Kind::Ads, "GRÜN Resorts", "tanggal akun iklan", range.start, range.end);
        out.title = "Search term dan headline Google Ads · GRÜN Resorts".into();
        out.synthetic = self.source == "Fixture sintetis";
        out.sources = vec![Source::Ads];
        let say = |value: Value, unit: Unit| shown(&value, unit).unwrap_or_default();
        let cost: u64 = feed.terms.iter().map(|term| term.cost_idr).sum();
        let idle: u64 = feed.terms.iter().filter(|term| term.conversions == 0.0).map(|term| term.cost_idr).sum();
        let waste = feed.target_cpa_idr.map(|target| feed.waste(target));
        let mut worth: Vec<_> = feed.terms.iter().filter(|term| !term.keyword && term.conversions > 0.0).filter_map(|term| Some((term, term.roas()?))).filter(|(_, roas)| feed.target_roas.is_some_and(|target| *roas >= target)).collect();
        worth.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (label, unit, value) in [
            ("Belanja search term", Unit::Idr, json!(cost)), ("Belanja tanpa konversi", Unit::Idr, json!(idle)),
            ("Bagian tanpa konversi", Unit::Percent, json!((cost > 0).then(|| idle as f64 / cost as f64 * 100.0))),
            ("Kata untuk dikecualikan", Unit::Count, json!(waste.as_ref().map(Vec::len))), ("Search term untuk ditambah", Unit::Count, json!(feed.target_roas.map(|_| worth.len()))),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        if let Some((waste, target)) = waste.as_ref().zip(feed.target_cpa_idr).filter(|(waste, _)| !waste.is_empty()) {
            out.sections.push(Section::new("Kata yang layak dikecualikan", Table::new(&[("Kata", Unit::Text), ("Belanja", Unit::Idr), ("Klik", Unit::Count), ("Search term", Unit::Count)],
                waste.iter().take(LISTED).map(|row| vec![json!(row.words), json!(row.cost), json!(row.clicks), json!(row.terms)]).collect()))
                .chart(ChartSpec::ranking("Belanja kata yang tidak menghasilkan konversi", "Kata mana yang menghabiskan anggaran tanpa hasil?", &[1, 2]))
                .note(format!("Rangkaian satu sampai tiga kata yang belanjanya dalam {DAYS} hari sudah mencapai sasaran biaya per konversi, {}, tanpa satu pun konversi.", say(json!(target), Unit::Idr))));
            out.findings.push(format!("“{}” menghabiskan {} tanpa konversi dalam {DAYS} hari.", waste[0].words, say(json!(waste[0].cost), Unit::Idr)));
            out.recommendations.push(format!("Periksa “{}” di daftar search term. Kecualikan hanya bila maksud pencariannya memang tidak cocok.", waste[0].words));
        }
        if let Some((first, target)) = worth.first().zip(feed.target_roas) {
            out.sections.push(Section::new("Search term yang layak ditambahkan", Table::new(&[("Search term", Unit::Text), ("ROAS", Unit::Decimal), ("Konversi", Unit::Decimal), ("Belanja", Unit::Idr), ("Nilai konversi", Unit::Idr)],
                worth.iter().take(LISTED).map(|(term, roas)| vec![json!(term.term), json!(roas), json!(term.conversions), json!(term.cost_idr), json!(term.conversion_value_idr)]).collect()))
                .chart(ChartSpec::ranking("ROAS search term yang belum menjadi keyword", "Pencarian mana yang layak dijadikan keyword?", &[1, 2]))
                .note(format!("Sudah menghasilkan konversi dengan ROAS sedikitnya {} menurut Google Ads, tetapi belum menjadi keyword.", say(json!(target), Unit::Decimal))));
            out.findings.push(format!("“{}” belum menjadi keyword, padahal ROAS-nya {}.", first.0.term, say(json!(first.1), Unit::Decimal)));
            out.recommendations.push(format!("Tambahkan “{}” sebagai exact atau phrase setelah halaman tujuannya diperiksa.", first.0.term));
        }
        let judged = feed.judged();
        if judged.is_empty() {
            out.missing.push(Missing { title: "Tema headline".into(), reason: format!("Belum ada ad group dengan {PEERS} headline yang masing-masing mendapat {SEEN} tayangan.") });
        } else {
            let mut themes = BTreeMap::<&str, (u64, u64, usize, usize)>::new();
            for (row, won) in &judged {
                let sum = themes.entry(row.theme()).or_default();
                *sum = (sum.0 + row.impressions, sum.1 + row.clicks, sum.2 + usize::from(*won), sum.3 + 1);
            }
            let mut rows: Vec<_> = themes.into_iter().map(|(name, (seen, clicks, won, count))| (name, clicks as f64 / seen as f64 * 100.0, won, count)).collect();
            rows.sort_by(|a, b| b.1.total_cmp(&a.1));
            out.sections.push(Section::new("Tema headline", Table::new(&[("Tema", Unit::Text), ("CTR", Unit::Percent), ("Headline menang", Unit::Count), ("Headline dinilai", Unit::Count)],
                rows.iter().map(|(name, ctr, won, count)| vec![json!(name), json!(ctr), json!(won), json!(count)]).collect()))
                .chart(ChartSpec::ranking("CTR dan headline yang menang per tema", "Kalimat bertema apa yang paling menarik?", &[1, 2]))
                .note(format!("Headline menang bila CTR dan konversinya di atas median ad group-nya, dengan sedikitnya {SEEN} tayangan dan {PEERS} headline di ad group itu. Temanya ditentukan dari kata di dalam headline.")));
            let mut winners: Vec<_> = judged.iter().filter(|(_, won)| *won).map(|(row, _)| *row).collect();
            winners.sort_by(|a, b| b.ctr().total_cmp(&a.ctr()));
            if let Some(best) = winners.first() {
                out.sections.push(Section::new("Headline yang menang", Table::new(&[("Headline", Unit::Text), ("Ad group", Unit::Text), ("Tema", Unit::Text), ("CTR", Unit::Percent), ("Konversi", Unit::Decimal), ("Tayangan", Unit::Count)],
                    winners.iter().take(LISTED).map(|row| vec![json!(row.text), json!(row.ad_group), json!(row.theme()), json!(row.ctr()), json!(row.conversions), json!(row.impressions)]).collect())));
                out.findings.push(format!("Headline “{}” menang di {} dengan CTR {}.", best.text, best.ad_group, say(json!(best.ctr()), Unit::Percent)));
            }
        }
        let mut parts = BTreeMap::<By, Vec<(&Segment, f64)>>::new();
        for row in &feed.segments {
            parts.entry(row.by).or_default().push((row, row.conversion_value_idr as f64 / row.cost_idr as f64));
        }
        for (by, mut rows) in parts {
            let (name, column, purpose) = by.words();
            rows.sort_by(|a, b| b.1.total_cmp(&a.1));
            out.sections.push(Section::new(&format!("ROAS per {name}"), Table::new(&[(column, Unit::Text), ("ROAS", Unit::Decimal), ("Konversi", Unit::Decimal), ("Belanja", Unit::Idr)],
                rows.iter().take(LISTED).map(|(row, roas)| vec![json!(row.name), json!(roas), json!(row.conversions), json!(row.cost_idr)]).collect()))
                .chart(ChartSpec::ranking(&format!("ROAS dan konversi per {name}"), purpose, &[1, 2]))
                .note(format!("ROAS menurut Google Ads. Penyesuaian bid hanya diusulkan untuk bagian dengan sedikitnya {} konversi.", say(json!(ENOUGH), Unit::Count))));
            let weak = rows.iter().rev().find(|(row, roas)| row.conversions >= ENOUGH && feed.target_roas.is_some_and(|target| *roas < target));
            if let Some((row, roas)) = weak {
                out.findings.push(format!("ROAS {} {}, di bawah sasaran.", row.name, say(json!(roas), Unit::Decimal)));
                out.recommendations.push(format!("Tinjau bid untuk {name} {}. Konversinya sudah cukup banyak untuk dinilai.", row.name));
            }
        }
        for (known, title, why) in [
            (feed.target_cpa_idr.is_some(), "Kata yang layak dikecualikan", "Marketing belum menetapkan sasaran biaya per konversi."),
            (feed.target_roas.is_some(), "Search term yang layak ditambahkan", "Marketing belum menetapkan sasaran ROAS."),
        ] {
            if !known {
                out.missing.push(Missing { title: title.into(), reason: why.into() });
            }
        }
        if out.findings.is_empty() {
            out.findings.push("Belum ada kata atau headline yang cukup jelas untuk diusulkan.".into());
        }
        if out.recommendations.is_empty() {
            out.recommendations.push("Pertahankan keyword yang ada sampai datanya cukup untuk dinilai.".into());
        }
        out.missing.push(Missing { title: "Booking nyata dari iklan".into(), reason: "Konversi dan ROAS di sini menurut Google Ads. Angkanya belum dicocokkan dengan booking VHP.".into() });
        out.origins.push(Origin { name: self.source.clone(), agent: "Google Ads".into(), time: None, status: COMPLETE.into(), scope: "Search term dan headline per akun, tanpa data pencari".into() });
        out.settle();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(text: &str, cost: u64, conversions: f64) -> Value {
        json!({"term": text, "keyword": false, "cost_idr": cost, "clicks": 10, "conversions": conversions, "conversion_value_idr": (conversions * 1000.0) as u64})
    }

    fn feed(terms: Vec<Value>, headlines: Vec<Value>) -> Result<Feed> {
        parse(&json!({"target_cpa_idr": 100, "target_roas": 5.0, "terms": terms, "headlines": headlines, "segments": []}).to_string())
    }

    #[test]
    fn a_word_is_proposed_only_when_all_of_its_terms_failed() {
        let found = feed(vec![term("cheap bali villa", 60, 0.0), term("cheap hotel", 50, 0.0), term("bali villa", 500, 2.0), term("bali jobs", 90, 0.0), term("villa jobs", 30, 0.0), term("land for lease", 70, 0.0), term("house for rent", 70, 0.0)], vec![]).unwrap();
        let waste: Vec<_> = found.waste(100).into_iter().map(|row| (row.words, row.cost, row.terms)).collect();
        // "bali" dan "villa" pernah menghasilkan, "for" hanya kata sambung, dan "cheap bali" tidak mengulang "cheap".
        assert_eq!(waste, [("jobs".to_owned(), 120, 2), ("cheap".to_owned(), 110, 2)]);
        assert!(found.waste(121).is_empty(), "belum mencapai sasaran biaya");
    }

    #[test]
    fn a_headline_needs_enough_views_and_peers() {
        let row = |text: &str, seen: u64, clicks: u64, conversions: f64| json!({"ad_group": "A", "text": text, "impressions": seen, "clicks": clicks, "conversions": conversions});
        let found = feed(vec![], vec![row("Romantic Stay", 1000, 90, 4.0), row("Ocean View", 1000, 50, 2.0), row("Book Now", 1000, 20, 1.0), row("Save More", 999, 900, 9.0)]).unwrap();
        let judged: Vec<_> = found.judged().into_iter().map(|(row, won)| (row.theme(), won)).collect();
        assert_eq!(judged, [("Romantis", true), ("Alam", false), ("Lainnya", false)]);
        assert!(feed(vec![], vec![row("A B", 1000, 9, 1.0), row("C D", 1000, 9, 1.0)]).unwrap().judged().is_empty(), "dua headline belum cukup dibandingkan");
    }

    #[test]
    fn a_bid_is_questioned_only_with_enough_conversions() {
        let row = |name: &str, conversions: f64, value: u64| json!({"by": "country", "name": name, "cost_idr": 100, "conversions": conversions, "conversion_value_idr": value});
        let feed = parse(&json!({"target_cpa_idr": 100, "target_roas": 5.0, "terms": [], "headlines": [], "segments": [row("A", 20.0, 400), row("B", 19.9, 100), row("C", 30.0, 900)]}).to_string()).unwrap();
        let out = Keywords { source: "uji".into(), feed }.document("2027-01-01".parse().unwrap());
        out.validate().unwrap();
        assert_eq!(out.recommendations, ["Tinjau bid untuk negara A. Konversinya sudah cukup banyak untuk dinilai."]);
    }

    #[test]
    fn personal_searches_are_refused_and_missing_targets_propose_nothing() {
        for text in ["nama@contoh.test", "villa 0812 3456 7890"] {
            assert!(feed(vec![term(text, 1, 0.0)], vec![]).is_err(), "{text}");
        }
        let end = "2027-01-01".parse().unwrap();
        Keywords::fixture().unwrap().document(end).validate().unwrap();
        let mut found = Keywords::fixture().unwrap();
        (found.feed.target_cpa_idr, found.feed.target_roas) = (None, None);
        let out = found.document(end);
        out.validate().unwrap();
        assert!(out.sections.iter().all(|section| !section.title.contains("layak")));
        assert_eq!(out.missing.iter().filter(|gap| gap.reason.starts_with("Marketing belum")).count(), 2);
    }
}
