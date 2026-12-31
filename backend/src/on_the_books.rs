//! On the books: kamar terjual per tanggal inap, menurut acuan "Yielding & Sales".
//! Definisinya kedatangan ≤ malam < keberangkatan, status in-house atau dijamin, termasuk
//! complimentary. Reservasi tentative dan batal tidak dihitung.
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
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    path::Path,
};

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

/// Daily Forecast of Room Occupancy yang dicatat dari browser VHP, satu properti dan satu susunan
/// filter per berkas. Hanya menjadi pembanding, tidak pernah mengisi angka On the books.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Forecast {
    property: String,
    pub(crate) read_on: NaiveDate,
    filters: Filters,
    nights: Vec<ForecastNight>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filters {
    simulate_guaranteed_as_in_house: bool,
    exclude_in_house: bool,
    show_occupied_include_tentative: bool,
    /// Hanya mengubah kolom kamar tersedia, bukan kamar terisi.
    #[serde(rename = "show_available_less_out_of_order")]
    _show_available_less_out_of_order: bool,
}

/// Kamar aktif masih memuat OOO. Tidak satu pun kolom ini kapasitas jual yang disahkan.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ForecastNight {
    pub(crate) stay_date: NaiveDate,
    pub(crate) active: u32,
    /// Kamar in-house atau dijamin, definisi yang sama dengan `rooms`.
    pub(crate) occupied: u32,
    pub(crate) out_of_order: u32,
    pub(crate) available: i64,
    pub(crate) available_after_out_of_order: i64,
}

impl Forecast {
    /// Menolak catatan yang definisinya berbeda dari On the books atau yang angkanya tidak cocok sendiri.
    fn checked(self) -> Result<Self> {
        ensure!(
            self.filters.simulate_guaranteed_as_in_house
                && !self.filters.exclude_in_house
                && !self.filters.show_occupied_include_tentative,
            "Filter forecast VHP tidak menghitung kamar in-house dan dijamin saja."
        );
        let mut dates = BTreeSet::new();
        for night in &self.nights {
            ensure!(dates.insert(night.stay_date), "Tanggal inap ganda di forecast VHP.");
            ensure!(
                night.available == i64::from(night.active) - i64::from(night.occupied)
                    && night.available_after_out_of_order == night.available - i64::from(night.out_of_order),
                "Kolom forecast VHP untuk {} tidak cocok.",
                night.stay_date
            );
        }
        Ok(self)
    }

    pub(crate) fn load(path: &Path) -> Result<Self> {
        let file = File::open(path).context("Catatan forecast VHP tidak dapat dibuka.")?;
        serde_json::from_reader::<_, Self>(file).context("Bentuk catatan forecast VHP salah.")?.checked()
    }

    /// Malam sejak `start` untuk satu properti, menurut tanggal. Kosong bila catatannya milik properti lain.
    pub(crate) fn since(&self, property: Property, start: NaiveDate) -> Vec<&ForecastNight> {
        let mut found: Vec<_> = self.nights.iter().filter(|night| self.property == property.label() && night.stay_date >= start).collect();
        found.sort_by_key(|night| night.stay_date);
        found
    }

