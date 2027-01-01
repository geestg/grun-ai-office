//! Pola isi konten menurut Brief AI Office: subjek, pembuka, teks, caption, dan waktu tayang mana yang biasanya menang.
//! Yang dibandingkan skor terhadap kebiasaan akunnya sendiri (M5), jadi konten dari platform berbeda boleh dihitung bersama.
//! Pola disebut terbukti hanya bila menang di lebih dari satu brand atau lebih dari satu bulan; sisanya dugaan.
//! Kontrak tandanya `contracts/content-tags-v1.schema.json`.

use super::{market::median, social};
use crate::{
    consent::Source,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, Section, Table, Unit, shown},
    sales_scope::DateRange,
};
use anyhow::{Context, Result, ensure};
use chrono::{Datelike, Days, NaiveDate};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const CHOICE: (&str, &str) = ("pola-konten", "Pola isi konten");
pub(super) const UNTAGGED: &str = "Isi kontennya belum diberi tanda, misalnya subjek dan pembuka videonya. Marketing perlu memilih siapa yang mengisinya.";

/// Daftar tanda tetap, supaya hasilnya dapat dihitung. Subjeknya sama untuk konten organik dan iklan.
pub(super) const SUBJECTS: [&str; 9] = ["Eksterior treehouse", "Interior kamar", "Kolam", "Makanan", "Orang atau pasangan", "Keluarga", "Alam", "Drone", "Detail desain"];
const HOOKS: [&str; 5] = ["Gerakan", "Wajah", "Teks di layar", "Pemandangan", "Tidak ada"];
const TEXTS: [&str; 4] = ["Ada harga", "Ada promo", "Ada CTA", "Tanpa teks"];
const CAPTIONS: [&str; 7] = ["Pendek", "Panjang", "Cerita", "Fitur", "Bahasa Indonesia", "Bahasa Inggris", "Ada pertanyaan"];
const WEEKDAYS: [&str; 7] = ["Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu"];
const HOURS: [&str; 4] = ["00.00–06.00", "06.00–12.00", "12.00–18.00", "18.00–24.00"];

const DAYS: u64 = 90;
/// Pola disebut bila sedikitnya lima konten memakainya.
const ENOUGH: usize = 5;
/// Batas “menang”, sama dengan batas bawah grade Good.
const WIN: f64 = 1.3;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    platform: String,
    brand: String,
    days_ago: u64,
    hour: usize,
    score: f64,
    collab: bool,
    subject: String,
    hook: Option<String>,
    text: Vec<String>,
    caption: Vec<String>,
}

struct Content {
    platform: &'static str,
    brand: &'static str,
    date: NaiveDate,
    score: f64,
    collab: bool,
    /// Tanda per kelompok, menurut urutan `GROUPS`.
    tags: [Vec<String>; 6],
}

/// Judul, nama kolom, dan pertanyaan setiap kelompok tanda.
const GROUPS: [(&str, &str, &str); 6] = [
    ("Subjek utama", "Subjek", "Subjek apa yang biasanya menang?"),
    ("Pembuka video", "Pembuka", "Detik pertama seperti apa yang menang?"),
    ("Teks dan penawaran", "Teks", "Apakah harga atau promo di gambar membantu?"),
    ("Caption", "Caption", "Caption seperti apa yang menang?"),
    ("Hari tayang", "Hari", "Hari apa yang biasanya lebih baik?"),
    ("Jam tayang", "Jam WITA", "Jam berapa yang biasanya lebih baik?"),
];

pub(super) struct Patterns {
    source: String,
    contents: Vec<Content>,
}

/// Satu tanda yang sudah cukup sering dipakai.
struct Pattern {
    group: usize,
    tag: String,
    score: f64,
    count: usize,
    proven: bool,
}

impl Pattern {
    fn won(&self) -> bool {
        self.score >= WIN
    }

    fn status(&self) -> &'static str {
        match (self.won(), self.proven) {
            (true, true) => "Terbukti",
            (true, false) => "Dugaan",
            _ => "Belum menang",
        }
    }
}

