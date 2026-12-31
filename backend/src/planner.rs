use crate::{
    luna::{Call, ChatMessage, Luna},
    roster::{self, Agent},
};
use anyhow::Result;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use tokio_util::sync::CancellationToken;

const MAX_RECIPIENTS: usize = 3;
const HANDOFF_HELP: &str = "Gunakan /handoff <id-agen-atau-skill> <tugas>.";

#[derive(Deserialize)]
pub struct Assignment {
    pub target: String,
    pub brief: String,
}

#[derive(Deserialize)]
struct Output {
    action: String,
    #[serde(default)]
    question: String,
    #[serde(default)]
    tasks: Vec<Assignment>,
}

pub enum Plan {
    Reply,
    Clarify(String),
    Share {
        handoff: bool,
        assignments: Vec<Assignment>,
    },
}

fn parse_plan(text: &str, agent: &Agent) -> Option<Plan> {
    let output: Output = serde_json::from_str(text).ok()?;
    let question = output.question.trim();
    match output.action.as_str() {
        "reply" => Some(Plan::Reply),
        "clarify" if !question.is_empty() => {
            Some(Plan::Clarify(question.chars().take(700).collect()))
        }
        "delegate" | "handoff" => {
            let handoff = output.action == "handoff";
            let mut seen = HashSet::new();
            let assignments: Vec<_> = output
                .tasks
                .into_iter()
                .filter(|task| {
                    task.target != agent.id
                        && !task.brief.trim().is_empty()
                        && roster::find(&task.target).is_some()
                        && seen.insert(task.target.clone())
                })
                .take(if handoff { 1 } else { MAX_RECIPIENTS })
                .map(|task| Assignment {
                    brief: task.brief.trim().chars().take(1000).collect(),
                    ..task
                })
                .collect();
            (!assignments.is_empty()).then_some(Plan::Share {
                handoff,
                assignments,
            })
        }
        _ => None,
    }
}

pub async fn plan(
    luna: &Luna,
    agent: &Agent,
    messages: &[ChatMessage],
    task: &str,
    cancel: &CancellationToken,
) -> Result<Plan> {
    let request = &messages.last().expect("tugas memiliki pesan").content;
    let (command, tail) = request
        .split_once(char::is_whitespace)
        .unwrap_or((request, ""));
    if command.eq_ignore_ascii_case("/handoff") {
        let tail = tail.trim();
        if let Some((target, brief)) = tail.split_once(char::is_whitespace) {
            let id = target.to_ascii_lowercase();
            let selected = roster::find(&id).or_else(|| {
                roster::agents()
                    .find(|candidate| candidate.skills.iter().any(|skill| skill.id == id))
            });
            if let Some(selected) =
                selected.filter(|target| target.id != agent.id && !brief.trim().is_empty())
            {
                return Ok(Plan::Share {
                    handoff: true,
                    assignments: vec![Assignment {
                        target: selected.id.clone(),
                        brief: brief.trim().to_owned(),
                    }],
                });
            }
        }
        return Ok(Plan::Clarify(HANDOFF_HELP.into()));
    }

    let force = command.eq_ignore_ascii_case("/tim");
    let team: Vec<_> = roster::agents()
        .filter(|candidate| candidate.id != agent.id)
        .collect();
    let format = json!({
        "type": "object", "required": ["action", "question", "tasks"],
        "properties": {
            "action": { "enum": ["reply", "clarify", "delegate", "handoff"] },
            "question": { "type": "string" },
            "tasks": { "type": "array", "maxItems": MAX_RECIPIENTS,
              "items": { "type": "object", "required": ["target", "brief"],
                "properties": { "target": { "enum": team.iter().map(|a| &a.id).collect::<Vec<_>>() },
                    "brief": { "type": "string" } } } }
        }
    });
    let catalog = team
        .iter()
        .map(|a| {
            format!(
                "{} | {} | {}",
                a.id,
                a.skills
                    .iter()
                    .map(|s| s.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                a.focus
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let team_preference = if force {
        "Pengguna meminta kerja tim melalui /tim: pilih delegate bila ada spesialis yang relevan."
    } else {
        "Rutekan secara otomatis bila keahlian agen lain diperlukan."
    };
    let system = format!(
        "{}\nMODE PERENCANAAN TUGAS. Pilih satu action.\n\
        reply: agen ini dapat menjawab sendiri. clarify: tulis satu pertanyaan untuk input penting.\n\
        delegate: beri tugas pada satu sampai tiga spesialis dan rangkum hasilnya. handoff: satu spesialis memberi jawaban akhir.\n\
        {team_preference}\nTulis tujuan dan hasil yang diharapkan pada setiap brief. Hanya rencanakan tindakan yang tersedia.\n{catalog}",
        roster::system_prompt(agent),
    );
    let text = luna
        .run(
            Call {
                system,
                messages,
                tokens: 600,
                format: Some(format),
                cancel,
                task,
            },
            None,
        )
        .await?;
    Ok(parse_plan(&text, agent).unwrap_or_else(|| {
        if force {
            Plan::Clarify("Rencana delegasi belum valid. Sebutkan hasil dan spesialis yang diperlukan, atau gunakan /handoff.".into())
        } else {
            Plan::Reply
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_duplicate_self_and_unknown_recipients() {
        let plan = parse_plan(
            r#"{"action":"delegate","tasks":[
          {"target":"ghost","brief":"Uji"},{"target":"coordinator","brief":"Uji"},
          {"target":"grun-mail","brief":"Triase"},{"target":"grun-mail","brief":"Duplikat"},
          {"target":"social-media","brief":"Metrik"}]}"#,
            roster::find("coordinator").unwrap(),
        )
        .unwrap();
        let Plan::Share { assignments, .. } = plan else {
            panic!("expected delegation")
        };
        assert_eq!(
            assignments
                .iter()
                .map(|a| a.target.as_str())
                .collect::<Vec<_>>(),
            ["grun-mail", "social-media"]
        );
    }
}