    pub(crate) fn night(&self, property: Property, date: NaiveDate) -> Option<&ForecastNight> {
        self.nights.iter().find(|night| self.property == property.label() && night.stay_date == date)
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Night {
    pub(crate) date: NaiveDate,
    /// `None` berarti belum tersedia, bukan nol.
    pub(crate) rooms: Option<u32>,
    /// Kamar in-house atau dijamin di forecast VHP untuk properti dan tanggal inap yang sama.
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
    fn map(property: Property, range: DateRange, rows: Vec<Row>, forecast: &Forecast) -> Result<Self> {
        let mut found = BTreeMap::new();
        for row in rows {
            ensure!(
                row.property == property.label() && range.start <= row.stay_date && row.stay_date <= range.end,
                "Baris On the books di luar cakupan yang diminta."
            );
            ensure!(found.insert(row.stay_date, row).is_none(), "Tanggal inap ganda di On the books.");
        }
        let loaded = found.values().map(|row| row.last_loaded_at).min().context("On the books kosong.")?;
        let nights: Vec<_> = range
            .dates()
            .map(|date| Night {
                date,
                rooms: found.get(&date).and_then(|row| row.rooms),
                forecast: forecast.night(property, date).map(|night| night.occupied),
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
            vhp_forecast: Forecast,
        }
        let mut fixture: Fixture = serde_json::from_str(include_str!("../fixtures/on-the-books.json"))?;
        ensure!(fixture.source == "Fixture sintetis", "Fixture On the books harus berlabel sintetis.");
        let shift = date - fixture.first_night;
        for row in &mut fixture.rows {
            row.stay_date += shift;
            row.last_loaded_at += shift;
        }
        for night in &mut fixture.vhp_forecast.nights {
            night.stay_date += shift;
        }
        let range = DateRange { start: date, end: date + Days::new(6) };
        Self::map(Property::Uluwatu, range, fixture.rows, &fixture.vhp_forecast.checked()?)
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

    /// Angka contoh: 50 kamar aktif dan 6 OOO.
    fn forecast(property: &str, nights: &[(&str, u32)]) -> Value {
        let nights: Vec<_> = nights.iter().map(|&(date, occupied)| json!({"stay_date": date, "active": 50, "occupied": occupied,
            "out_of_order": 6, "available": 50 - i64::from(occupied), "available_after_out_of_order": 44 - i64::from(occupied)})).collect();
        json!({"property": property, "read_on": "2026-12-30", "nights": nights, "filters": {
            "simulate_guaranteed_as_in_house": true, "exclude_in_house": false,
            "show_occupied_include_tentative": false, "show_available_less_out_of_order": true}})
    }

    fn check(forecast: &Value) -> Result<Forecast> {
        serde_json::from_value::<Forecast>(forecast.clone())?.checked()
    }

    fn map(rows: Value, forecast: Value) -> Result<OnTheBooks> {
        let range = DateRange { start: "2026-12-30".parse()?, end: "2027-01-01".parse()? };
        OnTheBooks::map(Property::Uluwatu, range, serde_json::from_value(rows)?, &check(&forecast)?)
    }

    #[test]
    fn compares_only_the_same_property_and_stay_date() {
        let rows = json!([row("GRÜN Uluwatu", "2026-12-30", json!(42)), row("GRÜN Uluwatu", "2026-12-31", json!(0))]);
        let report = map(rows.clone(), forecast("GRÜN Uluwatu", &[("2026-12-30", 45)])).unwrap();
        let seen: Vec<_> = report.nights.iter().map(|night| (night.rooms, night.forecast, night.gap())).collect();
        // Nol yang tercatat berbeda dari malam tanpa baris.
        assert_eq!(seen, [(Some(42), Some(45), Some(-3)), (Some(0), None, None), (None, None, None)]);
        assert!(!report.complete, "satu malam belum tersedia");
        let other = map(rows, forecast("GRÜN Canggu", &[("2026-12-30", 45)])).unwrap();
        assert_eq!(other.tonight().gap(), None, "properti lain tidak dibandingkan");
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
            assert!(map(rows.clone(), forecast("GRÜN Uluwatu", &[])).is_err(), "{rows}");
        }
    }

    #[test]
    fn forecast_needs_the_same_definition_and_consistent_columns() {
        let good = forecast("GRÜN Uluwatu", &[("2026-12-30", 45)]);
        let night = check(&good).unwrap().night(Property::Uluwatu, "2026-12-30".parse().unwrap()).cloned().unwrap();
        assert_eq!((night.available, night.available_after_out_of_order), (5, -1), "kamar aktif masih memuat OOO");
        assert!(check(&good).unwrap().night(Property::Uluwatu, "2026-12-31".parse().unwrap()).is_none());

        for (path, value) in [
            ("/filters/simulate_guaranteed_as_in_house", json!(false)),
            ("/filters/exclude_in_house", json!(true)),
            ("/filters/show_occupied_include_tentative", json!(true)),
            ("/nights/0/available", json!(4)),
            ("/nights/0/available_after_out_of_order", json!(5)),
            ("/property", Value::Null),
            ("/filters", json!({})),
        ] {
            let mut bad = good.clone();
            *bad.pointer_mut(path).unwrap() = value;
            assert!(check(&bad).is_err(), "{path}");
        }
        assert!(check(&forecast("GRÜN Uluwatu", &[("2026-12-30", 45), ("2026-12-30", 44)])).is_err());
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