fn content(row: Sample, end: NaiveDate) -> Result<Content> {
    let known = |tags: &[String], list: &[&str]| {
        let unique: BTreeSet<_> = tags.iter().collect();
        unique.len() == tags.len() && tags.iter().all(|tag| list.contains(&tag.as_str()))
    };
    let hook: Vec<_> = row.hook.into_iter().collect();
    ensure!(known(std::slice::from_ref(&row.subject), &SUBJECTS) && known(&hook, &HOOKS) && known(&row.text, &TEXTS) && known(&row.caption, &CAPTIONS), "Tanda konten di luar daftar atau ganda.");
    ensure!(row.score.is_finite() && row.score >= 0.0 && row.hour < 24 && row.days_ago < DAYS, "Skor atau waktu konten tidak wajar.");
    let date = end - Days::new(row.days_ago);
    Ok(Content {
        platform: social::PLATFORMS.iter().find(|known| known.0 == row.platform).context("Platform tanda konten tidak dikenal.")?.0,
        brand: ["grun-resorts", "stilt-studios"].into_iter().find(|slug| *slug == row.brand).context("Brand tanda konten tidak dikenal.")?,
        date, score: row.score, collab: row.collab,
        tags: [vec![row.subject], hook, row.text, row.caption, vec![WEEKDAYS[date.weekday().num_days_from_monday() as usize].into()], vec![HOURS[row.hour / 6].into()]],
    })
}

fn middle<'a>(contents: impl Iterator<Item = &'a Content>) -> Option<f64> {
    // Dibulatkan seperti skor di laporan konten, supaya “menang” selalu cocok dengan angka yang tertulis.
    median(contents.map(|content| content.score).collect()).map(|score| (score * 10.0).round() / 10.0)
}

fn patterns(contents: &[&Content]) -> Vec<Pattern> {
    let mut found = Vec::new();
    for group in 0..GROUPS.len() {
        let tags: BTreeSet<_> = contents.iter().flat_map(|content| &content.tags[group]).collect();
        let mut rows: Vec<_> = tags.into_iter().filter_map(|tag| {
            let mine: Vec<_> = contents.iter().copied().filter(|content| content.tags[group].contains(tag)).collect();
            let score = middle(mine.iter().copied()).filter(|_| mine.len() >= ENOUGH)?;
            let brands: BTreeSet<_> = mine.iter().map(|content| content.brand).collect();
            let months: BTreeSet<_> = mine.iter().map(|content| (content.date.year(), content.date.month())).collect();
            let wins = |part: &dyn Fn(&Content) -> bool| middle(mine.iter().copied().filter(|content| part(content))).is_some_and(|score| score >= WIN);
            let proven = score >= WIN && (brands.iter().filter(|brand| wins(&|content| content.brand == **brand)).count() > 1
                || months.iter().filter(|month| wins(&|content| (content.date.year(), content.date.month()) == **month)).count() > 1);
            Some(Pattern { group, tag: tag.clone(), score, count: mine.len(), proven })
        }).collect();
        rows.sort_by(|a, b| b.score.total_cmp(&a.score).then(b.count.cmp(&a.count)));
        found.extend(rows);
    }
    found
}

impl Patterns {
    pub(super) fn fixture(end: NaiveDate) -> Result<Self> {
        #[derive(Deserialize)]
        struct Fixture {
            source: String,
            contents: Vec<Sample>,
        }
        let found: Fixture = serde_json::from_str(include_str!("../../fixtures/content-tags.json"))?;
        ensure!(found.source == "Fixture sintetis", "Fixture tanda konten harus berlabel sintetis.");
        Ok(Self { source: found.source, contents: found.contents.into_iter().map(|row| content(row, end)).collect::<Result<_>>()? })
    }

