//! On the books: kamar terjual per tanggal inap, menurut acuan "Yielding & Sales".
//! Definisinya kedatangan ≤ malam < keberangkatan, status bukan batal, termasuk complimentary.
//!
//! Belum ada view berizin dengan bentuk ini, jadi pemetaannya baru dipakai oleh fixture sintetis.
//! Baris tanggal booking (Pick Up) ditolak oleh bentuknya, dan tidak ada persentase okupansi
//! karena kapasitas jual belum disahkan.

use crate::{
    sales_production::WITA,
    sales_scope::{DateRange, Property},
};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Days, FixedOffset, NaiveDate};
use serde::Deserialize;
use std::collections::BTreeMap;

/// Satu baris view per properti dan tanggal inap. Kolom lain, termasuk tanggal booking, ditolak.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    property: String,
    stay_date: NaiveDate,
    rooms: Option<u32>,
    last_loaded_at: DateTime<FixedOffset>,
    is_complete: bool,
}

/// Daily Forecast VHP yang dicatat dari browser. Hanya menjadi pembanding, tidak pernah mengisi angka.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Forecast {
    /// Kosong bila properti atau filternya belum dicatat; barisnya lalu tidak dibandingkan.
    property: Option<String>,
    stay_date: NaiveDate,
    /// Kamar terisi atau dijamin, definisi yang sama dengan `rooms`.
    occupied: u32,
    /// Kamar aktif dan OOO disimpan sebagai catatan. Keduanya bukan kapasitas jual.
    #[serde(rename = "active")]
    _active: Option<u32>,
    #[serde(rename = "out_of_order")]
    _out_of_order: Option<u32>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Night {
    pub(crate) date: NaiveDate,
    /// `None` berarti belum tersedia, bukan nol.
    pub(crate) rooms: Option<u32>,
    /// Kamar terisi atau dijamin di forecast VHP untuk properti dan tanggal inap yang sama.
    pub(crate) forecast: Option<u32>,
}

impl Night {
    pub(crate) fn gap(&self) -> Option<i64> {
        Some(i64::from(self.rooms?) - i64::from(self.forecast?))
    }
}

#[derive(Debug)]
pub(crate) struct OnTheBooks {
    pub(crate) property: Property,
    pub(crate) range: DateRange,
    pub(crate) nights: Vec<Night>,
    /// Pemuatan paling lama membatasi kesegaran seluruh periode.
    pub(crate) loaded: DateTime<FixedOffset>,
    pub(crate) complete: bool,
}

impl OnTheBooks {
    /// Memetakan baris sumber dan pembandingnya untuk satu properti dan rentang tanggal inap.
    fn map(property: Property, range: DateRange, rows: Vec<Row>, forecasts: Vec<Forecast>) -> Result<Self> {
        let mut found = BTreeMap::new();
        for row in rows {
            ensure!(
                row.property == property.label() && range.start <= row.stay_date && row.stay_date <= range.end,
                "Baris On the books di luar cakupan yang diminta."
            );
            ensure!(found.insert(row.stay_date, row).is_none(), "Tanggal inap ganda di On the books.");
        }
        let loaded = found.values().map(|row| row.last_loaded_at).min().context("On the books kosong.")?;
        let mut known = BTreeMap::new();
        for forecast in forecasts.into_iter().filter(|item| item.property.as_deref() == Some(property.label())) {
            ensure!(
                known.insert(forecast.stay_date, forecast.occupied).is_none(),
                "Tanggal inap ganda di forecast VHP."
            );
        }
        let nights: Vec<_> = range
            .dates()
            .map(|date| Night {
                date,
                rooms: found.get(&date).and_then(|row| row.rooms),
                forecast: known.get(&date).copied(),
            })
            .collect();
        Ok(Self {
            property,
            range,
            complete: nights.iter().all(|night| night.rooms.is_some()) && found.values().all(|row| row.is_complete),
            nights,
            loaded,
        })
    }

