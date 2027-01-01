//! Dari baris VHP ke agregat harian. Hanya kolom di berkas ini yang dibaca, dan tidak ada nomor reservasi, nomor
//! kamar, atau data tamu yang keluar dari sini. Definisinya sama dengan contracts/sales-production-access.review.sql,
//! supaya hasilnya dapat dibandingkan dengan Supabase.

use super::Account;
use anyhow::{Context, Result, bail, ensure};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const GUARANTEED: i64 = 1;
const IN_HOUSE: i64 = 6;
const CHECK_OUT: i64 = 8;
const CANCELLED: i64 = 9;
/// Disebut di dokumen voucher, tidak di tabel status rsvList.
const DELETED: i64 = 99;

/// Tanggal yang dipakai filter rsvList. Dokumen tidak menyebutnya, jadi dibuktikan dari baris yang datang.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Basis {
    Creation,
    Arrival,
    Stay,
}

impl Basis {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Creation => "tanggal pembuatan reservasi",
            Self::Arrival => "tanggal kedatangan",
            Self::Stay => "tanggal inap",
        }
    }
}

/// Tipe kamar per properti di akun Collective. Respons VHP tidak menyebut properti, dan ketiga daftar ini tidak
/// beririsan. Terbukti dari Supabase: jumlah harian per properti sama untuk 24–30 Desember 2026.
const COLLECTIVE: [(&str, &[&str]); 3] = [
    ("GRÜN Canggu", &["THA", "THB", "THC", "THCP", "THF", "THSP", "HFS", "HFSB", "TS", "TSS", "SNP", "CLV", "FVC"]),
    ("GRÜN Ubud", &["THE", "SE", "SSE"]),
    ("Villa Canggu", &["VBK", "VBTR"]),
];

fn property(account: Account, room_type: &str) -> Option<&'static str> {
    if account == Account::Uluwatu {
        return Some("GRÜN Uluwatu");
    }
    let find = |code: &str| COLLECTIVE.iter().find(|(_, codes)| codes.contains(&code)).map(|(name, _)| *name);
    // inhouseGuestList menambahkan satu huruf jenis tempat tidur, misalnya THAD untuk THA.
    find(room_type).or_else(|| find(room_type.get(..room_type.len().checked_sub(1)?)?))
}

/// Baris per properti. `None` bila ada tipe kamar yang belum dipetakan: properti tidak pernah ditebak.
pub(super) fn split(account: Account, rows: &[Value]) -> Option<BTreeMap<&'static str, Vec<Value>>> {
    let mut found = BTreeMap::<_, Vec<_>>::new();
    for row in rows {
        found.entry(property(account, &label(row, "room-type", ""))?).or_default().push(row.clone());
    }
    Some(found)
}

/// Booking, room nights, revenue.
pub(super) type Totals = [i64; 3];

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
// Tanpa `tag`: serde tidak dapat membaca kembali kunci angka di dalam enum bertag.
#[serde(rename_all = "kebab-case")]
pub(super) enum Figures {
    PickUp {
        totals: Totals,
        channels: BTreeMap<String, Totals>,
        /// Semua status, termasuk yang tidak ikut dihitung, supaya selisih antarsumber dapat dijelaskan.
        statuses: BTreeMap<i64, Totals>,
        room_nights_by_type: BTreeMap<String, i64>,
        complimentary_lines: i64,
        /// Baris yang sama persis dan hanya dihitung sekali.
        duplicates: i64,
        last_modified: Option<NaiveDate>,
        /// Room nights per bulan inap (`YYYY-MM`). Kosong di simpanan yang dibuat sebelum kolom ini ada.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stay_months: Option<BTreeMap<String, i64>>,
    },
    /// Kamar terjual per malam inap, termasuk complimentary.
    OnTheBooks { rooms: i64, rooms_by_type: BTreeMap<String, i64>, duplicates: i64 },
    /// `lodging` adalah biaya kamar menurut VHP. Mata uangnya tidak disebut di respons.
    InHouse { rooms: i64, complimentary_rooms: i64, lodging: i64, rooms_by_type: BTreeMap<String, i64>, duplicates: i64 },
    /// Kunci `by_type` adalah kode `ind`. Arti kodenya tidak ada di dokumen.
    OutOfOrder { rooms: i64, by_type: BTreeMap<String, i64> },
}

