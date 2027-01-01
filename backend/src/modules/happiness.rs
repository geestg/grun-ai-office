//! Guest Happiness: ulasan, skor saat check-out, dan masalah yang berulang. Hanya agregat, tanpa nama, nomor kamar,
//! atau teks ulasan. Kontraknya `contracts/guest-happiness-v1.schema.json`.

use crate::{
    briefing::day,
    consent::Source,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, Section, Table, Unit, shown},
};
use anyhow::{Result, ensure};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};

pub(super) const UNAVAILABLE: &str = "Menunggu izin pemilik proses di Issue #10. Ringkasan ulasan, skor check-out, dan kategori masalah sudah punya kontrak tanpa nama tamu, tetapi view-nya belum dibuat.";
/// [USULAN H7] Kategori yang muncul sedikitnya tiga kali disebut berulang.
const RECURRING: u64 = 3;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Happiness {
    source: String,
    property: String,
    since: NaiveDate,
    as_of: NaiveDate,
    checkouts: u64,
    months: Vec<Month>,
    platforms: Vec<Platform>,
    scores: Vec<Band>,
    sentiment: Vec<Band>,
    issues: Vec<Issue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Month {
    month: String,
    reviews: u64,
    scored: u64,
    /// Jumlah skor yang sudah disetarakan ke skala 10.
    score_sum: f64,
    low: u64,
    unanswered_low: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Platform {
    label: String,
    reviews: u64,
    scored: u64,
    score_sum: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Band {
    label: String,
    count: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Issue {
    category: String,
    cases: u64,
    /// Jumlah pada periode sebelumnya yang sama panjang.
    earlier: u64,
    open: u64,
}

fn average(sum: f64, count: u64) -> Option<f64> {
    (count > 0).then(|| sum / count as f64)
}

impl Happiness {
    pub(super) fn fixture() -> Result<Self> {
        let found: Self = serde_json::from_str(include_str!("../../fixtures/guest-happiness.json"))?;
        ensure!(found.source == "Fixture sintetis", "Fixture Guest Happiness harus berlabel sintetis.");
        found.checked()
    }

    fn checked(self) -> Result<Self> {
        let (reviews, scored): (u64, u64) = self.months.iter().fold((0, 0), |sum, month| (sum.0 + month.reviews, sum.1 + month.scored));
        ensure!(reviews == self.platforms.iter().map(|row| row.reviews).sum::<u64>(), "Jumlah ulasan per bulan dan per platform berbeda.");
        ensure!(scored == self.scores.iter().map(|band| band.count).sum::<u64>(), "Distribusi skor tidak berjumlah sama dengan ulasan berskor.");
        let total = |sums: &mut dyn Iterator<Item = f64>| sums.sum::<f64>();
        ensure!((total(&mut self.months.iter().map(|month| month.score_sum)) - total(&mut self.platforms.iter().map(|row| row.score_sum))).abs() < 0.5, "Jumlah skor per bulan dan per platform berbeda.");
        ensure!(self.sentiment.iter().map(|band| band.count).sum::<u64>() <= self.checkouts, "Check-out berskor melebihi seluruh check-out.");
        ensure!(self.months.iter().all(|month| month.scored <= month.reviews && month.low <= month.scored && month.unanswered_low <= month.low), "Ulasan rendah melebihi ulasannya.");
        ensure!(
            self.months.iter().map(|month| (month.score_sum, month.scored)).chain(self.platforms.iter().map(|row| (row.score_sum, row.scored))).all(|(sum, count)| (0.0..=10.0 * count as f64).contains(&sum)),
            "Skor ulasan di luar skala 10.",
        );
        ensure!(self.issues.iter().all(|issue| issue.open <= issue.cases), "Masalah terbuka melebihi kasusnya.");
        Ok(self)
    }

    pub(super) fn document(&self) -> Document {
        let mut out = Document::new(Kind::GuestHappiness, self.property.clone(), "tanggal ulasan dan check-out WITA", self.since, self.as_of);
        out.synthetic = self.source == "Fixture sintetis";
        out.sources = vec![Source::Operations];
        let say = |value: Value, unit: Unit| shown(&value, unit).unwrap_or_default();
        let sum = |of: fn(&Month) -> u64| self.months.iter().map(of).sum::<u64>();
        let (reviews, scored, low, unanswered) = (sum(|month| month.reviews), sum(|month| month.scored), sum(|month| month.low), sum(|month| month.unanswered_low));
        let rating = average(self.months.iter().map(|month| month.score_sum).sum(), scored);
        for (label, unit, value) in [
            ("Rating rata-rata, skala 10", Unit::Decimal, json!(rating)),
            ("Ulasan", Unit::Count, json!(reviews)),
            ("Ulasan dibanding check-out", Unit::Percent, json!((self.checkouts > 0).then(|| reviews as f64 / self.checkouts as f64 * 100.0))),
            ("Ulasan rendah belum dibalas", Unit::Count, json!(unanswered)),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        out.sections.push(Section::new("Tren rating", Table::new(&[("Bulan", Unit::Text), ("Rating", Unit::Decimal), ("Ulasan berskor", Unit::Count)],
            self.months.iter().map(|row| vec![json!(row.month), json!(average(row.score_sum, row.scored)), json!(row.scored)]).collect()))
            .chart(ChartSpec::line("Rating rata-rata per bulan, skala 10", "Apakah penilaian tamu membaik?", &[1]).top(10.0)).note("Skor setiap platform disetarakan ke skala 10. Bulan tanpa ulasan berskor dibiarkan kosong."));
        out.sections.push(Section::new("Volume ulasan", Table::new(&[("Bulan", Unit::Text), ("Ulasan", Unit::Count), ("Ulasan rendah", Unit::Count), ("Belum dibalas", Unit::Count)],
            self.months.iter().map(|row| vec![json!(row.month), json!(row.reviews), json!(row.low), json!(row.unanswered_low)]).collect())
            .with_total(Some(vec![json!("Total"), json!(reviews), json!(low), json!(unanswered)])))
            .chart(ChartSpec::line("Ulasan dan ulasan rendah per bulan", "Apakah jumlah ulasan bertambah?", &[1, 2])).note("Ulasan rendah bernilai 6 ke bawah dari 10."));
        out.sections.push(Section::new("Distribusi skor", Table::new(&[("Skor", Unit::Text), ("Ulasan", Unit::Count)],
            self.scores.iter().map(|band| vec![json!(band.label), json!(band.count)]).collect()).with_total(Some(vec![json!("Total"), json!(scored)])))
            .chart(ChartSpec::ranking("Ulasan menurut skor", "Di skor berapa ulasan paling banyak?", &[1]).ordered()));
        let judged: u64 = self.sentiment.iter().map(|band| band.count).sum();
        out.sections.push(Section::new("Sentimen saat check-out", Table::new(&[("Penilaian", Unit::Text), ("Check-out", Unit::Count), ("Porsi", Unit::Percent)],
            self.sentiment.iter().map(|band| vec![json!(band.label), json!(band.count), json!((judged > 0).then(|| band.count as f64 / judged as f64 * 100.0))]).collect()))
            .chart(ChartSpec::ranking("Penilaian tamu saat check-out", "Berapa banyak tamu yang pulang dengan puas?", &[1, 2]).ordered())
            .note(format!("{} dari {} check-out punya skor. 9 ke atas puas, 7 sampai 8 netral, 6 ke bawah tidak puas.", say(json!(judged), Unit::Count), say(json!(self.checkouts), Unit::Count))));
        out.sections.push(Section::new("Rating per platform", Table::new(&[("Platform", Unit::Text), ("Rating", Unit::Decimal), ("Ulasan", Unit::Count)],
            self.platforms.iter().map(|row| vec![json!(row.label), json!(average(row.score_sum, row.scored)), json!(row.reviews)]).collect()))
            .chart(ChartSpec::ranking("Rating dan ulasan per platform", "Platform mana yang ratingnya perlu diperhatikan?", &[1, 2])));

        // Urutan perbaikan: yang belum selesai lebih dulu, lalu yang paling sering muncul.
        let mut issues: Vec<_> = self.issues.iter().collect();
        issues.sort_by_key(|issue| (std::cmp::Reverse((issue.open, issue.cases)), &issue.category));
        out.sections.push(Section::new("Masalah berulang", Table::new(&[("Kategori", Unit::Text), ("Kasus", Unit::Count), ("Periode sebelumnya", Unit::Count), ("Belum selesai", Unit::Count)],
            issues.iter().map(|issue| vec![json!(issue.category), json!(issue.cases), json!(issue.earlier), json!(issue.open)]).collect()))
            .chart(ChartSpec::grouped("Kasus dan yang belum selesai per kategori", "Masalah mana yang perlu diperbaiki lebih dulu?", &[1, 3]).ordered())
            .note(format!("Kasus 30 hari terakhir dibanding 30 hari sebelumnya, diurutkan dari yang paling banyak belum selesai, lalu yang paling sering muncul. Disebut berulang mulai {RECURRING} kasus. Urutan ini usulan.")));

        if let (Some(now), Some((first, last))) = (rating, self.months.first().zip(self.months.last())) {
            out.findings.push(format!("Rating rata-rata {} dari {} ulasan berskor.", say(json!(now), Unit::Decimal), say(json!(scored), Unit::Count)));
            if let (Some(before), Some(after)) = (average(first.score_sum, first.scored), average(last.score_sum, last.scored)) {
                let moved = if (after - before).abs() < 0.05 { "tetap" } else if after > before { "naik" } else { "turun" };
                out.findings.push(format!("Rating bulanan {moved} dari {} menjadi {}.", say(json!(before), Unit::Decimal), say(json!(after), Unit::Decimal)));
            }
        }
        let recurring: Vec<_> = issues.iter().filter(|issue| issue.cases >= RECURRING).collect();
        if let Some(top) = recurring.first() {
            out.findings.push(format!("Masalah berulang yang paling mendesak: {}, {} kasus, {} belum selesai.", top.category, top.cases, top.open));
            out.recommendations.push(format!("Perbaiki penyebab {} lebih dulu, lalu periksa apakah kasusnya berkurang pada periode berikutnya.", top.category));
        }
        if let Some(grown) = recurring.iter().filter(|issue| issue.cases > issue.earlier).max_by_key(|issue| issue.cases - issue.earlier) {
            out.findings.push(format!("Kenaikan terbesar: {}, dari {} menjadi {} kasus.", grown.category, grown.earlier, grown.cases));
        }
        if unanswered > 0 {
            out.recommendations.push(format!("Balas {} ulasan rendah yang belum dijawab.", say(json!(unanswered), Unit::Count)));
        }
        if out.recommendations.is_empty() {
            out.recommendations.push("Tidak ada masalah berulang pada periode ini. Lanjutkan pencatatan yang sama.".into());
        }
        out.missing.push(Missing { title: "Sentimen dari teks ulasan".into(), reason: "Teks ulasan dan percakapan tamu tidak dibaca. Penilaiannya berasal dari skor, sampai pemilik data memberi izin.".into() });
        out.origins.push(Origin {
            name: self.source.clone(), agent: "Operations Desk".into(), time: Some(format!("data {}", day(self.as_of))), status: COMPLETE.into(),
            scope: "Agregat ulasan penginapan, skor check-out, dan kategori masalah. Tanpa nama, nomor kamar, atau teks ulasan".into(),
        });
        out.settle();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(change: impl FnOnce(&mut Value)) -> Result<Happiness> {
        let mut value: Value = serde_json::from_str(include_str!("../../fixtures/guest-happiness.json")).unwrap();
        change(&mut value);
        serde_json::from_value::<Happiness>(value)?.checked()
    }

    #[test]
    fn ratings_distribution_and_issues_come_from_one_set_of_counts() {
        let found = Happiness::fixture().unwrap();
        let document = found.document();
        document.validate().unwrap();
        assert!(document.synthetic);
        let public = document.public();
        let section = |title: &str| public["sections"].as_array().unwrap().iter().find(|section| section["title"] == title).unwrap_or_else(|| panic!("{title}")).clone();
        // Distribusi hanya memuat ulasan berskor, jadi dibandingkan dengan kolom itu, bukan dengan seluruh ulasan.
        let scored: u64 = section("Tren rating")["rows"].as_array().unwrap().iter().map(|row| row[2].as_str().unwrap().parse::<u64>().unwrap()).sum();
        assert_eq!(section("Distribusi skor")["total"][1], scored.to_string());
        // Yang belum selesai didahulukan, walaupun kategori lain lebih sering muncul.
        let issues = section("Masalah berulang");
        assert_eq!(issues["rows"][0][0], "Kebisingan");
        assert!(document.findings.iter().any(|text| text.contains("Kebisingan")) && document.recommendations[0].contains("Kebisingan"));
    }

    #[test]
    fn guest_details_and_counts_that_do_not_add_up_are_refused() {
        assert!(read(|_| {}).is_ok());
        for (path, key) in [("/issues/0", "guest_name"), ("/issues/0", "room"), ("/months/0", "text"), ("/platforms/0", "author")] {
            assert!(read(|value| value.pointer_mut(path).unwrap()[key] = json!("x")).is_err(), "{key}");
        }
        assert!(read(|value| value["scores"][0]["count"] = json!(1)).is_err(), "distribusi tidak cocok");
        assert!(read(|value| value["platforms"][0]["reviews"] = json!(1)).is_err(), "platform tidak cocok");
        assert!(read(|value| value["months"][0]["score_sum"] = json!(99999)).is_err(), "skor di luar skala");
        assert!(read(|value| value["issues"][0]["open"] = json!(99)).is_err(), "terbuka melebihi kasus");
    }

    #[test]
    fn a_month_without_scores_stays_empty() {
        let found = read(|value| {
            let month = json!({"month": "2026-06", "reviews": 0, "scored": 0, "score_sum": 0.0, "low": 0, "unanswered_low": 0});
            value["months"].as_array_mut().unwrap().insert(0, month);
        }).unwrap();
        let public = found.document().public();
        assert!(public["sections"][0]["chart"]["measures"][0]["series"][0]["values"][0].is_null());
    }
}
