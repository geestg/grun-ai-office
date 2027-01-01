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
    /// Agen yang hasilnya dibutuhkan lebih dulu.
    #[serde(default)]
    pub after: Vec<String>,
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

/// Benar bila setiap tugas akhirnya dapat dimulai.
fn sortable(tasks: &[Assignment]) -> bool {
    let mut done = HashSet::new();
    while done.len() < tasks.len() {
        let ready: Vec<_> = tasks.iter().filter(|task| !done.contains(&task.target) && task.after.iter().all(|id| done.contains(id))).map(|task| task.target.clone()).collect();
        if ready.is_empty() {
            return false;
        }
        done.extend(ready);
    }
    true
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
            let mut assignments: Vec<_> = output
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
            let chosen: Vec<_> = assignments.iter().map(|task| task.target.clone()).collect();
            for task in &mut assignments {
                let own = task.target.clone();
                task.after.retain(|id| *id != own && chosen.contains(id));
            }
            // Tugas yang saling menunggu tidak akan pernah mulai, jadi urutannya dilepas dan semuanya berjalan bersamaan.
            if !sortable(&assignments) {
                assignments.iter_mut().for_each(|task| task.after.clear());
            }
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
                        after: Vec::new(),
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
                    "brief": { "type": "string" },
                    "after": { "type": "array", "items": { "enum": team.iter().map(|a| &a.id).collect::<Vec<_>>() } } } } }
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
        {team_preference}\nTulis tujuan dan hasil yang diharapkan pada setiap brief. Isi after hanya bila tugas itu memerlukan hasil agen lain; tugas lainnya berjalan bersamaan. Hanya rencanakan tindakan yang tersedia.\n{catalog}",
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

    #[test]
    fn tasks_wait_only_for_chosen_agents_and_never_for_each_other() {
        let after = |tasks: &str| {
            let text = format!(r#"{{"action":"delegate","tasks":[{tasks}]}}"#);
            let Some(Plan::Share { assignments, .. }) = parse_plan(&text, roster::find("coordinator").unwrap()) else { panic!("expected delegation") };
            assignments.into_iter().map(|task| task.after).collect::<Vec<_>>()
        };
        assert_eq!(
            after(r#"{"target":"social-media","brief":"Metrik"},{"target":"grun-mail","brief":"Draf","after":["social-media","meta-ads","grun-mail"]}"#),
            [vec![], vec!["social-media".to_owned()]],
            "agen di luar rencana dan dirinya sendiri tidak ditunggu"
        );
        assert!(after(r#"{"target":"social-media","brief":"A","after":["grun-mail"]},{"target":"grun-mail","brief":"B","after":["social-media"]}"#).iter().all(Vec::is_empty));
    }
}
