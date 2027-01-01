//! Hour by Hour: produksi yang dibukukan sepanjang hari, dibandingkan pada jam yang sama. VHP belum mengirim jam
//! pembuatan booking (permintaan E), jadi pembacanya menunggu. Barisnya wajib mengikuti
//! `contracts/booking-hours-v1.schema.json`, dan hanya memuat jumlah.

use crate::{
    briefing::day,
    consent::Source,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, shown},
    sales_scope::Property,
};
use anyhow::{Result, ensure};
use chrono::{Days, NaiveDate};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

/// Hari biasa: rata-rata hari yang sama pada empat minggu terakhir.
const WEEKS: [u64; 4] = [7, 14, 21, 28];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    property: String,
    business_date: NaiveDate,
    hour: usize,
    bookings: u64,
    room_nights: u64,
    revenue_booked_idr: u64,
}

pub(super) struct Hours {
    source: String,
    /// Booking, room nights, dan revenue booked per jam, mulai pukul 00. Hari yang sudah lewat berisi 24 jam.
    days: BTreeMap<(String, NaiveDate), Vec<[u64; 3]>>,
}

fn parse(text: &str, today: NaiveDate) -> Result<BTreeMap<(String, NaiveDate), Vec<[u64; 3]>>> {
    let mut rows: Vec<Row> = serde_json::from_str(text)?;
    rows.sort_by(|a, b| (&a.property, a.business_date, a.hour).cmp(&(&b.property, b.business_date, b.hour)));
    let mut days = BTreeMap::<_, Vec<[u64; 3]>>::new();
    for row in rows {
        ensure!(Property::ALL.iter().any(|property| property.label() == row.property), "Properti pada booking per jam tidak dikenal.");
        ensure!(row.room_nights >= row.bookings && row.business_date <= today, "Booking per jam tidak wajar.");
        let day = days.entry((row.property, row.business_date)).or_default();
        ensure!(day.len() == row.hour && row.hour < 24, "Booking per jam harus memuat setiap jam satu kali.");
        day.push([row.bookings, row.room_nights, row.revenue_booked_idr]);
    }
    ensure!(days.iter().all(|((_, date), hours)| *date == today || hours.len() == 24), "Hari yang sudah lewat harus memuat 24 jam.");
    Ok(days)
}

impl Hours {
    pub(super) fn fixture(today: NaiveDate) -> Result<Self> {
        #[derive(Deserialize)]
        struct Fixture {
            source: String,
            as_of_hour: usize,
            properties: Vec<Series>,
        }
        #[derive(Deserialize)]
        struct Series {
            property: String,
            /// Kuncinya jumlah hari sebelum hari ini.
            days: BTreeMap<String, Vec<[u64; 3]>>,
        }
        let found: Fixture = serde_json::from_str(include_str!("../../fixtures/booking-hours.json"))?;
        ensure!(found.source == "Fixture sintetis", "Fixture booking per jam harus berlabel sintetis.");
        let mut rows = Vec::new();
        for series in &found.properties {
            for (back, hours) in &series.days {
                let back: u64 = back.parse()?;
                ensure!(back > 0 || hours.len() == found.as_of_hour, "Jam terakhir fixture tidak cocok.");
                rows.extend(hours.iter().enumerate().map(|(hour, [bookings, nights, revenue])| json!({
                    "property": series.property, "business_date": today - Days::new(back), "hour": hour, "bookings": bookings, "room_nights": nights, "revenue_booked_idr": revenue,
                })));
            }
        }
        Ok(Self { source: found.source, days: parse(&json!(rows).to_string(), today)? })
    }

    /// Jumlah berjalan sampai akhir setiap jam. Jam yang belum berjalan kosong.
    fn running(&self, property: Property, date: NaiveDate, measure: usize) -> Vec<Option<f64>> {
        let hours = self.days.get(&(property.label().to_owned(), date));
        let mut sum = 0;
        (0..24).map(|hour| {
            sum += hours?.get(hour)?[measure];
            Some(sum as f64)
        }).collect()
    }

