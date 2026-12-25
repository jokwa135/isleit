//! Focus Timer (Pomodoro cycles), Zen Mode state, and persistent Focus Journal.

use std::path::Path;

use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};

use crate::settings::{AmbientNoise, Settings};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FocusPhase {
    Idle,
    Work,
    ShortBreak,
    LongBreak,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FocusJournalEntry {
    pub started_at: Timestamp,
    pub duration_secs: u32,
    pub phase: FocusPhase,
    pub completed: bool,
}

#[derive(Clone, Debug)]
pub struct FocusEngine {
    pub phase: FocusPhase,
    pub running: bool,
    pub remaining_secs: u32,
    pub total_secs: u32,
    pub session_index: u32,
    pub cycles: u32,
    pub work_secs: u32,
    pub short_break_secs: u32,
    pub long_break_secs: u32,
    pub zen_active: bool,
    pub noise: AmbientNoise,
    pub noise_volume: f32,
    pub dim_screen: bool,
    pub journal: Vec<FocusJournalEntry>,
    started_at: Option<Timestamp>,
}

impl FocusEngine {
    pub fn from_settings(s: &Settings, data_dir: &Path) -> Self {
        let journal = load_journal(data_dir);
        let work_secs = s.focus_work_mins.max(1) * 60;
        Self {
            phase: FocusPhase::Idle,
            running: false,
            remaining_secs: work_secs,
            total_secs: work_secs,
            session_index: 1,
            cycles: s.focus_cycles.max(1),
            work_secs,
            short_break_secs: s.focus_short_break_mins.max(1) * 60,
            long_break_secs: s.focus_long_break_mins.max(1) * 60,
            zen_active: false,
            noise: s.zen_noise,
            noise_volume: s.zen_volume.clamp(0.0, 1.0),
            dim_screen: s.zen_dim_screen,
            journal,
            started_at: None,
        }
    }

    pub fn set_noise(&mut self, noise: AmbientNoise) {
        self.noise = noise;
        self.zen_active = noise != AmbientNoise::Off;
    }

    pub fn toggle_dim(&mut self) {
        self.dim_screen = !self.dim_screen;
    }

    pub fn effective_noise(&self) -> AmbientNoise {
        if self.running || self.zen_active {
            self.noise
        } else {
            AmbientNoise::Off
        }
    }

    pub fn effective_dim(&self) -> bool {
        self.dim_screen && self.running
    }

    pub fn toggle_start_pause(&mut self) {
        if self.phase == FocusPhase::Idle {
            self.phase = FocusPhase::Work;
            self.remaining_secs = self.work_secs;
            self.total_secs = self.work_secs;
            self.started_at = Some(Timestamp::now());
            self.running = true;
            self.zen_active = true;
        } else {
            self.running = !self.running;
            self.zen_active = self.running;
        }
    }

    pub fn reset(&mut self) {
        self.phase = FocusPhase::Idle;
        self.running = false;
        self.zen_active = false;
        self.remaining_secs = self.work_secs;
        self.total_secs = self.work_secs;
        self.session_index = 1;
        self.started_at = None;
    }

    /// Advances the timer by 1 second. Returns `Some(completed_phase)` when a phase finishes.
    pub fn tick_second(&mut self, data_dir: &Path) -> Option<FocusPhase> {
        if !self.running || self.phase == FocusPhase::Idle {
            return None;
        }
        if self.remaining_secs > 1 {
            self.remaining_secs -= 1;
            return None;
        }
        let finished = self.phase;
        if finished == FocusPhase::Work {
            self.journal.push(FocusJournalEntry {
                started_at: self.started_at.unwrap_or_else(Timestamp::now),
                duration_secs: self.total_secs,
                phase: finished,
                completed: true,
            });
            let _ = save_journal(data_dir, &self.journal);
        }
        self.advance_phase();
        Some(finished)
    }

    pub fn skip_phase(&mut self) {
        if self.phase == FocusPhase::Idle {
            self.toggle_start_pause();
        } else {
            self.advance_phase();
        }
    }

    fn advance_phase(&mut self) {
        match self.phase {
            FocusPhase::Work => {
                if self.session_index >= self.cycles {
                    self.phase = FocusPhase::LongBreak;
                    self.total_secs = self.long_break_secs;
                    self.remaining_secs = self.long_break_secs;
                } else {
                    self.phase = FocusPhase::ShortBreak;
                    self.total_secs = self.short_break_secs;
                    self.remaining_secs = self.short_break_secs;
                }
            }
            FocusPhase::ShortBreak => {
                self.session_index += 1;
                self.phase = FocusPhase::Work;
                self.total_secs = self.work_secs;
                self.remaining_secs = self.work_secs;
                self.started_at = Some(Timestamp::now());
            }
            FocusPhase::LongBreak | FocusPhase::Idle => {
                self.session_index = 1;
                self.phase = FocusPhase::Work;
                self.total_secs = self.work_secs;
                self.remaining_secs = self.work_secs;
                self.started_at = Some(Timestamp::now());
            }
        }
    }

    pub fn formatted_remaining(&self) -> String {
        let mins = self.remaining_secs / 60;
        let secs = self.remaining_secs % 60;
        format!("{mins:02}:{secs:02}")
    }

    pub fn progress(&self) -> f32 {
        if self.total_secs == 0 {
            return 0.0;
        }
        1.0 - (self.remaining_secs as f32 / self.total_secs as f32)
    }

    pub fn completed_today(&self) -> usize {
        let today = ZonedDateTime::now().date();
        self.journal
            .iter()
            .filter(|e| {
                e.completed
                    && e.phase == FocusPhase::Work
                    && e.started_at.to_zoned_datetime(TimeZone::system()).date() == today
            })
            .count()
    }
}

fn load_journal(data_dir: &Path) -> Vec<FocusJournalEntry> {
    std::fs::read(data_dir.join("focus_journal.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_journal(data_dir: &Path, entries: &[FocusJournalEntry]) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let path = data_dir.join("focus_journal.json");
    let tmp = data_dir.join("focus_journal.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(entries).unwrap_or_default())?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pomodoro_cycles_through_work_and_breaks() {
        let tmp = std::env::temp_dir().join(format!("hi-focus-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let s = Settings {
            focus_work_mins: 1,
            focus_short_break_mins: 1,
            focus_cycles: 2,
            ..Default::default()
        };
        let mut engine = FocusEngine::from_settings(&s, &tmp);
        engine.work_secs = 2;
        engine.short_break_secs = 2;
        engine.toggle_start_pause();
        assert_eq!(engine.phase, FocusPhase::Work);
        assert_eq!(engine.tick_second(&tmp), None);
        assert_eq!(engine.tick_second(&tmp), Some(FocusPhase::Work));
        assert_eq!(engine.phase, FocusPhase::ShortBreak);
        assert_eq!(engine.completed_today(), 1);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
