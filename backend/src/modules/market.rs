//! Posisi kita di pasar: harga terhadap hotel pembanding, dan peringkat di hasil pencarian OTA. Keduanya menunggu sumber:
//! daftar pembanding disahkan Revenue (P5), dan peringkat dari metode yang diizinkan (P6). Barisnya wajib
//! mengikuti `contracts/compset-prices-v1.schema.json` dan `contracts/ota-rank-v1.schema.json`.

use crate::{
    briefing::day,
    consent::Source,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, hidden as unseen, shown},
    sales_scope::{DateRange, Property},
};
use anyhow::{Result, ensure};
use chrono::{DateTime, Datelike, Days, FixedOffset, NaiveDate};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Median pembanding tidak dihitung bila kurang dari tiga hotel menampilkan harga.
const ENOUGH: usize = 3;
/// Harga pembanding dibaca 30 malam ke depan, supaya kuotanya tetap kecil.
const NIGHTS: u64 = 30;
/// Malam ramai: sedikitnya separuh pembanding habis terjual atau menaikkan harga 10% atau lebih.
const BUSY: f64 = 50.0;
const RISE: f64 = 10.0;
const OTAS: [&str; 4] = ["Booking.com", "Traveloka", "Trip.com", "Expedia"];
/// Korelasi diskon dan posisi perlu sedikitnya delapan pasangan per OTA.
const PAIRS: usize = 8;

pub(super) fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    match values.len() {
        0 => None,
        count if count % 2 == 1 => Some(values[middle]),
        _ => Some((values[middle - 1] + values[middle]) / 2.0),
    }
}

fn say(value: impl Into<Value>, unit: Unit) -> String {
    shown(&value.into(), unit).unwrap_or_default()
}

// ---------- harga pembanding ----------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Price {
    property: String,
    stay_date: NaiveDate,
    /// Kosong berarti harga kita sendiri.
    hotel: Option<String>,
    price_idr: Option<u64>,
    previous_price_idr: Option<u64>,
    read_at: DateTime<FixedOffset>,
}

pub(super) struct Compset {
    source: String,
    rows: Vec<Price>,
}

struct Night {
    date: NaiveDate,
    own: Option<u64>,
    median: Option<f64>,
    /// Persen pembanding yang habis terjual atau menaikkan harga.
    demand: Option<f64>,
}

impl Night {
    /// Harga kita terhadap median pembanding, dalam persen selisih.
    fn gap(&self) -> Option<f64> {
        self.own.zip(self.median).map(|(own, median)| (own as f64 / median - 1.0) * 100.0)
    }

    fn busy(&self) -> bool {
        self.demand.is_some_and(|share| share >= BUSY)
    }
}

fn prices(text: &str) -> Result<Vec<Price>> {
    let rows: Vec<Price> = serde_json::from_str(text)?;
    let (mut seen, mut hotels) = (BTreeSet::new(), BTreeMap::<&str, BTreeSet<&str>>::new());
    for row in &rows {
        ensure!(Property::ALL.iter().any(|property| property.label() == row.property), "Properti pada harga pembanding tidak dikenal.");
        ensure!(seen.insert((&row.property, row.stay_date, &row.hotel)), "Harga pembanding memuat baris ganda.");
        ensure!(row.price_idr != Some(0) && row.previous_price_idr != Some(0), "Harga pembanding tidak boleh nol.");
        if let Some(hotel) = &row.hotel {
            hotels.entry(&row.property).or_default().insert(hotel);
        }
    }
    ensure!(!hotels.is_empty() && hotels.values().all(|known| (4..=6).contains(&known.len())), "Setiap properti memerlukan empat sampai enam hotel pembanding.");
    Ok(rows)
}

#[derive(Deserialize)]
struct Fixture {
    source: String,
    compset: Vec<Pool>,
    ranks: Vec<Ladder>,
}

#[derive(Deserialize)]
struct Pool {
    property: String,
    own: Vec<u64>,
    hotels: Vec<Rival>,
}

#[derive(Deserialize)]
struct Rival {
    hotel: String,
    /// Harga sebelumnya dan sekarang per malam.
    nights: Vec<[Option<u64>; 2]>,
}

#[derive(Deserialize)]
struct Ladder {
    property: String,
    ota: String,
    sort: String,
    before: Vec<(String, Option<u32>, f64)>,
    now: Vec<(String, Option<u32>, f64)>,
}