    /// `Err` berisi alasan bila kanal yang dipilih belum punya konten bertanda yang cukup.
    pub(super) fn document(&self, platform: Option<&str>, brand: Option<&str>, end: NaiveDate) -> Result<Document, String> {
        let range = DateRange { start: end - Days::new(DAYS - 1), end };
        let chosen: Vec<_> = self.contents.iter().filter(|content| platform.is_none_or(|slug| slug == content.platform) && brand.is_none_or(|slug| slug == content.brand)).collect();
        let (shared, own): (Vec<_>, Vec<_>) = chosen.into_iter().partition(|content| content.collab);
        let found = patterns(&own);
        if found.is_empty() {
            return Err(format!("Belum ada {ENOUGH} konten bertanda yang sama di kanal ini."));
        }
        let brands: BTreeSet<_> = own.iter().map(|content| social::brand(content.brand)).collect();
        let mut out = Document::new(Kind::SocialMedia, brands.into_iter().collect::<Vec<_>>().join(" dan "), "tanggal konten", range.start, range.end);
        out.title = format!("Pola isi konten · {}", out.property);
        out.synthetic = self.source == "Fixture sintetis";
        out.sources = vec![Source::Linkedin];
        let say = |value: Value| shown(&value, Unit::Decimal).unwrap_or_default();
        let (proven, guess): (Vec<_>, Vec<_>) = found.iter().filter(|pattern| pattern.won()).partition(|pattern| pattern.proven);
        for (label, unit, value) in [
            ("Median skor", Unit::Decimal, json!(middle(own.iter().copied()))), ("Konten dinilai", Unit::Count, json!(own.len())),
            ("Good atau Strong", Unit::Count, json!(own.iter().filter(|content| content.score >= WIN).count())),
            ("Pola terbukti", Unit::Count, json!(proven.len())), ("Masih dugaan", Unit::Count, json!(guess.len())),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        for (group, (title, column, purpose)) in GROUPS.iter().enumerate() {
            let rows: Vec<_> = found.iter().filter(|pattern| pattern.group == group)
                .map(|pattern| vec![json!(pattern.tag), json!((pattern.score - 1.0) * 100.0), json!(pattern.score), json!(pattern.count), json!(pattern.status())]).collect();
            if rows.is_empty() {
                continue;
            }
            out.sections.push(Section::new(title, Table::new(&[(column, Unit::Text), ("Terhadap biasanya", Unit::Change), ("Median skor", Unit::Decimal), ("Konten", Unit::Count), ("Status", Unit::Text)], rows))
                .chart(ChartSpec::diverging("Median skor terhadap kebiasaan akunnya, 90 hari", purpose, &[1], "Biasanya").ordered())
                .note(format!("Hanya tanda dengan sedikitnya {ENOUGH} konten. Menang berarti skornya {} ke atas. Terbukti berarti menang di lebih dari satu brand atau lebih dari satu bulan; selain itu masih dugaan.", say(json!(WIN)))));
        }
        let platforms: BTreeSet<_> = own.iter().map(|content| content.platform).collect();
        if platforms.len() > 1 {
            let mut rows = Vec::new();
            for pattern in found.iter().filter(|pattern| pattern.group == 0) {
                for slug in &platforms {
                    let score = middle(own.iter().copied().filter(|content| content.platform == *slug && content.tags[0].contains(&pattern.tag)));
                    rows.push(vec![json!(pattern.tag), json!(social::platform(slug)), json!(score)]);
                }
            }
            if !rows.is_empty() {
                out.sections.push(Section::new("Subjek per platform", Table::new(&[("Subjek", Unit::Text), ("Platform", Unit::Text), ("Median skor", Unit::Decimal)], rows))
                    .chart(ChartSpec::heatmap("Median skor per subjek dan platform", "Apakah subjek yang sama menang di semua platform?", 0, 1, 2))
                    .note("Skor membandingkan konten dengan kebiasaan akunnya sendiri, jadi boleh dibaca berdampingan antarplatform."));
            }
        }
        let about = |pattern: &Pattern| match pattern.group {
            0 => format!("dengan subjek “{}”", pattern.tag),
            1 => format!("dengan pembuka “{}”", pattern.tag),
            2 => format!("dengan teks “{}”", pattern.tag),
            3 => format!("dengan caption “{}”", pattern.tag),
            4 => format!("pada hari {}", pattern.tag),
            _ => format!("pada jam {} WITA", pattern.tag),
        };
        // Isi konten didahulukan dari hari dan jam, karena itulah pertanyaan utamanya.
        let mut ranked = proven.clone();
        ranked.sort_by(|a, b| (a.group > 3).cmp(&(b.group > 3)).then(b.score.total_cmp(&a.score)).then(b.count.cmp(&a.count)));
        if let Some((best, others)) = ranked.split_first() {
            out.findings.push(format!("Konten {} biasanya mencapai {} kali kebiasaan akunnya, dari {} konten. Pola ini terbukti.", about(best), say(json!(best.score)), best.count));
            let others: Vec<_> = others.iter().take(2).map(|pattern| format!("{} ({} kali)", about(pattern), say(json!(pattern.score)))).collect();
            if !others.is_empty() {
                out.findings.push(format!("Yang juga terbukti: konten {}.", others.join(" dan ")));
            }
            out.recommendations.push(match ranked.iter().find(|pattern| pattern.group != best.group) {
                Some(next) => format!("Ulangi yang terbukti: konten {}, {}.", about(best), about(next)),
                None => format!("Ulangi yang terbukti: konten {}.", about(best)),
            });
        }
        if let Some(weak) = found.iter().filter(|pattern| pattern.group == 0).min_by(|a, b| a.score.total_cmp(&b.score)).filter(|pattern| pattern.score < 1.0) {
            out.findings.push(format!("Konten {} biasanya hanya {} kali kebiasaan akunnya, dari {} konten.", about(weak), say(json!(weak.score)), weak.count));
        }
        if let Some(next) = guess.iter().max_by(|a, b| a.score.total_cmp(&b.score)) {
            out.findings.push(format!("Konten {} juga menang, {} kali, tetapi belum terbukti di brand atau bulan lain.", about(next), say(json!(next.score))));
            out.recommendations.push(format!("Uji lagi konten {} sebagai variasi, karena masih dugaan.", about(next)));
        }
        let mut rare = BTreeMap::new();
        for subject in SUBJECTS {
            let count = own.iter().filter(|content| content.tags[0].iter().any(|tag| tag == subject)).count();
            if count < ENOUGH {
                rare.insert((std::cmp::Reverse(count), subject), count);
            }
        }
        if let Some(((_, subject), _)) = rare.first_key_value() {
            out.recommendations.push(format!("Coba satu konten baru dengan subjek “{subject}”, yang contohnya belum cukup untuk dinilai."));
        }
        if out.findings.is_empty() {
            out.findings.push("Belum ada tanda yang jelas menang atau kalah dari kebiasaan akunnya.".into());
        }
        if out.recommendations.is_empty() {
            out.recommendations.push("Pertahankan ragam konten sampai polanya cukup jelas.".into());
        }
        if !shared.is_empty() {
            out.missing.push(Missing { title: "Konten kolaborasi".into(), reason: format!("{} konten kolaborasi tidak ikut dihitung, karena dinilai terhadap akun pemiliknya.", shared.len()) });
        }
        out.origins.push(Origin { name: self.source.clone(), agent: "Social Media".into(), time: None, status: COMPLETE.into(), scope: "Skor dan tanda per konten, tanpa gambar atau teks captionnya".into() });
        out.settle();
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end() -> NaiveDate {
        "2027-01-01".parse().unwrap()
    }

    fn sample(brand: &str, days_ago: u64, score: f64, subject: &str) -> Content {
        let row = json!({"platform": "instagram", "brand": brand, "days_ago": days_ago, "hour": 9, "score": score, "collab": false, "subject": subject, "hook": null, "text": [], "caption": []});
        content(serde_json::from_value(row).unwrap(), end()).unwrap()
    }

    #[test]
    fn a_pattern_is_proven_only_across_brands_or_months() {
        // 2 sampai 31 hari sebelum 1 Januari 2027 semuanya Desember 2026.
        let one: Vec<_> = (2..7).map(|day| sample("grun-resorts", day, 1.6, "Kolam")).collect();
        let status = |contents: &[Content]| patterns(&contents.iter().collect::<Vec<_>>()).iter().find(|pattern| pattern.tag == "Kolam").map(Pattern::status);
        assert_eq!(status(&one), Some("Dugaan"));
        assert_eq!(status(&one[..4]), None, "empat konten belum menjadi pola");
        let months: Vec<_> = (0..5).map(|n| sample("grun-resorts", 5 + n * 15, 1.6, "Kolam")).collect();
        assert_eq!(status(&months), Some("Terbukti"));
        let brands: Vec<_> = (2..7).map(|day| sample(if day < 4 { "stilt-studios" } else { "grun-resorts" }, day, 1.6, "Kolam")).collect();
        assert_eq!(status(&brands), Some("Terbukti"));
        let weak: Vec<_> = (0..5).map(|n| sample("grun-resorts", 5 + n * 15, 1.2, "Kolam")).collect();
        assert_eq!(status(&weak), Some("Belum menang"));
    }

    #[test]
    fn collaborations_are_left_out_and_every_channel_validates() {
        let found = Patterns::fixture(end()).unwrap();
        let all = found.document(None, None, end()).unwrap();
        all.validate().unwrap();
        let own = found.contents.iter().filter(|content| !content.collab).count();
        assert!(own < found.contents.len());
        assert_eq!(all.kpis[1].value, json!(own));
        assert!(all.sections.iter().any(|section| section.title == "Subjek per platform"));
        for platform in ["instagram", "linkedin", "pinterest"] {
            let one = found.document(Some(platform), Some("grun-resorts"), end()).unwrap();
            one.validate().unwrap();
            assert!(one.sections.iter().all(|section| section.title != "Subjek per platform"));
        }
        assert!(found.document(Some("facebook"), None, end()).is_err());
    }

    #[test]
    fn tags_outside_the_list_are_refused() {
        let row = |subject: &str, text: Value| json!({"platform": "instagram", "brand": "grun-resorts", "days_ago": 9, "hour": 9, "score": 1.0, "collab": false, "subject": subject, "hook": null, "text": text, "caption": []});
        for bad in [row("Nama tamu", json!([])), row("Kolam", json!(["Ada harga", "Ada harga"]))] {
            assert!(content(serde_json::from_value(bad).unwrap(), end()).is_err());
        }
    }
}
