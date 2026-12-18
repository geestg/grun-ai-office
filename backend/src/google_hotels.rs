use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, Days, FixedOffset, NaiveDate, Weekday};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const LABEL: &str = "Perbandingan harga tampil Google Hotels";
const PROPERTIES: [&str; 3] = ["Uluwatu", "Canggu", "Ubud"];

#[derive(Deserialize)]
pub struct Snapshot {
    property: String,
    check_in: NaiveDate,
    fetched_at: DateTime<FixedOffset>,
    response: Value,
}

fn wita() -> FixedOffset {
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

fn report(snapshot: &Snapshot) -> Result<Value> {
    ensure!(
        PROPERTIES.contains(&snapshot.property.as_str()),
        "Properti tidak didukung"
    );
    let response = &snapshot.response;
    ensure!(
        response["search_metadata"]["status"] == "Success" && response.get("error").is_none(),
        "Snapshot SerpApi gagal"
    );
    let parameters = &response["search_parameters"];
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
        "source": "Google Hotels via SerpApi", "snapshot_id": response["search_metadata"]["id"],
        "official_price_conflict": official_price_conflict, "offers": listings,
    }))
}

pub fn replay(input: &str) -> Result<Value> {
    report(&serde_json::from_str(input)?)
}

pub fn plan(start: NaiveDate) -> Value {
    let dates: Vec<_> = dates(start).collect();
    json!({"properties": PROPERTIES, "check_in_dates_wita": dates, "searches": dates.len() * PROPERTIES.len()})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Snapshot {
        serde_json::from_str(include_str!("../fixtures/google-hotels-snapshot.json")).unwrap()
    }

    #[test]
    fn deduplicates_sections_but_keeps_distinct_rates_and_exact_boundaries() {
        let result = report(&fixture()).unwrap();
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
        let result = report(&snapshot).unwrap();
        for offer in entries(&result["offers"]) {
            assert!(!offer["prices"].as_array().unwrap().is_empty());
            assert!(offer["comparison"].is_null());
            assert_eq!(offer["reason"], "Pembanding Situs Resmi tidak tersedia");
        }
        snapshot.response["search_parameters"]["adults"] = json!(3);
        assert!(report(&snapshot).is_err());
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
        let result = report(&snapshot).unwrap();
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
        let result = report(&snapshot).unwrap();
        assert_eq!(result["official_price_conflict"], false);
        assert_eq!(result["offers"][1]["comparison"]["status"], "Parity");

        snapshot.response["featured_prices"][0]["rate_per_night"]["extracted_after_taxes_fees"] =
            json!(900_000);
        let result = report(&snapshot).unwrap();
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
        let result = report(&snapshot).unwrap();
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
        let result = report(&snapshot).unwrap();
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
        let result = report(&snapshot).unwrap();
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
        let result = report(&snapshot).unwrap();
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