fn sample() -> Result<Fixture> {
    let found: Fixture = serde_json::from_str(include_str!("../../fixtures/market.json"))?;
    ensure!(found.source == "Fixture sintetis", "Fixture pasar harus berlabel sintetis.");
    Ok(found)
}

fn read_at(today: NaiveDate) -> String {
    format!("{today}T07:00:00+08:00")
}

impl Compset {
    pub(super) fn fixture(today: NaiveDate) -> Result<Self> {
        let found = sample()?;
        let mut rows = Vec::new();
        for pool in &found.compset {
            let mut add = |at: usize, hotel: Option<&str>, before: Option<u64>, now: Option<u64>| rows.push(json!({
                "property": pool.property, "stay_date": today + Days::new(at as u64), "hotel": hotel, "price_idr": now, "previous_price_idr": before, "read_at": read_at(today),
            }));
            pool.own.iter().enumerate().for_each(|(at, price)| add(at, None, Some(*price), Some(*price)));
            for rival in &pool.hotels {
                rival.nights.iter().enumerate().for_each(|(at, [before, now])| add(at, Some(&rival.hotel), *before, *now));
            }
        }
        Ok(Self { source: found.source, rows: prices(&json!(rows).to_string())? })
    }

    fn night(&self, property: Property, date: NaiveDate) -> Night {
        let rows: Vec<_> = self.rows.iter().filter(|row| row.property == property.label() && row.stay_date == date).collect();
        let rivals: Vec<_> = rows.iter().filter(|row| row.hotel.is_some()).collect();
        let open: Vec<f64> = rivals.iter().filter_map(|row| row.price_idr).map(|price| price as f64).collect();
        let moved = rivals.iter().filter(|row| match (row.price_idr, row.previous_price_idr) {
            (None, _) => true,
            (Some(now), Some(before)) => (now as f64 / before as f64 - 1.0) * 100.0 >= RISE,
            (Some(_), None) => false,
        }).count();
        Night {
            date,
            own: rows.iter().find(|row| row.hotel.is_none()).and_then(|row| row.price_idr),
            median: if open.len() >= ENOUGH { median(open) } else { None },
            demand: (!rivals.is_empty()).then(|| moved as f64 / rivals.len() as f64 * 100.0),
        }
    }

