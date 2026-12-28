//! Tandem, the voice assistant, shown on the island: whether it listens or talks, which agents work, and
//! what they ask. It runs as its own app and is reached over a private pipe that only answers ISLEit.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};
use serde_json::{Value, json};

use crate::avatar::{Scene, Shown};
use crate::state::BgUpdate;

const PIPE: &str = r"\\.\pipe\tandem-island";
/// Longest line accepted from the pipe.
const MAX_LINE: u64 = 4 * 1024 * 1024;

/// Agents a message can go to, as shown.
pub const AGENTS: [&str; 4] = ["Claude", "Codex", "Hermes", "Neon"];
const AGENT_IDS: [&str; 4] = ["claude", "codex", "hermes", "antigravity"];

fn agent_index(v: &Value) -> Option<usize> {
    let id = v.as_str()?;
    AGENT_IDS.iter().position(|a| *a == id)
}

fn agent_name(id: &str) -> String {
    match AGENT_IDS.iter().position(|a| *a == id) {
        Some(i) => AGENTS[i].to_string(),
        None => match id {
            "you" => "You".into(),
            "jarvis" | "off" => "Tandem".into(),
            "" => "Agent".into(),
            other => other[..1].to_uppercase() + &other[1..],
        },
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Voice {
    #[default]
    Off,
    Connecting,
    Listening,
    Thinking,
    Speaking,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Approval {
    pub id: String,
    pub agent: String,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub who: String,
    pub mine: bool,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Busy {
    id: String,
    pub agent: String,
    pub since: Instant,
}

/// Everything the island knows about Tandem.
#[derive(Debug, Default)]
pub struct Assist {
    pub installed: bool,
    pub online: bool,
    pub voice: Voice,
    pub muted: bool,
    /// Loudness of you or of Tandem, 0 to 1.
    pub level: f32,
    /// What it is saying.
    pub caption: String,
    pub busy: Vec<Busy>,
    pub approvals: Vec<Approval>,
    pub lines: Vec<Line>,
    /// Index in `AGENTS` of who typed messages go to.
    pub target: usize,
    /// It reads something aloud outside a live conversation.
    reading: bool,
    live: Voice,
    /// Who you talk to live.
    host: Option<usize>,
    /// Who is being read aloud, when Tandem says so, and who wrote last.
    source: Option<usize>,
    wrote: Option<usize>,
    /// What each agent in `AGENTS` is up to.
    scenes: [Option<Scene>; 4],
}

pub enum Update {
    Offline { installed: bool },
    /// The full picture, sent after connecting.
    State(Value),
    Event(String, Value),
    /// A command failed; the text is for the user.
    Failed(String),
}

pub enum Command {
    Talk(bool),
    Mute(bool),
    Send { to: usize, text: String },
    Decide { id: String, allow: bool },
    Stop,
    Open,
}

const MAX_LINES: usize = 30;

impl Assist {
    pub fn is_active(&self) -> bool {
        self.voice != Voice::Off || !self.busy.is_empty() || !self.approvals.is_empty()
    }

    /// Who to show while Tandem runs, chosen as Tandem does: whoever asks, talks or works, else who your messages go to.
    pub fn shown(&self) -> Shown {
        let named = |name: &str| AGENTS.iter().position(|a| *a == name);
        let host = self.host.unwrap_or(self.target);
        let plain = |agent| Shown { agent, ..Shown::default() };
        if let Some(a) = self.approvals.first() {
            return Shown { waiting: true, ..plain(named(&a.agent).unwrap_or(self.target)) };
        }
        match self.voice {
            Voice::Speaking if self.reading => {
                return Shown { speaking: true, ..plain(self.source.or(self.wrote).unwrap_or(self.target)) };
            }
            Voice::Speaking => return Shown { speaking: true, ..plain(host) },
            Voice::Listening | Voice::Connecting => return plain(host),
            Voice::Thinking => return Shown { scene: self.scenes[host].or(Some(Scene::Thinking)), ..plain(host) },
            Voice::Off => {}
        }
        let agent = self.busy.first().and_then(|b| named(&b.agent)).unwrap_or(self.target);
        Shown { scene: self.scenes[agent], ..plain(agent) }
    }

    fn say(&mut self, who: String, mine: bool, text: &str) {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        // The same words can arrive as speech and as a room message
        if text.is_empty() || self.lines.last().is_some_and(|l| l.text == text) {
            return;
        }
        if !mine {
            self.caption = text.clone();
        }
        self.lines.push(Line { who, mine, text });
        if self.lines.len() > MAX_LINES {
            self.lines.remove(0);
        }
    }

    fn live_state(&mut self, v: &Value) {
        self.muted = v["muted"].as_bool().unwrap_or(false);
        self.host = agent_index(&v["provider"]);
        self.live = match (v["active"].as_bool().unwrap_or(false), v["state"].as_str().unwrap_or("")) {
            (false, _) => Voice::Off,
            (_, "connecting" | "starting") => Voice::Connecting,
            (_, "speaking" | "talking") => Voice::Speaking,
            (_, "thinking" | "working" | "waiting") => Voice::Thinking,
            _ => Voice::Listening,
        };
        self.settle();
    }

    fn settle(&mut self) {
        self.voice = if self.reading { Voice::Speaking } else { self.live };
        if matches!(self.voice, Voice::Off | Voice::Thinking | Voice::Connecting) {
            self.level = 0.0;
        }
    }

    fn agents(&mut self, v: &Value) {
        let working: Vec<&str> =
            v.as_array().into_iter().flatten().filter(|a| a["state"] == "working").filter_map(|a| a["agent"].as_str()).collect();
        for a in v.as_array().into_iter().flatten() {
            if let Some(i) = agent_index(&a["agent"]) {
                self.scenes[i] = scene_for(a["state"].as_str().unwrap_or(""), a["activity"].as_str().unwrap_or(""));
            }
        }
        self.busy.retain(|b| working.contains(&b.id.as_str()));
        for id in working {
            if !self.busy.iter().any(|b| b.id == id) {
                self.busy.push(Busy { id: id.into(), agent: agent_name(id), since: Instant::now() });
            }
        }
    }

    fn approval(&mut self, v: &Value) {
        let text = |k: &str| v[k].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        let id = v["id"].as_str().unwrap_or("").to_string();
        if !id.is_empty() && !self.approvals.iter().any(|a| a.id == id) {
            self.approvals.push(Approval { id, agent: agent_name(&text("agent")), title: text("title"), detail: text("detail") });
        }
    }

    fn message(&mut self, m: &Value) {
        let from = m["from"].as_str().unwrap_or("");
        // Agents mark the part to read aloud; the mark itself is not for reading
        let text = m["text"].as_str().unwrap_or("").replace("<speak>", "").replace("</speak>", " ");
        self.wrote = agent_index(&m["from"]).or(self.wrote);
        self.say(agent_name(from), from == "you", &text);
    }

    /// Takes one update. Returns true when the user should be made aware of something new.
    pub fn apply(&mut self, u: Update) -> bool {
        let asked = self.approvals.len();
        match u {
            Update::Offline { installed } => *self = Self { installed, target: self.target, ..Self::default() },
            Update::State(v) => {
                *self = Self { installed: true, online: true, target: self.target, ..Self::default() };
                v["messages"].as_array().into_iter().flatten().for_each(|m| self.message(m));
                self.caption.clear();
                self.live_state(&v["live"]);
                self.agents(&v["agents"]);
                v["approvals"].as_array().into_iter().flatten().for_each(|a| self.approval(a));
                if let Some(i) = v["target"].as_str().and_then(|t| AGENT_IDS.iter().position(|a| *a == t)) {
                    self.target = i;
                }
            }
            Update::Event(name, v) => match name.as_str() {
                "live-state" => self.live_state(&v),
                "live-mute" => self.muted = v.as_bool().unwrap_or(false),
                "live-levels" => {
                    let side = if self.voice == Voice::Speaking { "output" } else { "input" };
                    self.level = v[side].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                }
                "speech-source" => self.source = agent_index(&v),
                "speech-state" => {
                    self.reading = v == "speaking";
                    self.settle();
                }
                "speech-level" if self.reading => self.level = v.as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32,
                "voice-transcript" => {
                    let who = v["source"].as_str().unwrap_or("");
                    let name = if who == "you" { "You".into() } else { "Tandem".to_string() };
                    self.say(name, who == "you", v["text"].as_str().unwrap_or(""));
                }
                "agent-status" => self.agents(&v),
                "agent-approval" => self.approval(&v),
                "agent-approval-done" => self.approvals.retain(|a| v != a.id.as_str()),
                "room-message" => self.message(&v),
                _ => {}
            },
            Update::Failed(_) => {}
        }
        self.approvals.len() > asked
    }
}

/// The scene for an agent's state, as Tandem picks it.
fn scene_for(state: &str, activity: &str) -> Option<Scene> {
    let does = |words: &[&str]| {
        let activity = activity.to_lowercase();
        words.iter().any(|w| activity.contains(w))
    };
    match state {
        "stopped" | "failed" => Some(Scene::Offline),
        "starting" => Some(Scene::Thinking),
        "working" if does(&["read", "search", "brows", "fetch", "look up", "lookup", "inspect", "grep", "find", "scan"]) => Some(Scene::Searching),
        "working" if does(&["think", "plan", "reason", "analys", "analyz"]) => Some(Scene::Thinking),
        "working" => Some(Scene::Working),
        _ => None,
    }
}

/// Where Tandem is installed. `custom` is the program the user's settings name, if any.
fn installed_exe(custom: &str) -> Option<PathBuf> {
    let mut places = vec![PathBuf::from(custom)];
    if let Some(local) = dirs::data_local_dir() {
        places.push(local.join(r"Programs\Tandem\tandem.exe"));
        places.push(local.join(r"Tandem\tandem.exe"));
    }
    places.into_iter().find(|p| p.is_file())
}

/// The program at the other end of a pipe, and its process id.
fn server_program(pipe: &File) -> Option<(PathBuf, u32)> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    let (mut pid, mut buf) = (0, [0u16; 1024]);
    let mut len = buf.len() as u32;
    unsafe {
        GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut pid).ok()?;
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let got = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, windows_core::PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        got.ok()?;
    }
    Some((PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])), pid))
}