impl Figures {
    pub(super) fn is_zero(&self) -> bool {
        match self {
            Self::PickUp { statuses, .. } => statuses.is_empty(),
            Self::OnTheBooks { rooms, .. } | Self::InHouse { rooms, .. } | Self::OutOfOrder { rooms, .. } => *rooms == 0,
        }
    }

    /// Satu baris untuk terminal lokal.
    pub(super) fn line(&self) -> String {
        match self {
            Self::PickUp { totals: [bookings, nights, revenue], channels, statuses, .. } => format!(
                "{bookings} booking, {nights} room nights, revenue {revenue}, {} kanal, {} batal",
                channels.len(), statuses.get(&CANCELLED).map_or(0, |found| found[0])),
            Self::OnTheBooks { rooms, .. } => format!("{rooms} kamar terjual"),
            Self::InHouse { rooms, complimentary_rooms, lodging, .. } => format!("{rooms} kamar in-house ({complimentary_rooms} complimentary), lodging {lodging}"),
            Self::OutOfOrder { rooms, .. } => format!("{rooms} kamar tidak beroperasi"),
        }
    }
}

fn blank(value: &Value) -> bool {
    value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty())
}

/// Angka JSON atau teks. Koma hanya diterima sebagai pemisah ribuan yang letaknya benar.
pub(super) fn number(value: &Value) -> Option<f64> {
    let text = match value {
        Value::Number(number) => return number.as_f64(),
        Value::String(text) => text.trim(),
        _ => return None,
    };
    let whole = text.trim_start_matches('-').split('.').next()?;
    let grouped = whole.contains(',').then(|| whole.split(',').enumerate().all(|(index, part)| if index == 0 { (1..=3).contains(&part.len()) } else { part.len() == 3 }));
    if grouped == Some(false) {
        return None;
    }
    text.replace(',', "").parse().ok().filter(|number: &f64| number.is_finite())
}

pub(super) fn day(value: &Value) -> Option<NaiveDate> {
    value.as_str()?.trim().get(..10)?.parse().ok()
}

/// Kosong memakai nilai bawaan, sama seperti `coalesce` di SQL. Isi yang tidak terbaca menggagalkan seluruh tarikan.
fn amount(row: &Value, name: &str, empty: f64) -> Result<f64> {
    if blank(&row[name]) {
        return Ok(empty);
    }
    number(&row[name]).with_context(|| format!("Kolom {name} berisi angka yang tidak terbaca."))
}

fn whole(row: &Value, name: &str, empty: Option<i64>) -> Result<i64> {
    if let (true, Some(empty)) = (blank(&row[name]), empty) {
        return Ok(empty);
    }
    number(&row[name]).filter(|number| number.fract() == 0.0 && number.abs() < 1e12).map(|number| number as i64)
        .with_context(|| format!("Kolom {name} kosong atau bukan bilangan bulat."))
}

fn date(row: &Value, name: &str) -> Result<NaiveDate> {
    day(&row[name]).with_context(|| format!("Kolom {name} kosong atau bukan tanggal YYYY-MM-DD."))
}

fn label(row: &Value, name: &str, empty: &str) -> String {
    match row[name].as_str().map(str::trim) {
        Some(text) if !text.is_empty() => text.replace(['\r', '\n'], " "),
        _ => empty.to_owned(),
    }
}

/// Satu baris rsvList tanpa kolom pribadi. Nomor reservasi hanya dipakai untuk deduplikasi di memori.
#[derive(Clone, PartialEq)]
pub(super) struct Reservation {
    key: (i64, i64),
    created: NaiveDate,
    arrival: NaiveDate,
    departure: NaiveDate,
    modified: Option<NaiveDate>,
    status: i64,
    rooms: i64,
    nights: i64,
    revenue: i64,
    complimentary: bool,
    channel: String,
    room_type: String,
}

