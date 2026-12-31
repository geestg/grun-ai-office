//! Repeat Guest Analytics. Hanya agregat yang boleh masuk: pencocokan tamu terjadi di database pemilik data, dan
//! kelompok yang terlalu kecil ditolak supaya tidak menunjuk satu orang. Kontraknya `contracts/repeat-guest-v1.schema.json`.

use crate::{
    consent::Source,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, Section, Table, Unit, shown},
};
use anyhow::{Result, ensure};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::json;

pub(super) const UNAVAILABLE: &str = "Menunggu persetujuan pemilik data tamu. Pencocokan tamu memakai email dan telepon, jadi aplikasi hanya boleh membaca view agregat tanpa data pribadi. View itu sudah dirancang, tetapi belum dibuat.";
/// Kelompok yang lebih kecil dari ini bisa mengungkap satu tamu.
const SMALLEST: u64 = 5;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Guests {
    source: String,
    property: String,
    as_of: NaiveDate,
    since: NaiveDate,
    identified_guests: u64,
    repeat_guests: u64,
    /// Reservasi berbayar tanpa email atau telepon yang dapat dipakai.
    stays_without_identity: u64,
    paid_stays: u64,
    visits: Vec<Visits>,
    upcoming: Upcoming,
    sources: Vec<Group>,
    segments: Vec<Group>,
    months: Vec<Month>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Visits {
    visits: String,
    guests: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Upcoming {
    bookings: u64,
    repeat_bookings: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    label: String,
    identified: u64,
    repeat: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Month {
    month: String,
    /// Kosong bila bulan itu terlalu sedikit tamunya untuk dikirim.
    identified: Option<u64>,
    repeat: Option<u64>,
}

impl Guests {
    pub(super) fn fixture() -> Result<Self> {
        let found: Self = serde_json::from_str(include_str!("../../fixtures/repeat-guest.json"))?;
        ensure!(found.source == "Fixture sintetis", "Fixture Repeat Guest harus berlabel sintetis.");
        found.checked()
    }

    fn checked(self) -> Result<Self> {
        ensure!(self.repeat_guests <= self.identified_guests && self.stays_without_identity <= self.paid_stays, "Jumlah tamu berulang melebihi tamu yang dikenali.");
        ensure!(self.visits.iter().map(|row| row.guests).sum::<u64>() == self.repeat_guests, "Distribusi kunjungan tidak berjumlah sama dengan tamu berulang.");
        let groups = || self.sources.iter().chain(&self.segments);
        ensure!(groups().all(|group| group.repeat <= group.identified), "Kelompok memuat tamu berulang lebih banyak daripada tamunya.");
        let counts = self.visits.iter().map(|row| row.guests).chain(groups().flat_map(|group| [group.identified, group.repeat])).chain(self.months.iter().flat_map(|month| [month.identified, month.repeat]).flatten());
        ensure!(counts.into_iter().all(|count| count == 0 || count >= SMALLEST), "Kelompok di bawah {SMALLEST} tamu harus digabung sebelum dikirim.");
        Ok(self)
    }

    pub(super) fn document(&self) -> Document {
        let mut out = Document::new(Kind::RepeatGuest, self.property.clone(), "tanggal kedatangan WITA", self.since, self.as_of);
        out.synthetic = self.source == "Fixture sintetis";
        out.sources = vec![Source::Vhp];
        let rate = |part: u64, whole: u64| (whole > 0).then(|| part as f64 / whole as f64 * 100.0);
        let say = |value: serde_json::Value, unit: Unit| shown(&value, unit).unwrap_or_default();
        let overall = rate(self.repeat_guests, self.identified_guests);
        for (label, unit, value) in [
            ("Tamu teridentifikasi", Unit::Count, json!(self.identified_guests)),
            ("Repeat guest, minimum", Unit::Count, json!(self.repeat_guests)),
            ("Repeat guest rate", Unit::Percent, json!(overall)),
            ("Booking mendatang", Unit::Count, json!(self.upcoming.bookings)),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        let groups = |rows: &[Group]| rows.iter().map(|row| vec![json!(row.label), json!(rate(row.repeat, row.identified)), json!(row.repeat), json!(row.identified)]).collect::<Vec<_>>();
        let columns = |name: &'static str| [(name, Unit::Text), ("Repeat guest rate", Unit::Percent), ("Repeat guest", Unit::Count), ("Tamu teridentifikasi", Unit::Count)];
        out.sections.push(Section::new("Tren repeat guest", Table::new(&columns("Bulan kedatangan"),
            self.months.iter().map(|row| vec![json!(row.month), json!(row.repeat.zip(row.identified).and_then(|(repeat, all)| rate(repeat, all))), json!(row.repeat), json!(row.identified)]).collect()))
            .chart(ChartSpec::line("Repeat guest rate per bulan kedatangan", "Apakah porsi tamu yang kembali membaik?", &[1])));
        out.sections.push(Section::new("Distribusi kunjungan", Table::new(&[("Jumlah kunjungan", Unit::Text), ("Tamu", Unit::Count)],
            self.visits.iter().map(|row| vec![json!(row.visits), json!(row.guests)]).collect()).with_total(Some(vec![json!("Total"), json!(self.repeat_guests)])))
            .chart(ChartSpec::ranking("Tamu menurut jumlah kunjungan", "Berapa kali tamu yang kembali sudah menginap?", &[1]).ordered()));
        out.sections.push(Section::new("Sumber reservasi", Table::new(&columns("Sumber"), groups(&self.sources)))
            .chart(ChartSpec::ranking("Repeat guest menurut sumber reservasi", "Kanal mana yang membawa tamu kembali?", &[1, 2])));
        out.sections.push(Section::new("Segmentasi", Table::new(&columns("Asal tamu"), groups(&self.segments)))
            .chart(ChartSpec::ranking("Repeat guest menurut asal tamu", "Pasar mana yang paling sering kembali?", &[1, 2])).note(format!("Kelompok di bawah {SMALLEST} tamu digabung.")));
        out.sections.push(Section::new("Booking mendatang", Table::new(&[("Ukuran", Unit::Text), ("Booking", Unit::Count)],
            vec![vec![json!("Seluruh booking mendatang"), json!(self.upcoming.bookings)], vec![json!("Dari tamu yang pernah menginap"), json!(self.upcoming.repeat_bookings)]])));

        out.findings.push(format!("Sedikitnya {} dari {} tamu teridentifikasi pernah kembali, {}.", say(json!(self.repeat_guests), Unit::Count), say(json!(self.identified_guests), Unit::Count), say(json!(overall), Unit::Percent)));
        let best = |rows: &[Group]| rows.iter().filter_map(|row| Some((rate(row.repeat, row.identified)?, row.label.clone()))).max_by(|a, b| a.0.total_cmp(&b.0));
        for (name, found) in [("Sumber", best(&self.sources)), ("Asal tamu", best(&self.segments))] {
            if let Some((share, label)) = found {
                out.findings.push(format!("{name} dengan repeat guest rate tertinggi: {label}, {}.", say(json!(share), Unit::Percent)));
            }
        }
        if self.upcoming.repeat_bookings > 0 {
            out.findings.push(format!("{} booking mendatang berasal dari tamu yang pernah menginap.", say(json!(self.upcoming.repeat_bookings), Unit::Count)));
            out.recommendations.push("Tandai kedatangan tamu yang pernah menginap di front office supaya sambutannya sesuai riwayatnya.".into());
        }
        out.recommendations.push("Minta email langsung dari tamu OTA saat check-in, supaya kunjungan berikutnya dapat dikenali.".into());
        if self.stays_without_identity > 0 {
            out.missing.push(Missing { title: "Tamu tanpa identitas".into(), reason: format!("{} dari {} inap berbayar tidak punya email atau telepon yang dapat dipakai. Jumlah repeat guest adalah batas minimum.", say(json!(self.stays_without_identity), Unit::Count), say(json!(self.paid_stays), Unit::Count)) });
        }
        out.origins.push(Origin {
            name: self.source.clone(),
            agent: "Revenue & Yield".into(),
            time: Some(format!("data {}", crate::briefing::day(self.as_of))),
            status: COMPLETE.into(),
            scope: "Agregat tamu berbayar. Satu tamu dikenali dari email atau telepon yang sama. Inap bersambung atau berjeda satu hari dihitung satu kunjungan".into(),
        });
        out.settle();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn read(change: impl FnOnce(&mut Value)) -> Result<Guests> {
        let mut value: Value = serde_json::from_str(include_str!("../../fixtures/repeat-guest.json")).unwrap();
        change(&mut value);
        serde_json::from_value::<Guests>(value)?.checked()
    }

    #[test]
    fn repeat_guests_are_stated_as_a_minimum() {
        let document = Guests::fixture().unwrap().document();
        document.validate().unwrap();
        assert!(document.findings[0].starts_with("Sedikitnya") && document.missing[0].reason.contains("batas minimum"));
        assert!(document.synthetic);
    }

    #[test]
    fn personal_data_and_small_groups_are_refused() {
        assert!(read(|_| {}).is_ok());
        for key in ["email", "phone_number", "guest_name", "reservation_number"] {
            assert!(read(|value| value["segments"][0][key] = json!("x")).is_err(), "{key}");
        }
        assert!(read(|value| value["segments"][0]["repeat"] = json!(2)).is_err(), "kelompok terlalu kecil");
        assert!(read(|value| value["visits"][0]["guests"] = json!(99)).is_err(), "distribusi tidak cocok");
    }
}