struct Link {
    pipe: String,
    /// The only program trusted to be Tandem; `None` accepts any, for tests.
    exe: Option<PathBuf>,
}

impl Link {
    fn open(&self, call: &str, args: Value) -> Result<BufReader<File>, String> {
        let gone = |_| "Tandem isn't running.".to_string();
        let mut pipe = File::options().read(true).write(true).open(&self.pipe).map_err(gone)?;
        if let Some(exe) = &self.exe {
            let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
                (Ok(a), Ok(b)) => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
                _ => false,
            };
            let Some((_, pid)) = server_program(&pipe).filter(|(p, _)| same(p, exe)) else {
                return Err("Another program is answering for Tandem.".into());
            };
            // Tests run a second Tandem on a desktop of their own, which is not the user's
            if !hi_win::windows::on_this_desktop(pid) {
                return Err("Tandem is being tested.".into());
            }
        }
        let mut line = json!({ "protocol": "tandem-ipc/1", "call": call, "args": args }).to_string();
        line.push('\n');
        pipe.write_all(line.as_bytes()).map_err(gone)?;
        Ok(BufReader::new(pipe))
    }

    fn next(from: &mut BufReader<File>) -> Option<Value> {
        let mut line = Vec::new();
        from.by_ref().take(MAX_LINE).read_until(b'\n', &mut line).ok()?;
        serde_json::from_slice(&line).ok()
    }

    fn call(&self, call: &str, args: Value) -> Result<Value, String> {
        let mut pipe = self.open(call, args)?;
        while let Some(frame) = Self::next(&mut pipe) {
            if let Some(v) = frame.get("ok") {
                return Ok(v.clone());
            }
            if let Some(e) = frame.get("error") {
                return Err(e.as_str().unwrap_or("Tandem couldn't do that.").to_string());
            }
        }
        Err("Tandem didn't answer.".into())
    }
}

