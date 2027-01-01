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
    /// Tamu baru, lalu tamu kembali.
    patterns: [Pattern; 2],
    /// Tamu Uluwatu teridentifikasi yang juga pernah menginap di properti GRÜN lain.
    elsewhere: Vec<Elsewhere>,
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pattern {
    label: String,
    visits: u64,
    /// Median hari dari tanggal booking sampai tanggal datang.
    lead_days: Option<f64>,
    /// Rata-rata malam per kunjungan.
    nights: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Elsewhere {
    label: String,
    guests: u64,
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
        let counts = self.visits.iter().map(|row| row.guests).chain(groups().flat_map(|group| [group.identified, group.repeat])).chain(self.months.iter().flat_map(|month| [month.identified, month.repeat]).flatten()).chain(self.elsewhere.iter().map(|row| row.guests));
        ensure!(counts.into_iter().all(|count| count == 0 || count >= SMALLEST), "Kelompok di bawah {SMALLEST} tamu harus digabung sebelum dikirim.");
        // Kunjungan pertama setiap tamu adalah kunjungan tamu baru; sisanya kunjungan ulang.
        let [new, back] = &self.patterns;
        ensure!(new.visits == self.identified_guests && back.visits >= self.repeat_guests, "Jumlah kunjungan tamu baru atau tamu kembali tidak cocok dengan jumlah tamunya.");
        ensure!(self.patterns.iter().flat_map(|row| [row.lead_days, row.nights]).flatten().all(|value| value >= 0.0), "Jarak booking atau lama inap negatif.");
        ensure!(self.elsewhere.iter().all(|row| row.guests <= self.identified_guests), "Tamu di properti lain melebihi tamu yang dikenali.");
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
        // Bulan dengan 1 sampai 4 tamu baru juga disembunyikan, karena selisihnya bisa menunjuk satu orang.
        let fresh = |row: &Month| row.identified.zip(row.repeat).map(|(all, back)| all.saturating_sub(back)).filter(|new| *new == 0 || *new >= SMALLEST);
        out.sections.push(Section::new("Tamu baru dan tamu kembali", Table::new(&[("Bulan kedatangan", Unit::Text), ("Tamu baru", Unit::Count), ("Tamu kembali", Unit::Count)],
            self.months.iter().map(|row| vec![json!(row.month), json!(fresh(row)), json!(row.repeat)]).collect()))
            .chart(ChartSpec::line("Tamu baru dan tamu kembali per bulan", "Apakah pertumbuhannya dari tamu baru atau tamu lama?", &[1, 2])));
        out.sections.push(Section::new("Lead time dan lama inap", Table::new(&[("Kelompok", Unit::Text), ("Lead time median, hari", Unit::Decimal), ("Malam per kunjungan", Unit::Decimal), ("Kunjungan", Unit::Count)],
            self.patterns.iter().map(|row| vec![json!(row.label), json!(row.lead_days), json!(row.nights), json!(row.visits)]).collect()))
            .chart(ChartSpec::ranking("Lead time dan lama inap", "Apakah tamu lama memesan dan menginap dengan cara berbeda?", &[1, 2]).ordered())
            .note("Lead time adalah hari dari tanggal booking sampai tanggal datang."));
        let mut places = vec![vec![json!(self.property), json!(self.repeat_guests)]];
        places.extend(self.elsewhere.iter().map(|row| vec![json!(row.label), json!(row.guests)]));
        out.sections.push(Section::new("Properti yang dikunjungi kembali", Table::new(&[("Properti", Unit::Text), ("Tamu", Unit::Count)], places))
            .chart(ChartSpec::ranking("Tamu Uluwatu menurut properti yang dikunjungi kembali", "Ke properti mana tamu kembali?", &[1]))
            .note(format!("{}: tamu yang datang lagi ke properti yang sama. Properti lain: tamu Uluwatu yang juga menginap di sana. Satu tamu bisa masuk lebih dari satu baris.", self.property)));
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
        if let [Pattern { lead_days: Some(new), .. }, Pattern { lead_days: Some(back), .. }] = &self.patterns {
            let nearer = if (back - new).abs() < 0.05 { "sama dengan" } else if back < new { "lebih dekat daripada" } else { "lebih awal daripada" };
            out.findings.push(format!("Tamu kembali memesan {} hari sebelum datang, {nearer} tamu baru, {} hari.", say(json!(back), Unit::Decimal), say(json!(new), Unit::Decimal)));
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
        assert!(read(|value| value["elsewhere"][0]["guests"] = json!(3)).is_err(), "properti lain terlalu kecil");
        assert!(read(|value| value["patterns"][0]["visits"] = json!(1)).is_err(), "kunjungan pertama tidak cocok");
        assert!(read(|value| value["patterns"][1]["lead_days"] = json!(-2)).is_err(), "lead time negatif");
    }

    #[test]
    fn new_guests_are_hidden_when_the_difference_points_to_a_few_people() {
        let found = read(|value| value["months"][0] = json!({"month": "2026-01", "identified": 27, "repeat": 25})).unwrap();
        let public = found.document().public();
        let split = public["sections"].as_array().unwrap().iter().find(|section| section["title"] == "Tamu baru dan tamu kembali").unwrap();
        assert!(split["rows"][0][1].is_null() && split["rows"][0][2] == "25", "{}", split["rows"][0]);
    }
}