    pub(super) fn document(&self, property: Property, today: NaiveDate) -> Result<Document, String> {
        let passed = self.days.get(&(property.label().to_owned(), today)).map_or(0, Vec::len);
        if passed == 0 {
            return Err("Belum ada jam yang selesai dibaca hari ini.".into());
        }
        let compared = [today, today - Days::new(1), today - Days::new(7)];
        let normal = |measure: usize| -> Vec<Option<f64>> {
            let weeks: Vec<_> = WEEKS.iter().map(|back| self.running(property, today - Days::new(*back), measure)).collect();
            (0..24).map(|hour| weeks.iter().map(|week| week[hour]).sum::<Option<f64>>().map(|sum| sum / WEEKS.len() as f64)).collect()
        };
        let mut out = Document::new(Kind::Hours, property.label(), "jam booking WITA", today, today);
        out.synthetic = self.source == "Fixture sintetis";
        out.sources = vec![Source::Vhp];
        let until = format!("{:02}.59", passed - 1);
        let at = passed - 1;
        let say = |value: Option<f64>, unit: Unit| value.and_then(|value| shown(&json!(value), unit)).unwrap_or_default();

        let nights: Vec<_> = compared.iter().map(|date| self.running(property, *date, 1)).collect();
        let usual = normal(1);
        let (now, yesterday, week) = (nights[0][at], nights[1][at], nights[2][at]);
        // Aturan L2: rata-rata kemarin dan hari yang sama minggu lalu, pada jam yang sama.
        let average = yesterday.zip(week).map(|(a, b)| (a + b) / 2.0).filter(|average| *average > 0.0);
        let change = |base: Option<f64>| now.zip(base.filter(|base| *base > 0.0)).map(|(now, base)| (now - base) / base * 100.0);
        let strength = change(average);
        for (label, unit, value) in [
            ("Room nights hari ini", Unit::Count, json!(now)), ("Kemarin, jam yang sama", Unit::Count, json!(yesterday)), ("Minggu lalu, jam yang sama", Unit::Count, json!(week)),
            ("Revenue booked hari ini", Unit::Idr, json!(self.running(property, today, 2)[at])), ("Kekuatan hari", Unit::Change, json!(strength)),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        let running = |title: &str, purpose: &str, unit: Unit, measure: usize| {
            let (series, usual) = (compared.map(|date| self.running(property, date, measure)), normal(measure));
            // Rata-rata empat hari tidak selalu bulat, dan rupiah tidak punya pecahan.
            let usual_unit = if unit == Unit::Count { Unit::Decimal } else { unit };
            Section::new(title, Table::new(&[("Jam WITA", Unit::Text), ("Hari ini", unit), ("Kemarin", unit), ("Minggu lalu", unit), ("Hari biasa", usual_unit)],
                (0..24).map(|hour| vec![json!(format!("{hour:02}.00")), json!(series[0][hour]), json!(series[1][hour]), json!(series[2][hour]), json!(usual[hour].map(|value| if unit == Unit::Idr { value.round() } else { value }))]).collect()))
                .chart(ChartSpec::line(title, purpose, &[1, 2, 3]))
                .note("Setiap jam memuat jumlah dari tengah malam sampai jam itu berakhir.")
        };
        out.sections.push(running("Room nights sepanjang hari", "Apakah hari ini lebih cepat dari biasanya?", Unit::Count, 1));
        let rows: Vec<_> = [("Kemarin", yesterday), ("Minggu lalu", week), ("Hari biasa", usual[at])].into_iter().map(|(label, base)| vec![json!(label), json!(change(base)), json!(base)]).collect();
        let drawn = rows.iter().any(|row| row[1].is_number());
        let compare = Section::new("Strength of the Day", Table::new(&[("Pembanding", Unit::Text), ("Selisih hari ini", Unit::Change), ("Room nights", Unit::Decimal)], rows))
            .note(format!("Semua hari dihitung sampai {until}. Hari kuat bila sedikitnya 10% di atas rata-rata kemarin dan minggu lalu, lemah bila lebih dari 10% di bawahnya. Hari biasa adalah rata-rata hari yang sama pada empat minggu terakhir."));
        out.sections.push(if drawn { compare.chart(ChartSpec::diverging("Room nights hari ini terhadap hari lain", "Hari ini kuat atau lemah?", &[1], "Jam yang sama").ordered()) } else { compare });
        out.sections.push(running("Revenue booked sepanjang hari", "Apakah nilainya mengikuti jumlah kamarnya?", Unit::Idr, 2));

        out.findings.push(format!("Sampai {until}, terjual {} room nights. Kemarin pada jam yang sama {}.", say(now, Unit::Count), if yesterday.is_some() { say(yesterday, Unit::Count) } else { "belum tercatat".into() }));
        if let Some(moved) = strength {
            let verdict = if moved >= super::sales::STRONG { "kuat" } else if moved < -super::sales::STRONG { "lemah" } else { "normal" };
            out.findings.push(format!("Hari {verdict} dibanding rata-rata kemarin dan minggu lalu. Selisihnya {}.", say(strength, Unit::Change)));
            out.recommendations.push(match verdict {
                "lemah" => "Periksa stok dan harga di setiap kanal sebelum hari berakhir.",
                "kuat" => "Pastikan kamar dan harga malam terdekat masih sesuai permintaannya.",
                _ => "Lanjutkan pemantauan. Belum ada perubahan yang perlu ditindaklanjuti.",
            }.into());
        } else {
            out.recommendations.push("Lengkapi jam booking hari pembanding sebelum menilai hari ini.".into());
            out.missing.push(Missing { title: "Hari pembanding".into(), reason: "Kemarin atau hari yang sama minggu lalu belum lengkap, atau belum ada penjualan pada jam itu.".into() });
        }
        out.missing.push(Missing { title: "Sisa hari ini".into(), reason: format!("Jam setelah {until} belum berjalan, jadi total hari ini belum final.") });
        let whole = compared[1..].iter().copied().chain(WEEKS.iter().map(|back| today - Days::new(*back))).all(|date| self.days.contains_key(&(property.label().to_owned(), date)));
        out.origins.push(Origin { name: self.source.clone(), agent: Kind::Hours.reader().into(), time: Some(format!("sampai {} {until} WITA", day(today))), status: if whole { COMPLETE } else { PARTIAL }.into(), scope: "Jumlah booking menurut jam pembuatannya".into() });
        out.settle();
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: &str = "2027-01-02";

    fn today() -> NaiveDate {
        TODAY.parse().unwrap()
    }

    fn hours(days: &[(u64, usize, u64)]) -> Result<Hours> {
        let rows: Vec<_> = days.iter().flat_map(|(back, count, nights)| (0..*count).map(move |hour| json!({
            "property": "GRÜN Ubud", "business_date": today() - Days::new(*back), "hour": hour, "bookings": 1, "room_nights": nights, "revenue_booked_idr": nights * 1000,
        }))).collect();
        Ok(Hours { source: "uji".into(), days: parse(&json!(rows).to_string(), today())? })
    }

    #[test]
    fn today_is_compared_at_the_same_hour_and_future_hours_stay_empty() {
        // Sepuluh jam pertama: hari ini 3 per jam, kemarin 2, minggu lalu 3. Kemarin penuh 48, tetapi yang dipakai 20.
        let out = hours(&[(0, 10, 3), (1, 24, 2), (7, 24, 3), (14, 24, 1), (21, 24, 1), (28, 24, 3)]).unwrap().document(Property::Ubud, today()).unwrap();
        out.validate().unwrap();
        let value = |label: &str| out.kpis.iter().find(|kpi| kpi.label == label).unwrap().value.as_f64();
        assert_eq!([value("Room nights hari ini"), value("Kemarin, jam yang sama"), value("Minggu lalu, jam yang sama"), value("Kekuatan hari")], [Some(30.0), Some(20.0), Some(30.0), Some(20.0)]);
        let sections = &out.public()["sections"];
        let today: Vec<_> = sections[0]["chart"]["measures"][0]["series"][0]["values"].as_array().unwrap().iter().map(serde_json::Value::as_f64).collect();
        assert!(today[9] == Some(30.0) && today[10..].iter().all(Option::is_none), "{today:?}");
        assert_eq!(sections[0]["rows"][9][4], "20", "rata-rata empat minggu: (3+1+1+3) ÷ 4 × 10 jam");
        assert!(out.findings[1].starts_with("Hari kuat"), "{:?}", out.findings);
    }

    #[test]
    fn an_incomplete_day_is_refused_and_a_missing_one_is_named() {
        assert!(hours(&[(0, 10, 3), (1, 20, 2)]).is_err(), "kemarin harus 24 jam");
        let out = hours(&[(0, 10, 3), (1, 24, 2)]).unwrap().document(Property::Ubud, today()).unwrap();
        out.validate().unwrap();
        assert!(out.missing.iter().any(|gap| gap.title == "Hari pembanding") && !out.findings.iter().any(|text| text.contains("kuat")));
        assert!(hours(&[(1, 24, 2)]).unwrap().document(Property::Ubud, today()).is_err(), "belum ada jam hari ini");
        for property in Property::ALL {
            Hours::fixture(today()).unwrap().document(property, today()).unwrap().validate().unwrap();
        }
    }
}