impl Reservation {
    fn read(row: &Value) -> Result<Self> {
        Ok(Self {
            key: (whole(row, "reservation-number", None)?, whole(row, "reservation-line-nr", None)?),
            created: date(row, "creation-date")?,
            arrival: date(row, "arrival-date")?,
            departure: date(row, "departure-date")?,
            modified: day(&row["modified-date"]),
            status: whole(row, "reservation-status", None)?,
            rooms: whole(row, "room-qty", Some(1))?,
            nights: whole(row, "nights", Some(0))?,
            revenue: amount(row, "total-revenue", 0.0)?.round() as i64,
            complimentary: whole(row, "complimentary", Some(0))? != 0,
            channel: label(row, "source-of-business", "Other"),
            room_type: label(row, "room-type", "Belum tercatat"),
        })
    }

    fn matches(&self, basis: Basis, start: NaiveDate, end: NaiveDate) -> bool {
        match basis {
            Basis::Creation => (start..=end).contains(&self.created),
            Basis::Arrival => (start..=end).contains(&self.arrival),
            Basis::Stay => self.arrival <= end && self.departure > start,
        }
    }

    fn sold_on(&self, night: NaiveDate) -> bool {
        matches!(self.status, GUARANTEED | IN_HOUSE | CHECK_OUT) && self.arrival <= night && night < self.departure
    }
}

pub(super) struct Reservations {
    lines: Vec<Reservation>,
    duplicates: BTreeMap<NaiveDate, i64>,
}

impl Reservations {
    /// Baris kembar dihitung sekali. Nomor yang sama dengan isi berbeda tidak dapat dipilih salah satunya.
    pub(super) fn read(rows: &[Value]) -> Result<Self> {
        let mut found: BTreeMap<(i64, i64), Reservation> = BTreeMap::new();
        let mut duplicates = BTreeMap::new();
        for row in rows {
            let line = Reservation::read(row)?;
            match found.get(&line.key) {
                Some(seen) if *seen == line => *duplicates.entry(line.created).or_default() += 1,
                Some(_) => bail!("Satu baris reservasi datang dua kali dengan isi berbeda."),
                None => {
                    found.insert(line.key, line);
                }
            }
        }
        Ok(Self { lines: found.into_values().collect(), duplicates })
    }

    pub(super) fn count(&self, basis: Basis, start: NaiveDate, end: NaiveDate) -> usize {
        self.lines.iter().filter(|line| line.matches(basis, start, end)).count()
    }

    pub(super) fn len(&self) -> usize {
        self.lines.len()
    }

    /// Dasar filter, hanya bila semua baris cocok dengan tepat satu tafsiran. Kedatangan di dalam rentang selalu
    /// juga tanggal inap di dalam rentang, jadi "inap" hanya terbukti bila ada baris yang datang sebelum rentangnya.
    pub(super) fn basis(&self, start: NaiveDate, end: NaiveDate) -> Option<Basis> {
        let all = |basis| !self.lines.is_empty() && self.count(basis, start, end) == self.lines.len();
        match (all(Basis::Creation), all(Basis::Arrival), all(Basis::Stay)) {
            (true, false, false) => Some(Basis::Creation),
            (false, true, _) => Some(Basis::Arrival),
            (false, false, true) => Some(Basis::Stay),
            _ => None,
        }
    }

    pub(super) fn pick_up(&self, date: NaiveDate) -> Figures {
        type Group = (BTreeSet<i64>, i64, i64);
        fn add(group: &mut Group, line: &Reservation) {
            group.0.insert(line.key.0);
            group.1 += line.nights * line.rooms;
            group.2 += line.revenue;
        }
        let totals = |(bookings, nights, revenue): &Group| [bookings.len() as i64, *nights, *revenue];
        let (mut all, mut channels, mut statuses) = (Group::default(), BTreeMap::<String, Group>::new(), BTreeMap::<i64, Group>::new());
        let (mut types, mut months, mut complimentary, mut modified) = (BTreeMap::new(), BTreeMap::new(), 0, None);
        for line in self.lines.iter().filter(|line| line.created == date) {
            add(statuses.entry(line.status).or_default(), line);
            modified = modified.max(line.modified);
            complimentary += i64::from(line.complimentary);
            if line.complimentary || matches!(line.status, CANCELLED | DELETED) {
                continue;
            }
            add(&mut all, line);
            add(channels.entry(line.channel.clone()).or_default(), line);
            *types.entry(line.room_type.clone()).or_default() += line.nights * line.rooms;
            for night in line.arrival.iter_days().take_while(|night| *night < line.departure) {
                *months.entry(night.format("%Y-%m").to_string()).or_default() += line.rooms;
            }
        }
        Figures::PickUp {
            totals: totals(&all),
            channels: channels.iter().map(|(name, group)| (name.clone(), totals(group))).collect(),
            statuses: statuses.iter().map(|(status, group)| (*status, totals(group))).collect(),
            room_nights_by_type: types,
            complimentary_lines: complimentary,
            duplicates: self.duplicates.get(&date).copied().unwrap_or_default(),
            last_modified: modified,
            stay_months: Some(months),
        }
    }

