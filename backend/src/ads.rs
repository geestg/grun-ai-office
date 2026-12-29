//! Struktur konektor Google Ads dan Meta Ads. Kontrak barisnya ada di `contracts/ads-daily-v1.schema.json`.
//! Pengambilan data belum dipasang karena akun belum dipilih dan dipetakan ke merek.

use anyhow::{Context, Result, ensure};
use chrono::NaiveDate;
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
pub enum Platform {
    #[serde(rename = "google_ads")]
    Google,
    #[serde(rename = "meta_ads")]
    Meta,
}

impl Platform {
    pub fn name(self) -> &'static str {
        match self {
            Self::Google => "Google Ads",
            Self::Meta => "Meta Ads",
        }
    }

    /// Nama konektor di Windsor.ai.
    pub fn connector(self) -> &'static str {
        match self {
            Self::Google => "google_ads",
            Self::Meta => "facebook",
        }
    }
}

/// Satu tanggal akun iklan. Nilai kosong berarti belum tersedia, bukan nol.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdsDay {
    pub platform: Platform,
    pub account_id: String,
    pub date: NaiveDate,
    pub impressions: Option<u64>,
    pub clicks: Option<u64>,
    pub spend_idr: Option<u64>,
}

/// Menerima baris hanya untuk platform, akun, dan periode yang diminta, tanpa tanggal ganda.
pub fn parse(
    json: &str,
    platform: Platform,
    account_id: &str,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<Vec<AdsDay>> {
    let days: Vec<AdsDay> =
        serde_json::from_str(json).context("Data iklan tidak sesuai kontrak harian.")?;
    let mut dates = BTreeSet::new();
    for day in &days {
        ensure!(
            day.platform == platform
                && day.account_id == account_id
                && (start..=end).contains(&day.date)
                && dates.insert(day.date),
            "Data iklan memuat akun, periode, atau tanggal di luar permintaan."
        );
        ensure!(
            day.clicks.zip(day.impressions).is_none_or(|(clicks, seen)| clicks <= seen),
            "Klik iklan melebihi tayangan."
        );
    }
    Ok(days)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: &str = r#"{"platform":"google_ads","account_id":"uji","date":"2026-12-22","impressions":100,"clicks":7,"spend_idr":null}"#;

    fn read(json: &str) -> Result<Vec<AdsDay>> {
        let date = "2026-12-22".parse().unwrap();
        parse(json, Platform::Google, "uji", date, date)
    }

    #[test]
    fn rows_must_match_the_requested_account_and_period() {
        let days = read(&format!("[{DAY}]")).unwrap();
        assert_eq!((days[0].clicks, days[0].spend_idr), (Some(7), None));
        for wrong in [
            format!("[{DAY},{DAY}]"),
            format!("[{}]", DAY.replace("google_ads", "meta_ads")),
            format!("[{}]", DAY.replace("\"uji\"", "\"lain\"")),
            format!("[{}]", DAY.replace("12-22", "12-23")),
            format!("[{}]", DAY.replace(":7", ":101")),
            format!("[{}]", DAY.replace("clicks", "conversions")),
        ] {
            assert!(read(&wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn schema_lists_the_same_fields() {
        let schema: serde_json::Value =
            serde_json::from_str(include_str!("../../contracts/ads-daily-v1.schema.json")).unwrap();
        let example: serde_json::Value = serde_json::from_str(DAY).unwrap();
        let fields = |value: &serde_json::Value| {
            value.as_object().unwrap().keys().cloned().collect::<BTreeSet<_>>()
        };
        assert_eq!(fields(&schema["items"]["properties"]), fields(&example));
    }
}
