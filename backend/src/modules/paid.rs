//! Paid Media: iklan berbayar per platform, terpisah dari performa organik. Rasio periode dihitung dari totalnya, dan
//! tidak ada konversi atau biaya per booking sampai klik dan booking punya kunci penghubung. Pembaca akunnya menunggu
//! akses; barisnya sudah wajib lolos `contracts/ads-daily-v1.schema.json`.

use crate::{
    consent::Source,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, shown},
    sales_scope::DateRange,
};
use anyhow::{Result, ensure};
use chrono::{Days, NaiveDate};
use grun_ai_office::{ads::{self, AdsDay, Platform}, linkedin_report::PAGES};
use serde::Deserialize;
use serde_json::{Value, json};

pub(super) struct Feed {
    platform: Platform,
    source: String,
    accounts: Vec<(&'static str, Vec<AdsDay>)>,
}

/// Jumlah satu periode. Satu tanggal tanpa nilai membuat jumlahnya kosong, bukan lebih kecil.
#[derive(Clone, Copy, Default)]
struct Total {
    impressions: Option<u64>,
    clicks: Option<u64>,
    spend: Option<u64>,
}

impl Total {
    fn of(days: &[AdsDay], range: DateRange) -> Self {
        let sum = |of: fn(&AdsDay) -> Option<u64>| range.dates().map(|date| days.iter().find(|day| day.date == date).and_then(of)).sum();
        Self { impressions: sum(|day| day.impressions), clicks: sum(|day| day.clicks), spend: sum(|day| day.spend_idr) }
    }

    fn add(self, other: Self) -> Self {
        let sum = |a: Option<u64>, b: Option<u64>| a.zip(b).map(|(a, b)| a + b);
        Self { impressions: sum(self.impressions, other.impressions), clicks: sum(self.clicks, other.clicks), spend: sum(self.spend, other.spend) }
    }

    fn ctr(&self) -> Option<f64> {
        ratio(self.clicks, self.impressions).map(|share| share * 100.0)
    }

    fn per_click(&self) -> Option<f64> {
        ratio(self.spend, self.clicks).map(f64::round)
    }
}

fn ratio(part: Option<u64>, whole: Option<u64>) -> Option<f64> {
    part.zip(whole.filter(|whole| *whole > 0)).map(|(part, whole)| part as f64 / whole as f64)
}

fn change(now: Option<u64>, base: Option<u64>) -> Option<f64> {
    ratio(now, base).map(|ratio| (ratio - 1.0) * 100.0)
}

impl Feed {
    /// Fixture sintetis. Tanggal terakhirnya mengikuti akhir periode yang diminta. `None` bila platform itu tidak ada di dalamnya.
    pub(super) fn fixture(platform: Platform, end: NaiveDate) -> Result<Option<Self>> {
        #[derive(Deserialize)]
        struct Fixture {
            source: String,
            accounts: Vec<Series>,
        }
        #[derive(Deserialize)]
        struct Series {
            platform: Platform,
            account_id: String,
            brand: String,
            /// Tayangan, klik, dan belanja per tanggal.
            days: Vec<[Option<u64>; 3]>,
        }
        let fixture: Fixture = serde_json::from_str(include_str!("../../fixtures/paid-media.json"))?;
        ensure!(fixture.source == "Fixture sintetis", "Fixture Paid Media harus berlabel sintetis.");
        let mut accounts = Vec::new();
        for (_, name, slug) in PAGES {
            let Some(series) = fixture.accounts.iter().find(|series| series.platform == platform && series.brand == slug) else { continue };
            let start = end - Days::new(series.days.len() as u64 - 1);
            let rows: Vec<_> = series.days.iter().enumerate().map(|(at, [impressions, clicks, spend])| json!({
                "platform": if platform == Platform::Google { "google_ads" } else { "meta_ads" }, "account_id": series.account_id,
                "date": start + Days::new(at as u64), "impressions": impressions, "clicks": clicks, "spend_idr": spend,
            })).collect();
            accounts.push((name, ads::parse(&json!(rows).to_string(), platform, &series.account_id, start, end)?));
        }
        Ok((!accounts.is_empty()).then_some(Self { platform, source: fixture.source, accounts }))
    }

