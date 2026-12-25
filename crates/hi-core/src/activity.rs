//! Live Rustyfiles / HyperDownload operation activity feed.

use std::collections::HashMap;

use jiff::{SignedDuration, Timestamp};

/// Live progress pill item pushed by Rustyfiles (file copy/move/archive) or HyperDownload.
#[derive(Clone, Debug)]
pub struct LiveActivity {
    pub id: String,
    pub label: String,
    /// 0.0..=1.0
    pub progress: f32,
    pub updated_at: Timestamp,
}

#[derive(Default)]
pub struct ActivityHub {
    activities: HashMap<String, LiveActivity>,
}

impl ActivityHub {
    pub fn upsert_activity(&mut self, act: LiveActivity) {
        self.activities.insert(act.id.clone(), act);
        prune_activities(&mut self.activities);
    }

    pub fn remove_activity(&mut self, id: &str) {
        self.activities.remove(id);
    }

    pub fn is_empty(&self) -> bool {
        self.activities.is_empty()
    }

    /// Activities, most recently updated first.
    pub fn activities(&self) -> Vec<&LiveActivity> {
        let mut list: Vec<&LiveActivity> = self.activities.values().collect();
        list.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
        list
    }
}

fn prune_activities(map: &mut HashMap<String, LiveActivity>) {
    let cutoff = Timestamp::now() - SignedDuration::from_hours(1);
    map.retain(|_, a| a.updated_at >= cutoff);
    while map.len() > 32 {
        if let Some(k) = map.iter().min_by_key(|(_, a)| a.updated_at).map(|(k, _)| k.clone()) {
            map.remove(&k);
        } else {
            break;
        }
    }
}
