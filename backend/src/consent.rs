//! Izin mengirim data perusahaan ke GPT-6 Luna, per sumber. Tanpa persetujuan tercatat,
//! hasil sumber hanya tampil di kantor dan tidak ikut dalam permintaan apa pun ke Luna.

use crate::{luna::ChatMessage, sources::Facts, store::Task};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    Vhp,
    Linkedin,
    GoogleHotels,
    CompanyDrive,
    SalesCrm,
    Operations,
    Ads,
    Website,
    Whatsapp,
    OtaRank,
    Mail,
}

impl Source {
    fn label(self) -> &'static str {
        match self {
            Self::Vhp => "VHP via Supabase",
            Self::Linkedin => "LinkedIn via Windsor.ai",
            Self::GoogleHotels => "Google Hotels",
            Self::CompanyDrive => "dokumen perusahaan",
            Self::SalesCrm => "Sales CRM",
            Self::Operations => "Operations",
            Self::Ads => "iklan berbayar",
            Self::Website => "Google Analytics",
            Self::Whatsapp => "percakapan WhatsApp",
            Self::OtaRank => "peringkat OTA",
            Self::Mail => "GRÜN Mail",
        }
    }
}

fn labels(sources: &[Source]) -> String {
    sources.iter().map(|source| source.label()).collect::<Vec<_>>().join(", ")
}

pub fn add(into: &mut Vec<Source>, more: &[Source]) {
    for source in more {
        if !into.contains(source) {
            into.push(*source);
        }
    }
}

/// Pengganti ringkasan saat sumbernya belum boleh dikirim.
pub fn withheld(blocked: &[Source]) -> String {
    format!(
        "Hasil ini dihitung backend. Ringkasan Luna tidak dibuat karena pengiriman data {} ke Luna belum disetujui.",
        labels(blocked)
    )
}

/// Hasil sumber yang tampil tanpa tugas chat, misalnya di panel atau sebagai briefing.
#[derive(Clone, PartialEq)]
pub struct Shown {
    pub message: Option<String>,
    pub figures: String,
    /// Kalimat yang tetap dikenali walau hanya disalin sebagian pesan.
    pub phrases: Vec<String>,
    pub sources: Vec<Source>,
}

#[derive(Default)]
pub struct Consent(Vec<Source>);

impl Consent {
    /// Daftar sumber dipisah koma dari `GRUN_LUNA_APPROVED_SOURCES`.
    pub fn parse(value: &str) -> Result<Self> {
        let mut approved = Vec::new();
        for name in value.split(',').map(str::trim).filter(|name| !name.is_empty()) {
            let source = match name {
                "vhp" => Source::Vhp,
                "linkedin" => Source::Linkedin,
                "google-hotels" => Source::GoogleHotels,
                "company-drive" => Source::CompanyDrive,
                "sales-crm" => Source::SalesCrm,
                "operations" => bail!(
                    "Data Operations belum dapat dikirim ke Luna. Izin dan penyaring kolomnya menunggu Issue #10."
                ),
                "ads" => Source::Ads,
                "website" | "whatsapp" => bail!(
                    "Data website dan WhatsApp belum dapat dikirim ke Luna. Pemilik datanya belum menyetujui pembacaannya."
                ),
                "ota-rank" | "mail" => bail!("Peringkat OTA dan GRÜN Mail belum dapat dikirim ke Luna. Sumbernya belum disetujui."),
                _ => bail!("GRUN_LUNA_APPROVED_SOURCES memuat sumber yang tidak dikenal."),
            };
            add(&mut approved, &[source]);
        }
        Ok(Self(approved))
    }

    pub fn blocked(&self, sources: &[Source]) -> Vec<Source> {
        sources.iter().copied().filter(|source| !self.0.contains(source)).collect()
    }

