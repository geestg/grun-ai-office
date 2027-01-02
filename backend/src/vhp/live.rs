//! Pembaca simpanan agregat untuk agen, Reporting Desk, dan halaman Koordinator. Tidak pernah mengirim request ke VHP,
//! tidak membaca kredensial, dan tidak menulis apa pun. Yang menarik data tetap hanya `scripts/vhp.py`.

use super::{Account, DATA_DIR, Endpoint, aggregate::Figures, pull::{self, Stored}};
use crate::{briefing::{Notice, day, rupiah}, sales_scope::{DateRange, Property}, supabase_sales::Produced};
use anyhow::{Result, ensure};
use chrono::{DateTime, FixedOffset, NaiveDate};
use std::{collections::BTreeMap, env, fs, path::PathBuf};

pub(crate) struct Direct {
    data: PathBuf,
}

/// Satu malam inap yang sudah lewat, dari daftar tamu in-house. Kamar dihitung sekali walau tamunya beberapa.
pub(crate) struct Night {
    pub(crate) date: NaiveDate,
    pub(crate) rooms: u64,
    pub(crate) complimentary: u64,
    pub(crate) checked_at: DateTime<FixedOffset>,
}

/// Kamar yang tidak dapat dijual pada satu malam, hari ini ke depan.
pub(crate) struct Closed {
    pub(crate) date: NaiveDate,
    pub(crate) rooms: i64,
    pub(crate) kinds: BTreeMap<String, i64>,
    pub(crate) checked_at: DateTime<FixedOffset>,
}

fn account(property: Property) -> Account {
    if property == Property::Uluwatu { Account::Uluwatu } else { Account::Collective }
}

impl Direct {
    pub(crate) fn from_env() -> Result<Option<Self>> {
        let Some(data) = env::var_os(DATA_DIR).filter(|path| !path.is_empty()).map(PathBuf::from) else { return Ok(None) };
        ensure!(data.is_absolute(), "{DATA_DIR} harus jalur absolut.");
        Ok(Some(Self { data }))
    }

    /// Angka satu properti. Simpanan yang rusak dicatat dan diperlakukan sebagai belum tersedia, bukan nol.
    fn day(&self, property: Property, endpoint: Endpoint, date: NaiveDate) -> Option<(Stored, Option<Figures>)> {
        let mut stored = pull::stored(&self.data, account(property), endpoint, date).inspect_err(|error| eprintln!("{error:#}")).ok()??;
        if stored.synthetic != crate::hermes::fixture_enabled() || stored.properties.is_empty() && !stored.figures.is_zero() {
            return None;
        }
        let figures = stored.properties.remove(property.label());
        Some((stored, figures))
    }

    fn pick_up(&self, property: Property, date: NaiveDate) -> Option<Produced> {
        let (stored, figures) = self.day(property, Endpoint::Reservations, date)?;
        let positive = |totals: [i64; 3]| -> Option<[u64; 3]> { Some([totals[0].try_into().ok()?, totals[1].try_into().ok()?, totals[2].try_into().ok()?]) };
        let (metrics, channels) = match figures {
            // Akunnya terbaca, dan properti ini memang tidak punya booking pada tanggal itu.
            None => ([0; 3], Vec::new()),
            Some(Figures::PickUp { totals, channels, .. }) => (
                positive(totals)?,
                channels.into_iter().map(|(name, totals)| Some((Some(name), positive(totals)?))).collect::<Option<_>>()?,
            ),
            Some(_) => return None,
        };
        Some(Produced { metrics, loaded: stored.checked_at, complete: stored.complete, channels: Some(channels), channels_failed: false })
    }

    /// Pick Up per tanggal booking di dalam `window`. `None` bila tidak satu pun tanggal `range` pernah ditarik.
    pub(crate) fn produced(&self, property: Property, range: DateRange, window: DateRange) -> Option<BTreeMap<NaiveDate, Produced>> {
        let days: BTreeMap<_, _> = window.dates().filter_map(|date| Some((date, self.pick_up(property, date)?))).collect();
        range.dates().any(|date| days.contains_key(&date)).then_some(days)
    }

