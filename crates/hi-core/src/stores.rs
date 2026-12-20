//! Local persistent stores: Clipboard History, Scratchpad Notes, Notification Inbox, and File Shelf.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

fn atomic_write<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value).unwrap_or_default())?;
    std::fs::rename(tmp, path)
}

fn hash_str(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    h.finalize().iter().take(12).map(|b| format!("{b:02x}")).collect()
}

// --------------------------------------------------------------------------- Clipboard History

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipKind {
    Text,
    Files,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClipItem {
    pub id: String,
    pub kind: ClipKind,
    pub text: String,
    pub files: Vec<String>,
    pub pinned: bool,
    pub copied_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default)]
pub struct ClipboardStore {
    pub items: Vec<ClipItem>,
    pub max_items: usize,
    path: PathBuf,
}

impl ClipboardStore {
    pub fn load(data_dir: &Path, max_items: usize) -> Self {
        let path = data_dir.join("clipboard.json");
        let items: Vec<ClipItem> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            items,
            max_items: max_items.max(10),
            path,
        }
    }

    pub fn push_text(&mut self, text: String) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return false;
        }
        let id = hash_str(trimmed);
        if let Some(pos) = self.items.iter().position(|i| i.id == id) {
            let mut item = self.items.remove(pos);
            item.copied_at = Utc::now();
            self.items.insert(0, item);
        } else {
            self.items.insert(
                0,
                ClipItem {
                    id,
                    kind: ClipKind::Text,
                    text,
                    files: Vec::new(),
                    pinned: false,
                    copied_at: Utc::now(),
                },
            );
        }
        self.trim_and_save();
        true
    }

    pub fn push_files(&mut self, files: Vec<String>) -> bool {
        if files.is_empty() {
            return false;
        }
        let joined = files.join("\n");
        let id = hash_str(&joined);
        let label = if files.len() == 1 {
            Path::new(&files[0])
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| files[0].clone())
        } else {
            format!("{} files", files.len())
        };
        self.items.retain(|i| i.id != id);
        self.items.insert(
            0,
            ClipItem {
                id,
                kind: ClipKind::Files,
                text: label,
                files,
                pinned: false,
                copied_at: Utc::now(),
            },
        );
        self.trim_and_save();
        true
    }

    pub fn toggle_pin(&mut self, id: &str) {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.pinned = !item.pinned;
            let _ = atomic_write(&self.path, &self.items);
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.items.retain(|i| i.id != id);
        let _ = atomic_write(&self.path, &self.items);
    }

    pub fn search(&self, query: &str) -> Vec<&ClipItem> {
        let q = query.trim().to_lowercase();
        let mut out: Vec<&ClipItem> = self
            .items
            .iter()
            .filter(|i| q.is_empty() || i.text.to_lowercase().contains(&q))
            .collect();
        // Pinned items float to top while preserving recency within each group
        out.sort_by_key(|i| !i.pinned);
        out
    }

    fn trim_and_save(&mut self) {
        while self.items.len() > self.max_items {
            if let Some(idx) = self.items.iter().rposition(|i| !i.pinned) {
                self.items.remove(idx);
            } else {
                break;
            }
        }
        let _ = atomic_write(&self.path, &self.items);
    }
}

// --------------------------------------------------------------------------- Notes

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NoteItem {
    pub id: String,
    pub body: String,
    pub pinned: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default)]
pub struct NotesStore {
    pub items: Vec<NoteItem>,
    path: PathBuf,
}

impl NotesStore {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("notes.json");
        let items: Vec<NoteItem> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self { items, path }
    }

    pub fn add(&mut self, body: String) -> String {
        let now = Utc::now();
        let id = hash_str(&format!("{}-{}", now.timestamp_nanos_opt().unwrap_or(0), body));
        self.items.insert(
            0,
            NoteItem {
                id: id.clone(),
                body,
                pinned: false,
                created_at: now,
                updated_at: now,
            },
        );
        let _ = atomic_write(&self.path, &self.items);
        id
    }

    pub fn update(&mut self, id: &str, body: String) {
        if let Some(n) = self.items.iter_mut().find(|n| n.id == id) {
            n.body = body;
            n.updated_at = Utc::now();
            let _ = atomic_write(&self.path, &self.items);
        }
    }

    pub fn toggle_pin(&mut self, id: &str) {
        if let Some(n) = self.items.iter_mut().find(|n| n.id == id) {
            n.pinned = !n.pinned;
            let _ = atomic_write(&self.path, &self.items);
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.items.retain(|n| n.id != id);
        let _ = atomic_write(&self.path, &self.items);
    }

    pub fn ordered(&self) -> Vec<&NoteItem> {
        let mut out: Vec<&NoteItem> = self.items.iter().collect();
        out.sort_by_key(|n| !n.pinned);
        out
    }
}

// --------------------------------------------------------------------------- Notification Inbox

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NotificationItem {
    pub id: u64,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub received_at: DateTime<Utc>,
    pub read: bool,
}