    /// Percakapan yang boleh dikirim ke Luna. Jawaban lama hanya ikut bila tercatat sebagai tugas
    /// tanpa sumber tertutup. Riwayat datang dari browser, jadi yang tidak dikenal juga dilepas.
    pub fn clean(
        &self,
        messages: &[ChatMessage],
        tasks: impl Iterator<Item = Result<Task>>,
        shown: &[Shown],
    ) -> Result<Vec<ChatMessage>> {
        let mut known: Vec<(String, Vec<Source>)> = Vec::new();
        let mut closed = Closed::default();
        for item in shown {
            let blocked = self.blocked(&item.sources);
            if !blocked.is_empty() {
                closed.record(&item.figures, &blocked);
                closed.phrases.extend(
                    item.phrases.iter().map(|text| line(text)).filter(|text| text.len() >= 8).map(|text| (text, blocked.clone())),
                );
            }
            if let Some(message) = &item.message {
                known.push((flat(message), blocked));
            }
        }
        for task in tasks {
            let task = task?;
            let blocked = self.blocked(&task.sources());
            let output = task.output();
            if !blocked.is_empty() {
                closed.record(&output, &blocked);
            }
            known.push((flat(&output), blocked.clone()));
            for message in task.history.iter().filter(|message| message.role == "ROLE_AGENT") {
                known.push((flat(&message.text()), blocked.clone()));
            }
        }
        let last = messages.len().saturating_sub(1);
        messages
            .iter()
            .enumerate()
            .map(|(index, message)| {
                let removed = if message.role == "assistant" {
                    let text = flat(&message.content);
                    // Klien memotong pesan panjang, jadi awalan yang panjang juga cocok.
                    let cut = message.content.chars().count() >= 3900;
                    let mut found = known
                        .iter()
                        .filter(|(output, _)| *output == text || (cut && output.starts_with(&text)))
                        .peekable();
                    if found.peek().is_some() && found.all(|(_, blocked)| blocked.is_empty()) {
                        return Ok(message.clone());
                    }
                    "[Jawaban sebelumnya tidak disertakan karena memuat data yang belum disetujui untuk Luna atau asalnya tidak tercatat.]"
                } else {
                    let Some(blocked) = closed.found_in(&message.content) else {
                        return Ok(message.clone());
                    };
                    if index == last {
                        bail!(
                            "Pesan ini memuat hasil {} yang belum disetujui untuk dikirim ke GPT-6 Luna. Hapus bagian itu lalu kirim lagi.",
                            labels(blocked)
                        );
                    }
                    "[Pesan sebelumnya tidak disertakan karena memuat data yang belum disetujui untuk Luna.]"
                };
                Ok(ChatMessage::new(&message.role, removed.into()))
            })
            .collect()
    }
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Baris tanpa tanda Markdown, supaya salinan dari tampilan chat tetap dikenali.
fn line(text: &str) -> String {
    flat(&text.replace(['|', '*', '#', '-', '`'], " ")).to_lowercase()
}

/// Potongan utuh, supaya "34 room nights" tidak cocok dengan "134 room nights".
fn holds(message: &str, phrase: &str) -> bool {
    message.match_indices(phrase).any(|(at, _)| {
        !message[..at].ends_with(|c: char| c.is_ascii_digit() || c == '.')
            && !message[at + phrase.len()..].starts_with(|c: char| c.is_ascii_digit())
    })
}

/// Isi hasil sumber yang tidak boleh keluar lewat pesan pengguna.
#[derive(Default)]
struct Closed {
    lines: HashMap<String, Vec<Source>>,
    figures: HashMap<String, Vec<Source>>,
    phrases: Vec<(String, Vec<Source>)>,
}

impl Closed {
    fn record(&mut self, output: &str, blocked: &[Source]) {
        for text in output.lines().filter(|text| {
            text.starts_with(['|', '-']) && text.contains(|c: char| c.is_ascii_digit())
        }) {
            self.lines.insert(line(text), blocked.to_vec());
        }
        for figure in Facts::parse(output).metrics() {
            // Angka pendek dan bulat terlalu umum untuk dianggap salinan.
            if figure.len() >= 6 && !figure.ends_with("000") {
                self.figures.insert(figure.to_owned(), blocked.to_vec());
            }
        }
    }