    pub(super) fn on_the_books(&self, night: NaiveDate) -> Figures {
        let mut types = BTreeMap::new();
        for line in self.lines.iter().filter(|line| line.sold_on(night)) {
            *types.entry(line.room_type.clone()).or_default() += line.rooms;
        }
        Figures::OnTheBooks { rooms: types.values().sum(), rooms_by_type: types, duplicates: self.duplicates.values().sum() }
    }
}

/// Kamar in-house per tanggal. Tamu sekamar datang sebagai baris sendiri, jadi kamar dihitung dari nomor yang berbeda.
pub(super) fn in_house(rows: &[Value], start: NaiveDate, end: NaiveDate) -> Result<BTreeMap<NaiveDate, Figures>> {
    #[derive(Default)]
    struct Day {
        rooms: BTreeMap<String, (String, bool)>,
        lodging: f64,
        duplicates: i64,
    }
    let mut days: BTreeMap<_, Day> = start.iter_days().take_while(|date| *date <= end).map(|date| (date, Day::default())).collect();
    let mut seen = BTreeSet::new();
    for row in rows {
        let found = days.get_mut(&date(row, "inhouse-date")?).context("VHP mengirim tanggal in-house di luar rentang yang diminta.")?;
        if !seen.insert(row.to_string()) {
            found.duplicates += 1;
            continue;
        }
        found.lodging += amount(row, "lodging", 0.0)?;
        let room = label(row, "room-number", "");
        ensure!(!room.is_empty(), "Baris in-house tanpa nomor kamar tidak dapat dihitung.");
        // Kamar complimentary hanya bila tidak ada baris berbayar di kamar itu.
        let free = whole(row, "compliment", Some(0))? != 0;
        found.rooms.entry(room).and_modify(|(_, all_free)| *all_free &= free).or_insert((label(row, "room-type", "Belum tercatat"), free));
    }
    Ok(days.into_iter().map(|(date, day)| {
        let mut types = BTreeMap::new();
        for (kind, _) in day.rooms.values() {
            *types.entry(kind.clone()).or_default() += 1;
        }
        (date, Figures::InHouse {
            rooms: day.rooms.len() as i64,
            complimentary_rooms: day.rooms.values().filter(|(_, free)| *free).count() as i64,
            lodging: day.lodging.round() as i64,
            rooms_by_type: types,
            duplicates: day.duplicates,
        })
    }).collect())
}

