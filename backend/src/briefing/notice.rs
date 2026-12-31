//! Notifikasi manajer dari briefing tersimpan. Kuncinya diturunkan dari isi, jadi kejadian yang sama
//! selalu memiliki kunci yang sama dan tidak muncul dua kali.

use super::{Item, Stored, Topic, day};
use chrono::{DateTime, FixedOffset};
use serde::Serialize;

#[derive(Clone, Serialize)]
pub(crate) struct Notice {
    pub(crate) id: String,
    /// "tinggi", "sedang", atau "rendah".
    pub(crate) priority: &'static str,
    pub(crate) at: DateTime<FixedOffset>,
    pub(crate) agent: &'static str,
    pub(crate) title: String,
    pub(crate) text: String,
    /// Hash halaman di kantor.
    pub(crate) link: String,
}

pub(super) fn agent(topic: Topic) -> &'static str {
    match topic {
        Topic::Yielding => "rate-parity",
        Topic::Sosial => "social-media",
        Topic::Tamu => "reporting-desk",
        Topic::Penjualan | Topic::Inap | Topic::B2b | Topic::Langsung => "revenue-yield",
    }
}

/// Notifikasi menyebut fungsi bisnisnya. Platform seperti LinkedIn disebut di kalimat temuannya.
fn function(topic: Topic) -> &'static str {
    match topic {
        Topic::Penjualan | Topic::Langsung => "Sales & Pick Up",
        Topic::Yielding | Topic::Inap => "Pricing & Yielding",
        Topic::Sosial => "Social Media",
        Topic::Tamu => "Operations",
        Topic::B2b => "B2B",
    }
}

fn priority(weight: i32) -> &'static str {
    match weight {
        90.. => "tinggi",
        60..90 => "sedang",
        _ => "rendah",
    }
}

fn topic_key(item: &Item) -> String {
    // Kalimat B2B menghitung hari menunggu, jadi yang menandai kejadiannya adalah kontaknya.
    let text = if item.topic == Topic::B2b { item.context.split(" · ").next().unwrap_or_default() } else { &item.headline };
    // Kalimatnya sudah memuat tanggal datanya. Angka yang sama pada briefing berikutnya bukan kejadian baru.
    let words: Vec<_> = text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_owned).collect();
    format!("temuan:{:?}:{}", item.topic, words.join("-")).to_lowercase()
}

/// Dari briefing tersimpan, urut terbaru lebih dulu. Sumber tidak dibaca.
pub(crate) fn notices(recent: &[Stored]) -> Vec<Notice> {
    let mut found: Vec<Notice> = Vec::new();
    let mut add = |notice: Notice| {
        if !found.iter().any(|known| known.id == notice.id) {
            found.push(notice);
        }
    };
    // Dari yang terlama, supaya waktu kejadian adalah saat pertama kali muncul.
    for (index, stored) in recent.iter().enumerate().rev() {
        let briefing = &stored.briefing;
        let latest_of_day = !recent[..index].iter().any(|newer| newer.briefing.date == briefing.date);
        let label = if briefing.synthetic { " (data contoh)" } else { "" };
        for item in briefing.items.iter().filter(|item| item.weight >= 60 && item.headline != briefing.headline) {
            add(Notice {
                id: topic_key(item),
                priority: priority(item.weight),
                at: briefing.created_at,
                agent: agent(item.topic),
                title: format!("{}{label}", function(item.topic)),
                text: item.headline.clone(),
                // Temuan membuka fungsinya sendiri di Koordinator; yang tidak punya fungsi membuka Morning Board-nya.
                link: match (item.link.is_empty(), item.topic) {
                    (false, _) => item.link.clone(),
                    (true, Topic::B2b) => "ruang-koordinator/fungsi/b2b-mail".into(),
                    (true, Topic::Yielding | Topic::Inap) => "ruang-koordinator/fungsi/pricing-yielding".into(),
                    (true, _) => format!("ruang-koordinator/laporan/{}", briefing.id),
                },
            });
        }
        if latest_of_day {
            let weight = briefing.items.iter().map(|item| item.weight).max().unwrap_or_default();
            add(Notice {
                id: format!("briefing:{}", briefing.id),
                priority: priority(weight),
                at: briefing.created_at,
                agent: "coordinator",
                title: format!("{} {}{label}", if briefing.revision > 1 { "Morning Board diperbarui" } else { "Morning Board" }, day(briefing.date)),
                text: briefing.headline.clone(),
                link: format!("ruang-koordinator/laporan/{}", briefing.id),
            });
        }
    }
    if let Some(latest) = recent.first() {
        let briefing = &latest.briefing;
        let broken: Vec<_> = briefing.gaps.iter().filter(|gap| gap.failed.is_some()).map(|gap| gap.title.as_str()).collect();
        if latest.refresh_failed || !broken.is_empty() {
            let since = latest.failed_since.unwrap_or(briefing.created_at);
            add(Notice {
                id: format!("sumber-gagal:{}", since.timestamp()),
                priority: "tinggi",
                at: since,
                agent: "coordinator",
                title: "Sumber gagal dibaca".into(),
                text: if broken.is_empty() {
                    "Sebagian sumber gagal dibaca. Angka terakhir dipertahankan.".into()
                } else {
                    format!("{} gagal dibaca. Angka terakhir dipertahankan bila ada.", broken.join(", "))
                },
                link: format!("ruang-koordinator/laporan/{}", briefing.id),
            });
        }
        if let Some(checked) = latest.pick_up.as_ref().filter(|checked| checked.late) {
            add(Notice {
                id: format!("vhp-terlambat:{}", checked.loaded_at.timestamp()),
                priority: "sedang",
                // Saat batas jedanya terlewati, bukan saat terakhir diperiksa.
                at: checked.loaded_at + chrono::TimeDelta::hours(crate::snapshots::LATE_HOURS),
                agent: "revenue-yield",
                title: "Pemuatan VHP terlambat".into(),
                text: format!("Pemuatan terakhir {}. Angka Pick Up bisa tertinggal.", super::moment(checked.loaded_at)),
                link: "ruang-koordinator/fungsi/sales-pick-up".into(),
            });
        }
    }
    found.sort_by_key(|notice| std::cmp::Reverse(notice.at));
    found
}
