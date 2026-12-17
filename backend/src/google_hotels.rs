use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, Days, FixedOffset, NaiveDate, Utc, Weekday};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{env, io::Write, time::Duration};

const ENDPOINT: &str = "https://serpapi.com/search.json";
const LABEL: &str = "Perbandingan harga tampil Google Hotels";
const PROPERTIES: [(&str, &str); 3] = [
    ("Uluwatu", "GRUN_GOOGLE_HOTELS_ULUWATU_TOKEN"),
    ("Canggu", "GRUN_GOOGLE_HOTELS_CANGGU_TOKEN"),
    ("Ubud", "GRUN_GOOGLE_HOTELS_UBUD_TOKEN"),
];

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

fn add_offer(offers: &mut Vec<Offer>, seller: &Value, room: &Value, rate: &Value, currency: &str) {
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

fn comparison(offer: &Offer, all: &[Offer]) -> Option<Value> {
    for quote in &offer.prices {
        let reference = all
            .iter()
            .filter(|candidate| candidate.official)
            .flat_map(|candidate| &candidate.prices)
            .filter(|candidate| comparable(quote, candidate))
            .min_by_key(|candidate| (candidate.amount, candidate.basis != quote.basis));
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

pub fn report(snapshot: &Snapshot, synthetic: bool) -> Result<Value> {
    ensure!(
        PROPERTIES.iter().any(|(p, _)| *p == snapshot.property),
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
            && (parameters["children"].is_null()
                || parameters["children"] == 0
                || parameters["children"] == "0"),
        "Parameter snapshot tidak sesuai"
    );
    let mut offers = Vec::new();
    for seller in entries(&response["featured_prices"]).chain(entries(&response["prices"])) {
        if entries(&seller["rooms"]).next().is_none() {
            add_offer(&mut offers, seller, &Value::Null, seller, "IDR");
            continue;
        }
        for room in entries(&seller["rooms"]) {
            if entries(&room["rates"]).next().is_none() {
                add_offer(&mut offers, seller, room, room, "IDR");
            }
            for rate in entries(&room["rates"]) {
                add_offer(&mut offers, seller, room, rate, "IDR");
            }
        }
    }
    let has_official = offers
        .iter()
        .any(|offer| offer.official && !offer.prices.is_empty());
    let listings: Vec<_> = offers.iter().map(|offer| {
        let prices: Vec<_> = offer.prices.iter().map(|p| json!({
            "amount": p.amount as f64 / 100.0, "currency": p.currency, "basis": p.basis, "taxes_fees": p.taxes
        })).collect();
        let comparison = (!offer.official).then(|| comparison(offer, &offers)).flatten();
        let reason = if offer.official || comparison.is_some() { None } else if !has_official {
            Some("Pembanding Situs Resmi tidak tersedia")
        } else {
            Some("Harga, mata uang, atau basis pajak/biaya tidak sebanding")
        };
        json!({
            "seller": offer.seller, "official": offer.official, "prices": prices,
            "conditions": offer.conditions, "comparison": comparison, "reason": reason,
        })
    }).collect();
    Ok(json!({
        "title": LABEL, "rate_equivalence": "Kesetaraan tarif belum diketahui",
        "synthetic": synthetic, "property": snapshot.property, "check_in": check_in, "check_out": check_out,
        "nights": 1, "rooms": 1, "adults": 2, "children": 0, "currency": "IDR", "market": "ID",
        "fetched_at_wita": snapshot.fetched_at.with_timezone(&wita()).to_rfc3339(),
        "source": "Google Hotels via SerpApi", "snapshot_id": response["search_metadata"]["id"],
        "offers": listings,
    }))
}

pub fn replay(input: &str) -> Result<Value> {
    report(&serde_json::from_str(input)?, true)
}

pub fn plan(start: NaiveDate) -> Value {
    let dates: Vec<_> = dates(start).collect();
    json!({"properties": PROPERTIES.map(|(property, _)| property), "check_in_dates_wita": dates, "searches": dates.len() * PROPERTIES.len()})
}

pub async fn collect() -> Result<()> {
    let api_key = env::var("SERPAPI_API_KEY")
        .ok()
        .filter(|key| !key.trim().is_empty())
        .context("SERPAPI_API_KEY belum tersedia")?;
    let properties = PROPERTIES
        .map(|(property, key)| {
            env::var(key)
                .ok()
                .filter(|token| !token.trim().is_empty())
                .map(|token| (property, token))
                .with_context(|| format!("{key} belum tersedia"))
        })
        .into_iter()
        .collect::<Result<Vec<_>>>()?;
    let today = Utc::now().with_timezone(&wita()).date_naive();
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(45))
        .build()?;
    let mut failed = 0;
    for check_in in dates(today) {
        for (property, token) in &properties {
            let result = capture(&client, property, token, &api_key, check_in).await;
            let line = match result {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    failed += 1;
                    json!({"property": property, "check_in": check_in, "error": error.to_string()})
                }
            };
            writeln!(std::io::stdout().lock(), "{line}")?;
        }
    }
    ensure!(failed == 0, "{failed} snapshot gagal");
    Ok(())
}

async fn capture(
    client: &reqwest::Client,
    property: &str,
    token: &str,
    api_key: &str,
    check_in: NaiveDate,
) -> Result<Value> {
    let query = format!("Grün {property}");
    let in_date = check_in.to_string();
    let out_date = (check_in + Days::new(1)).to_string();
    let result = client
        .get(ENDPOINT)
        .query(&[
            ("engine", "google_hotels"),
            ("q", &query),
            ("property_token", token),
            ("check_in_date", &in_date),
            ("check_out_date", &out_date),
            ("adults", "2"),
            ("children", "0"),
            ("currency", "IDR"),
            ("gl", "id"),
            ("hl", "id"),
            ("api_key", api_key),
            ("no_cache", "true"),
        ])
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("Request SerpApi gagal"))?;
    ensure!(
        result.status().is_success(),
        "SerpApi HTTP {}",
        result.status().as_u16()
    );
    let response: Value = result
        .json()
        .await
        .map_err(|_| anyhow::anyhow!("Respons SerpApi tidak valid"))?;
    let expected = format!("grün {property}").to_lowercase().replace('ü', "u");
    ensure!(
        field(&response, "name")
            .is_some_and(|name| name.to_lowercase().replace('ü', "u").contains(&expected)),
        "Identitas properti pada snapshot tidak cocok"
    );
    report(
        &Snapshot {
            property: property.into(),
            check_in,
            fetched_at: Utc::now().with_timezone(&wita()),
            response,
        },
        false,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Snapshot {
        serde_json::from_str(include_str!("../fixtures/google-hotels-snapshot.json")).unwrap()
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