    pub(super) fn document(&self, property: Property, today: NaiveDate) -> Document {
        let range = DateRange { start: today, end: today + Days::new(NIGHTS - 1) };
        let nights: Vec<_> = range.dates().map(|date| self.night(property, date)).collect();
        let mut out = Document::new(Kind::Compset, property.label(), "tanggal inap WITA", range.start, range.end);
        out.synthetic = self.source == "Fixture sintetis";
        out.sources = vec![Source::GoogleHotels];
        let gaps: Vec<_> = nights.iter().filter_map(Night::gap).collect();
        let (above, below) = (gaps.iter().filter(|gap| **gap > 0.0).count(), gaps.iter().filter(|gap| **gap < 0.0).count());
        let busy: Vec<_> = nights.iter().filter(|night| night.busy()).collect();
        let cheap: Vec<_> = busy.iter().filter(|night| night.gap().is_some_and(|gap| gap < 0.0)).collect();
        // Malam ramai yang pembandingnya hampir habis tidak punya median, jadi tidak boleh dinilai murah atau mahal.
        let closed: Vec<_> = busy.iter().filter(|night| night.gap().is_none()).collect();
        for (label, unit, value) in [
            ("Posisi harga terhadap median", Unit::Change, json!(median(gaps))), ("Malam di atas median", Unit::Count, json!(above)),
            ("Malam di bawah median", Unit::Count, json!(below)), ("Malam ramai di pasar", Unit::Count, json!(busy.len())), ("Ramai, kita di bawah median", Unit::Count, json!(cheap.len())),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        out.sections.push(Section::new("Harga kita dan median pembanding", Table::new(&[("Tanggal inap", Unit::Text), (property.label(), Unit::Idr), ("Median pembanding", Unit::Idr), ("Selisih", Unit::Change)],
            nights.iter().map(|night| vec![json!(night.date.to_string()), json!(night.own), json!(night.median.map(f64::round)), json!(night.gap())]).collect()))
            .chart(ChartSpec::line("Harga kita dan median hotel pembanding", "Malam mana yang harga kita jauh dari pasar?", &[1, 2]))
            .note(format!("Median dihitung bila sedikitnya {ENOUGH} hotel menampilkan harga. Hotel yang habis terjual tidak punya harga.")));
        out.sections.push(Section::new("Permintaan pasar", Table::new(&[("Tanggal inap", Unit::Text), ("Pembanding habis atau naik", Unit::Percent)],
            nights.iter().map(|night| vec![json!(night.date.to_string()), json!(night.demand)]).collect()))
            .chart(ChartSpec::line("Pembanding yang habis terjual atau menaikkan harga", "Malam mana yang pasarnya ramai?", &[1]))
            .note(format!("Bagian hotel pembanding yang habis terjual, atau yang harganya naik {RISE}% atau lebih sejak pembacaan sebelumnya. Malam disebut ramai mulai {BUSY}%.")));
        let hotels: BTreeSet<_> = self.rows.iter().filter(|row| row.property == property.label()).filter_map(|row| row.hotel.as_deref()).collect();
        let mut table: Vec<_> = hotels.iter().map(|hotel| {
            let found = self.rows.iter().filter(|row| row.property == property.label() && row.hotel.as_deref() == Some(hotel) && range.dates().any(|date| date == row.stay_date));
            let (open, full) = found.fold((Vec::new(), 0), |(mut open, full), row| match row.price_idr { Some(price) => { open.push(price as f64); (open, full) }, None => (open, full + 1) });
            (*hotel, median(open).map(f64::round), full)
        }).collect();
        table.sort_by(|a, b| b.1.unwrap_or(0.0).total_cmp(&a.1.unwrap_or(0.0)));
        out.sections.push(Section::new("Hotel pembanding", Table::new(&[("Hotel", Unit::Text), ("Harga median", Unit::Idr), ("Malam habis terjual", Unit::Count)],
            table.iter().map(|(hotel, price, full)| vec![json!(hotel), json!(price), json!(full)]).collect()))
            .chart(ChartSpec::ranking("Harga median per hotel pembanding", "Hotel mana yang membentuk harga pasar?", &[1, 2])));
        if let Some(far) = cheap.iter().min_by(|a, b| a.gap().unwrap_or(0.0).total_cmp(&b.gap().unwrap_or(0.0))) {
            out.findings.push(format!("Pasar ramai dan harga kita di bawah median pada {} malam. Terjauh {}, {} dari median.", cheap.len(), day(far.date), say(json!(far.gap()), Unit::Change)));
            out.recommendations.push(format!("Tinjau harga malam {} lebih dulu: banyak pembanding habis atau naik.", day(far.date)));
            let dates: Vec<_> = cheap.iter().map(|night| vec![json!(night.date.to_string()), json!(night.gap()), json!(night.demand)]).collect();
            out.sections.push(Section::new("Malam yang perlu ditinjau", Table::new(&[("Tanggal inap", Unit::Text), ("Selisih dari median", Unit::Change), ("Pembanding habis atau naik", Unit::Percent)], dates)));
        } else if busy.is_empty() {
            out.findings.push("Belum ada malam yang pasarnya ramai pada rentang ini.".into());
        } else if closed.len() == busy.len() {
            out.findings.push("Pasar ramai, tetapi harga kita belum dapat dibandingkan pada malam itu.".into());
        } else {
            out.findings.push("Pada malam ramai yang dapat dibandingkan, harga kita tidak di bawah median.".into());
        }
        if !closed.is_empty() {
            out.missing.push(Missing { title: "Median pada malam ramai".into(), reason: format!("{} malam ramai punya kurang dari {ENOUGH} hotel yang masih menampilkan harga, jadi tidak dibandingkan.", closed.len()) });
        }
        out.recommendations.push("Bandingkan malam ramai dengan pickup kita sebelum mengubah harga. Aplikasi tidak mengubah tarif.".into());
        out.missing.push(Missing { title: "Okupansi pembanding".into(), reason: "Hotel lain tidak membuka okupansinya, jadi indeks seperti MPI dan RGI tidak dihitung.".into() });
        let read = self.rows.iter().map(|row| row.read_at).min();
        out.origins.push(Origin { name: self.source.clone(), agent: Kind::Compset.reader().into(), time: read.map(|at| format!("dibaca {} {} WITA", day(at.date_naive()), at.format("%H:%M"))), status: if nights.iter().all(|night| night.gap().is_some()) { COMPLETE } else { PARTIAL }.into(), scope: "Harga tampil hotel pembanding per malam".into() });
        out.settle();
        out
    }
}

// ---------- peringkat OTA ----------

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
enum Place {
    Shown,
    Hidden,
    SoldOut,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rank {
    read_on: NaiveDate,
    ota: String,
    property: String,
    search: Search,
    check_in: NaiveDate,
    sort: String,
    status: Place,
    position: Option<u32>,
    page: Option<u32>,
    price_idr: Option<u64>,
    strike_price_idr: Option<u64>,
    discount_percent: f64,
    badges: Vec<String>,
}

/// Pencarian tetap menurut Brief. Pencarian lain memberi urutan lain, jadi tidak dapat dibandingkan.
#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Search {
    destination: String,
    nights: u32,
    adults: u32,
    currency: String,
    market: String,
    signed_in: bool,
}

impl Search {
    fn of(property: &str) -> Self {
        Self { destination: property.trim_start_matches("GRÜN ").into(), nights: 2, adults: 2, currency: "IDR".into(), market: "ID".into(), signed_in: false }
    }
}

pub(super) struct Ranks {
    source: String,
    rows: Vec<Rank>,
}

fn ranks(text: &str) -> Result<Vec<Rank>> {
    let rows: Vec<Rank> = serde_json::from_str(text)?;
    let mut seen = BTreeSet::new();
    for row in &rows {
        ensure!(OTAS.contains(&row.ota.as_str()) && Property::ALL.iter().any(|property| property.label() == row.property), "OTA atau properti pada peringkat tidak dikenal.");
        ensure!(seen.insert((row.read_on, &row.ota, &row.property, row.check_in)), "Peringkat OTA memuat baris ganda.");
        ensure!((row.status == Place::Shown) == row.position.is_some() && row.position.is_none_or(|at| (1..=400).contains(&at)), "Posisi OTA tidak cocok dengan statusnya.");
        ensure!(row.search == Search::of(&row.property), "Peringkat OTA dibaca dengan pencarian lain dari yang ditetapkan Brief.");
        ensure!(row.check_in.weekday() == chrono::Weekday::Fri && row.check_in >= row.read_on, "Check-in peringkat OTA harus Jumat yang belum lewat.");
        ensure!(row.page != Some(0) && row.badges.iter().all(|badge| !badge.trim().is_empty()), "Halaman atau badge OTA tidak wajar.");
        // Diskon dihitung dari dua harga yang sama-sama tampil, jadi ketiganya harus cocok.
        let told = row.price_idr.zip(row.strike_price_idr).map(|(now, full)| (1.0 - now as f64 / full as f64) * 100.0);
        ensure!(told.is_none_or(|told| (told - row.discount_percent).abs() <= 1.0), "Diskon OTA tidak cocok dengan harga coretnya.");
        ensure!((0.0..=100.0).contains(&row.discount_percent) && !row.sort.trim().is_empty(), "Diskon atau urutan OTA tidak wajar.");
    }
    Ok(rows)
}

/// Korelasi peringkat Spearman: negatif berarti diskon besar datang bersama posisi yang lebih atas.
fn spearman(pairs: &[(f64, f64)]) -> Option<f64> {
    if pairs.len() < PAIRS {
        return None;
    }
    let order = |of: fn(&(f64, f64)) -> f64| -> Vec<f64> {
        let all: Vec<f64> = pairs.iter().map(of).collect();
        all.iter().map(|value| {
            let (less, same) = all.iter().fold((0.0, 0.0), |(less, same), other| (less + f64::from(u8::from(other < value)), same + f64::from(u8::from(other == value))));
            less + (same + 1.0) / 2.0
        }).collect()
    };
    let (a, b) = (order(|pair| pair.0), order(|pair| pair.1));
    let mean = (pairs.len() as f64 + 1.0) / 2.0;
    let sum = |x: &[f64], y: &[f64]| x.iter().zip(y).map(|(x, y)| (x - mean) * (y - mean)).sum::<f64>();
    let spread = (sum(&a, &a) * sum(&b, &b)).sqrt();
    (spread > 0.0).then(|| sum(&a, &b) / spread)
}

impl Ranks {
    pub(super) fn fixture(today: NaiveDate) -> Result<Self> {
        let found = sample()?;
        let friday = today + Days::new((11 - u64::from(today.weekday().num_days_from_monday())) % 7);
        let rows: Vec<_> = found.ranks.iter().flat_map(|ladder| [(7, &ladder.before), (0, &ladder.now)].into_iter().flat_map(move |(back, run)| run.iter().enumerate().map(move |(week, (status, position, discount))| json!({
            "read_on": today - Days::new(back), "ota": ladder.ota, "property": ladder.property, "check_in": friday + Days::new(7 * week as u64),
            "search": {"destination": ladder.property.trim_start_matches("GRÜN "), "nights": 2, "adults": 2, "currency": "IDR", "market": "ID", "signed_in": false},
            "sort": ladder.sort, "status": status, "position": position, "page": position.map(|at| at.div_ceil(25)),
            "price_idr": null, "strike_price_idr": null, "discount_percent": discount, "badges": [],
        })))).collect();
        Ok(Self { source: found.source, rows: ranks(&json!(rows).to_string())? })
    }