    pub(super) fn document(&self, range: DateRange) -> Document {
        let length = range.dates().count();
        let last = DateRange { start: range.start - Days::new(length as u64), end: range.end - Days::new(length as u64) };
        let brands: Vec<_> = self.accounts.iter().map(|(brand, _)| *brand).collect();
        let mut out = Document::new(Kind::Ads, brands.join(" dan "), "tanggal akun iklan", range.start, range.end);
        out.synthetic = self.source == "Fixture sintetis";
        out.sources = vec![Source::Ads];
        let say = |value: Value, unit: Unit| shown(&value, unit).unwrap_or_default();

        let found: Vec<_> = self.accounts.iter().map(|(brand, days)| (*brand, Total::of(days, range), Total::of(days, last))).collect();
        // Satu platform dan satu mata uang, jadi kedua akun boleh dijumlahkan.
        let all = found.iter().map(|(_, now, _)| *now).reduce(Total::add).unwrap_or_default();
        for (label, unit, value) in [
            ("Belanja iklan", Unit::Idr, json!(all.spend)), ("Klik", Unit::Count, json!(all.clicks)),
            ("CTR", Unit::Percent, json!(all.ctr())), ("Biaya per klik", Unit::Idr, json!(all.per_click())),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }

        let daily = |title: &str, chart: &str, purpose: &str, unit: Unit, of: fn(&AdsDay) -> Value| {
            let mut columns = vec![("Tanggal", Unit::Text)];
            columns.extend(brands.iter().map(|brand| (*brand, unit)));
            let rows = range.dates().map(|date| std::iter::once(json!(date.to_string()))
                .chain(self.accounts.iter().map(|(_, days)| days.iter().find(|day| day.date == date).map_or(Value::Null, of))).collect()).collect();
            Section::new(title, Table::new(&columns, rows)).chart(ChartSpec::line(chart, purpose, &(1..=brands.len()).collect::<Vec<_>>()))
        };
        out.sections.push(daily("Belanja per hari", "Belanja iklan per hari", "Hari mana yang belanjanya berubah?", Unit::Idr, |day| json!(day.spend_idr)));
        let rows: Vec<_> = found.iter().map(|(brand, now, before)| vec![
            json!(brand), json!(change(now.spend, before.spend)), json!(change(now.clicks, before.clicks)), json!(now.spend), json!(now.impressions),
            json!(now.clicks), json!(now.ctr()), json!(before.ctr()), json!(now.per_click()), json!(before.per_click()),
        ]).collect();
        let compared = rows.iter().any(|row| row[1].is_number()) && rows.iter().any(|row| row[2].is_number());
        let summary = Section::new("Ringkasan per brand", Table::new(&[
            ("Brand", Unit::Text), ("Perubahan belanja", Unit::Change), ("Perubahan klik", Unit::Change), ("Belanja", Unit::Idr), ("Tayangan", Unit::Count),
            ("Klik", Unit::Count), ("CTR", Unit::Percent), ("CTR sebelumnya", Unit::Percent), ("Biaya per klik", Unit::Idr), ("Biaya per klik sebelumnya", Unit::Idr),
        ], rows)).note("CTR membagi seluruh klik dengan seluruh tayangan. Biaya per klik membagi seluruh belanja dengan seluruh klik. Keduanya bukan rata-rata harian.");
        out.sections.push(if compared {
            summary.chart(ChartSpec::diverging("Perubahan terhadap periode sebelumnya", "Apakah belanja dan klik bergerak searah?", &[1, 2], "Periode sebelumnya"))
        } else { summary });
        out.sections.push(daily("Klik per hari", "Klik iklan per hari", "Hari mana yang paling banyak menarik klik?", Unit::Count, |day| json!(day.clicks)));

        for (brand, now, before) in &found {
            let known = self.accounts.iter().find(|(name, _)| name == brand).map_or(0, |(_, days)| days.iter().filter(|day| range.dates().any(|date| date == day.date) && day.spend_idr.is_some() && day.clicks.is_some() && day.impressions.is_some()).count());
            if known < length {
                out.missing.push(Missing { title: format!("Angka iklan {brand}"), reason: format!("{known} dari {length} hari punya nilai lengkap, jadi totalnya ditahan.") });
                continue;
            }
            if let (Some(spend), Some(clicks)) = (change(now.spend, before.spend), change(now.clicks, before.clicks)) {
                out.findings.push(format!("{brand}: belanja {}, klik {} terhadap periode sebelumnya.", say(json!(spend), Unit::Change), say(json!(clicks), Unit::Change)));
                if spend.round() > 0.0 && clicks.round() < 0.0 {
                    out.recommendations.push(format!("Belanja {brand} naik sedangkan kliknya turun. Periksa kata kunci dan materi yang biaya per kliknya naik."));
                }
            }
        }
        if out.findings.is_empty() {
            out.findings.push("Belum ada periode sebelumnya yang utuh untuk dibandingkan.".into());
        }
        if out.recommendations.is_empty() {
            out.recommendations.push("Pertahankan anggaran berjalan sampai klik dapat dihubungkan dengan booking.".into());
        }
        out.missing.push(Missing { title: "Konversi dan biaya per booking".into(), reason: "Klik iklan dan booking VHP belum punya kunci penghubung, jadi keduanya tidak dibagi satu sama lain.".into() });
        out.origins.push(Origin {
            name: self.source.clone(),
            agent: self.platform.name().into(),
            time: None,
            status: if all.spend.is_some() && all.clicks.is_some() && all.impressions.is_some() { COMPLETE } else { PARTIAL }.into(),
            scope: format!("{} per akun dan tanggal akun iklan", self.platform.name()),
        });
        out.settle();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range() -> DateRange {
        DateRange { start: "2026-12-25".parse().unwrap(), end: "2026-12-31".parse().unwrap() }
    }

    fn feed() -> Feed {
        Feed::fixture(Platform::Google, range().end).unwrap().unwrap()
    }

    #[test]
    fn ratios_come_from_totals_and_bookings_are_never_attributed() {
        let mut feed = feed();
        feed.accounts.truncate(1);
        for day in &mut feed.accounts[0].1 {
            // Satu hari sepi dengan CTR 50%, sisanya 1%.
            (day.impressions, day.clicks, day.spend_idr) = if day.date == range().start { (Some(10), Some(5), Some(50_000)) } else { (Some(1000), Some(10), Some(20_000)) };
        }
        let found = feed.document(range());
        found.validate().unwrap();
        assert!((found.kpis[2].value.as_f64().unwrap() - 65.0 / 6010.0 * 100.0).abs() < 1e-9);
        assert_eq!(found.kpis[3].value, json!((170_000.0_f64 / 65.0).round()));
        assert!(found.missing.iter().any(|gap| gap.title == "Konversi dan biaya per booking"));
        let sections = found.public()["sections"].to_string();
        assert!(!sections.contains("onversi") && !sections.contains("ooking"), "{sections}");
    }

    #[test]
    fn a_missing_day_withholds_every_total_that_needs_it() {
        let mut feed = feed();
        feed.accounts[0].1.retain(|day| day.date != range().end);
        let found = feed.document(range());
        found.validate().unwrap();
        assert!(found.kpis.iter().all(|kpi| kpi.value.is_null()), "total gabungan menunggu kedua akun");
        assert_eq!(found.status, PARTIAL);
        assert!(found.missing[0].reason.starts_with("6 dari 7 hari"), "{}", found.missing[0].reason);
    }

    #[test]
    fn a_platform_without_an_account_has_no_document() {
        assert!(Feed::fixture(Platform::Meta, range().end).unwrap().is_none());
    }
}