    /// Room nights yang dibooking selama `range`, per bulan inap. `None` bila satu tanggalnya belum lengkap atau simpanannya
    /// belum memuat bulan inap: jumlah sebagian akan terbaca sebagai pickup yang lambat.
    pub(crate) fn booked_for(&self, property: Property, range: DateRange) -> Option<BTreeMap<String, i64>> {
        let mut found = BTreeMap::new();
        for date in range.dates() {
            let (stored, figures) = self.day(property, Endpoint::Reservations, date)?;
            match figures {
                _ if !stored.complete => return None,
                None => {}
                Some(Figures::PickUp { stay_months: Some(months), .. }) => months.into_iter().for_each(|(month, nights)| *found.entry(month).or_default() += nights),
                Some(_) => return None,
            }
        }
        Some(found)
    }

    pub(crate) fn nights(&self, property: Property, range: DateRange) -> Vec<Night> {
        range.dates().filter_map(|date| {
            let (stored, figures) = self.day(property, Endpoint::Inhouse, date)?;
            let (rooms, complimentary) = match figures {
                None => (0, 0),
                Some(Figures::InHouse { rooms, complimentary_rooms, .. }) => (rooms, complimentary_rooms),
                Some(_) => return None,
            };
            // Malam yang masih berjalan belum selesai check-in.
            stored.complete.then_some(Night { date, rooms: rooms.try_into().ok()?, complimentary: complimentary.try_into().ok()?, checked_at: stored.checked_at })
        }).collect()
    }

    /// Out of order satu akun mulai `from`. Akun Collective tidak dapat dipisah per properti, jadi angkanya satu akun.
    pub(crate) fn closed(&self, uluwatu: bool, from: NaiveDate) -> Vec<Closed> {
        let account = if uluwatu { Account::Uluwatu } else { Account::Collective };
        let mut dates: Vec<_> = self.dates(account, Endpoint::OutOfOrder).into_iter().filter(|date| *date >= from).collect();
        dates.sort_unstable();
        dates.into_iter().filter_map(|date| {
            let stored = pull::stored(&self.data, account, Endpoint::OutOfOrder, date).inspect_err(|error| eprintln!("{error:#}")).ok()??;
            let Figures::OutOfOrder { rooms, by_type } = stored.figures else { return None };
            (stored.synthetic == crate::hermes::fixture_enabled()).then_some(Closed { date, rooms, kinds: by_type, checked_at: stored.checked_at })
        }).collect()
    }