    pub(super) fn document(&self, property: Property) -> Document {
        let mine: Vec<_> = self.rows.iter().filter(|row| row.property == property.label()).collect();
        let runs: BTreeSet<_> = mine.iter().map(|row| row.read_on).collect();
        let latest = runs.last().copied().unwrap_or_default();
        let before = runs.iter().rev().nth(1).copied();
        let run = |date: Option<NaiveDate>, ota: Option<&str>| -> Vec<&Rank> { mine.iter().copied().filter(|row| Some(row.read_on) == date && ota.is_none_or(|ota| row.ota == ota)).collect() };
        let typical = |rows: &[&Rank]| median(rows.iter().filter_map(|row| row.position).map(f64::from).collect());
        let now = run(Some(latest), None);
        let (first, last) = (now.iter().map(|row| row.check_in).min().unwrap_or(latest), now.iter().map(|row| row.check_in).max().unwrap_or(latest));
        let mut out = Document::new(Kind::OtaRank, property.label(), "tanggal check-in Jumat", first, last);
        out.synthetic = self.source == "Fixture sintetis";
        out.sources = vec![Source::OtaRank];
        let inside = |rows: &[&Rank], low: u32, high: u32| rows.iter().filter(|row| row.position.is_some_and(|at| (low..=high).contains(&at))).count();
        let hidden = |rows: &[&Rank]| rows.iter().filter(|row| row.status == Place::Hidden).count();
        for (label, unit, value) in [
            ("Posisi median", Unit::Decimal, json!(typical(&now))), ("Posisi median sebelumnya", Unit::Decimal, json!(typical(&run(before, None).into_iter().filter(|row| now.iter().any(|known| known.check_in == row.check_in)).collect::<Vec<_>>()))),
            ("Di posisi 1–15", Unit::Count, json!(inside(&now, 1, 15))), ("Tersembunyi", Unit::Count, json!(hidden(&now))), ("Pencarian yang dibaca", Unit::Count, json!(now.len())),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        let each: Vec<_> = OTAS.iter().map(|ota| (*ota, run(Some(latest), Some(ota)), run(before, Some(ota)))).filter(|(_, now, _)| !now.is_empty()).collect();
        let absent = |ota: &str, row: Option<&&Rank>| match row.map(|row| row.status) { Some(Place::Shown) => None, Some(Place::Hidden) => Some(unseen(ota)), Some(Place::SoldOut) => Some(format!("{ota} habis terjual")), None => Some(format!("{ota} belum dibaca")) };
        let fridays: BTreeSet<_> = now.iter().map(|row| row.check_in).collect();
        let columns: Vec<_> = [("Check-in", Unit::Text)].into_iter().chain(each.iter().map(|(ota, ..)| (*ota, Unit::Count))).chain([("Tanpa posisi", Unit::Text)]).collect();
        out.sections.push(Section::new("Posisi per Jumat", Table::new(&columns, fridays.iter().map(|friday| {
            let found: Vec<_> = each.iter().map(|(ota, now, _)| (*ota, now.iter().find(|row| row.check_in == *friday))).collect();
            let gone = found.iter().filter_map(|(ota, row)| absent(ota, *row)).collect::<Vec<_>>().join(", ");
            [json!(friday.to_string())].into_iter().chain(found.iter().map(|(_, row)| json!(row.and_then(|row| row.position)))).chain([json!(if gone.is_empty() { "—".into() } else { gone })]).collect()
        }).collect()))
            .chart(ChartSpec::zones("Posisi kita untuk setiap Jumat check-in", "Jumat mana yang tampil di layar pertama, dan mana yang tersembunyi?", &(1..=each.len()).collect::<Vec<_>>(), each.len() + 1)));
        // Senin membaca 52 Jumat dan hari lain 12, jadi perubahan hanya dihitung dari Jumat yang ada di kedua pembacaan.
        let same = |rows: &[&Rank], other: &[&Rank]| typical(&rows.iter().copied().filter(|row| other.iter().any(|known| known.check_in == row.check_in && known.ota == row.ota)).collect::<Vec<_>>());
        out.sections.push(Section::new("Posisi per OTA", Table::new(&[("OTA", Unit::Text), ("Sekarang", Unit::Decimal), ("Sebelumnya", Unit::Decimal)],
            each.iter().map(|(ota, now, before)| vec![json!(ota), json!(if before.is_empty() { typical(now) } else { same(now, before) }), json!(same(before, now))]).collect()))
            .chart(ChartSpec::grouped("Posisi median per OTA, makin kecil makin atas", "Di OTA mana posisi kita berubah?", &[1, 2]))
            .note("Angka lebih kecil berarti lebih atas. Median hanya dari pencarian yang menampilkan properti kita, pada Jumat yang dibaca di kedua waktu."));
        out.sections.push(Section::new("Zona posisi", Table::new(&[("Zona", Unit::Text), ("Pencarian", Unit::Count)], vec![
            vec![json!("1–15, layar pertama"), json!(inside(&now, 1, 15))], vec![json!("16–60, lewat filter"), json!(inside(&now, 16, 60))],
            vec![json!("61 ke bawah"), json!(inside(&now, 61, 400))], vec![json!("Tersembunyi"), json!(hidden(&now))],
            vec![json!("Habis terjual"), json!(now.iter().filter(|row| row.status == Place::SoldOut).count())],
        ])).chart(ChartSpec::ranking("Pencarian menurut zona posisi", "Seberapa sering kita tampil di layar pertama?", &[1]).ordered())
            .note("Tersembunyi: dapat dibooking, tetapi tidak ada di 400 hasil teratas."));
        out.sections.push(Section::new("Diskon dan posisi", Table::new(&[("OTA", Unit::Text), ("Diskon rata-rata", Unit::Percent), ("Korelasi dengan posisi", Unit::Decimal), ("Tersembunyi", Unit::Count)],
            each.iter().map(|(ota, now, _)| {
                let pairs: Vec<_> = now.iter().filter_map(|row| Some((row.discount_percent, f64::from(row.position?)))).collect();
                vec![json!(ota), json!(now.iter().map(|row| row.discount_percent).sum::<f64>() / now.len() as f64), json!(spearman(&pairs)), json!(hidden(now))]
            }).collect()))
            .chart(ChartSpec::ranking("Diskon rata-rata per OTA", "OTA mana yang paling banyak memakai diskon?", &[1]))
            .note(format!("Korelasi mendekati −1 berarti diskon besar datang bersama posisi yang lebih atas, dan 0 berarti tidak berhubungan. Dihitung bila ada sedikitnya {PAIRS} pencarian per OTA. Korelasi bukan bukti sebab.")));
        let unseen: Vec<_> = each.iter().flat_map(|(ota, now, _)| now.iter().filter(|row| row.status == Place::Hidden).map(move |row| vec![json!(row.check_in.to_string()), json!(ota), json!(row.discount_percent)])).collect();
        if !unseen.is_empty() {
            out.sections.push(Section::new("Check-in yang tersembunyi", Table::new(&[("Check-in", Unit::Text), ("OTA", Unit::Text), ("Diskon", Unit::Percent)], unseen)));
        }
        let moved = |gap: &f64| gap.abs() > 0.0;
        if let Some((ota, gap)) = each.iter().filter_map(|(ota, now, before)| Some((*ota, same(now, before)? - same(before, now)?))).filter(|(_, gap)| moved(gap)).max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())) {
            let (from, to) = each.iter().find(|(known, _, _)| *known == ota).map(|(_, now, before)| (same(before, now), same(now, before))).expect("OTA yang dibandingkan");
            out.findings.push(format!("Perubahan terbesar di {ota}: posisi median {} dari {} menjadi {}.", if gap < 0.0 { "naik" } else { "turun" }, say(json!(from), Unit::Decimal), say(json!(to), Unit::Decimal)));
        }
        if let Some((ota, rows, _)) = each.iter().filter(|(_, now, _)| hidden(now) > 0).max_by_key(|(_, now, _)| hidden(now)) {
            let dates: Vec<_> = rows.iter().filter(|row| row.status == Place::Hidden).map(|row| day(row.check_in)).collect();
            out.findings.insert(0, format!("Tersembunyi di {ota} untuk check-in {}.", dates.join(" dan ")));
            out.recommendations.push(format!("Periksa status dan stok di {ota} untuk tanggal itu. Kamarnya masih dapat dibooking."));
        }
        out.recommendations.push("Bandingkan perubahan posisi dengan perubahan diskon dan stok sebelum menambah diskon.".into());
        if out.findings.is_empty() {
            out.findings.push("Posisi median tidak berubah sejak pembacaan sebelumnya.".into());
        }
        if before.is_none() {
            out.missing.push(Missing { title: "Pembacaan sebelumnya".into(), reason: "Baru ada satu pembacaan, jadi perubahan posisi belum dapat dihitung.".into() });
        }
        let sorts: BTreeSet<_> = now.iter().map(|row| format!("{}: {}", row.ota, row.sort)).collect();
        out.origins.push(Origin { name: self.source.clone(), agent: Kind::OtaRank.reader().into(), time: Some(format!("dibaca {}", day(latest))), status: if before.is_some() { COMPLETE } else { PARTIAL }.into(), scope: format!("Pencarian tanpa login, dua dewasa, dua malam. Urutan {}", sorts.into_iter().collect::<Vec<_>>().join(", ")) });
        out.settle();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: &str = "2027-01-02";

