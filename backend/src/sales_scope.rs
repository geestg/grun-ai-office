use chrono::{DateTime, Datelike, Days, FixedOffset, NaiveDate};

use crate::sales_production::WITA;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Property {
    Uluwatu,
    Canggu,
    Ubud,
}

impl Property {
    pub(crate) const ALL: [Self; 3] = [Self::Uluwatu, Self::Canggu, Self::Ubud];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Uluwatu => "GRÜN Uluwatu",
            Self::Canggu => "GRÜN Canggu",
            Self::Ubud => "GRÜN Ubud",
        }
    }

    pub(crate) fn mentioned(words: &[&str]) -> impl Iterator<Item = Self> {
        [
            ("uluwatu", Self::Uluwatu),
            ("canggu", Self::Canggu),
            ("ubud", Self::Ubud),
        ]
        .into_iter()
        .filter_map(|(name, property)| words.contains(&name).then_some(property))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DateRange {
    pub(crate) start: NaiveDate,
    pub(crate) end: NaiveDate,
}

impl DateRange {
    pub(crate) fn day(date: NaiveDate) -> Self {
        Self {
            start: date,
            end: date,
        }
    }

    /// Periode yang disebut dalam kalimat, relatif terhadap `today`. `None` bila tidak disebut.
    pub(crate) fn mentioned(words: &[&str], today: NaiveDate) -> Option<Result<Self, &'static str>> {
        const ONE_PERIOD: &str = "Sebut satu tanggal atau satu periode (kemarin, 7 hari, minggu lalu, 30 hari, bulan lalu).";
        let mut periods = mentioned_periods(words);
        let period = periods.next()?;
        if has_range_marker(words) || periods.next().is_some() {
            return Some(Err(ONE_PERIOD));
        }
        Some(period.and_then(|period| period.resolve(today).ok_or(ONE_PERIOD)))
    }

    pub(crate) fn dates(self) -> impl Iterator<Item = NaiveDate> {
        self.start
            .iter_days()
            .take_while(move |&date| date <= self.end)
    }
}

#[derive(Clone, Copy, Debug)]
enum Period {
    Date(NaiveDate),
    Today,
    Yesterday,
    LastDays(u64),
    PreviousWeek,
    PreviousMonth,
}

impl Period {
    fn resolve(self, today: NaiveDate) -> Option<DateRange> {
        let range = match self {
            Self::Date(date) => DateRange::day(date),
            Self::Today => DateRange::day(today),
            Self::Yesterday => DateRange::day(today.pred_opt()?),
            // Acuan menghitung hari penuh: periode bergulir berakhir kemarin.
            Self::LastDays(days) => DateRange {
                start: today.checked_sub_days(Days::new(days))?,
                end: today.pred_opt()?,
            },
            Self::PreviousWeek => {
                let end = today
                    .checked_sub_days(Days::new(today.weekday().number_from_monday().into()))?;
                DateRange {
                    start: end.checked_sub_days(Days::new(6))?,
                    end,
                }
            }
            Self::PreviousMonth => {
                let end = today.with_day(1)?.pred_opt()?;
                DateRange {
                    start: end.with_day(1)?,
                    end,
                }
            }
        };
        Some(range)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Selection {
    pub(crate) property: Property,
    period: Period,
}

pub(crate) const CHOOSE_SCOPE: &str = "Sales Production / Pick Up Report: data belum tersedia. Pilih satu properti (Uluwatu, Canggu, Ubud) dan satu periode (hari ini, kemarin, 7 hari, minggu lalu, bulan lalu, 30 hari) atau satu tanggal eksplisit dalam WITA.";

impl Selection {
    pub(crate) fn parse(
        words: &[&str],
        explicit_report: bool,
    ) -> Option<Result<Self, &'static str>> {
        let mut properties = Property::mentioned(words);
        let property = properties.next();
        let date = words
            .windows(3)
            .enumerate()
            .find_map(|(index, parts)| explicit_date(parts).map(|_| index));
        let mut periods = mentioned_periods(words);
        let period = periods.next();
        if !explicit_report && (property.is_none() || period.is_none()) {
            return None;
        }
        let has_extra_date_part = date.is_some_and(|start| {
            let prefix = &words[..start];
            prefix.ends_with(&["dari"])
                || prefix.ends_with(&["dari", "tanggal"])
                || prefix.ends_with(&["from"])
                // A shared month/year can leave another endpoint outside the matched date.
                || prefix.iter().chain(&words[start + 3..]).any(|word| {
                    *word != "v3" && word.bytes().any(|byte| byte.is_ascii_digit())
                })
        });
        if has_range_marker(words) || has_extra_date_part {
            return Some(Err(CHOOSE_SCOPE));
        }
        Some(match (property, period) {
            (Some(property), Some(Ok(period)))
                if properties.next().is_none() && periods.next().is_none() =>
            {
                Ok(Self { property, period })
            }
            (_, Some(Err(error))) => Err(error),
            _ => Err(CHOOSE_SCOPE),
        })
    }

    pub(crate) fn today(property: Property) -> Self {
        Self {
            property,
            period: Period::Today,
        }
    }

    pub(crate) fn yesterday(property: Property) -> Self {
        Self { property, period: Period::Yesterday }
    }

    pub(crate) fn range(self, now: DateTime<FixedOffset>) -> Option<DateRange> {
        self.period.resolve(now.with_timezone(&WITA).date_naive())
    }
}

fn mentioned_periods(words: &[&str]) -> impl Iterator<Item = Result<Period, &'static str>> {
    words
        .windows(2)
        .filter_map(|pair| match pair {
            ["hari", "ini"] => Some(Period::Today),
            ["7", "hari"] => Some(Period::LastDays(7)),
            ["minggu", "lalu"] => Some(Period::PreviousWeek),
            ["bulan", "lalu"] => Some(Period::PreviousMonth),
            ["30", "hari"] => Some(Period::LastDays(30)),
            _ => None,
        })
        .chain(words.contains(&"kemarin").then_some(Period::Yesterday))
        .map(Ok)
        .chain(words.windows(3).find_map(explicit_date))
}

