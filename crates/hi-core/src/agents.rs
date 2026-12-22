//! Coding Agent session hub (Claude Code, Codex, Cursor, Copilot, Antigravity)
//! and live Rustyfiles / HyperDownload operation activity feed.

use std::collections::HashMap;
use std::sync::mpsc::Sender;

use chrono::{DateTime, Utc};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    ClaudeCode,
    Codex,
    Cursor,
    Copilot,
    Antigravity,
    Custom(String),
}

impl AgentKind {
    pub fn display_name(&self) -> &str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
            Self::Cursor => "Cursor",
            Self::Copilot => "Copilot",
            Self::Antigravity => "Antigravity",
            Self::Custom(s) => s.as_str(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Working,
    WaitingForInput,
    Done,
    Idle,
    Error,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentQuestion {
    pub ask_id: String,
    pub prompt: String,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentSession {
    pub id: String,
    pub kind: AgentKind,
    pub title: String,
    pub detail: String,
    pub status: AgentStatus,
    pub cwd: Option<String>,
    pub updated_at: DateTime<Utc>,
    pub pending_question: Option<AgentQuestion>,
}

/// Incoming event payload from an agent hook (named pipe or JSON-RPC).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentEventPayload {
    pub session_id: String,
    #[serde(default = "default_kind")]
    pub kind: AgentKind,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub detail: String,
    pub status: AgentStatus,
    #[serde(default)]
    pub cwd: Option<String>,
}

fn default_kind() -> AgentKind {
    AgentKind::ClaudeCode
}

/// Live progress pill item pushed by Rustyfiles (file copy/move/archive) or HyperDownload.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LiveActivity {
    pub id: String,
    /// e.g. `"copy"`, `"move"`, `"archive"`, `"download"`
    pub kind: String,
    pub label: String,
    /// 0.0..=1.0
    pub progress: f32,
    pub speed_bps: u64,
    pub eta_secs: Option<u64>,
    pub paused: bool,
    pub updated_at: DateTime<Utc>,
}

pub struct ActivityHub {
    sessions: RwLock<HashMap<String, AgentSession>>,
    waiters: RwLock<HashMap<String, Sender<String>>>,
    activities: RwLock<HashMap<String, LiveActivity>>,
}

impl Default for ActivityHub {
    fn default() -> Self {
        Self::new()
    }
}

impl ActivityHub {
    pub fn new() -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
            waiters: RwLock::new(HashMap::new()),
            activities: RwLock::new(HashMap::new()),
        }
    }

    pub fn record_event(&self, ev: AgentEventPayload) {
        let mut stale_ask_id = None;
        {
            let mut map = self.sessions.write();
            let entry = map.entry(ev.session_id.clone()).or_insert_with(|| AgentSession {
                id: ev.session_id.clone(),
                kind: ev.kind.clone(),
                title: ev.kind.display_name().to_string(),
                detail: String::new(),
                status: ev.status,
                cwd: ev.cwd.clone(),
                updated_at: Utc::now(),
                pending_question: None,
            });
            entry.kind = ev.kind;
            if !ev.title.is_empty() {
                entry.title = ev.title;
            }
            entry.detail = ev.detail;
            entry.status = ev.status;
            if ev.cwd.is_some() {
                entry.cwd = ev.cwd;
            }
            entry.updated_at = Utc::now();
            if ev.status != AgentStatus::WaitingForInput {
                stale_ask_id = entry.pending_question.take().map(|q| q.ask_id);
            }
            prune_sessions(&mut map);
        }
        if let Some(id) = stale_ask_id {
            self.waiters.write().remove(&id);
        }
    }

    pub fn register_question(
        &self,
        session_id: String,
        kind: AgentKind,
        question: AgentQuestion,
        reply_tx: Sender<String>,
    ) {
        let ask_id = question.ask_id.clone();
        let replaced_ask_id;
        self.waiters.write().insert(ask_id, reply_tx);
        {
            let mut map = self.sessions.write();
            let entry = map.entry(session_id.clone()).or_insert_with(|| AgentSession {
                id: session_id,
                kind: kind.clone(),
                title: kind.display_name().to_string(),
                detail: question.prompt.clone(),
                status: AgentStatus::WaitingForInput,
                cwd: None,
                updated_at: Utc::now(),
                pending_question: None,
            });
            entry.status = AgentStatus::WaitingForInput;
            entry.detail = question.prompt.clone();
            replaced_ask_id = entry.pending_question.replace(question).map(|q| q.ask_id);
            entry.updated_at = Utc::now();
            prune_sessions(&mut map);
        }
        if let Some(old_id) = replaced_ask_id {
            self.waiters.write().remove(&old_id);
        }
    }

    pub fn answer_question(&self, ask_id: &str, answer: String) -> bool {
        let tx = self.waiters.write().remove(ask_id);
        let mut sessions = self.sessions.write();
        for s in sessions.values_mut() {
            if s.pending_question.as_ref().is_some_and(|q| q.ask_id == ask_id) {
                s.pending_question = None;
                s.status = AgentStatus::Working;
                s.updated_at = Utc::now();
            }
        }
        if let Some(tx) = tx {
            tx.send(answer).is_ok()
        } else {
            false
        }
    }

    pub fn sessions(&self) -> Vec<AgentSession> {
        let mut list: Vec<AgentSession> = self.sessions.read().values().cloned().collect();
        list.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
        list
    }

    pub fn active_agent(&self) -> Option<AgentSession> {
        let list = self.sessions();
        list.iter()
            .find(|s| s.status == AgentStatus::WaitingForInput)
            .or_else(|| list.iter().find(|s| s.status == AgentStatus::Working))
            .cloned()
    }

    pub fn upsert_activity(&self, act: LiveActivity) {
        let mut map = self.activities.write();
        map.insert(act.id.clone(), act);
        prune_activities(&mut map);
    }

    pub fn remove_activity(&self, id: &str) {
        self.activities.write().remove(id);
    }

    pub fn activities(&self) -> Vec<LiveActivity> {
        let mut list: Vec<LiveActivity> = self.activities.read().values().cloned().collect();
        list.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
        list
    }
}

