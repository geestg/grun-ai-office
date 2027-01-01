use chrono::{DateTime, FixedOffset, NaiveDate, TimeDelta};
use serde::Deserialize;
use std::fmt::Write;

pub const AGENT: &str = "rate-parity";
const COMMAND: &str = "/paritas";
const UNCOMPARABLE: &str = "Tidak dapat dibandingkan";

/// Harga bergerak, jadi kedua sisi dibaca paling lama satu jam terpisah.
const APART: TimeDelta = TimeDelta::hours(1);

#[derive(Deserialize)]
struct Pair {
    ota: Rate,
    direct: Option<Rate>,
    official: Option<Official>,
}

/// Satu pembacaan booking engine menurut `contracts/booking-engine-rates-v1.schema.json`. Sumbernya menunggu P4.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Official {
    source: String,
    property: String,
    read_at: DateTime<FixedOffset>,
    search: Search,
    currency: String,
    rates: Vec<Sold>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Search {
    check_in: NaiveDate,
    check_out: NaiveDate,
    rooms: u32,
    adults: u32,
    children: u32,
    child_ages: Vec<u8>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Sold {
    room_type: String,
    /// Nama kamar ini di OTA, hanya yang disahkan Revenue.
    #[serde(default)]
    seller_names: Vec<String>,
    package: Option<String>,
    cancellation_policy: Option<String>,
    public_rate: Option<bool>,
    tax_included: Option<bool>,
    service_included: Option<bool>,
    mandatory_fees_included: Option<bool>,
    stay_total_minor: Option<u64>,
}

impl Official {
    fn rate(&self, sold: &Sold) -> Rate {
        Rate {
            property: Some(self.property.clone()),
            room_type: Some(sold.room_type.clone()),
            check_in: Some(self.search.check_in),
            check_out: Some(self.search.check_out),
            rooms: Some(self.search.rooms),
            adults: Some(self.search.adults),
            children: Some(self.search.children),
            child_ages: Some(self.search.child_ages.clone()),
            currency: Some(self.currency.clone()),
            package: sold.package.clone(),
            cancellation_policy: sold.cancellation_policy.clone(),
            public_rate: sold.public_rate,
            tax_included: sold.tax_included,
            service_included: sold.service_included,
            mandatory_fees_included: sold.mandatory_fees_included,
            stay_total_minor: sold.stay_total_minor,
            read_at: Some(self.read_at),
        }
    }

    /// Tarif resmi yang setara dengan tarif OTA. Kamarnya hanya dipasangkan lewat nama yang sudah disahkan.
    fn answer(&self, mut ota: Rate) -> String {
        let refuse = |reason: String| format!("{UNCOMPARABLE}\n- {reason}");
        if self.rates.is_empty() {
            return refuse("Booking engine tidak menjual kamar pada pencarian ini.".into());
        }
        let Some(name) = text_field(&ota.room_type).map(str::to_owned) else {
            return refuse("Tipe kamar OTA belum terkonfirmasi atau tidak valid.".into());
        };
        let rooms: Vec<_> = self.rates.iter().filter(|sold| sold.room_type == name || sold.seller_names.contains(&name)).collect();
        let Some(first) = rooms.first() else {
            return refuse(format!("Kamar OTA “{name}” belum dipasangkan dengan tipe kamar resmi."));
        };
        if rooms.iter().any(|sold| sold.room_type != first.room_type) {
            return refuse(format!("Kamar OTA “{name}” dipasangkan dengan lebih dari satu tipe kamar resmi."));
        }
        let Some(read_at) = ota.read_at else {
            return refuse("Waktu baca tarif OTA belum diketahui.".into());
        };
        if (read_at - self.read_at).abs() > APART {
            return refuse("Kedua tarif dibaca lebih dari satu jam terpisah.".into());
        }
        ota.room_type = Some(first.room_type.clone());
        // Tamu melihat tarif setara yang paling murah. Bila tidak ada yang setara, sebutkan sebab dari yang paling dekat.
        let mut results: Vec<_> = rooms.iter().map(|sold| {
            let direct = self.rate(sold);
            (reasons(&ota, &direct), sold.stay_total_minor, direct)
        }).collect();
        results.sort_by_key(|(reasons, total, _)| (reasons.len(), *total));
        let (_, _, direct) = &results[0];
        format!("{}\nTarif resmi: {}, {}.", compare(&ota, direct), first.room_type, self.source)
    }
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
    read_at: Option<DateTime<FixedOffset>>,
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
        Ok(Pair { ota, official: Some(official), direct: None }) => official.answer(ota),
        Ok(Pair { ota, official: None, direct: Some(direct) }) => compare(&ota, &direct),
        Ok(_) => format!("{UNCOMPARABLE}. Kirim salah satu: direct atau official."),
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

/// Semua pembanding yang berbeda atau belum diketahui. Kosong berarti kedua tarif setara.
fn reasons(ota: &Rate, direct: &Rate) -> Vec<String> {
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
    reasons
}

fn compare(ota: &Rate, direct: &Rate) -> String {
    let reasons = reasons(ota, direct);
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

    fn official(change: impl FnOnce(&mut Value)) -> String {
        let mut pair: Value = serde_json::from_str(include_str!("../fixtures/booking-engine-rates.json")).unwrap();
        change(&mut pair);
        answer(&format!("/paritas {pair}"))
    }

    #[test]
    fn the_official_feed_answers_only_for_an_equivalent_rate() {
        let found = official(|_| {});
        assert!(found.starts_with("Undercut · Selisih -5.00%\nTarif resmi: Cabin Demo"), "{found}");
        // Tarif setara yang termurah menjadi acuan, seperti yang dilihat tamu.
        let cheaper = official(|pair| {
            let mut same = pair["official"]["rates"][0].clone();
            same["stayTotalMinor"] = json!(96000000);
            pair["official"]["rates"].as_array_mut().unwrap().push(same);
        });
        assert!(cheaper.starts_with("Parity · Selisih -1.04%"), "{cheaper}");
        for (reason, change) in [
            ("Kebijakan pembatalan berbeda", Box::new(|pair: &mut Value| pair["ota"]["cancellationPolicy"] = json!("refundable until 2027-01-17T18:00:00+08:00")) as Box<dyn FnOnce(&mut Value)>),
            // Google Hotels tidak menyebut paket, jadi harganya saja tidak pernah cukup.
            ("Paket OTA belum terkonfirmasi", Box::new(|pair| pair["ota"]["package"] = Value::Null)),
            ("belum dipasangkan", Box::new(|pair| pair["ota"]["roomType"] = json!("Cabin Demo OTA"))),
            ("lebih dari satu tipe kamar resmi", Box::new(|pair| pair["official"]["rates"][3]["sellerNames"] = json!(["Cabin Demo (OTA)"]))),
            ("lebih dari satu jam", Box::new(|pair| pair["ota"]["readAt"] = json!("2027-01-10T10:00:01+08:00"))),
            ("Waktu baca tarif OTA", Box::new(|pair| pair["ota"]["readAt"] = Value::Null)),
            ("tidak menjual kamar", Box::new(|pair| pair["official"]["rates"] = json!([]))),
            ("Total masa inap direct", Box::new(|pair| for rate in pair["official"]["rates"].as_array_mut().unwrap() { rate["stayTotalMinor"] = Value::Null })),
            ("Kirim salah satu", Box::new(|pair| pair["direct"] = pair["ota"].clone())),
            ("JSON tarif tidak valid", Box::new(|pair| pair["official"]["guest"] = json!("x"))),
        ] {
            let found = official(change);
            assert!(found.starts_with(UNCOMPARABLE) && found.contains(reason), "{reason}: {found}");
            assert!(!found.contains('%'), "{found}");
        }
    }

    #[test]
    fn the_feed_matches_its_contract() {
        let schema: Value = serde_json::from_str(include_str!("../../contracts/booking-engine-rates-v1.schema.json")).unwrap();
        let fixture: Value = serde_json::from_str(include_str!("../fixtures/booking-engine-rates.json")).unwrap();
        let keys = |value: &Value| value.as_object().unwrap().keys().cloned().collect::<std::collections::BTreeSet<_>>();
        let rate = &schema["properties"]["rates"]["items"];
        for (spec, sample) in [(&schema, &fixture["official"]), (&schema["properties"]["search"], &fixture["official"]["search"]), (rate, &fixture["official"]["rates"][0])] {
            assert_eq!(keys(&spec["properties"]), keys(sample));
            assert_eq!(spec["additionalProperties"], false);
        }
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