    /// Fixture sintetis yang malam pertamanya digeser ke tanggal briefing.
    pub(crate) fn fixture(date: NaiveDate) -> Result<Self> {
        #[derive(Deserialize)]
        struct Fixture {
            source: String,
            first_night: NaiveDate,
            rows: Vec<Row>,
            vhp_forecast: Vec<Forecast>,
        }
        let mut fixture: Fixture = serde_json::from_str(include_str!("../fixtures/on-the-books.json"))?;
        ensure!(fixture.source == "Fixture sintetis", "Fixture On the books harus berlabel sintetis.");
        let shift = date - fixture.first_night;
        for row in &mut fixture.rows {
            row.stay_date += shift;
            row.last_loaded_at += shift;
        }
        for forecast in &mut fixture.vhp_forecast {
            forecast.stay_date += shift;
        }
        let range = DateRange { start: date, end: date + Days::new(6) };
        Self::map(Property::Uluwatu, range, fixture.rows, fixture.vhp_forecast)
    }

    pub(crate) fn tonight(&self) -> &Night {
        &self.nights[0]
    }

    pub(crate) fn loaded_wita(&self) -> DateTime<FixedOffset> {
        self.loaded.with_timezone(&WITA)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn row(property: &str, date: &str, rooms: Value) -> Value {
        json!({"property": property, "stay_date": date, "rooms": rooms,
            "last_loaded_at": "2026-12-30T07:57:00+08:00", "is_complete": true})
    }

    fn forecast(property: Value, date: &str, occupied: u32) -> Value {
        json!({"property": property, "stay_date": date, "occupied": occupied, "active": 50, "out_of_order": 9})
    }

    fn map(rows: Value, forecasts: Value) -> Result<OnTheBooks> {
        let range = DateRange { start: "2026-12-30".parse()?, end: "2027-01-01".parse()? };
        OnTheBooks::map(Property::Uluwatu, range, serde_json::from_value(rows)?, serde_json::from_value(forecasts)?)
    }

    #[test]
    fn compares_only_the_same_property_and_stay_date() {
        let rows = json!([row("GRÜN Uluwatu", "2026-12-30", json!(42)), row("GRÜN Uluwatu", "2026-12-31", json!(0))]);
        let forecasts = json!([
            forecast(json!("GRÜN Uluwatu"), "2026-12-30", 45),
            forecast(json!("GRÜN Canggu"), "2026-12-31", 12),
            forecast(Value::Null, "2026-12-31", 40),
        ]);
        let report = map(rows, forecasts).unwrap();
        let seen: Vec<_> = report.nights.iter().map(|night| (night.rooms, night.forecast, night.gap())).collect();
        // Nol yang tercatat berbeda dari malam tanpa baris, dan forecast tanpa properti tidak dipakai.
        assert_eq!(seen, [(Some(42), Some(45), Some(-3)), (Some(0), None, None), (None, None, None)]);
        assert!(!report.complete, "satu malam belum tersedia");
    }

    #[test]
    fn rejects_booking_date_rows_and_ambiguous_scope() {
        let good = row("GRÜN Uluwatu", "2026-12-30", json!(42));
        let pick_up = json!({"property": "GRÜN Uluwatu", "business_date": "2026-12-22", "room_nights": 31,
            "last_loaded_at": "2026-12-30T07:57:00+08:00", "is_complete": false});
        let mut mixed = good.clone();
        mixed["booking_date"] = json!("2026-12-22");
        for rows in [
            json!([pick_up]),
            json!([mixed]),
            json!([good, good]),
            json!([row("GRÜN Canggu", "2026-12-30", json!(5))]),
            json!([row("GRÜN Uluwatu", "2027-01-02", json!(5))]),
            json!([]),
        ] {
            assert!(map(rows.clone(), json!([])).is_err(), "{rows}");
        }
        let twice = json!([forecast(json!("GRÜN Uluwatu"), "2026-12-30", 45), forecast(json!("GRÜN Uluwatu"), "2026-12-30", 44)]);
        assert!(map(json!([good]), twice).is_err());
    }

    #[test]
    fn fixture_follows_the_briefing_date() {
        let date = "2027-02-10".parse().unwrap();
        let report = OnTheBooks::fixture(date).unwrap();
        assert_eq!((report.nights.len(), report.tonight().date, report.loaded_wita().date_naive()), (7, date, date));
        assert!(report.nights.iter().any(|night| night.gap().is_some_and(|gap| gap != 0)));
        assert!(report.nights.iter().any(|night| night.rooms.is_some() && night.forecast.is_none()));
    }
}