fn prune_sessions(map: &mut HashMap<String, AgentSession>) {
    let cutoff = Utc::now() - chrono::Duration::hours(6);
    map.retain(|_, s| s.updated_at >= cutoff || s.status == AgentStatus::WaitingForInput);
    while map.len() > 32 {
        let oldest = map
            .iter()
            .filter(|(_, s)| s.status != AgentStatus::WaitingForInput)
            .min_by_key(|(_, s)| s.updated_at)
            .map(|(k, _)| k.clone());
        if let Some(k) = oldest {
            map.remove(&k);
        } else {
            break;
        }
    }
}

fn prune_activities(map: &mut HashMap<String, LiveActivity>) {
    let cutoff = Utc::now() - chrono::Duration::hours(1);
    map.retain(|_, a| a.updated_at >= cutoff);
    while map.len() > 32 {
        if let Some(k) = map.iter().min_by_key(|(_, a)| a.updated_at).map(|(k, _)| k.clone()) {
            map.remove(&k);
        } else {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_question_and_answer_flow() {
        let hub = ActivityHub::new();
        let (tx, rx) = std::sync::mpsc::channel();
        hub.register_question(
            "sess-1".into(),
            AgentKind::ClaudeCode,
            AgentQuestion {
                ask_id: "ask-42".into(),
                prompt: "Run cargo test?".into(),
                options: vec!["Allow".into(), "Deny".into()],
            },
            tx,
        );
        assert_eq!(hub.active_agent().unwrap().status, AgentStatus::WaitingForInput);
        assert!(hub.answer_question("ask-42", "Allow".into()));
        assert_eq!(rx.recv().unwrap(), "Allow");
        assert_eq!(hub.active_agent().unwrap().status, AgentStatus::Working);
    }
}
