//! Live activity progress feed for sibling `-it` apps, Rustyfiles, and add-ons.

use std::collections::HashMap;

use jiff::{SignedDuration, Timestamp};

/// Live progress item pushed by an external app (e.g. STACKit, RIPit, WIPEit, Rustyfiles).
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
        prune_activities(&mut self.activities, Timestamp::now());
    }

    pub fn remove_activity(&mut self, id: &str) {
        self.activities.remove(id);
    }

    pub fn is_empty(&self) -> bool {
        self.activities.is_empty()
    }

    /// Drops stale activities that have not been updated within the timeout.
    /// Returns `true` if any activity was removed.
    pub fn prune_stale(&mut self, now: Timestamp) -> bool {
        let before = self.activities.len();
        prune_activities(&mut self.activities, now);
        self.activities.len() != before
    }

    /// Activities, most recently updated first.
    pub fn activities(&self) -> Vec<&LiveActivity> {
        let mut list: Vec<&LiveActivity> = self.activities.values().collect();
        list.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
        list
    }
}

fn prune_activities(map: &mut HashMap<String, LiveActivity>, now: Timestamp) {
    let cutoff = now - SignedDuration::from_mins(10);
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
    fn stale_activities_are_pruned_gracefully() {
        let mut hub = ActivityHub::default();
        let now = Timestamp::now();
        hub.upsert_activity(LiveActivity {
            id: "ripit-job".into(),
            label: "Ripping clip".into(),
            progress: 0.4,
            updated_at: now - SignedDuration::from_mins(12),
        });
        assert!(hub.is_empty());

        hub.upsert_activity(LiveActivity {
            id: "wipeit-clean".into(),
            label: "Cleaning cache".into(),
            progress: 0.5,
            updated_at: now,
        });
        assert!(!hub.prune_stale(now + SignedDuration::from_mins(5)));
        assert_eq!(hub.activities().len(), 1);
        assert!(hub.prune_stale(now + SignedDuration::from_mins(11)));
        assert!(hub.is_empty());
    }
}