    fn found_in(&self, message: &str) -> Option<&[Source]> {
        let whole = line(message);
        if let Some((_, sources)) = self.phrases.iter().find(|(text, _)| holds(&whole, text)) {
            return Some(sources);
        }
        message
            .lines()
            .find_map(|text| self.lines.get(&line(text)))
            .or_else(|| {
                crate::sources::figures(message).iter().find_map(|figure| self.figures.get(figure))
            })
            .map(Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Artifact, Metadata, Part, Phase, Status};

    const TABLE: &str = "| Kanal | Booking | Revenue booked IDR |\n| --- | --- | --- |\n| OTA | 4 | 2160455 |\n\nHasil ini dihitung backend.";

    fn task(output: &str, sources: Vec<Source>) -> Task {
        Task {
            id: "uji".into(),
            context_id: "uji".into(),
            status: Status::new(Phase::Completed, None),
            metadata: Metadata {
                agent_id: "coordinator".into(),
                root_task_id: "uji".into(),
                created_at: String::new(),
                parent_task_id: None,
                from_agent_id: None,
                partial: None, trail: Vec::new(),
                sources,
            },
            history: Vec::new(),
            artifacts: vec![Artifact {
                artifact_id: "uji".into(),
                name: "uji".into(),
                parts: vec![Part { text: output.into() }],
            }],
            reporting_evidence: None,
        }
    }

    fn clean(consent: &str, messages: &[(&str, &str)]) -> Result<Vec<String>> {
        let messages: Vec<_> = messages
            .iter()
            .map(|(role, text)| ChatMessage::new(role, (*text).into()))
            .collect();
        let tasks = [task(TABLE, vec![Source::Vhp]), task("Halo dari Luna.", Vec::new())];
        Ok(Consent::parse(consent)?
            .clean(&messages, tasks.into_iter().map(Ok), &[Shown {
                message: Some("Briefing uji.".into()),
                figures: "- ADR: IDR 147674".into(),
                phrases: vec!["Uluwatu menjual 34 room nights, 58% dari target.".into(), "34 room nights".into(), "Rp900.000".into()],
                sources: vec![Source::Vhp],
            }])?
            .into_iter()
            .map(|message| message.content)
            .collect())
    }

    #[test]
    fn history_keeps_only_answers_recorded_without_closed_sources() {
        let history = [
            ("assistant", TABLE),
            ("assistant", "Jawaban lama: 14 booking."),
            ("assistant", "Halo  dari\nLuna."),
            ("user", "Lanjutkan"),
        ];
        let sent = clean("", &history).unwrap();
        assert!(sent[0].starts_with("[Jawaban sebelumnya tidak disertakan"));
        assert!(sent[1].starts_with("[Jawaban sebelumnya tidak disertakan"));
        assert_eq!(sent[2..], ["Halo  dari\nLuna.", "Lanjutkan"]);
        assert_eq!(clean("vhp", &history).unwrap()[0], TABLE);
        assert_ne!(clean("linkedin", &history).unwrap()[0], TABLE);
        let briefing = [("assistant", "Briefing uji."), ("user", "Lanjutkan")];
        assert!(clean("", &briefing).unwrap()[0].starts_with("[Jawaban sebelumnya"));
        assert_eq!(clean("vhp", &briefing).unwrap()[0], "Briefing uji.");
    }

    #[test]
    fn copied_results_are_refused_in_the_request_and_dropped_from_history() {
        for copied in ["Jelaskan:\nOTA\t4\t2160455", "Kenapa revenue Rp2.160.455?", "ADR Rp147.674 bagus?",
            "Tolong ringkas: Uluwatu menjual 34 room nights, 58% dari target. Terima kasih", "Agoda Rp900.000 kenapa?"] {
            let error = clean("", &[("user", copied)]).unwrap_err().to_string();
            assert!(error.contains("VHP via Supabase"), "{error}");
            let sent = clean("", &[("user", copied), ("user", "Lanjut")]).unwrap();
            assert!(sent[0].starts_with("[Pesan sebelumnya"));
            assert_eq!(clean("vhp", &[("user", copied)]).unwrap(), [copied]);
        }
        for free in ["Buat agenda 4 rapat untuk 2026", "Ada 134 room nights di contoh ini"] {
            assert!(clean("", &[("user", free)]).is_ok(), "{free}");
        }
    }

    #[test]
    fn approval_names_are_explicit_and_operations_stays_closed() {
        assert!(Consent::parse("semua").is_err());
        assert!(Consent::parse("operations").is_err());
        assert_eq!(
            Consent::parse(" vhp, ").unwrap().blocked(&[Source::Vhp, Source::Linkedin]),
            [Source::Linkedin]
        );
    }
}