    fn dates(&self, account: Account, endpoint: Endpoint) -> Vec<NaiveDate> {
        let folder = self.data.join(account.id()).join(endpoint.id());
        fs::read_dir(folder).into_iter().flatten()
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.strip_suffix(".json")?.parse().ok()).collect()
    }

    /// Tanggal booking terakhir yang pernah ditarik.
    pub(crate) fn newest(&self) -> Option<NaiveDate> {
        Account::ALL.into_iter().flat_map(|account| self.dates(account, Endpoint::Reservations)).max()
    }

    /// Tanggal booking terakhir satu properti yang ditarik setelah harinya selesai.
    pub(crate) fn newest_complete(&self, property: Property) -> Option<NaiveDate> {
        let mut dates: Vec<_> = Account::ALL.into_iter().flat_map(|account| self.dates(account, Endpoint::Reservations)).collect();
        dates.sort_unstable_by(|a, b| b.cmp(a));
        dates.dedup();
        dates.into_iter().find(|date| self.pick_up(property, *date).is_some_and(|day| day.complete))
    }

    /// Perubahan angka di antara dua pembacaan nyata. Pembacaan pertama bukan perubahan.
    pub(crate) fn notices(&self) -> Vec<Notice> {
        let mut found = Vec::new();
        for account in Account::ALL {
            for date in self.dates(account, Endpoint::Reservations) {
                let Ok(Some(stored)) = pull::stored(&self.data, account, Endpoint::Reservations, date) else { continue };
                let Some(change) = stored.changed.filter(|_| stored.synthetic == crate::hermes::fixture_enabled()) else { continue };
                for (property, [old, new]) in change.totals {
                    let shown = |label: &str, index: usize, format: fn(f64) -> String| {
                        (old[index] != new[index]).then(|| format!("{label} {} menjadi {}", format(old[index] as f64), format(new[index] as f64)))
                    };
                    let parts: Vec<_> = [shown("booking", 0, crate::briefing::number), shown("room nights", 1, crate::briefing::number), shown("revenue", 2, rupiah)].into_iter().flatten().collect();
                    found.push(Notice {
                        id: format!("vhp-langsung:{}:{date}:{}", property.to_lowercase().replace(' ', "-"), change.at.timestamp()),
                        priority: "rendah",
                        at: change.at,
                        agent: "revenue-yield",
                        title: format!("Pick Up {} berubah", property.trim_start_matches("GRÜN ")),
                        text: format!("Tanggal booking {}: {}. Dibaca langsung dari VHP.", day(date), parts.join(", ")),
                        link: "ruang-koordinator/fungsi/sales-pick-up".into(),
                    });
                }
            }
        }
        found
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// Simpanan seperti yang ditulis `pull`, dengan angka buatan. `day` berisi booking, room nights, dan revenue per properti.
    pub(crate) fn store(folder: &std::path::Path, account: &str, date: &str, day: &[(&str, [i64; 3])], complete: bool, extra: Value) {
        let figures = |totals: [i64; 3]| json!({"pick-up": {"totals": totals, "channels": {"OTA": totals}, "statuses": {"1": totals},
            "room_nights_by_type": {}, "complimentary_lines": 0, "duplicates": 0, "last_modified": null}});
        let sum = day.iter().fold([0; 3], |sum, (_, found)| std::array::from_fn(|at| sum[at] + found[at]));
        let mut stored = json!({"version": 1, "loaded_at": "2026-12-31T12:00:00+08:00", "checked_at": "2026-12-31T12:30:00+08:00", "failed_at": null,
            "complete": complete, "synthetic": false, "figures": figures(sum),
            "properties": day.iter().map(|(name, totals)| (name.to_string(), figures(*totals))).collect::<BTreeMap<_, _>>()});
        stored.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        write(folder, account, "rsvList", date, &stored);
    }

    pub(crate) fn night(folder: &std::path::Path, date: &str, rooms: i64, complete: bool) {
        let house = json!({"in-house": {"rooms": rooms, "complimentary_rooms": 2, "lodging": 1, "rooms_by_type": {}, "duplicates": 0}});
        write(folder, "uluwatu", "inhouseGuestList", date, &json!({"version": 1, "loaded_at": "2026-12-31T12:00:00+08:00", "checked_at": "2026-12-31T12:30:00+08:00",
            "failed_at": null, "complete": complete, "synthetic": false, "figures": house, "properties": {"GRÜN Uluwatu": house}}));
    }

    pub(crate) fn closed(folder: &std::path::Path, account: &str, date: &str, rooms: i64) {
        write(folder, account, "historyOOO", date, &json!({"version": 1, "loaded_at": "2026-12-31T12:00:00+08:00", "checked_at": "2026-12-31T12:30:00+08:00",
            "failed_at": null, "complete": false, "synthetic": false, "figures": {"out-of-order": {"rooms": rooms, "by_type": {"DLX": rooms}}}}));
    }

    fn write(folder: &std::path::Path, account: &str, endpoint: &str, date: &str, stored: &Value) {
        let folder = folder.join(account).join(endpoint);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("{date}.json")), stored.to_string()).unwrap();
    }

    pub(crate) fn direct(folder: &std::path::Path) -> Direct {
        Direct { data: folder.into() }
    }

    fn range(start: &str, end: &str) -> DateRange {
        DateRange { start: start.parse().unwrap(), end: end.parse().unwrap() }
    }

    #[test]
    fn stay_months_are_summed_only_when_every_day_has_them() {
        let folder = tempfile::tempdir().unwrap();
        let day = |date: &str, months: Value, complete: bool| {
            let figures = json!({"pick-up": {"totals": [1, 2, 3], "channels": {}, "statuses": {"1": [1, 2, 3]}, "room_nights_by_type": {}, "complimentary_lines": 0, "duplicates": 0, "last_modified": null, "stay_months": months}});
            store(folder.path(), "uluwatu", date, &[("GRÜN Uluwatu", [1, 2, 3])], complete, json!({"figures": figures, "properties": {"GRÜN Uluwatu": figures}}));
        };
        day("2026-12-29", json!({"2026-12": 2, "2027-01": 1}), true);
        day("2026-12-30", json!({"2027-01": 4}), true);
        day("2026-12-31", Value::Null, true);
        day("2027-01-01", json!({"2027-01": 9}), false);
        let read = |start, end| direct(folder.path()).booked_for(Property::Uluwatu, range(start, end));
        assert_eq!(read("2026-12-29", "2026-12-30"), Some(BTreeMap::from([("2026-12".into(), 2), ("2027-01".into(), 5)])));
        assert_eq!(read("2026-12-30", "2026-12-31"), None, "simpanan lama belum memuat bulan inap");
        assert_eq!(read("2027-01-01", "2027-01-01"), None, "hari yang masih berjalan");
        assert_eq!(read("2026-12-28", "2026-12-29"), None, "tanggal yang belum ditarik");
    }

    #[test]
    fn missing_zero_and_unsplit_days_stay_apart() {
        let folder = tempfile::tempdir().unwrap();
        let day = |date: &str| range(date, date);
        store(folder.path(), "collective", "2026-12-29", &[("GRÜN Canggu", [5, 8, 900])], true, json!({}));
        store(folder.path(), "collective", "2026-12-30", &[("GRÜN Canggu", [2, 2, 200])], true, json!({"properties": {}}));
        store(folder.path(), "collective", "2026-12-28", &[("GRÜN Canggu", [2, 2, 200])], true, json!({"synthetic": true}));
        let found = direct(folder.path());
        let read = |property, date: &str| found.produced(property, day(date), day(date)).and_then(|mut days| days.remove(&date.parse().unwrap()));
        assert_eq!(read(Property::Canggu, "2026-12-29").unwrap().metrics, [5, 8, 900]);
        let ubud = read(Property::Ubud, "2026-12-29").unwrap();
        assert_eq!((ubud.metrics, ubud.channels), ([0; 3], Some(vec![])), "akunnya terbaca, Ubud memang kosong");
        for (property, date, why) in [
            (Property::Canggu, "2026-12-30", "properti tidak dapat dipastikan"), (Property::Canggu, "2026-12-28", "sintetis"),
            (Property::Canggu, "2026-12-27", "belum ditarik"), (Property::Uluwatu, "2026-12-29", "akun lain"),
        ] {
            assert!(read(property, date).is_none(), "{why}");
        }
        assert_eq!(found.produced(Property::Canggu, range("2026-12-27", "2026-12-29"), range("2026-12-20", "2026-12-30")).unwrap().len(), 1);
        fs::write(folder.path().join("collective/rsvList/2026-12-29.json"), "{").unwrap();
        assert!(read(Property::Canggu, "2026-12-29").is_none(), "simpanan rusak bukan nol");
    }

    #[test]
    fn a_night_counts_only_after_it_has_passed() {
        let folder = tempfile::tempdir().unwrap();
        night(folder.path(), "2026-12-29", 12, true);
        night(folder.path(), "2026-12-30", 15, false);
        let nights = direct(folder.path()).nights(Property::Uluwatu, range("2026-12-28", "2026-12-30"));
        assert_eq!(nights.iter().map(|night| (night.date.to_string(), night.rooms, night.complimentary)).collect::<Vec<_>>(), [("2026-12-29".into(), 12, 2)]);
    }

    #[test]
    fn a_notice_names_what_changed_and_keeps_its_key() {
        let folder = tempfile::tempdir().unwrap();
        store(folder.path(), "uluwatu", "2026-12-29", &[("GRÜN Uluwatu", [1, 2, 300])], true, json!({}));
        assert!(direct(folder.path()).notices().is_empty(), "pembacaan pertama bukan perubahan");
        store(folder.path(), "uluwatu", "2026-12-31", &[("GRÜN Uluwatu", [3, 7, 9000])], false,
            json!({"changed": {"at": "2026-12-31T12:30:00+08:00", "totals": {"GRÜN Uluwatu": [[3, 4, 5000], [3, 7, 9000]]}}}));
        let notices = direct(folder.path()).notices();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].text, "Tanggal booking 31 Desember 2026: room nights 4 menjadi 7, revenue Rp5.000 menjadi Rp9.000. Dibaca langsung dari VHP.");
        assert_eq!(notices[0].id, direct(folder.path()).notices()[0].id);
        assert_eq!(direct(folder.path()).newest(), Some("2026-12-31".parse().unwrap()));
    }
}
