use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, Days, FixedOffset, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

/// Baris acuan laporan. Selisihnya terhadap dirinya sendiri nol, jadi tidak ikut digambar.
const OFFICIAL: &str = "Situs Resmi";
const LABEL: &str = "Perbandingan harga tampil Google Hotels";
pub(crate) const PROPERTIES: [&str; 3] = ["Uluwatu", "Canggu", "Ubud"];

#[derive(Deserialize)]
pub struct Snapshot {
    property: String,
    check_in: NaiveDate,
    fetched_at: DateTime<FixedOffset>,
    response: Value,
}

pub(crate) fn wita() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).unwrap()
}

fn dates(start: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    let days = if start.weekday() == Weekday::Mon {
        90
    } else {
        30
    };
    (0..days).filter_map(move |offset| start.checked_add_days(Days::new(offset)))
}

fn entries(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value[key]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn price(rate: &Value, key: &str) -> Option<u64> {
    let n = rate[key].as_f64()?;
    // Use hundredths of the displayed currency for exact threshold arithmetic.
    (n.is_finite() && n > 0.0 && n <= 1e12)
        .then(|| (n * 100.0).round() as u64)
        .filter(|&n| n > 0)
}

#[derive(Clone, Debug, PartialEq)]
struct Quote {
    amount: u64,
    currency: String,
    taxes: &'static str,
    basis: &'static str,
    displayed: bool,
}

fn displayed_currency(text: &str) -> Option<&str> {
    let label = text.trim_start();
    if label.starts_with("Rp") {
        return Some("IDR");
    }
    if label.starts_with(['$', '€', '£', '¥']) {
        return Some("unknown");
    }
    label.get(..3).filter(|prefix| {
        prefix.bytes().all(|b| b.is_ascii_uppercase())
            && label
                .as_bytes()
                .get(3)
                .is_some_and(|b| b.is_ascii_whitespace() || b.is_ascii_digit())
    })
}

fn quotes(offer: &Value, currency: &str) -> Vec<Quote> {
    let mut quotes = Vec::new();
    for (suffix, taxes) in [
        ("after_taxes_fees", "included"),
        ("before_taxes_fees", "excluded"),
        ("display_price", "unknown"),
    ] {
        for (key, basis) in [
            ("total_rate", "stay_total"),
            ("rate_per_night", "per_night"),
        ] {
            let rate = &offer[key];
            let amount = price(rate, &format!("extracted_{suffix}")).or_else(|| {
                if suffix == "display_price" {
                    price(rate, "extracted_lowest")
                } else {
                    None
                }
            });
            if let Some(amount) = amount {
                let currency = field(rate, "currency")
                    .or_else(|| field(offer, "currency"))
                    .or_else(|| field(rate, suffix).and_then(displayed_currency))
                    .unwrap_or(currency)
                    .to_ascii_uppercase();
                quotes.push(Quote {
                    amount,
                    currency,
                    taxes,
                    basis,
                    displayed: suffix == "display_price"
                        && price(rate, "extracted_display_price").is_some(),
                });
            }
        }
    }
    quotes
}

#[derive(PartialEq)]
struct Offer {
    seller: String,
    official: bool,
    prices: Vec<Quote>,
    conditions: Value,
}

fn add_offer(offers: &mut Vec<Offer>, seller: &Value, room: &Value, rate: &Value) {
    let Some(name) = field(seller, "source") else {
        return;
    };
    let official = seller["official"] == true || name.eq_ignore_ascii_case("Situs Resmi");
    let mut terms = serde_json::Map::new();
    for key in [
        "num_guests",
        "free_cancellation",
        "free_cancellation_until_date",
        "free_cancellation_until_time",
        "cancellation_policy",
        "breakfast_included",
        "inclusions",
        "discount_remarks",
        "benefits",
        "beds",
        "rate_id",
        "rate_plan_id",
        "package",
    ] {
        if let Some(v) = rate
            .get(key)
            .or_else(|| room.get(key))
            .or_else(|| seller.get(key))
        {
            terms.insert(key.into(), v.clone());
        }
    }
    if let Some(name) = field(room, "name").or_else(|| field(rate, "room_type")) {
        terms.insert("room".into(), json!(name));
    }
    let currency = field(room, "currency")
        .or_else(|| field(seller, "currency"))
        .unwrap_or("IDR");
    let offer = Offer {
        seller: name.to_owned(),
        official,
        prices: quotes(rate, currency),
        conditions: Value::Object(terms),
    };
    if !offers.contains(&offer) {
        offers.push(offer);
    }
}

fn comparable(a: &Quote, b: &Quote) -> bool {
    a.currency == "IDR" && b.currency == a.currency && a.taxes != "unknown" && b.taxes == a.taxes
    // Stay totals and nightly rates have identical duration for this one-night search.
}

fn has_price_conflict(offer: &Offer, currency: &str) -> bool {
    offer.prices.iter().any(|total| {
        total.currency == currency
            && total.basis == "stay_total"
            && offer.prices.iter().any(|nightly| {
                nightly.basis == "per_night"
                    && comparable(total, nightly)
                    && total.amount != nightly.amount
            })
    })
}

fn official_prices(offers: &[Offer]) -> (BTreeMap<&str, &Quote>, bool) {
    let mut prices = BTreeMap::<&str, &Quote>::new();
    for quote in offers
        .iter()
        .filter(|offer| offer.official)
        .flat_map(|offer| &offer.prices)
    {
        if quote.currency != "IDR" || quote.taxes == "unknown" {
            continue;
        }
        let reference = prices.entry(quote.taxes).or_insert(quote);
        if reference.amount != quote.amount {
            return (prices, true);
        }
    }
    (prices, false)
}

fn comparison(offer: &Offer, official: &BTreeMap<&str, &Quote>) -> Option<Value> {
    for quote in &offer.prices {
        let reference = official
            .get(quote.taxes)
            .filter(|reference| comparable(quote, reference));
        if let Some(reference) = reference {
            let delta = i128::from(quote.amount) - i128::from(reference.amount);
            let (status, percent) = crate::parity::classify(quote.amount, reference.amount);
            return Some(json!({
                "status": status, "difference_idr": delta as f64 / 100.0,
                "difference_pct": percent, "seller_price_idr": quote.amount as f64 / 100.0,
                "official_price_idr": reference.amount as f64 / 100.0,
                "seller_basis": quote.basis, "official_basis": reference.basis, "taxes_fees": quote.taxes,
            }));
        }
    }
    None
}

fn report(snapshot: &Snapshot, synthetic: bool) -> Result<Value> {
    ensure!(
        PROPERTIES.contains(&snapshot.property.as_str()),
        "Properti tidak didukung"
    );
    let raw = &snapshot.response;
    let response = raw.get("property_details").unwrap_or(raw);
    ensure!(
        raw["search_metadata"]["status"] == "Success" && raw.get("error").is_none(),
        "Snapshot SerpApi gagal"
    );
    let parameters = &raw["search_parameters"];
    let check_in = snapshot.check_in.to_string();
    let check_out = snapshot
        .check_in
        .checked_add_days(Days::new(1))
        .context("Tanggal inap tidak valid")?
        .to_string();
    ensure!(
        parameters["engine"] == "google_hotels"
            && parameters["currency"] == "IDR"
            && parameters["gl"] == "id"
            && parameters["check_in_date"] == check_in
            && parameters["check_out_date"] == check_out
            && (parameters["adults"] == 2 || parameters["adults"] == "2")
            && (parameters["rooms"].is_null()
                || parameters["rooms"] == 1
                || parameters["rooms"] == "1")
            && (parameters["children"].is_null()
                || parameters["children"] == 0
                || parameters["children"] == "0"),
        "Parameter snapshot tidak sesuai"
    );
    let updated = if synthetic {
        snapshot.fetched_at
    } else {
        let hotel = field(response, "name").context("Identitas hotel tidak tersedia")?;
        let normalized = hotel.to_lowercase().replace('ü', "u");
        let property = snapshot.property.to_ascii_lowercase();
        ensure!(
            normalized == format!("grun {property}")
                || normalized == format!("grun resort {property}")
                || matches!(
                    (property.as_str(), normalized.as_str()),
                    ("canggu", "grun canggu garden - treehouse boutique")
                        | ("ubud", "grun ubud - treehouse studio")
                ),
            "Identitas hotel berbeda dari properti yang diminta"
        );
        let metadata = &raw["search_metadata"];
        DateTime::parse_from_rfc3339(
            field(metadata, "processed_at")
                .or_else(|| field(metadata, "created_at"))
                .context("Waktu pembaruan Google Hotels tidak tersedia")?,
        )
        .context("Waktu pembaruan Google Hotels tidak valid")?
    };
    let mut offers = Vec::new();
    for seller in entries(&response["featured_prices"]).chain(entries(&response["prices"])) {
        if entries(&seller["rooms"]).next().is_none() {
            add_offer(&mut offers, seller, &Value::Null, seller);
            continue;
        }
        for room in entries(&seller["rooms"]) {
            if entries(&room["rates"]).next().is_none() {
                add_offer(&mut offers, seller, room, room);
            }
            for rate in entries(&room["rates"]) {
                add_offer(&mut offers, seller, room, rate);
            }
        }
        if !quotes(seller, field(seller, "currency").unwrap_or("IDR")).is_empty() {
            add_offer(&mut offers, seller, &Value::Null, seller);
        }
    }
    if !synthetic {
        return Ok(display_report(
            snapshot, updated, check_in, check_out, &offers,
        ));
    }
    let (official, official_price_conflict) = official_prices(&offers);
    let has_official = offers
        .iter()
        .any(|offer| offer.official && !offer.prices.is_empty());
    let listings: Vec<_> = offers.iter().map(|offer| {
        let prices: Vec<_> = offer.prices.iter().map(|p| json!({
            "amount": p.amount as f64 / 100.0, "currency": p.currency, "basis": p.basis, "taxes_fees": p.taxes
        })).collect();
        let own_conflict = has_price_conflict(offer, "IDR");
        let comparison = (!offer.official && !official_price_conflict && !own_conflict)
            .then(|| comparison(offer, &official)).flatten();
        let reason = if own_conflict {
            Some("Konflik harga per malam dan total inap pada basis pajak/biaya yang sama")
        } else if offer.official || comparison.is_some() {
            None
        } else if official_price_conflict {
            Some("Harga Situs Resmi bertentangan pada basis pajak/biaya yang sama")
        } else if !has_official {
            Some("Pembanding Situs Resmi tidak tersedia")
        } else {
            Some("Harga, mata uang, atau basis pajak/biaya tidak sebanding")
        };
        json!({
            "seller": offer.seller, "official": offer.official, "prices": prices,
            "conditions": offer.conditions, "price_conflict": own_conflict, "comparison": comparison, "reason": reason,
        })
    }).collect();
    Ok(json!({
        "title": LABEL, "rate_equivalence": "Kesetaraan tarif belum diketahui",
        "synthetic": true, "property": snapshot.property, "check_in": check_in, "check_out": check_out,
        "nights": 1, "rooms": 1, "adults": 2, "children": 0, "currency": "IDR", "market": "ID",
        "fetched_at_wita": snapshot.fetched_at.with_timezone(&wita()).to_rfc3339(),
        "source": "Google Hotels via SerpApi", "snapshot_id": raw["search_metadata"]["id"],
        "official_price_conflict": official_price_conflict, "offers": listings,
    }))
}

fn shown(offer: &Offer) -> Option<Quote> {
    let displayed = offer
        .prices
        .iter()
        .find(|price| price.displayed)
        .or_else(|| offer.prices.first())?;
    let mut result = displayed.clone();
    if displayed.displayed {
        let explicit = offer.prices.iter().filter(|price| {
            price.taxes != "unknown"
                && price.basis == displayed.basis
                && price.currency == displayed.currency
        });
        if let Some(known) = explicit
            .clone()
            .find(|price| price.amount == displayed.amount)
        {
            result.taxes = known.taxes;
        } else if explicit.count() == 0 && displayed.currency == "IDR" {
            // This path is only used for validated gl=id snapshots. SerpApi documents display_price as tax-inclusive in this market.
            result.taxes = "included";
        }
    }
    Some(result)
}

fn display_report(
    snapshot: &Snapshot,
    updated: DateTime<FixedOffset>,
    check_in: String,
    check_out: String,
    offers: &[Offer],
) -> Value {
    let mut visible = Vec::<(&Offer, Quote)>::new();
    for offer in offers {
        let Some(quote) = shown(offer) else { continue };
        if !visible.iter().any(|(existing, price)| {
            existing.seller.eq_ignore_ascii_case(&offer.seller)
                && existing.official == offer.official
                && *price == quote
                && ["room", "rate_id", "rate_plan_id"]
                    .iter()
                    .all(|key| existing.conditions.get(key) == offer.conditions.get(key))
                && existing.conditions.as_object().is_some_and(|terms| {
                    terms.iter().all(|(key, value)| {
                        offer.conditions.get(key).is_none_or(|other| other == value)
                    })
                })
        }) {
            visible.push((offer, quote));
        }
    }
    // Prefer the seller's own displayed summary where a seller also has room-rate detail.
    let is_summary = |offer: &Offer| offer.conditions.get("room").is_none();
    let official_summary = visible
        .iter()
        .any(|(offer, _)| offer.official && is_summary(offer));
    let mut official = visible
        .iter()
        .filter(|(offer, _)| offer.official && (!official_summary || is_summary(offer)))
        .map(|(_, quote)| quote);
    let reference = official
        .next()
        .filter(|quote| {
            official.all(|other| {
                other.amount == quote.amount
                    && other.currency == quote.currency
                    && other.taxes == quote.taxes
            })
        })
        .cloned();
    let listings: Vec<_> = visible.into_iter().map(|(offer, price)| {
        let comparison = reference.as_ref().filter(|reference| !offer.official && comparable(&price, reference))
            .map(|reference| {
                let (status, difference_pct) = crate::parity::classify(price.amount, reference.amount);
                json!({
                    "difference_idr": (price.amount as i128 - reference.amount as i128) as f64 / 100.0,
                    "difference_pct": difference_pct, "status": status,
                })
            });
        json!({"seller": offer.seller, "official": offer.official, "conditions": offer.conditions,
            "amount": price.amount as f64 / 100.0, "currency": price.currency, "comparison": comparison})
    }).collect();
    json!({
        "title": LABEL, "synthetic": false, "property": snapshot.property,
        "check_in": check_in, "check_out": check_out,
        "checked_at_wita": updated.with_timezone(&wita()).to_rfc3339(),
        "snapshot_id": snapshot.response["search_metadata"]["id"],
        "offers": listings,
    })
}

pub(crate) fn captured(directory: &Path, property: &str, check_in: NaiveDate) -> Result<Value> {
    let path = directory.join(format!("{property}-{check_in}.json"));
    let snapshot: Snapshot = serde_json::from_slice(&fs::read(path)?)?;
    ensure!(
        snapshot.property == property && snapshot.check_in == check_in,
        "Cakupan snapshot berbeda"
    );
    report(&snapshot, false)
}

/// Harga satu platform di satu properti, dengan selisih terhadap Situs Resmi pada pemindaian yang sama.
#[derive(Clone, Copy, Deserialize, Serialize)]
pub(crate) struct Price {
    amount: f64,
    difference_idr: Option<f64>,
    difference_pct: Option<f64>,
    /// Hanya bila penjualnya menyebutkannya. Kosong berarti tidak disebut, bukan tidak bisa dibatalkan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    free_cancellation: Option<bool>,
}

impl Price {
    /// Status harga tampil dari nominalnya, supaya selisih tepat 2% tidak bergeser karena pembulatan.
    fn status(self) -> Option<&'static str> {
        let cents = |amount: f64| (amount * 100.0).round() as u64;
        Some(crate::parity::classify(cents(self.amount), cents(self.amount - self.difference_idr?)).0)
    }
}