fn run(link: &Link, command: Command) -> Result<(), String> {
    let (call, args) = match command {
        Command::Talk(on) => (if on { "live_start" } else { "live_stop" }, Value::Null),
        Command::Mute(muted) => ("live_mute", json!({ "muted": muted })),
        Command::Send { to, text } => ("send", json!({ "to": AGENT_IDS[to % AGENT_IDS.len()], "text": text })),
        Command::Decide { id, allow } => ("decide", json!({ "id": id, "allow": allow })),
        Command::Stop => ("stop", Value::Null),
        Command::Open => match link.call("show", Value::Null) {
            Ok(_) => return Ok(()),
            Err(_) => {
                let exe = link.exe.as_ref().ok_or("Tandem isn't installed.")?;
                std::process::Command::new(exe).spawn().map_err(|_| "Tandem couldn't be started.")?;
                return Ok(());
            }
        },
    };
    link.call(call, args).map(|_| ())
}

/// Follows Tandem for as long as `on` is set, and returns where to send commands.
pub fn start(tx: Sender<BgUpdate>, on: Arc<AtomicBool>, custom_exe: &str) -> Sender<Command> {
    let pipe = std::env::var("ISLEIT_TANDEM_PIPE").ok();
    // A test pipe has no installed program behind it
    let exe = if pipe.is_some() { None } else { installed_exe(custom_exe) };
    let link = Arc::new(Link { pipe: pipe.unwrap_or_else(|| PIPE.into()), exe });
    let (commands, inbox): (Sender<Command>, Receiver<Command>) = crossbeam_channel::unbounded();

    let (l, t) = (link.clone(), tx.clone());
    let _ = std::thread::Builder::new().name("hi-tandem-send".into()).spawn(move || {
        while let Ok(c) = inbox.recv() {
            let (l, t) = (l.clone(), t.clone());
            // Starting a conversation can take seconds; stopping must not wait for it
            std::thread::spawn(move || {
                if let Err(e) = run(&l, c) {
                    let _ = t.send(BgUpdate::Assist(Update::Failed(e)));
                }
            });
        }
    });
    let _ = std::thread::Builder::new().name("hi-tandem".into()).spawn(move || {
        let installed = link.exe.is_some() || std::env::var_os("ISLEIT_TANDEM_PIPE").is_some();
        let _ = tx.send(BgUpdate::Assist(Update::Offline { installed }));
        loop {
            // Events first, so nothing is missed between the picture and the first event
            if on.load(Ordering::Relaxed)
                && installed
                && let Ok(mut events) = link.open("subscribe", Value::Null)
                && Link::next(&mut events).is_some_and(|f| f.get("ok").is_some())
                && let Ok(state) = link.call("state", Value::Null)
            {
                let _ = tx.send(BgUpdate::Assist(Update::State(state)));
                while let Some(frame) = Link::next(&mut events) {
                    let ui = &frame["ui"];
                    if let Some(name) = ui["name"].as_str() {
                        let _ = tx.send(BgUpdate::Assist(Update::Event(name.into(), ui["payload"].clone())));
                    }
                    if !on.load(Ordering::Relaxed) {
                        break;
                    }
                }
                let _ = tx.send(BgUpdate::Assist(Update::Offline { installed }));
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
    commands
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(a: &mut Assist, name: &str, v: Value) -> bool {
        a.apply(Update::Event(name.into(), v))
    }

    #[test]
    fn it_shows_whoever_talks_works_or_asks() {
        let mut a = Assist::default();
        let state = |s: &str, does: &str| json!([{ "agent": "hermes", "state": s, "activity": does }]);
        a.apply(Update::State(json!({ "live": { "active": false, "state": "stopped" }, "agents": state("idle", ""), "approvals": [], "messages": [], "target": "codex" })));
        assert_eq!(a.shown(), Shown { agent: 1, ..Shown::default() });
        event(&mut a, "agent-status", state("working", "Searching the web"));
        assert_eq!(a.shown(), Shown { agent: 2, scene: Some(Scene::Searching), ..Shown::default() });
        // Without a source from Tandem, whoever wrote last is the one being read aloud
        event(&mut a, "room-message", json!({ "from": "antigravity", "text": "Hi" }));
        event(&mut a, "speech-state", json!("speaking"));
        assert_eq!(a.shown(), Shown { agent: 3, speaking: true, ..Shown::default() });
        event(&mut a, "speech-source", json!("hermes"));
        assert_eq!(a.shown().agent, 2);
        event(&mut a, "speech-state", json!("idle"));
        event(&mut a, "live-state", json!({ "active": true, "provider": "claude", "state": "speaking" }));
        assert_eq!(a.shown(), Shown { agent: 0, speaking: true, ..Shown::default() });
        event(&mut a, "agent-approval", json!({ "id": "1", "agent": "codex", "title": "Run", "detail": "ls" }));
        assert_eq!(a.shown(), Shown { agent: 1, waiting: true, ..Shown::default() });
    }

    #[test]
    fn it_follows_a_conversation() {
        let mut a = Assist::default();
        a.apply(Update::State(json!({ "live": { "active": false, "muted": false, "state": "stopped" }, "agents": [], "approvals": [], "messages": [{ "from": "claude", "text": "Old news" }], "target": "codex" })));
        assert!(a.online && !a.is_active() && a.caption.is_empty() && a.target == 1);
        event(&mut a, "live-state", json!({ "active": true, "muted": false, "state": "listening" }));
        event(&mut a, "live-levels", json!({ "input": 0.5, "output": 0.1 }));
        assert_eq!((a.voice, a.level), (Voice::Listening, 0.5));
        event(&mut a, "voice-transcript", json!({ "source": "you", "text": "run the tests" }));
        assert!(a.caption.is_empty());
        event(&mut a, "live-state", json!({ "active": true, "muted": false, "state": "speaking" }));
        event(&mut a, "voice-transcript", json!({ "source": "gemini", "text": "All\n passed." }));
        event(&mut a, "room-message", json!({ "from": "claude", "text": "<speak>All passed.</speak>" }));
        assert_eq!((a.voice, a.caption.as_str(), a.lines.len()), (Voice::Speaking, "All passed.", 3));
        event(&mut a, "live-state", json!({ "active": false, "muted": false, "state": "stopped" }));
        // Reading a reply aloud also counts as talking
        event(&mut a, "speech-state", json!("speaking"));
        assert_eq!(a.voice, Voice::Speaking);
        event(&mut a, "speech-state", json!("idle"));
        assert_eq!(a.voice, Voice::Off);
    }

    #[test]
    fn it_shows_who_works_and_what_they_ask() {
        let mut a = Assist::default();
        event(&mut a, "agent-status", json!([{ "agent": "codex", "state": "working" }, { "agent": "claude", "state": "idle" }]));
        assert_eq!(a.busy.iter().map(|b| b.agent.as_str()).collect::<Vec<_>>(), ["Codex"]);
        let ask = json!({ "id": "a-1", "agent": "antigravity", "title": "Run a command", "detail": "git push\n origin", "session": true });
        assert!(event(&mut a, "agent-approval", ask.clone()));
        assert!(!event(&mut a, "agent-approval", ask), "the same question is not new twice");
        assert_eq!((a.approvals[0].agent.as_str(), a.approvals[0].detail.as_str()), ("Neon", "git push origin"));
        event(&mut a, "agent-approval-done", json!("a-1"));
        event(&mut a, "agent-status", json!([]));
        assert!(!a.is_active());
    }
}