    fn today() -> NaiveDate {
        TODAY.parse().unwrap()
    }

    #[test]
    fn the_market_median_needs_three_open_hotels() {
        let row = |hotel: Option<&str>, now: Option<u64>, before: u64| json!({"property": "GRÜN Uluwatu", "stay_date": TODAY, "hotel": hotel, "price_idr": now, "previous_price_idr": before, "read_at": read_at(today())});
        let night = |rivals: [Option<u64>; 4]| {
            let mut rows = vec![row(None, Some(900), 900)];
            rows.extend(["A", "B", "C", "D"].iter().zip(rivals).map(|(hotel, now)| row(Some(hotel), now, 1000)));
            Compset { source: "uji".into(), rows: prices(&json!(rows).to_string()).unwrap() }.night(Property::Uluwatu, today())
        };
        let open = night([Some(1000), Some(1100), Some(1200), None]);
        assert_eq!((open.median, open.demand, open.busy()), (Some(1100.0), Some(75.0), true), "naik 10%, naik 20%, dan habis terjual");
        assert!((open.gap().unwrap() + 18.1818).abs() < 0.001);
        let few = night([Some(1000), Some(1010), None, None]);
        assert_eq!((few.median, few.gap(), few.demand), (None, None, Some(50.0)), "dua harga bukan pasar");
        // Pasar yang hampir habis ramai, tetapi tanpa median tidak ada yang boleh disebut murah atau mahal.
        let mut rows = vec![row(None, Some(900), 900)];
        rows.extend(["A", "B", "C", "D"].iter().zip([Some(1000), None, None, None]).map(|(hotel, now)| row(Some(hotel), now, 1000)));
        let sold_out = Compset { source: "uji".into(), rows: prices(&json!(rows).to_string()).unwrap() };
        assert!(sold_out.night(Property::Uluwatu, today()).busy());
        let out = sold_out.document(Property::Uluwatu, today());
        out.validate().unwrap();
        assert!(out.findings[0].contains("belum dapat dibandingkan") && out.recommendations.len() == 1, "{:?}", out.findings);
        assert!(out.missing.iter().any(|gap| gap.reason.starts_with("1 malam ramai")));
        let one = json!([row(None, Some(900), 900), row(Some("A"), Some(900), 900)]).to_string();
        assert!(prices(&one).is_err(), "pembanding kurang dari empat hotel ditolak");
    }

