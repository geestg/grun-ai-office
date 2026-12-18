use chrono::NaiveDate;
use serde::Deserialize;
use std::fmt::Write;

pub const AGENT: &str = "rate-parity";
const COMMAND: &str = "/paritas";
const UNCOMPARABLE: &str = "Tidak dapat dibandingkan";

#[derive(Deserialize)]
struct Pair {
    ota: Rate,
    direct: Rate,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rate {
    property: Option<String>,
    room_type: Option<String>,
    check_in: Option<NaiveDate>,
    check_out: Option<NaiveDate>,
    rooms: Option<u32>,
    adults: Option<u32>,
    children: Option<u32>,
    child_ages: Option<Vec<u8>>,
    currency: Option<String>,
    #[serde(rename = "package")]
    package: Option<String>,
    cancellation_policy: Option<String>,
    public_rate: Option<bool>,
    tax_included: Option<bool>,
    service_included: Option<bool>,
    mandatory_fees_included: Option<bool>,
    stay_total_minor: Option<u64>,
}

pub fn answer(request: &str) -> String {
    let (command, body) = request
        .trim()
        .split_once(char::is_whitespace)
        .unwrap_or((request.trim(), ""));
    if command == "/harga-tampil" {
        return match crate::google_hotels::replay(body) {
            Ok(report) => report.to_string(),
            Err(error) => format!("{UNCOMPARABLE}. {error}"),
        };
    }
    if command != COMMAND || body.trim().is_empty() {
        return format!(
            "{UNCOMPARABLE}. Kirim /paritas diikuti JSON tarif OTA dan direct sesuai format README. Gunakan null untuk informasi yang belum terkonfirmasi. Gunakan /harga-tampil untuk replay snapshot Google Hotels."
        );
    }
    match serde_json::from_str::<Pair>(body) {
        Ok(pair) => compare(&pair.ota, &pair.direct),
        Err(error) => format!(
            "{UNCOMPARABLE}. JSON tarif tidak valid pada baris {}, kolom {}.",
            error.line(),
            error.column()
        ),
    }
}

fn text_field(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

fn currency(rate: &Rate) -> Option<&str> {
    text_field(&rate.currency).filter(|s| s.len() == 3 && s.bytes().all(|b| b.is_ascii_uppercase()))
}

fn child_ages(rate: &Rate) -> Option<Vec<u8>> {
    let children = rate.children?;
    if children == 0 && rate.child_ages.as_ref().is_none_or(Vec::is_empty) {
        return Some(Vec::new());
    }
    let mut ages = rate.child_ages.clone()?;
    if ages.len() != children as usize {
        return None;
    }
    ages.sort_unstable();
    Some(ages)
}

fn same_field<T: PartialEq>(
    reasons: &mut Vec<String>,
    label: &str,
    ota: Option<T>,
    direct: Option<T>,
) {
    match (ota, direct) {
        (Some(a), Some(b)) if a != b => reasons.push(format!("{label} berbeda.")),
        (Some(_), Some(_)) => {}
        (None, Some(_)) => {
            reasons.push(format!("{label} OTA belum terkonfirmasi atau tidak valid."))
        }
        (Some(_), None) => reasons.push(format!(
            "{label} direct belum terkonfirmasi atau tidak valid."
        )),
        (None, None) => reasons.push(format!(
            "{label} OTA dan direct belum terkonfirmasi atau tidak valid."
        )),
    }
}

fn compare(ota: &Rate, direct: &Rate) -> String {
    let mut reasons = Vec::new();
    for (label, first, second) in [
        (
            "Properti",
            text_field(&ota.property),
            text_field(&direct.property),
        ),
        (
            "Tipe kamar",
            text_field(&ota.room_type),
            text_field(&direct.room_type),
        ),
        ("Mata uang", currency(ota), currency(direct)),
        (
            "Paket",
            text_field(&ota.package),
            text_field(&direct.package),
        ),
        (
            "Kebijakan pembatalan",
            text_field(&ota.cancellation_policy),
            text_field(&direct.cancellation_policy),
        ),
    ] {
        same_field(&mut reasons, label, first, second);
    }
    same_field(
        &mut reasons,
        "Tanggal check-in",
        ota.check_in,
        direct.check_in,
    );
    same_field(
        &mut reasons,
        "Tanggal check-out",
        ota.check_out,
        direct.check_out,
    );
    for (label, first, second) in [
        (
            "Jumlah kamar",
            ota.rooms.filter(|&n| n > 0),
            direct.rooms.filter(|&n| n > 0),
        ),
        (
            "Jumlah dewasa",
            ota.adults.filter(|&n| n > 0),
            direct.adults.filter(|&n| n > 0),
        ),
        ("Jumlah anak", ota.children, direct.children),
    ] {
        same_field(&mut reasons, label, first, second);
    }
    if [ota, direct].into_iter().any(|rate| {
        rate.children.is_some_and(|n| n > 0)
            || rate
                .child_ages
                .as_ref()
                .is_some_and(|ages| !ages.is_empty())
    }) {
        same_field(
            &mut reasons,
            "Usia anak",
            child_ages(ota),
            child_ages(direct),
        );
    }
    for (side, rate) in [("OTA", ota), ("direct", direct)] {
        if let (Some(start), Some(end)) = (rate.check_in, rate.check_out)
            && end <= start
        {
            reasons.push(format!("Tanggal check-out {side} harus setelah check-in."));
        }
        for (label, value, rejected) in [
            (
                "Kelayakan tarif publik",
                rate.public_rate,
                "memerlukan kelayakan khusus",
            ),
            (
                "Cakupan pajak",
                rate.tax_included,
                "tidak termasuk dalam total",
            ),
            (
                "Cakupan biaya layanan",
                rate.service_included,
                "tidak termasuk dalam total",
            ),
            (
                "Cakupan biaya wajib",
                rate.mandatory_fees_included,
                "tidak termasuk dalam total",
            ),
        ] {
            match value {
                Some(true) => {}
                Some(false) => reasons.push(format!("{label} {side} {rejected}.")),
                None => reasons.push(format!("{label} {side} belum dikonfirmasi.")),
            }
        }
        if !rate.stay_total_minor.is_some_and(|total| total > 0) {
            reasons.push(format!(
                "Total masa inap {side} belum tersedia atau bukan nilai positif."
            ));
        }
    }
    if !reasons.is_empty() {
        let mut output = UNCOMPARABLE.to_owned();
        for reason in reasons {
            let _ = write!(output, "\n- {reason}");
        }
        return output;
    }

    let (status, percent) = classify(
        ota.stay_total_minor.unwrap(),
        direct.stay_total_minor.unwrap(),
    );
    format!("{status} · Selisih {percent:+.2}%")
}

pub(crate) fn classify(seller: u64, official: u64) -> (&'static str, f64) {
    let direct_total = i128::from(official);
    let difference = (i128::from(seller) - direct_total) * 100;
    let status = if difference.abs() <= direct_total * 2 {
        "Parity"
    } else if difference < 0 {
        "Undercut"
    } else {
        "Website unggul"
    };
    let percent = difference as f64 / direct_total as f64;
    (status, percent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../fixtures/rate-parity.json")).unwrap()
    }

    fn evaluate(direct: Value, ota: Value) -> String {
        answer(&format!(
            "/paritas {}",
            json!({"ota": ota, "direct": direct})
        ))
    }

    #[test]
    fn compares_only_equivalent_fixture_rates() {
        let fixture = fixture();
        let direct = &fixture["direct"];
        for case in fixture["cases"].as_array().unwrap() {
            let mut ota = direct.clone();
            for (key, value) in case["ota"].as_object().unwrap() {
                ota[key] = value.clone();
            }
            let actual = evaluate(direct.clone(), ota);
            if let Some(expected) = case["expected"].as_str() {
                assert_eq!(actual, expected);
            } else if let Some(prefix) = case["expectedPrefix"].as_str() {
                assert!(actual.starts_with(prefix), "{actual}");
            } else {
                assert!(actual.starts_with(UNCOMPARABLE), "{actual}");
                assert!(
                    actual.contains(case["reason"].as_str().unwrap()),
                    "{actual}"
                );
                assert!(!actual.contains('%'), "{actual}");
            }
        }
    }

    #[test]
    fn rejects_property_room_date_occupancy_currency_package_and_cost_differences() {
        let direct = fixture()["direct"].clone();
        for (field, other, reason) in [
            ("property", json!("Properti B"), "Properti berbeda"),
            ("roomType", json!("Suite"), "Tipe kamar berbeda"),
            ("checkIn", json!("2027-01-19"), "Tanggal check-in berbeda"),
            ("checkOut", json!("2027-01-22"), "Tanggal check-out berbeda"),
            ("rooms", json!(2), "Jumlah kamar berbeda"),
            ("adults", json!(1), "Jumlah dewasa berbeda"),
            ("children", json!(1), "Jumlah anak berbeda"),
            ("currency", json!("USD"), "Mata uang berbeda"),
            ("package", json!("breakfast"), "Paket berbeda"),
            ("publicRate", json!(false), "Kelayakan tarif publik OTA"),
            ("taxIncluded", json!(false), "Cakupan pajak OTA"),
            (
                "mandatoryFeesIncluded",
                json!(false),
                "Cakupan biaya wajib OTA",
            ),
            ("stayTotalMinor", json!(0), "Total masa inap OTA"),
        ] {
            let mut ota = direct.clone();
            ota[field] = other;
            let actual = evaluate(direct.clone(), ota);
            assert!(actual.starts_with(UNCOMPARABLE), "{field}: {actual}");
            assert!(actual.contains(reason), "{field}: {actual}");
            assert!(!actual.contains('%'), "{field}: {actual}");
        }
    }

    #[test]
    fn requires_comparable_ages_when_children_are_included() {
        let mut direct = fixture()["direct"].clone();
        direct["children"] = json!(1);
        direct["childAges"] = json!([7]);
        let mut ota = direct.clone();
        ota["childAges"] = Value::Null;
        assert!(
            evaluate(direct.clone(), ota.clone()).contains("Usia anak OTA belum terkonfirmasi")
        );
        ota["childAges"] = json!([5]);
        assert!(evaluate(direct, ota).contains("Usia anak berbeda"));
    }

    #[test]
    fn rejects_child_ages_that_contradict_zero_children() {
        let direct = fixture()["direct"].clone();
        let mut ota = direct.clone();
        ota["childAges"] = json!([7]);
        let actual = evaluate(direct, ota);
        assert!(actual.starts_with(UNCOMPARABLE));
        assert!(actual.contains("Usia anak OTA"));
        assert!(!actual.contains('%'));
    }

    #[test]
    fn rejects_incomplete_or_malformed_requests_without_a_percentage() {
        for request in ["/paritas", "/paritas {", "Bandingkan dua tarif tanpa data"] {
            let actual = answer(request);
            assert!(actual.starts_with(UNCOMPARABLE));
            assert!(!actual.contains('%'));
        }
        let missing = evaluate(json!({}), json!({}));
        assert!(missing.contains("Properti OTA dan direct belum terkonfirmasi"));
        assert!(!missing.contains('%'));
    }
}
