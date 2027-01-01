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

/// Kolom wajib boleh bernilai kosong, tetapi tidak boleh hilang dari barisnya.
fn present<'de, D: serde::Deserializer<'de>>(value: D) -> Result<Option<u64>, D::Error> {
    Option::deserialize(value)
}

/// Satu tanggal akun iklan. Nilai kosong berarti belum tersedia, bukan nol.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdsDay {
    pub platform: Platform,
    pub account_id: String,
    pub date: NaiveDate,
    #[serde(deserialize_with = "present")]
    pub impressions: Option<u64>,
    #[serde(deserialize_with = "present")]
    pub clicks: Option<u64>,
    #[serde(deserialize_with = "present")]
    pub spend_idr: Option<u64>,
    /// Akun unik pada tanggal itu. Tidak pernah dijumlahkan antartanggal.
    #[serde(default)]
    pub reach: Option<u64>,
    /// Percakapan yang dimulai dari iklan. Hanya Meta.
    #[serde(default)]
    pub chats: Option<u64>,
    /// Konversi dan nilainya menurut platform itu sendiri. Google mencatat pecahan.
    #[serde(default)]
    pub conversions: Option<f64>,
    #[serde(default)]
    pub conversion_value_idr: Option<u64>,
    /// Tayangan iklan video, tayangan sedikitnya tiga detik, dan ThruPlay.
    #[serde(default)]
    pub video_impressions: Option<u64>,
    #[serde(default)]
    pub video_views_3s: Option<u64>,
    #[serde(default)]
    pub video_thruplays: Option<u64>,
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
        let within = |part: Option<u64>, whole: Option<u64>| part.zip(whole).is_none_or(|(part, whole)| part <= whole);
        ensure!(
            within(day.reach, day.impressions)
                && within(day.video_impressions, day.impressions)
                && within(day.video_views_3s, day.video_impressions)
                && within(day.video_thruplays, day.video_views_3s),
            "Reach atau tayangan video iklan melebihi tayangannya."
        );
        ensure!(day.conversions.is_none_or(|count| count >= 0.0), "Konversi iklan negatif.");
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
        let mut full = example.clone();
        for (name, value) in [("reach", 80), ("chats", 2), ("conversions", 1), ("conversion_value_idr", 900), ("video_impressions", 60), ("video_views_3s", 20), ("video_thruplays", 5)] {
            full[name] = value.into();
        }
        assert!(read(&format!("[{full}]")).is_ok());
        for (name, value) in [("reach", 101), ("video_views_3s", 61), ("video_thruplays", 21)] {
            let mut wrong = full.clone();
            wrong[name] = value.into();
            assert!(read(&format!("[{wrong}]")).is_err(), "{name}");
        }
        let fields = |value: &serde_json::Value| {
            value.as_object().unwrap().keys().cloned().collect::<BTreeSet<_>>()
        };
        assert_eq!(fields(&schema["items"]["properties"]), fields(&full));
        let required: BTreeSet<_> = schema["items"]["required"].as_array().unwrap().iter().map(|name| name.as_str().unwrap().to_owned()).collect();
        assert_eq!(required, fields(&example));
    }
}