/// Kamar yang tercatat OOO atau off-market pada tiap tanggal, tanggal akhir ikut dihitung. Laporan ini juga memuat
/// baris `HISTORY`, catatan yang sudah dilepas dengan rencana tanggal akhir lamanya. Hanya baris `ACTIVE` yang dihitung,
/// jadi hasilnya hanya sah untuk malam ini dan sesudahnya.
pub(super) fn out_of_order(rows: &[Value], start: NaiveDate, end: NaiveDate) -> Result<BTreeMap<NaiveDate, Figures>> {
    let mut periods = Vec::new();
    for row in rows {
        let room = label(row, "roomno", "");
        ensure!(!room.is_empty(), "Baris OOO tanpa nomor kamar tidak dapat dihitung.");
        match label(row, "rec-type", "").as_str() {
            "ACTIVE" => {}
            "HISTORY" => continue,
            _ => bail!("Baris OOO dengan rec-type yang belum dikenal tidak dapat dihitung."),
        }
        periods.push((room, whole(row, "ind", Some(0))?, date(row, "from-date")?, date(row, "to-date")?));
    }
    Ok(start.iter_days().take_while(|date| *date <= end).map(|date| {
        let on: Vec<_> = periods.iter().filter(|(_, _, from, to)| (*from..=*to).contains(&date)).collect();
        let mut kinds: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for (room, kind, ..) in &on {
            kinds.entry(kind.to_string()).or_default().insert(room);
        }
        let rooms: BTreeSet<_> = on.iter().map(|(room, ..)| room).collect();
        (date, Figures::OutOfOrder { rooms: rooms.len() as i64, by_type: kinds.into_iter().map(|(kind, rooms)| (kind, rooms.len() as i64)).collect() })
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn d(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn line(number: i64, status: i64, extra: Value) -> Value {
        let mut row = json!({"reservation-number": number, "reservation-line-nr": 1, "creation-date": "2026-12-22", "arrival-date": "2026-12-24",
            "departure-date": "2026-12-26", "modified-date": "", "nights": 2, "room-qty": 1, "reservation-status": status, "complimentary": 0,
            "total-revenue": 1000000.4, "source-of-business": "OTA", "room-type": "DLX", "guest-name": "Nama Tamu"});
        row.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        row
    }

    #[test]
    fn pick_up_follows_the_supabase_definition() {
        let rows = [
            line(1, 1, json!({})),
            line(1, 1, json!({})),
            line(1, 1, json!({"reservation-line-nr": 2, "room-qty": 2, "total-revenue": "2,000,000.00"})),
            line(2, 9, json!({})),
            line(3, 1, json!({"complimentary": 1})),
            line(4, 3, json!({"source-of-business": "", "room-qty": null, "modified-date": "2026-12-23"})),
            line(5, 1, json!({"creation-date": "2026-12-21"})),
        ];
        let found = Reservations::read(&rows).unwrap();
        let figures = found.pick_up(d("2026-12-22"));
        let Figures::PickUp { totals, channels, statuses, duplicates, complimentary_lines, last_modified, stay_months, .. } = &figures else { panic!() };
        assert_eq!(*totals, [2, 8, 4_000_000], "batal dan complimentary tidak ikut, baris kembar sekali");
        assert_eq!(channels, &BTreeMap::from([("OTA".into(), [1, 6, 3_000_000]), ("Other".into(), [1, 2, 1_000_000])]));
        assert_eq!((statuses[&9], *duplicates, *complimentary_lines, *last_modified), ([1, 2, 1_000_000], 1, 1, Some(d("2026-12-23"))));
        assert_eq!(stay_months, &Some(BTreeMap::from([("2026-12".into(), 8)])));
        // Inap yang melewati akhir bulan dibagi menurut malamnya.
        let over = Reservations::read(&[line(9, 1, json!({"arrival-date": "2026-12-30", "departure-date": "2027-01-02", "nights": 3}))]).unwrap().pick_up(d("2026-12-22"));
        let Figures::PickUp { stay_months: Some(months), .. } = over else { panic!() };
        assert_eq!(months, BTreeMap::from([("2026-12".into(), 2), ("2027-01".into(), 1)]));
        let text = serde_json::to_string(&figures).unwrap();
        assert!(!text.contains("Nama"));
        assert_eq!(serde_json::from_str::<Figures>(&text).unwrap(), figures, "simpanan terbaca kembali utuh");
        assert!(Reservations::read(&[line(1, 1, json!({})), line(1, 9, json!({}))]).is_err(), "nomor sama, isi berbeda");
        for bad in [json!({"nights": "dua"}), json!({"creation-date": "22/12/2026"}), json!({"reservation-status": null}), json!({"total-revenue": "1.000.000"})] {
            assert!(Reservations::read(&[line(1, 1, bad.clone())]).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_filter_basis_needs_proof() {
        let basis = |rows: &[Value], start: &str, end: &str| Reservations::read(rows).unwrap().basis(d(start), d(end));
        let two = [line(1, 1, json!({})), line(2, 1, json!({"arrival-date": "2026-12-25"}))];
        assert_eq!(basis(&two, "2026-12-22", "2026-12-22"), Some(Basis::Creation));
        assert_eq!(basis(&two, "2026-12-24", "2026-12-25"), Some(Basis::Arrival));
        assert_eq!(basis(&two, "2026-12-25", "2026-12-25"), Some(Basis::Stay));
        assert_eq!(basis(&two, "2026-12-22", "2026-12-25"), None, "dua tafsiran cocok");
        assert_eq!(basis(&two, "2026-12-30", "2026-12-30"), None);
        assert_eq!(basis(&[], "2026-12-22", "2026-12-22"), None, "tanpa baris tidak ada bukti");
    }

    #[test]
    fn nights_count_rooms_not_guests() {
        let found = Reservations::read(&[
            line(1, 1, json!({"room-qty": 2})), line(2, 8, json!({"complimentary": 1})), line(3, 3, json!({})), line(4, 11, json!({})), line(5, 9, json!({})),
        ]).unwrap();
        for (night, rooms) in [("2026-12-23", 0), ("2026-12-24", 3), ("2026-12-25", 3), ("2026-12-26", 0)] {
            assert!(matches!(found.on_the_books(d(night)), Figures::OnTheBooks { rooms: found, .. } if found == rooms), "{night}");
        }
        let guest = |room: &str, name: &str, lodging: &str, free: &str| json!({"inhouse-date": "2026-12-24", "room-number": room, "room-type": "DLX",
            "lodging": lodging, "compliment": free, "last-name": name});
        let rows = [guest("101", "A", "1,500,000.00", "0"), guest("101", "B", "0.00", "1"), guest("101", "A", "1,500,000.00", "0"), guest("102", "C", "0", "1")];
        let days = in_house(&rows, d("2026-12-24"), d("2026-12-25")).unwrap();
        assert!(matches!(days[&d("2026-12-24")], Figures::InHouse { rooms: 2, complimentary_rooms: 1, lodging: 1_500_000, duplicates: 1, .. }));
        assert!(days[&d("2026-12-25")].is_zero());
        assert!(in_house(&rows, d("2026-12-25"), d("2026-12-25")).is_err(), "tanggal di luar rentang");
    }

    #[test]
    fn a_room_out_of_order_twice_counts_once() {
        let period = |room: &str, ind: i64, from: &str, to: &str| json!({"rec-type": "ACTIVE", "roomno": room, "ind": ind, "from-date": from, "to-date": to, "reason": "x"});
        let mut released = period("103", 0, "2026-12-01", "2027-12-31");
        released["rec-type"] = json!("HISTORY");
        let rows = [released.clone(), period("101", 1, "2026-12-20", "2026-12-24"), period("101", 2, "2026-12-24", "2026-12-25"), period("102", 1, "2026-12-01", "2026-12-02")];
        let days = out_of_order(&rows, d("2026-12-24"), d("2026-12-26")).unwrap();
        assert_eq!(days[&d("2026-12-24")], Figures::OutOfOrder { rooms: 1, by_type: BTreeMap::from([("1".into(), 1), ("2".into(), 1)]) });
        assert!(days[&d("2026-12-26")].is_zero());
        released["rec-type"] = json!("LAIN");
        assert!(out_of_order(&[released], d("2026-12-24"), d("2026-12-24")).is_err());
    }

    #[test]
    fn collective_rows_are_split_by_known_room_types_only() {
        let row = |kind: &str| json!({"room-type": kind});
        let found = split(Account::Collective, &[row("THA"), row("THAD"), row("THCP"), row("SSED"), row("VBK")]).unwrap();
        assert_eq!(found.iter().map(|(name, rows)| (*name, rows.len())).collect::<Vec<_>>(), [("GRÜN Canggu", 3), ("GRÜN Ubud", 1), ("Villa Canggu", 1)]);
        for unknown in ["BARU", "", "É"] {
            assert!(split(Account::Collective, &[row("THA"), row(unknown)]).is_none(), "{unknown}");
        }
        assert_eq!(split(Account::Uluwatu, &[row("BARU")]).unwrap()["GRÜN Uluwatu"].len(), 1);
        let codes: Vec<_> = COLLECTIVE.iter().flat_map(|(_, codes)| *codes).collect();
        assert_eq!(codes.iter().collect::<BTreeSet<_>>().len(), codes.len(), "satu tipe hanya di satu properti");
    }

    #[test]
    fn numbers_reject_ambiguous_separators() {
        for (text, expected) in [("1,234,567.89", Some(1234567.89)), ("-1,000", Some(-1000.0)), ("12", Some(12.0)), ("12,5", None), ("1.234.567", None), ("", None), ("NaN", None)] {
            assert_eq!(number(&json!(text)), expected, "{text}");
        }
    }
}