const UNDERCUT: &str = "Undercut";
const PARITY: &str = "Parity";
/// Dua tingkat validasi: yang ini harga tampil, dan hanya booking engine yang mengonfirmasi paritasnya.
const DISPLAYED: &str = "Ini harga tampil. Paritas baru terkonfirmasi setelah kamar, paket, dan syarat batalnya dicocokkan dengan booking engine.";

#[derive(Deserialize, Serialize)]
pub(crate) struct Platform {
    name: String,
    /// Urutannya sama dengan `PriceCheck::properties`.
    prices: Vec<Option<Price>>,
    average_pct: Option<f64>,
}

#[derive(Serialize)]
pub(crate) struct Scan {
    pub(crate) property: &'static str,
    checked_at: Option<String>,
    official: Option<f64>,
    /// Platform termurah dan selisihnya terhadap Situs Resmi.
    pub(crate) lowest: Option<(String, f64)>,
    /// Jumlah penawaran yang tampil saat dipindai.
    offers: usize,
}

impl Scan {
    /// Sudah dipindai, tetapi Google tidak menampilkan satu harga pun.
    pub(crate) fn is_empty(&self) -> bool {
        self.checked_at.is_some() && self.offers == 0
    }
}

/// Price check menurut acuan: satu harga per platform untuk ketiga properti pada satu malam.
#[derive(Serialize)]
pub(crate) struct PriceCheck {
    check_in: NaiveDate,
    check_out: NaiveDate,
    pub(crate) properties: Vec<Scan>,
    platforms: Vec<Platform>,
}