#[derive(Clone, Debug, Default)]
pub struct InboxStore {
    pub items: Vec<NotificationItem>,
    pub max_items: usize,
    path: PathBuf,
}

impl InboxStore {
    pub fn load(data_dir: &Path, max_items: usize) -> Self {
        let path = data_dir.join("inbox.json");
        let items: Vec<NotificationItem> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            items,
            max_items: max_items.max(20),
            path,
        }
    }

    pub fn upsert(&mut self, item: NotificationItem) -> bool {
        if self.items.iter().any(|n| n.id == item.id) {
            return false;
        }
        self.items.insert(0, item);
        self.items.truncate(self.max_items);
        let _ = atomic_write(&self.path, &self.items);
        true
    }

    pub fn dismiss(&mut self, id: u64) {
        self.items.retain(|n| n.id != id);
        let _ = atomic_write(&self.path, &self.items);
    }

    pub fn mark_all_read(&mut self) {
        for n in &mut self.items {
            n.read = true;
        }
        let _ = atomic_write(&self.path, &self.items);
    }

    pub fn clear(&mut self) {
        self.items.clear();
        let _ = atomic_write(&self.path, &self.items);
    }

    pub fn unread_count(&self) -> usize {
        self.items.iter().filter(|n| !n.read).count()
    }

    pub fn grouped_by_app(&self) -> BTreeMap<String, Vec<&NotificationItem>> {
        let mut map: BTreeMap<String, Vec<&NotificationItem>> = BTreeMap::new();
        for n in &self.items {
            map.entry(n.app_name.clone()).or_default().push(n);
        }
        map
    }
}

// --------------------------------------------------------------------------- File Shelf

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShelfItem {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub added_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default)]
pub struct ShelfStore {
    pub items: Vec<ShelfItem>,
    path: PathBuf,
}

impl ShelfStore {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("shelf.json");
        let items: Vec<ShelfItem> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self { items, path }
    }

    pub fn add_paths(&mut self, paths: &[PathBuf]) -> usize {
        let mut added = 0;
        for p in paths {
            if self.items.iter().any(|i| i.path == *p) {
                continue;
            }
            let meta = std::fs::metadata(p).ok();
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string());
            self.items.insert(
                0,
                ShelfItem {
                    path: p.clone(),
                    name,
                    size_bytes: meta.as_ref().map_or(0, |m| m.len()),
                    is_dir: meta.as_ref().is_some_and(|m| m.is_dir()),
                    added_at: Utc::now(),
                },
            );
            added += 1;
        }
        if added > 0 {
            let _ = atomic_write(&self.path, &self.items);
        }
        added
    }

    pub fn remove(&mut self, path: &Path) {
        self.items.retain(|i| i.path != path);
        let _ = atomic_write(&self.path, &self.items);
    }

    pub fn clear(&mut self) {
        self.items.clear();
        let _ = atomic_write(&self.path, &self.items);
    }

    /// Zips all regular files currently on the shelf into `dest_zip`.
    pub fn quick_zip(&self, dest_zip: &Path) -> anyhow::Result<usize> {
        let file = std::fs::File::create(dest_zip)?;
        let mut writer = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut count = 0usize;
        for item in &self.items {
            if item.path.is_file() {
                writer.start_file(&item.name, opts)?;
                let data = std::fs::read(&item.path)?;
                writer.write_all(&data)?;
                count += 1;
            }
        }
        writer.finish()?;
        Ok(count)
    }
}

/// Formats a byte count into a compact human-readable string.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Formats a timestamp as a concise relative age ("just now", "3m", "2h", "4d").
pub fn relative_age(ts: DateTime<Utc>) -> String {
    let secs = (Utc::now() - ts).num_seconds().max(0);
    if secs < 45 {
        "now".into()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_dedup_pin_and_search() {
        let tmp = std::env::temp_dir().join(format!("hi-clip-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut store = ClipboardStore::load(&tmp, 20);
        assert!(store.push_text("hello hyperisle".into()));
        assert!(store.push_text("rustyfiles glass".into()));
        assert!(store.push_text("hello hyperisle".into()));
        assert_eq!(store.items.len(), 2);

        let id = store.items[1].id.clone();
        store.toggle_pin(&id);
        let found = store.search("");
        assert_eq!(found[0].id, id, "pinned item floats first");
        assert_eq!(store.search("glass").len(), 1);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn shelf_quick_zip_packs_files() {
        let tmp = std::env::temp_dir().join(format!("hi-shelf-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let f1 = tmp.join("a.txt");
        std::fs::write(&f1, b"hyperisle shelf payload").unwrap();

        let mut shelf = ShelfStore::load(&tmp);
        assert_eq!(shelf.add_paths(&[f1]), 1);
        let zip_path = tmp.join("bundle.zip");
        assert_eq!(shelf.quick_zip(&zip_path).unwrap(), 1);
        assert!(zip_path.is_file());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