fn has_range_marker(words: &[&str]) -> bool {
    words.iter().any(|word| {
        matches!(
            *word,
            "sampai" | "hingga" | "mulai" | "antara" | "until" | "through" | "between"
        )
    }) || words.windows(2).any(|pair| pair == ["s", "d"])
}

/// Nama bulan dalam huruf kecil.
pub(crate) const MONTHS: [&str; 12] = [
    "januari",
    "februari",
    "maret",
    "april",
    "mei",
    "juni",
    "juli",
    "agustus",
    "september",
    "oktober",
    "november",
    "desember",
];

fn explicit_date(words: &[&str]) -> Option<Result<Period, &'static str>> {
    let [first, middle, last] = <[&str; 3]>::try_from(words).ok()?;
    let (year, month, day) = if first.len() == 4 {
        (
            first.parse().ok()?,
            middle.parse().ok()?,
            last.parse().ok()?,
        )
    } else if last.len() == 4 {
        let month = MONTHS.iter().position(|&name| name == middle)? as u32 + 1;
        (last.parse().ok()?, month, first.parse().ok()?)
    } else {
        return None;
    };
    Some(
        NaiveDate::from_ymd_opt(year, month, day)
            .map(Period::Date)
            .ok_or("Tanggal Sales Production tidak valid. Gunakan YYYY-MM-DD atau tanggal WITA."),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(prompt: &str, now: &str) -> (String, String) {
        let words: Vec<_> = prompt.split_whitespace().collect();
        let selection = Selection::parse(&words, true).unwrap().unwrap();
        let range = selection
            .range(DateTime::parse_from_rfc3339(now).unwrap())
            .unwrap();
        (range.start.to_string(), range.end.to_string())
    }

    #[test]
    fn periods_follow_makassar_midnight_and_calendar_boundaries() {
        for (prompt, now, start, end) in [
            (
                "uluwatu hari ini",
                "2026-12-31T15:59:59Z",
                "2026-12-31",
                "2026-12-31",
            ),
            (
                "uluwatu hari ini",
                "2026-12-31T16:00:00Z",
                "2027-01-01",
                "2027-01-01",
            ),
            (
                "canggu kemarin",
                "2026-12-31T16:00:00Z",
                "2026-12-31",
                "2026-12-31",
            ),
            (
                "ubud 7 hari",
                "2026-12-31T16:00:00Z",
                "2026-12-25",
                "2026-12-31",
            ),
            (
                "canggu 30 hari",
                "2026-12-31T16:00:00Z",
                "2026-12-02",
                "2026-12-31",
            ),
            (
                "uluwatu minggu lalu",
                "2027-01-03T15:59:59Z",
                "2026-12-21",
                "2026-12-27",
            ),
            (
                "uluwatu minggu lalu",
                "2027-01-03T16:00:00Z",
                "2026-12-28",
                "2027-01-03",
            ),
            (
                "ubud bulan lalu",
                "2024-02-29T15:59:59Z",
                "2024-01-01",
                "2024-01-31",
            ),
            (
                "ubud bulan lalu",
                "2024-02-29T16:00:00Z",
                "2024-02-01",
                "2024-02-29",
            ),
            (
                "ubud bulan lalu",
                "2026-12-31T16:00:00Z",
                "2026-12-01",
                "2026-12-31",
            ),
        ] {
            assert_eq!(
                resolve(prompt, now),
                (start.to_owned(), end.to_owned()),
                "{prompt}"
            );
        }
    }
}
