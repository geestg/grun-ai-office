use crate::consent::{self, Source};
use anyhow::{Context, Result, ensure};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub fn timestamp() -> String {
    crate::clock::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Phase {
    #[serde(rename = "TASK_STATE_SUBMITTED")]
    Submitted,
    #[serde(rename = "TASK_STATE_WORKING")]
    Working,
    #[serde(rename = "TASK_STATE_COMPLETED")]
    Completed,
    #[serde(rename = "TASK_STATE_FAILED")]
    Failed,
    #[serde(rename = "TASK_STATE_CANCELED", alias = "TASK_STATE_CANCELLED")]
    Canceled,
    #[serde(rename = "TASK_STATE_INPUT_REQUIRED")]
    InputRequired,
}

impl Phase {
    pub fn running(self) -> bool {
        matches!(self, Self::Submitted | Self::Working)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Part {
    pub text: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub role: String,
    pub message_id: String,
    pub parts: Vec<Part>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_id: Option<String>,
}

impl Message {
    pub fn new(role: &str, text: String) -> Self {
        Self {
            role: role.into(),
            parts: vec![Part { text }],
            message_id: Uuid::new_v4().to_string(),
            task_id: None,
            context_id: None,
        }
    }

    pub fn text(&self) -> String {
        self.parts
            .iter()
            .map(|part| part.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn valid_user_message(&self) -> bool {
        let valid_id = |id: &str| !id.trim().is_empty() && id.chars().count() <= 128;
        self.role == "ROLE_USER"
            && valid_id(&self.message_id)
            && !self.parts.is_empty()
            && self.parts.len() <= 8
            && self.parts.iter().all(|part| !part.text.trim().is_empty())
            && self
                .parts
                .iter()
                .map(|part| part.text.chars().count())
                .sum::<usize>()
                <= 4000
            && self.task_id.as_deref().is_none_or(valid_id)
            && self.context_id.as_deref().is_none_or(valid_id)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Change {
    pub state: Phase,
    pub at: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    pub agent_id: String,
    pub root_task_id: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partial: Option<bool>,
    /// Setiap perubahan status beserta waktunya, dari diajukan sampai berakhir.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trail: Vec<Change>,
    /// Sumber yang benar-benar dibaca untuk angka dalam hasil tugas ini.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: Phase,
    pub timestamp: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<Message>,
}

impl Status {
    pub fn new(state: Phase, text: Option<String>) -> Self {
        Self {
            state,
            timestamp: timestamp(),
            message: text.map(|text| Message::new("ROLE_AGENT", text)),
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    pub artifact_id: String,
    pub name: String,
    pub parts: Vec<Part>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub context_id: String,
    pub status: Status,
    pub metadata: Metadata,
    #[serde(default)]
    pub history: Vec<Message>,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reporting_evidence: Option<crate::reporting::Evidence>,
}

impl Task {
    /// Satu-satunya jalan mengubah status, supaya setiap perubahannya ikut tercatat.
    pub fn turn(&mut self, status: Status) {
        self.metadata.trail.push(Change { state: status.state, at: status.timestamp.clone() });
        self.status = status;
    }

    pub fn sources(&self) -> Vec<Source> {
        let mut sources = self.metadata.sources.clone();
        if self.reporting_evidence.is_some() {
            consent::add(&mut sources, &[Source::CompanyDrive]);
        }
        sources
    }

    pub fn output(&self) -> String {
        self.artifacts
            .first()
            .and_then(|item| item.parts.first())
            .map(|part| part.text.clone())
            .or_else(|| self.status.message.as_ref().map(Message::text))
            .unwrap_or_default()
    }
}

pub struct Store {
    directory: PathBuf,
    _lock: File,
}

impl Store {
    pub fn open(directory: PathBuf) -> Result<Self> {
        if !directory.exists() {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(&directory)?;
        }
        let lock = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(directory.join(".backend.lock"))?;
        FileExt::try_lock_exclusive(&lock).context("Folder tugas sedang digunakan backend lain")?;
        let store = Self {
            directory,
            _lock: lock,
        };
        for record in store.iter()? {
            let mut task = record?;
            if task.status.state.running() {
                task.turn(Status::new(
                    Phase::Failed,
                    Some("Server berhenti saat tugas berjalan. Ajukan tugas kembali.".into()),
                ));
                store.save(&task)?;
            }
        }
        Ok(store)
    }

    pub fn get(&self, id: &str) -> Result<Option<Task>> {
        Self::load(&self.directory, id)
    }

    pub fn load(directory: &Path, id: &str) -> Result<Option<Task>> {
        if Uuid::parse_str(id).is_err() {
            return Ok(None);
        }
        match Self::read(&directory.join(format!("{id}.json"))) {
            Ok(task) => Ok(Some(task)),
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound) =>
            {
                Ok(None)
            }
            Err(error) => Err(error.into()),
        }
    }

    pub fn iter(&self) -> Result<impl Iterator<Item = Result<Task>>> {
        let files = fs::read_dir(&self.directory)?;
        Ok(files.filter_map(|entry| match entry {
            Ok(entry) => {
                let path = entry.path();
                let id = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or_default();
                (path
                    .extension()
                    .is_some_and(|extension| extension == "json")
                    && Uuid::parse_str(id).is_ok())
                .then(|| Self::read(&path))
            }
            Err(error) => Some(Err(error.into())),
        }))
    }

    fn read(path: &Path) -> Result<Task> {
        let task: Task = serde_json::from_reader(std::io::BufReader::new(File::open(path)?))
            .with_context(|| format!("Rekaman tugas tidak valid: {}", path.display()))?;
        ensure!(
            path.file_stem().is_some_and(|id| id == task.id.as_str()),
            "ID rekaman tugas berbeda dari berkas"
        );
        Ok(task)
    }

    pub fn save(&self, task: &Task) -> Result<()> {
        ensure!(Uuid::parse_str(&task.id).is_ok(), "ID tugas tidak valid");
        let mut temp = tempfile::NamedTempFile::new_in(&self.directory)?;
        serde_json::to_writer(temp.as_file_mut(), task)?;
        temp.as_file_mut().flush()?;
        temp.as_file().sync_all()?;
        temp.persist(self.directory.join(format!("{}.json", task.id)))?;
        Ok(())
    }
}