/// Pecahan panjang dapat bergeser saat JSON dibaca kembali, lalu harga yang sama terbaca sebagai perubahan.
fn hundredths(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

impl PriceCheck {
    /// `None` bila tidak satu pun properti punya harga tersimpan untuk malam itu.
    pub(crate) fn read(directory: &Path, check_in: NaiveDate) -> Option<Self> {
        let scans = PROPERTIES.map(|property| captured(directory, property, check_in).ok());
        Self::build(check_in, &scans)
    }

    /// Price check dari versi briefing tersimpan. `None` bila bentuknya tidak dikenali.
    pub(crate) fn stored(value: &Value) -> Option<Self> {
        let date = |key: &str| value[key].as_str()?.parse().ok();
        let properties = value["properties"].as_array()?.iter().map(|scan| {
            Some(Scan {
                property: PROPERTIES.into_iter().find(|name| scan["property"] == *name)?,
                checked_at: scan["checked_at"].as_str().map(str::to_owned),
                official: scan["official"].as_f64(),
                lowest: serde_json::from_value(scan["lowest"].clone()).ok()?,
                offers: scan["offers"].as_u64()? as usize,
            })
        }).collect::<Option<Vec<_>>>()?;
        let platforms = serde_json::from_value(value["platforms"].clone()).ok()?;
        Some(Self { check_in: date("check_in")?, check_out: date("check_out")?, properties, platforms })
    }

    fn build(check_in: NaiveDate, scans: &[Option<Value>; 3]) -> Option<Self> {
        let mut platforms = Vec::<Platform>::new();
        let mut properties = Vec::new();
        for (index, (property, report)) in PROPERTIES.into_iter().zip(scans).enumerate() {
            let offers = || report.iter().flat_map(|report| entries(&report["offers"])).filter(|offer| offer["currency"] == "IDR");
            for offer in offers().filter(|offer| offer["official"] != true) {
                let (Some(name), Some(amount)) = (field(offer, "seller"), offer["amount"].as_f64()) else { continue };
                let at = platforms.iter().position(|known| known.name.eq_ignore_ascii_case(name)).unwrap_or_else(|| {
                    platforms.push(Platform { name: name.into(), prices: vec![None; PROPERTIES.len()], average_pct: None });
                    platforms.len() - 1
                });
                // Harga ringkas penjual lebih dulu, seperti daftar "All options". Tarif per kamar hanya
                // dipakai bila penjual itu tidak punya harga ringkas.
                let rooms = |offer: &Value| offer["conditions"].get("room").is_some();
                if rooms(offer) && offers().any(|other| {
                    other["official"] != true && !rooms(other) && field(other, "seller").is_some_and(|other| other.eq_ignore_ascii_case(name))
                }) {
                    continue;
                }
                let price = &mut platforms[at].prices[index];
                if price.is_none_or(|known| amount < known.amount) {
                    *price = Some(Price {
                        amount,
                        difference_idr: offer["comparison"]["difference_idr"].as_f64().map(hundredths),
                        difference_pct: offer["comparison"]["difference_pct"].as_f64().map(hundredths),
                        free_cancellation: offer["conditions"]["free_cancellation"].as_bool(),
                    });
                }
            }
            let lowest = platforms
                .iter()
                .filter_map(|known| Some((known.name.clone(), known.prices[index]?.difference_pct?)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            // Harga resmi yang saling bertentangan tidak punya pembanding, jadi tidak ditampilkan sebagai acuan.
            let official = lowest.as_ref().and_then(|_| {
                offers()
                    .filter(|offer| offer["official"] == true)
                    .min_by_key(|offer| offer["conditions"].get("room").is_some())?["amount"]
                    .as_f64()
            });
            let checked_at = report.as_ref().and_then(|report| {
                let at = DateTime::parse_from_rfc3339(field(report, "checked_at_wita")?).ok()?;
                Some(at.format("%Y-%m-%d %H:%M WITA").to_string())
            });
            properties.push(Scan { property, checked_at, official, lowest, offers: offers().count() });
        }
        if platforms.is_empty() {
            return None;
        }
        for platform in &mut platforms {
            let gaps: Vec<_> = platform.prices.iter().flatten().filter_map(|price| price.difference_pct).collect();
            platform.average_pct = (!gaps.is_empty()).then(|| hundredths(gaps.iter().sum::<f64>() / gaps.len() as f64));
        }
        platforms.sort_by(|a, b| a.average_pct.unwrap_or(f64::MAX).total_cmp(&b.average_pct.unwrap_or(f64::MAX)));
        Some(Self { check_in, check_out: check_in + Days::new(1), properties, platforms })
    }

    pub(crate) fn night(&self) -> NaiveDate {
        self.check_in
    }

    /// Laporan harga tampil untuk satu properti atau ketiganya. `None` bila tidak ada harga yang bisa ditampilkan.
    pub(crate) fn document(&self, only: Option<crate::sales_scope::Property>, today: NaiveDate) -> Option<crate::reports::Document> {
        use crate::{briefing::day, consent::Source, reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, shown}};
        use serde_json::json;

        let named = |scan: &Scan| only.is_none_or(|property| property.label().ends_with(scan.property));
        let label = only.map_or("GRÜN Uluwatu, Canggu, dan Ubud", |property| property.label());
        let mut out = Document::new(Kind::Prices, label, "tanggal inap WITA", self.check_in, self.check_in);
        out.sources = vec![Source::GoogleHotels];
        for (index, scan) in self.properties.iter().enumerate().filter(|(_, scan)| named(scan)) {
            let mut rows: Vec<_> = self.platforms.iter().filter_map(|platform| Some((platform.name.as_str(), platform.prices[index]?))).collect();
            rows.sort_by(|a, b| a.1.amount.total_cmp(&b.1.amount));
            let checked = scan.checked_at.as_deref().and_then(|at| at.get(..10)?.parse::<NaiveDate>().ok());
            let age = checked.map_or(0, |checked| (today - checked).num_days());
            if rows.is_empty() {
                let reason = if scan.checked_at.is_some() { "Google Hotels tidak menampilkan harga saat dipindai." } else { "Belum ada harga tersimpan untuk malam ini." };
                out.missing.push(Missing { title: format!("Harga {}", scan.property), reason: reason.into() });
            } else {
                let below: Vec<_> = rows.iter().filter(|(_, price)| price.status() == Some(UNDERCUT)).collect();
                if scan.official.is_none() {
                    out.missing.push(Missing { title: format!("Harga Situs Resmi {}", scan.property), reason: "Belum ada harga resmi yang sebanding, jadi selisih tidak dihitung.".into() });
                } else {
                    // Jumlahnya juga menjadi angka laporan, supaya kalimat di bawah dapat dicocokkan.
                    out.kpis.push(Kpi { label: format!("Penjual Undercut, {}", scan.property), unit: Unit::Count, value: json!(below.len()) });
                    let lowest = below.first().map(|(name, price)| format!("terendah {name} dengan {}", shown(&json!(price.difference_pct), Unit::Change).unwrap_or_default()));
                    out.findings.push(format!("{}, inap {}: {}.", scan.property, day(self.night()), lowest.map_or("tidak ada penjual yang tampil Undercut".into(), |lowest| format!("{} penjual tampil Undercut, {lowest}", below.len()))));
                }
                if let Some((name, _)) = below.first() {
                    out.recommendations.push(format!("Cocokkan kamar, paket, dan syarat batal {name} di {} dengan booking engine sebelum menghubungi penjualnya.", scan.property));
                }
                let official = scan.official.map(|amount| vec![json!(OFFICIAL), json!(amount), json!(0), json!(0), json!("Acuan"), json!("—")]);
                let table = Table::new(
                    &[("Penjual", Unit::Text), ("Harga tampil", Unit::Idr), ("Selisih nominal", Unit::Idr), ("Selisih", Unit::Change), ("Status harga tampil", Unit::Text), ("Syarat yang disebut", Unit::Text)],
                    official.into_iter().chain(rows.iter().map(|(name, price)| {
                        let terms = if price.free_cancellation == Some(true) { "Gratis batal" } else { "—" };
                        vec![json!(name), json!(price.amount), json!(price.difference_idr), json!(price.difference_pct), json!(price.status().unwrap_or("Tanpa pembanding")), json!(terms)]
                    })).collect(),
                );
                out.sections.push(Section::new(scan.property, table)
                    .chart(match scan.official {
                        // Harga tampil, bukan paritas tarif: syarat pembatalan dan kamarnya belum dicocokkan.
                        Some(official) if rows.iter().any(|(_, price)| price.difference_pct.is_some()) => ChartSpec::diverging(
                            &format!("Selisih harga tampil terhadap Situs Resmi, inap {}", day(self.check_in)), "Penjual mana yang tampil lebih murah dari situs resmi?", &[3],
                            &format!("Situs Resmi {}", shown(&json!(official), Unit::Idr).unwrap_or_default()),
                        ).neutral(2.0).details(&[1, 2, 4]),
                        _ => ChartSpec::ranking(&format!("Harga tampil per malam, inap {}", day(self.check_in)), "Berapa harga tampil setiap penjual?", &[1]).details(&[4]),
                    })
                    .note(format!("1 kamar, 2 dewasa, 1 malam, termasuk pajak dan biaya. Parity berarti selisihnya paling banyak 2%. {DISPLAYED}")));
            }
            if age > 0 {
                out.missing.push(Missing { title: format!("Kesegaran harga {}", scan.property), reason: format!("Harga diambil {age} hari lalu.") });
            }
            out.origins.push(Origin {
                name: "Google Hotels via SerpApi".into(),
                agent: "Rate Parity".into(),
                time: scan.checked_at.as_ref().map(|at| format!("dipindai {at}")),
                status: if rows.is_empty() || scan.official.is_none() || age > 0 { PARTIAL } else { COMPLETE }.into(),
                scope: format!("Harga tampil {}", scan.property),
            });
        }
        if out.sections.is_empty() {
            return None;
        }
        if out.findings.is_empty() {
            out.findings.push("Harga tampil tersedia, tetapi belum ada harga Situs Resmi yang sebanding.".into());
        }
        if out.recommendations.is_empty() {
            out.recommendations.push("Pertahankan harga situs resmi dan pindai ulang besok.".into());
        }
        if out.missing.iter().any(|gap| gap.title.starts_with("Kesegaran")) {
            out.recommendations.push("Ambil ulang harga sebelum mengubah rate.".into());
        }
        out.settle();
        Some(out)
    }

    /// Harga yang tampil di panel, untuk penjaga pesan ke Luna.
    pub(crate) fn figures(&self) -> String {
        self.platforms.iter().flat_map(|platform| platform.prices.iter().flatten())
            .fold(self.markdown(), |mut out, price| {
                writeln!(out, "- Harga: {:.0}", price.amount).unwrap();
                out
            })
    }

    pub(crate) fn markdown(&self) -> String {
        // Dibulatkan lebih dulu, supaya selisih kecil tertulis 0% tanpa tanda.
        let signed = |gap: f64| match gap.round() as i64 {
            0 => "0%".to_owned(),
            gap => format!("{gap:+}%"),
        };
        let percent = |value: Option<f64>| value.map_or_else(|| "—".to_owned(), signed);
        let mut out = format!(
            "## Price check Google Hotels\n\nInap {} sampai {} WITA · 1 kamar · 2 dewasa · harga tampil termasuk pajak dan biaya.\n\n",
            self.check_in, self.check_out
        );
        for scan in &self.properties {
            let Some(checked) = &scan.checked_at else {
                writeln!(out, "- {}: data belum tersedia.", scan.property).unwrap();
                continue;
            };
            if scan.is_empty() {
                writeln!(out, "- {}: Google Hotels tidak menampilkan harga. Dipindai {checked}.", scan.property).unwrap();
                continue;
            }
            let official = scan.official.map_or_else(|| "harga belum sebanding".to_owned(), |price| format!("IDR {price:.0}"));
            let lowest = scan.lowest.as_ref().map_or_else(String::new, |(name, gap)| format!(", termurah {name} {}", signed(*gap)));
            writeln!(out, "- {}: Situs Resmi {official}{lowest}. Dipindai {checked}.", scan.property).unwrap();
        }
        writeln!(out, "\n| Platform | {} | Rata-rata |\n| --- | --- | --- | --- | --- |", PROPERTIES.join(" | ")).unwrap();
        for platform in &self.platforms {
            let prices: Vec<_> = platform.prices.iter()
                .map(|price| price.map_or_else(|| "—".to_owned(), |price| match price.difference_pct {
                    Some(gap) => signed(gap),
                    None => format!("IDR {:.0}", price.amount),
                }))
                .collect();
            writeln!(out, "| {} | {} | {} |", platform.name.replace(['\n', '\r'], " ").replace('|', "\\|"), prices.join(" | "), percent(platform.average_pct)).unwrap();
        }
        out.push_str("\nPersentase adalah selisih harga platform terhadap Situs Resmi. Rata-rata memakai properti yang punya harga.\n");
        out
    }
}

pub(crate) fn coordinator(request: &str, directory: Option<&Path>, today: NaiveDate) -> String {
    let args: Vec<_> = request.split_whitespace().skip(1).collect();
    if args == ["cakupan"] {
        let dates: Vec<_> = dates(today).collect();
        let last = dates.last().unwrap_or(&today);
        let checked_at = chrono::Utc::now()
            .with_timezone(&wita())
            .format("%Y-%m-%d %H:%M:%S WITA");
        let mut answer = format!(
            "## Cakupan price check Google Hotels\n\nPeriode inap {today}–{last} WITA · pemeriksaan cakupan {checked_at}.\n"
        );
        for property in PROPERTIES {
            let count = directory.map_or(0, |dir| {
                dates
                    .iter()
                    .filter(|&&date| {
                        captured(dir, property, date).is_ok_and(|result| {
                            result["checked_at_wita"]
                                .as_str()
                                .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                                .is_some_and(|at| at.date_naive() == today)
                                && result["offers"]
                                    .as_array()
                                    .is_some_and(|offers| !offers.is_empty())
                        })
                    })
                    .count()
            });
            writeln!(
                answer,
                "- {property} · {count}/{} tanggal memiliki snapshot berisi harga dari hari ini.",
                dates.len()
            )
            .unwrap();
        }
        return answer;
    }
    if let ["semua", rest @ ..] = args.as_slice() {
        let date = match rest {
            [] => Ok(today),
            [date] => date.parse::<NaiveDate>(),
            _ => "".parse(),
        };
        return match date {
            Ok(date) => directory.and_then(|directory| PriceCheck::read(directory, date)).map_or_else(
                || format!("Price check Google Hotels · inap {date} WITA · data belum tersedia."),
                |check| check.markdown(),
            ),
            Err(_) => "Gunakan tanggal inap YYYY-MM-DD.".into(),
        };
    }
    let [property, date] = args.as_slice() else {
        return "Gunakan /harga-tampil Uluwatu YYYY-MM-DD, /harga-tampil semua, atau /harga-tampil cakupan.".into();
    };
    let Some(property) = PROPERTIES
        .iter()
        .find(|name| name.eq_ignore_ascii_case(property))
        .copied()
    else {
        return "Properti yang tersedia untuk price check adalah Uluwatu, Canggu, dan Ubud.".into();
    };
    let Ok(date) = date.parse::<NaiveDate>() else {
        return "Gunakan tanggal inap YYYY-MM-DD.".into();
    };
    let unavailable = || {
        format!("Google Hotels via SerpApi · {property} · inap {date} WITA · data belum tersedia.")
    };
    let Some(report) = directory.and_then(|directory| captured(directory, property, date).ok())
    else {
        return unavailable();
    };
    let Some(offers) = report["offers"]
        .as_array()
        .filter(|offers| !offers.is_empty())
    else {
        return unavailable();
    };
    let mut out = format!(
        "## {LABEL} · {property}\n\nSumber Google Hotels via SerpApi · inap {date}–{} WITA · pembaruan {} · snapshot {}.\n\n1 kamar · 2 dewasa · 1 malam · IDR · filter bawaan.\n\n| Penjual | Harga tampil | Selisih Rp | Selisih % | Status |\n| --- | --- | --- | --- | --- |\n",
        field(&report, "check_out").unwrap_or(""),
        field(&report, "checked_at_wita").unwrap_or(""),
        field(&report, "snapshot_id").unwrap_or(""),
    );
    for offer in offers {
        let seller = field(offer, "seller")
            .unwrap_or("")
            .replace(['\n', '\r'], " ")
            .replace('|', "\\|");
        let seller = if offer["official"] == true {
            format!("{seller} (Situs Resmi)")
        } else {
            seller
        };
        let seller = field(&offer["conditions"], "room").map_or(seller.clone(), |room| {
            let room = room.replace(['\n', '\r'], " ").replace('|', "\\|");
            format!("{} · {room}", seller)
        });
        let amount = offer["amount"].as_f64().unwrap_or_default();
        let currency = field(offer, "currency").unwrap_or("IDR");
        let comparison = &offer["comparison"];
        let delta = comparison["difference_idr"]
            .as_f64()
            .map_or(String::new(), |n| format!("{n:+.2}"));
        let percent = comparison["difference_pct"]
            .as_f64()
            .map_or(String::new(), |n| format!("{n:+.2}%"));
        let status = field(comparison, "status").unwrap_or("");
        writeln!(
            out,
            "| {seller} | {currency} {amount:.2} | {delta} | {percent} | {status} |"
        )
        .unwrap();
    }
    out.push_str("\nSelisih dan status tersedia bila ada harga Situs Resmi yang sebanding, dengan basis pajak dan biaya terkonfirmasi.");
    out
}

pub fn replay(input: &str) -> Result<Value> {
    report(&serde_json::from_str(input)?, true)
}

pub fn plan(start: NaiveDate) -> Value {
    let dates: Vec<_> = dates(start).collect();
    json!({"properties": PROPERTIES, "check_in_dates_wita": dates, "searches": dates.len() * PROPERTIES.len()})
}

/// Penjual termurah satu malam terhadap Situs Resmi pada pengambilan yang sama.
struct Lowest {
    seller: String,
    gap: f64,
    status: &'static str,
}

/// Satu malam di satu properti: kapan dibaca, dan penjual termurahnya bila ada harga resmi yang sebanding.
#[derive(Default)]
struct Spot {
    taken: Option<NaiveDate>,
    lowest: Option<Lowest>,
}

/// Selisih penjual termurah untuk 90 malam inap, dari cuplikan yang sudah tersimpan. Malam tanpa cuplikan, tanpa penawaran,
/// atau tanpa harga resmi yang sebanding tetap kosong.
pub(crate) struct PriceNights {
    rows: Vec<(NaiveDate, [Spot; 3])>,
    /// Malam yang punya harga penjual, jadi rinciannya dapat dibuka.
    pub(crate) open: Vec<NaiveDate>,
}

/// Brief AI Office: 30 malam terdekat dibaca setiap hari, malam 31 sampai 90 setiap Senin.
const NIGHTS: usize = 90;
const DAILY: usize = 30;

impl PriceNights {
    /// Seluruh malam yang dapat dipilih di kalendernya.
    pub(crate) fn range(&self) -> crate::sales_scope::DateRange {
        crate::sales_scope::DateRange { start: self.rows[0].0, end: self.rows[self.rows.len() - 1].0 }
    }

    /// `None` bila tidak satu pun malam punya harga tersimpan.
    pub(crate) fn read(directory: &Path, today: NaiveDate) -> Option<Self> {
        let mut open = Vec::new();
        let rows = today.iter_days().take(NIGHTS).map(|night| {
            let mut spots = <[Spot; 3]>::default();
            if let Some(check) = PriceCheck::read(directory, night) {
                open.push(night);
                for (at, scan) in check.properties.iter().enumerate() {
                    spots[at].taken = scan.checked_at.as_deref().and_then(|at| at.get(..10)?.parse().ok());
                    spots[at].lowest = check.platforms.iter()
                        .filter_map(|platform| platform.prices[at].map(|price| (platform, price)))
                        .filter_map(|(platform, price)| Some(Lowest { seller: platform.name.clone(), gap: price.difference_pct?, status: price.status()? }))
                        .min_by(|a, b| a.gap.total_cmp(&b.gap));
                }
            }
            (night, spots)
        }).collect();
        (!open.is_empty()).then_some(Self { rows, open })
    }

    fn known(&self, at: usize) -> impl Iterator<Item = (NaiveDate, &Lowest)> {
        self.rows.iter().filter_map(move |(night, spots)| Some((*night, spots[at].lowest.as_ref()?)))
    }

    /// Menyisipkan kalender 90 malam di `place`, beserta angka dan temuannya untuk satu properti atau ketiganya. Barisnya
    /// selalu ketiga properti. Satu malam bukan pola, jadi tidak digambar.
    pub(crate) fn extend(&self, out: &mut crate::reports::Document, place: usize, only: Option<crate::sales_scope::Property>, today: NaiveDate) {
        use crate::{briefing::day, reports::{ChartSpec, Kpi, Missing, Section, Table, Unit, shown, span}};

        if (0..PROPERTIES.len()).flat_map(|at| self.known(at)).map(|(night, _)| night).collect::<std::collections::BTreeSet<_>>().len() < 2 {
            return;
        }
        let mine: Vec<_> = PROPERTIES.into_iter().enumerate().filter(|(_, name)| only.is_none_or(|property| property.label().ends_with(name))).collect();
        let sellers = PROPERTIES.map(|name| format!("Termurah {name}"));
        let mut columns = vec![("Tanggal inap", Unit::Text)];
        columns.extend(PROPERTIES.map(|name| (name, Unit::Change)));
        columns.extend(sellers.iter().map(|name| (name.as_str(), Unit::Text)));
        let table = Table::new(&columns, self.rows.iter().map(|(night, spots)| {
            std::iter::once(json!(night.to_string()))
                .chain(spots.iter().map(|spot| json!(spot.lowest.as_ref().map(|found| found.gap))))
                .chain(spots.iter().map(|spot| json!(spot.lowest.as_ref().map_or("—", |found| found.seller.as_str()))))
                .collect()
        }).collect());
        let count = |at: usize, status: &str| self.known(at).filter(|(_, found)| found.status == status).count();
        let nights = |at: usize| self.known(at).count();
        let (total, below, equal) = mine.iter().fold((0, 0, 0), |sum, (at, _)| (sum.0 + nights(*at), sum.1 + count(*at, UNDERCUT), sum.2 + count(*at, PARITY)));
        if total > 0 {
            let scope = if let [(_, name)] = mine[..] { name } else { "semua properti" };
            out.kpis.push(Kpi { label: format!("Malam Undercut, {scope}"), unit: Unit::Count, value: json!(below) });
            out.kpis.push(Kpi { label: format!("Malam Parity, {scope}"), unit: Unit::Percent, value: json!(equal as f64 / total as f64 * 100.0) });
        }
        for (at, name) in &mine {
            let (known, below) = (nights(*at), count(*at, UNDERCUT));
            let Some((night, worst)) = self.known(*at).min_by(|a, b| a.1.gap.total_cmp(&b.1.gap)).filter(|_| below > 0) else { continue };
            let gap = shown(&json!(worst.gap), Unit::Change).unwrap_or_default();
            out.findings.push(format!("Selisih terjauh di {name}: {}, {gap} di {}. Undercut pada {below} dari {known} malam yang sebanding.", day(night), worst.seller));
        }
        if mine.iter().any(|(at, _)| nights(*at) < NIGHTS) {
            let found = mine.iter().map(|(at, name)| format!("{name} {}", nights(*at))).collect::<Vec<_>>().join(", ");
            out.missing.push(Missing { title: "Harga per malam inap".into(), reason: format!("Dari {NIGHTS} malam ke depan, yang punya harga sebanding: {found}.") });
        }
        // Umur setiap malam dibaca terhadap jadwalnya sendiri, supaya malam jauh yang dibaca Senin tidak disebut usang.
        let ages = |late: bool| self.rows.iter().enumerate().flat_map(move |(ahead, (_, spots))| {
            taken(spots, only).map(move |taken| (today - taken).num_days()).filter(move |age| !late || *age > if ahead < DAILY { 0 } else { 7 })
        });
        if let Some(oldest) = ages(true).max() {
            out.missing.push(Missing { title: "Kesegaran harga per malam".into(), reason: format!("{} malam memakai harga yang lebih lama dari jadwalnya. Tertua diambil {oldest} hari lalu.", ages(true).count()) });
        }
        let all = || self.rows.iter().flat_map(|(_, spots)| spots.iter().filter_map(|spot| spot.taken));
        let when = all().min().zip(all().max()).map_or_else(String::new, |(oldest, newest)| span(oldest, newest));
        let told = PROPERTIES.iter().enumerate().map(|(at, name)| format!("{name} {} dari {}", count(at, UNDERCUT), nights(at))).collect::<Vec<_>>().join(", ");
        out.sections.insert(place, Section::new("Kalender harga 90 malam", table)
            .chart(ChartSpec::calendar("Selisih penjual termurah terhadap Situs Resmi, 90 malam ke depan", "Malam mana yang tampil lebih murah di penjual lain?", &[1, 2, 3], OFFICIAL).neutral(2.0).details(&[4, 5, 6]))
            .note(format!("Setiap kotak membandingkan penjual termurah dengan Situs Resmi pada pengambilan yang sama, diambil {when}. Undercut berarti lebih dari 2% di bawah Situs Resmi. Malam Undercut: {told}. Malam tanpa harga hanya ada di kalendernya. {DISPLAYED}")));
        out.settle();
    }
}

/// Tanggal pengambilan malam yang punya harga sebanding, untuk properti yang dilaporkan.
fn taken(spots: &[Spot; 3], only: Option<crate::sales_scope::Property>) -> impl Iterator<Item = NaiveDate> {
    spots.iter().zip(PROPERTIES).filter(move |(spot, name)| spot.lowest.is_some() && only.is_none_or(|property| property.label().ends_with(name))).filter_map(|(spot, _)| spot.taken)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Snapshot {
        serde_json::from_str(include_str!("../fixtures/google-hotels-snapshot.json")).unwrap()
    }

    /// Cuplikan buatan: harga resmi 1.000.000 dan selisih persen setiap penjual. Daftar kosong berarti tanpa penawaran.
    fn capture(folder: &Path, property: &str, night: &str, fetched: &str, sellers: &[(&str, f64)]) {
        let offer = |name: &str, amount: f64| json!({"source": name, "total_rate": {"extracted_after_taxes_fees": amount}});
        let night: NaiveDate = night.parse().unwrap();
        let mut official = offer(OFFICIAL, 1_000_000.0);
        official["official"] = json!(true);
        let snapshot = json!({"property": property, "check_in": night, "fetched_at": format!("{fetched}T06:00:00Z"), "response": {
            "name": format!("Grün {property}"), "search_metadata": {"id": "uji", "status": "Success", "processed_at": format!("{fetched}T06:00:00Z")},
            "search_parameters": {"engine": "google_hotels", "gl": "id", "currency": "IDR", "check_in_date": night, "check_out_date": night + Days::new(1), "adults": 2, "children": 0},
            "featured_prices": if sellers.is_empty() { json!([]) } else { json!([official]) },
            "prices": sellers.iter().map(|(name, gap)| offer(name, 1_000_000.0 * (1.0 + gap / 100.0))).collect::<Vec<_>>(),
        }});
        fs::write(folder.join(format!("{property}-{night}.json")), snapshot.to_string()).unwrap();
    }

    #[test]
    fn price_nights_keep_gaps_empty_and_name_the_furthest_night() {
        use crate::sales_scope::Property;
        let folder = tempfile::tempdir().unwrap();
        let today: NaiveDate = "2026-12-31".parse().unwrap();
        capture(folder.path(), "Canggu", "2026-12-31", "2026-12-31", &[("Agoda", -1.0), ("Traveloka", 6.0)]);
        assert!(PriceNights::read(folder.path(), today).is_some_and(|nights| nights.open == [today]));
        capture(folder.path(), "Canggu", "2027-01-01", "2026-12-31", &[("Agoda", -5.0), ("Traveloka", -12.0)]);
        capture(folder.path(), "Canggu", "2027-01-02", "2026-12-31", &[]);
        capture(folder.path(), "Canggu", "2027-01-04", "2026-12-29", &[("Agoda", 4.0)]);
        capture(folder.path(), "Uluwatu", "2026-12-31", "2026-12-31", &[("Agoda", 0.0)]);
        let nights = PriceNights::read(folder.path(), today).unwrap();
        let report = |only| {
            let mut out = PriceCheck::read(folder.path(), today).unwrap().document(only, today).unwrap();
            let end = out.sections.len();
            nights.extend(&mut out, end, only, today);
            out.validate().unwrap();
            serde_json::to_value(&out).unwrap()
        };
        let one = report(Some(Property::Canggu));
        let section = one["sections"].as_array().unwrap().last().unwrap();
        // Selalu 90 malam dan tiga properti. Malam tanpa penawaran (2 Januari) dan tanpa cuplikan (3 Januari) tetap kosong.
        let rows = section["table"]["rows"].as_array().unwrap();
        assert_eq!((rows.len(), &rows[89][0]), (90, &json!("2027-03-30")));
        assert_eq!(rows[..5], [
            json!(["2026-12-31", 0.0, -1.0, null, "Agoda", "Agoda", "—"]), json!(["2027-01-01", null, -12.0, null, "—", "Traveloka", "—"]),
            json!(["2027-01-02", null, null, null, "—", "—", "—"]), json!(["2027-01-03", null, null, null, "—", "—", "—"]), json!(["2027-01-04", null, 4.0, null, "—", "Agoda", "—"]),
        ]);
        assert!(one["findings"].as_array().unwrap().iter().any(|text| text == "Selisih terjauh di Canggu: 1 Januari 2027, −12% di Traveloka. Undercut pada 1 dari 3 malam yang sebanding."), "{}", one["findings"]);
        let kpi = |document: &Value, name: &str| document["kpis"].as_array().unwrap().iter().find(|kpi| kpi["label"] == name).unwrap()["value"].as_f64().unwrap();
        assert_eq!((kpi(&one, "Malam Undercut, Canggu"), kpi(&one, "Malam Parity, Canggu").round()), (1.0, 33.0));
        assert_eq!(one["status"], "parsial");
        assert!(one["missing"].as_array().unwrap().iter().any(|gap| gap["title"] == "Harga per malam inap" && gap["reason"] == "Dari 90 malam ke depan, yang punya harga sebanding: Canggu 3."), "{}", one["missing"]);
        assert!(one["missing"].as_array().unwrap().iter().any(|gap| gap["title"] == "Kesegaran harga per malam" && gap["reason"] == "1 malam memakai harga yang lebih lama dari jadwalnya. Tertua diambil 2 hari lalu."), "{}", one["missing"]);
        // Ketiga properti dijumlah bila laporannya untuk semuanya.
        let all = report(None);
        assert_eq!((kpi(&all, "Malam Undercut, semua properti"), kpi(&all, "Malam Parity, semua properti")), (1.0, 50.0));
        // Malam jauh dibaca setiap Senin, jadi umur sampai tujuh hari masih sesuai jadwal.
        capture(folder.path(), "Canggu", "2027-02-10", "2026-12-28", &[("Agoda", 1.0)]);
        let far = PriceNights::read(folder.path(), today).unwrap();
        let mut out = PriceCheck::read(folder.path(), today).unwrap().document(None, today).unwrap();
        far.extend(&mut out, 0, None, today);
        assert!(out.missing.iter().any(|gap| gap.reason.starts_with("1 malam memakai harga yang lebih lama")));
    }

    #[test]
    fn a_seller_is_named_by_the_exact_two_percent_rule() {
        use crate::sales_scope::Property;
        let folder = tempfile::tempdir().unwrap();
        let today: NaiveDate = "2026-12-31".parse().unwrap();
        capture(folder.path(), "Ubud", "2026-12-31", "2026-12-31", &[("Agoda", -2.001), ("Traveloka", -2.0), ("Expedia", 2.0), ("Trip.com", 2.001)]);
        let out = PriceCheck::read(folder.path(), today).unwrap().document(Some(Property::Ubud), today).unwrap();
        out.validate().unwrap();
        let rows = serde_json::to_value(&out).unwrap()["sections"][0]["table"]["rows"].clone();
        let told: Vec<_> = rows.as_array().unwrap().iter().map(|row| (row[0].as_str().unwrap(), row[2].as_f64().unwrap(), row[4].as_str().unwrap())).collect();
        assert_eq!(told, [(OFFICIAL, 0.0, "Acuan"), ("Agoda", -20_010.0, "Undercut"), ("Traveloka", -20_000.0, "Parity"), ("Expedia", 20_000.0, "Parity"), ("Trip.com", 20_010.0, "Website unggul")]);
    }

    #[test]
    fn compares_only_the_displayed_price_and_deduplicates_promotional_copy() {
        let mut snapshot = fixture();
        snapshot.response["name"] = json!("Grün Uluwatu");
        snapshot.response["search_metadata"]["processed_at"] = json!("2026-12-22T06:00:00Z");
        let offer = |seller, displayed, after: Option<u64>, before: Option<u64>| {
            json!({
                "source": seller, "total_rate": {
                    "extracted_display_price": displayed, "extracted_after_taxes_fees": after,
                    "extracted_before_taxes_fees": before,
                }
            })
        };
        let mut official = offer("Grün Uluwatu", 1000000, Some(1000000), Some(900000));
        official["official"] = json!(true);
        let edge = offer("Ambang", 980000, Some(980000), Some(850000));
        let mut promoted = edge.clone();
        promoted["benefits"] = json!("Teks promosi penjual");
        snapshot.response["featured_prices"] = json!([promoted]);
        snapshot.response["prices"] = json!([
            official,
            edge,
            offer("Bawah", 979999, Some(979999), Some(850000)),
            offer("Atas", 1020001, Some(1020001), Some(900000)),
            offer("Pajak berbeda", 950000, Some(1045000), Some(950000)),
            {"source": "Basis tak diketahui", "total_rate": {"extracted_lowest": 950000}},
            offer("Basis pasar ID", 1005000, None, None),
        ]);
        let report = report(&snapshot, false).unwrap();
        let offers = report["offers"].as_array().unwrap();
        assert_eq!(offers.len(), 7);
        let find = |seller| offers.iter().find(|row| row["seller"] == seller).unwrap();
        assert_eq!(find("Ambang")["comparison"]["status"], "Parity");
        assert_eq!(find("Ambang")["comparison"]["difference_idr"], -20000.0);
        assert_eq!(find("Bawah")["comparison"]["status"], "Undercut");
        assert_eq!(find("Atas")["comparison"]["status"], "Website unggul");
        assert!(find("Basis tak diketahui")["comparison"].is_null());
        assert_eq!(find("Basis pasar ID")["comparison"]["status"], "Parity");
        assert_eq!(find("Pajak berbeda")["amount"], 950000.0);
        // A seller's displayed pre-tax amount cannot use the official after-tax reference.
        assert!(find("Pajak berbeda")["comparison"].is_null());
    }

    #[test]
    fn the_price_check_compares_each_property_with_its_own_website() {
        let offer = |seller: &str, room: Option<&str>, amount: f64, gap: Option<f64>| {
            let conditions = room.map_or_else(|| json!({}), |room| json!({"room": room}));
            json!({"seller": seller, "official": gap.is_none(), "conditions": conditions, "currency": "IDR", "amount": amount,
                "comparison": gap.map(|gap| json!({"difference_idr": 0.0, "difference_pct": gap}))})
        };
        let scan = |offers: Vec<Value>| Some(json!({"checked_at_wita": "2026-12-30T13:10:00+08:00", "offers": offers}));
        let night = "2026-12-30".parse().unwrap();
        let check = PriceCheck::build(night, &[
            scan(vec![offer("Grün", None, 1000.0, None), offer("Agoda", None, 900.0, Some(-10.0)),
                offer("Agoda", Some("Cube"), 500.0, Some(-50.0)), offer("Trip.com", None, 1100.0, Some(10.0))]),
            scan(vec![offer("Grün", None, 500.0, None), offer("agoda", None, 400.0, Some(-20.0)), offer("Klook", Some("Studio"), 450.0, Some(-10.0))]),
            None,
        ]).unwrap();
        let rows: Vec<_> = check.platforms.iter().map(|row| (row.name.as_str(), row.average_pct)).collect();
        assert_eq!(rows, [("Agoda", Some(-15.0)), ("Klook", Some(-10.0)), ("Trip.com", Some(10.0))]);
        assert_eq!(check.platforms[0].prices[0].unwrap().amount, 900.0, "harga ringkas, bukan tarif satu kamar");
        assert_eq!(check.properties[1].lowest, Some(("Agoda".into(), -20.0)));
        assert_eq!((check.properties[0].official, check.properties[2].official), (Some(1000.0), None));
        let text = check.markdown();
        assert!(text.contains("| Agoda | -10% | -20% | — | -15% |") && text.contains("- Ubud: data belum tersedia."), "{text}");
        assert!(PriceCheck::build(night, &[None, None, None]).is_none());
        // Briefing membandingkan harga baru dengan harga yang pernah disimpan sebagai JSON.
        for step in 1..400 {
            let gap = |part: i32| Some(-100.0 / 7.0 * f64::from(step * part) / 13.0);
            let check = PriceCheck::build(night, &[scan(vec![offer("Agoda", None, 900.0, gap(1))]), scan(vec![offer("Agoda", None, 800.0, gap(3))]), None]);
            let fresh = json!(check);
            assert_eq!(serde_json::from_str::<Value>(&fresh.to_string()).unwrap(), fresh);
        }
        let partial = PriceCheck::build(night, &[scan(vec![]), scan(vec![offer("Grün", None, 500.0, None), offer("Agoda", None, 400.0, Some(-20.0))]), None]).unwrap();
        assert!(partial.properties[0].is_empty() && !partial.properties[1].is_empty() && !partial.properties[2].is_empty());
        assert!(partial.markdown().contains("- Uluwatu: Google Hotels tidak menampilkan harga. Dipindai 2026-12-30 13:10 WITA."));
    }

    #[test]
    fn deduplicates_sections_but_keeps_distinct_rates_and_exact_boundaries() {
        let result = report(&fixture(), true).unwrap();
        let offers = result["offers"].as_array().unwrap();
        let find = |seller: &str| offers.iter().find(|o| o["seller"] == seller).unwrap();
        assert_eq!(offers.len(), 10);
        assert_eq!(
            offers
                .iter()
                .filter(|o| o["seller"] == "Booking.com")
                .count(),
            2
        );
        assert_eq!(
            offers
                .iter()
                .filter(|o| o["seller"] == "Hotel Partner")
                .count(),
            2
        );
        assert_eq!(
            find("Booking.com")["comparison"]["difference_idr"],
            -20_000.0
        );
        assert_eq!(find("Booking.com")["comparison"]["difference_pct"], -2.0);
        assert_eq!(find("Booking.com")["comparison"]["status"], "Parity");
        assert_eq!(find("Traveloka")["comparison"]["difference_pct"], 2.0);
        assert_eq!(find("Traveloka")["comparison"]["status"], "Parity");
        assert_eq!(find("Agoda")["comparison"]["status"], "Undercut");
        assert_eq!(find("Trip.com")["comparison"]["status"], "Website unggul");
        assert_eq!(
            find("Hotel Partner")["comparison"]["seller_basis"],
            "per_night"
        );
        assert!(find("Expedia")["comparison"].is_null());
        assert!(find("Different currency")["comparison"].is_null());
        assert_eq!(find("Different currency")["prices"][0]["currency"], "USD");
        assert_eq!(result["fetched_at_wita"], "2026-12-17T20:00:00+08:00");
        assert_eq!(
            result["rate_equivalence"],
            "Kesetaraan tarif belum diketahui"
        );
    }

    #[test]
    fn preserves_available_prices_without_official_or_clear_basis() {
        let mut snapshot = fixture();
        snapshot.response["featured_prices"] = json!([]);
        snapshot.response["prices"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "source": "Display only", "total_rate": {"extracted_display_price":950000}
            }));
        let result = report(&snapshot, true).unwrap();
        for offer in entries(&result["offers"]) {
            assert!(!offer["prices"].as_array().unwrap().is_empty());
            assert!(offer["comparison"].is_null());
            assert_eq!(offer["reason"], "Pembanding Situs Resmi tidak tersedia");
        }
        snapshot.response["search_parameters"]["adults"] = json!(3);
        assert!(report(&snapshot, true).is_err());
    }

    #[test]
    fn nested_room_rates_inherit_seller_currency() {
        let mut snapshot = fixture();
        snapshot.response["prices"] = json!([{
            "source": "USD seller", "currency": "USD",
            "rooms": [{"name": "Cabin", "rates": [{
                "total_rate": {"extracted_after_taxes_fees": 100}
            }]}]
        }]);
        let result = report(&snapshot, true).unwrap();
        let offer = entries(&result["offers"])
            .find(|offer| offer["seller"] == "USD seller")
            .unwrap();
        assert_eq!(offer["prices"][0]["currency"], "USD");
        assert_eq!(offer["prices"][0]["amount"], 100.0);
        assert!(offer["comparison"].is_null());
    }

    #[test]
    fn official_conflict_requires_same_tax_basis_and_suppresses_parity() {
        let mut snapshot = fixture();
        snapshot.response["featured_prices"][0]["rate_per_night"] =
            json!({"extracted_before_taxes_fees": 900_000});
        let result = report(&snapshot, true).unwrap();
        assert_eq!(result["official_price_conflict"], false);
        assert_eq!(result["offers"][1]["comparison"]["status"], "Parity");

        snapshot.response["featured_prices"][0]["rate_per_night"]["extracted_after_taxes_fees"] =
            json!(900_000);
        let result = report(&snapshot, true).unwrap();
        assert_eq!(result["official_price_conflict"], true);
        let official = &result["offers"][0];
        assert_eq!(official["price_conflict"], true);
        assert_eq!(official["prices"][0]["amount"], 1_000_000.0);
        assert_eq!(official["prices"][1]["amount"], 900_000.0);
        assert!(entries(&result["offers"]).all(|offer| offer["comparison"].is_null()));
        assert_eq!(
            result["offers"][1]["reason"],
            "Harga Situs Resmi bertentangan pada basis pajak/biaya yang sama"
        );
    }

    #[test]
    fn official_summary_survives_unpriced_rooms_as_one_seller_offer() {
        let mut snapshot = fixture();
        snapshot.response["featured_prices"][0]["rooms"] = json!([
            {"name": "Cabin", "rates": [{"free_cancellation": true}]},
            {"name": "Villa"}
        ]);
        let result = report(&snapshot, true).unwrap();
        let official = entries(&result["offers"])
            .filter(|offer| offer["official"] == true)
            .collect::<Vec<_>>();
        assert_eq!(official.len(), 3);
        assert_eq!(official[0]["conditions"]["room"], "Cabin");
        assert_eq!(official[1]["conditions"]["room"], "Villa");
        assert!(official[0]["prices"].as_array().unwrap().is_empty());
        assert!(official[1]["prices"].as_array().unwrap().is_empty());
        assert!(official[2]["conditions"].get("room").is_none());
        assert_eq!(official[2]["prices"][0]["amount"], 1_000_000.0);
        let booking = entries(&result["offers"])
            .find(|offer| offer["seller"] == "Booking.com")
            .unwrap();
        assert_eq!(booking["comparison"]["status"], "Parity");

        snapshot.response["featured_prices"][0]["total_rate"] =
            json!({"extracted_before_taxes_fees": 1_000_000});
        let result = report(&snapshot, true).unwrap();
        let booking = entries(&result["offers"])
            .find(|offer| offer["seller"] == "Booking.com")
            .unwrap();
        assert!(booking["comparison"].is_null());
    }

    #[test]
    fn conflicting_official_prices_in_separate_rows_hold_classification() {
        let mut snapshot = fixture();
        snapshot.response["prices"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "source": "Situs Resmi",
                "total_rate": { "extracted_after_taxes_fees": 995_000 }
            }));
        let result = report(&snapshot, true).unwrap();
        assert_eq!(result["official_price_conflict"], true);
        assert_eq!(
            entries(&result["offers"])
                .filter(|offer| offer["official"] == true)
                .count(),
            2
        );
        assert!(entries(&result["offers"]).all(|offer| offer["comparison"].is_null()));
    }

    #[test]
    fn keeps_priced_summary_and_room_rates() {
        let mut snapshot = fixture();
        snapshot.response["prices"] = json!([{
            "source": "Hotel Partner",
            "total_rate": { "extracted_after_taxes_fees": 980_000 },
            "rooms": [{
                "name": "Cabin",
                "rates": [{ "total_rate": { "extracted_after_taxes_fees": 990_000 } }]
            }]
        }]);
        let result = report(&snapshot, true).unwrap();
        let partner = entries(&result["offers"])
            .filter(|offer| offer["seller"] == "Hotel Partner")
            .collect::<Vec<_>>();
        assert_eq!(partner.len(), 2);
        assert_eq!(partner[0]["conditions"]["room"], "Cabin");
        assert_eq!(partner[0]["prices"][0]["amount"], 990_000.0);
        assert_eq!(partner[1]["prices"][0]["amount"], 980_000.0);
    }

    #[test]
    fn plan_uses_wita_day_and_extends_only_on_monday() {
        let monday = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let tuesday = monday + Days::new(1);
        assert_eq!(plan(monday)["searches"], 270);
        assert_eq!(plan(tuesday)["searches"], 90);
        assert_eq!(dates(monday).last(), Some(monday + Days::new(89)));
        assert_eq!(dates(tuesday).last(), Some(tuesday + Days::new(29)));
        assert_eq!(dates(monday).next(), Some(monday));
    }
}