    #[test]
    fn hidden_listings_lead_and_never_count_as_a_position() {
        let found = Ranks::fixture(today()).unwrap();
        for property in Property::ALL {
            found.document(property).validate().unwrap();
        }
        let out = found.document(Property::Uluwatu);
        assert_eq!(out.start.weekday(), chrono::Weekday::Fri);
        let value = |label: &str| out.kpis.iter().find(|kpi| kpi.label == label).unwrap().value.clone();
        assert_eq!([value("Tersembunyi"), value("Pencarian yang dibaca")], [json!(3), json!(48)]);
        let zones = &out.public()["sections"][2]["rows"];
        let sum: u32 = zones.as_array().unwrap().iter().map(|row| row[1].as_str().unwrap().parse::<u32>().unwrap()).sum();
        assert_eq!(sum, 48, "setiap pencarian ada di satu zona");
        assert!(out.findings[0].starts_with("Tersembunyi di Traveloka"), "{:?}", out.findings);
        let row = |changes: Value| {
            let mut row = json!({"read_on": TODAY, "ota": "Expedia", "property": "GRÜN Ubud", "check_in": "2027-01-08", "sort": "Recommended", "status": "shown", "position": 3, "page": 1, "price_idr": 900_000, "strike_price_idr": 1_000_000, "discount_percent": 10, "badges": ["Deal"],
                "search": {"destination": "Ubud", "nights": 2, "adults": 2, "currency": "IDR", "market": "ID", "signed_in": false}});
            for (name, value) in changes.as_object().unwrap() {
                let place = if row["search"].get(name).is_some() { &mut row["search"] } else { &mut row };
                place[name] = value.clone();
            }
            ranks(&json!([row]).to_string())
        };
        assert!(row(json!({})).is_ok());
        // Pencarian yang tidak sama dengan Brief, status tanpa posisi, atau diskon yang tidak cocok tidak masuk.
        for changes in [json!({"status": "hidden"}), json!({"position": null}), json!({"nights": 1}), json!({"destination": "Canggu"}), json!({"signed_in": true}), json!({"check_in": "2027-01-09"}), json!({"discount_percent": 30})] {
            assert!(row(changes.clone()).is_err(), "{changes}");
        }
    }

    #[test]
    fn a_monday_run_compares_only_the_fridays_both_runs_read() {
        let mut found = Ranks::fixture(today()).unwrap();
        let median_of = |found: &Ranks| found.document(Property::Uluwatu).public()["sections"][1]["rows"].clone();
        let before = median_of(&found);
        // Senin membaca 40 Jumat tambahan yang semuanya jauh di bawah. Perubahan dari hari sebelumnya tidak boleh ikut turun.
        let text = |week: u64| json!([{"read_on": TODAY, "ota": "Booking.com", "property": "GRÜN Uluwatu", "check_in": "2027-01-08".parse::<NaiveDate>().unwrap() + Days::new(7 * week), "sort": "Our top picks", "status": "shown", "position": 300, "page": 12, "price_idr": null, "strike_price_idr": null, "discount_percent": 0, "badges": [],
            "search": {"destination": "Uluwatu", "nights": 2, "adults": 2, "currency": "IDR", "market": "ID", "signed_in": false}}]).to_string();
        (12..52).for_each(|week| found.rows.extend(ranks(&text(week)).unwrap()));
        assert_eq!(median_of(&found), before);
        let out = found.document(Property::Uluwatu);
        out.validate().unwrap();
        assert_eq!(out.public()["sections"][0]["rows"].as_array().unwrap().len(), 52);
    }

    #[test]
    fn correlation_needs_enough_pairs_and_keeps_its_sign() {
        let pairs: Vec<_> = (0..8).map(|at| (f64::from(at), 100.0 - f64::from(at * at))).collect();
        assert!((spearman(&pairs).unwrap() + 1.0).abs() < 1e-9);
        assert_eq!(spearman(&pairs[..7]), None);
        assert_eq!(spearman(&[(5.0, 1.0); 9]), None, "diskon yang sama di semua tanggal tidak berkorelasi");
    }

    #[test]
    fn every_property_passes_the_publishing_rules() {
        let found = Compset::fixture(today()).unwrap();
        for property in Property::ALL {
            let out = found.document(property, today());
            out.validate().unwrap();
            assert_eq!(out.public()["sections"][0]["rows"].as_array().unwrap().len(), 30);
        }
    }
}
