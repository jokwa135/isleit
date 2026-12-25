//! Local persistent stores: Clipboard History, Scratchpad Notes, Notification Inbox, and File Shelf.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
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
    pub copied_at: Timestamp,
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
            item.copied_at = Timestamp::now();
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
                    copied_at: Timestamp::now(),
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
        let preserved_pin = self
            .items
            .iter()
            .find(|i| i.id == id)
            .is_some_and(|i| i.pinned);
        self.items.retain(|i| i.id != id);
        self.items.insert(
            0,
            ClipItem {
                id,
                kind: ClipKind::Files,
                text: label,
                files,
                pinned: preserved_pin,
                copied_at: Timestamp::now(),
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

    /// Removes everything except pinned clips.
    pub fn clear(&mut self) {
        self.items.retain(|i| i.pinned);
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
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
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
        let now = Timestamp::now();
        let id = hash_str(&format!("{}-{}", now.as_nanosecond(), body));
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
    /// The sender as Windows knows it; empty when unknown.
    #[serde(default)]
    pub app_id: String,
    /// The address a click goes to, or else what the app wants to be told about the click.
    #[serde(default)]
    pub link: String,
    #[serde(default)]
    pub args: String,
    pub title: String,
    pub body: String,
    pub received_at: Timestamp,
    pub read: bool,
}

#[derive(Clone, Debug, Default)]
pub struct InboxStore {
    pub items: Vec<NotificationItem>,
    pub max_items: usize,
    path: PathBuf,
    dismissed_path: PathBuf,
    dismissed_ids: Vec<u64>,
}

impl InboxStore {
    pub fn load(data_dir: &Path, max_items: usize) -> Self {
        let path = data_dir.join("inbox.json");
        let dismissed_path = data_dir.join("inbox_dismissed.json");
        let items: Vec<NotificationItem> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let dismissed_ids: Vec<u64> = std::fs::read(&dismissed_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            items,
            max_items: max_items.max(20),
            path,
            dismissed_path,
            dismissed_ids,
        }
    }

    fn record_dismissed(&mut self, id: u64) {
        if !self.dismissed_ids.contains(&id) {
            self.dismissed_ids.push(id);
            if self.dismissed_ids.len() > 500 {
                let excess = self.dismissed_ids.len() - 500;
                self.dismissed_ids.drain(..excess);
            }
        }
    }

    pub fn upsert(&mut self, item: NotificationItem) -> bool {
        if self.dismissed_ids.contains(&item.id) {
            return false;
        }
        if let Some(old) = self.items.iter_mut().find(|n| n.id == item.id) {
            // Saved before its sender was known
            if old.app_id.is_empty() && !item.app_id.is_empty() {
                *old = NotificationItem { received_at: old.received_at, read: old.read, ..item };
                let _ = atomic_write(&self.path, &self.items);
            }
            return false;
        }
        self.items.insert(0, item);
        self.items.sort_by_key(|a| std::cmp::Reverse(a.received_at));
        self.items.truncate(self.max_items);
        let _ = atomic_write(&self.path, &self.items);
        true
    }

    pub fn dismiss(&mut self, id: u64) {
        self.record_dismissed(id);
        self.items.retain(|n| n.id != id);
        let _ = atomic_write(&self.path, &self.items);
        let _ = atomic_write(&self.dismissed_path, &self.dismissed_ids);
    }

    pub fn mark_read(&mut self, id: u64) {
        if let Some(n) = self.items.iter_mut().find(|n| n.id == id)
            && !n.read
        {
            n.read = true;
            let _ = atomic_write(&self.path, &self.items);
        }
    }

    pub fn mark_all_read(&mut self) {
        for n in &mut self.items {
            n.read = true;
        }
        let _ = atomic_write(&self.path, &self.items);
    }

    pub fn clear(&mut self) {
        let ids: Vec<u64> = self.items.iter().map(|n| n.id).collect();
        for id in ids {
            self.record_dismissed(id);
        }
        self.items.clear();
        let _ = atomic_write(&self.path, &self.items);
        let _ = atomic_write(&self.dismissed_path, &self.dismissed_ids);
    }

    pub fn unread_count(&self) -> usize {
        self.items.iter().filter(|n| !n.read).count()
    }
}

// --------------------------------------------------------------------------- File Shelf

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShelfItem {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub added_at: Timestamp,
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
                    added_at: Timestamp::now(),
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

    /// Zips all files and directories currently on the shelf into `dest_zip` (streaming, deduplicated).
    /// Leaves no file behind when nothing was packed or an item could not be read.
    pub fn quick_zip(&self, dest_zip: &Path) -> anyhow::Result<usize> {
        let packed = self.write_zip(dest_zip);
        if !matches!(packed, Ok(n) if n > 0) {
            let _ = std::fs::remove_file(dest_zip);
        }
        packed
    }

    fn write_zip(&self, dest_zip: &Path) -> anyhow::Result<usize> {
        let file = std::fs::File::create(dest_zip)?;
        let mut writer = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut used_names = HashSet::new();
        let mut count = 0usize;
        for item in &self.items {
            if item.path.is_file() {
                let archive_name = unique_archive_name(&item.name, &mut used_names);
                writer.start_file(&archive_name, opts)?;
                let mut f = std::fs::File::open(&item.path)?;
                std::io::copy(&mut f, &mut writer)?;
                count += 1;
            } else if item.path.is_dir() {
                let root_name = unique_archive_name(&item.name, &mut used_names);
                zip_dir_recursive(&item.path, &root_name, &mut writer, opts, &mut count)?;
            }
        }
        writer.finish()?;
        Ok(count)
    }
}

fn unique_archive_name(base: &str, used: &mut HashSet<String>) -> String {
    if used.insert(base.to_string()) {
        return base.to_string();
    }
    let path = Path::new(base);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(base);
    let ext = path.extension().and_then(|s| s.to_str());
    let mut n = 2usize;
    loop {
        let cand = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({n}).{e}"),
            _ => format!("{stem} ({n})"),
        };
        if used.insert(cand.clone()) {
            return cand;
        }
        n += 1;
    }
}

fn zip_dir_recursive(
    dir: &Path,
    prefix: &str,
    writer: &mut zip::ZipWriter<std::fs::File>,
    opts: zip::write::SimpleFileOptions,
    count: &mut usize,
) -> anyhow::Result<()> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("item");
        let arc_path = format!("{prefix}/{name}");
        if p.is_file() {
            writer.start_file(&arc_path, opts)?;
            let mut f = std::fs::File::open(&p)?;
            std::io::copy(&mut f, writer)?;
            *count += 1;
        } else if p.is_dir() {
            zip_dir_recursive(&p, &arc_path, writer, opts, count)?;
        }
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_dedup_pin_and_search() {
        let tmp = std::env::temp_dir().join(format!("hi-clip-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut store = ClipboardStore::load(&tmp, 20);
        assert!(store.push_text("hello isleit".into()));
        assert!(store.push_text("rustyfiles glass".into()));
        assert!(store.push_text("hello isleit".into()));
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
        std::fs::write(&f1, b"isleit shelf payload").unwrap();

        let mut shelf = ShelfStore::load(&tmp);
        assert_eq!(shelf.add_paths(&[f1]), 1);
        let zip_path = tmp.join("bundle.zip");
        assert_eq!(shelf.quick_zip(&zip_path).unwrap(), 1);
        assert!(zip_path.is_file());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn clipboard_clear_keeps_pinned_and_persists() {
        let tmp = std::env::temp_dir().join(format!("hi-clip-clear-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut store = ClipboardStore::load(&tmp, 20);
        assert!(store.push_text("one".into()));
        assert!(store.push_text("two".into()));
        let pinned = store.items[1].id.clone();
        store.toggle_pin(&pinned);
        store.clear();

        let reloaded = ClipboardStore::load(&tmp, 20);
        assert_eq!(reloaded.items.len(), 1);
        assert_eq!(reloaded.items[0].text, "one");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn inbox_dismiss_persists_across_reload_and_upsert() {
        let tmp = std::env::temp_dir().join(format!("hi-inbox-dismiss-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let item = NotificationItem {
            id: 42,
            app_name: "TestApp".into(),
            app_id: String::new(),
            link: String::new(),
            args: String::new(),
            title: "Hello".into(),
            body: "Body".into(),
            received_at: Timestamp::now(),
            read: false,
        };
        let mut inbox = InboxStore::load(&tmp, 20);
        assert!(inbox.upsert(item.clone()));
        inbox.mark_read(42);
        // Its sender can become known later, without making it new again
        assert!(!inbox.upsert(NotificationItem { app_id: "Test.App".into(), ..item.clone() }));
        assert_eq!((inbox.items[0].app_id.as_str(), inbox.items[0].read), ("Test.App", true));
        inbox.dismiss(42);
        assert!(inbox.items.is_empty());
        assert!(!inbox.upsert(item.clone()));

        let mut reloaded = InboxStore::load(&tmp, 20);
        assert!(!reloaded.upsert(item));
        assert!(reloaded.items.is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn shelf_quick_zip_handles_recursive_dir_and_duplicate_basenames() {
        let tmp = std::env::temp_dir().join(format!("hi-shelf-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let d1 = tmp.join("one");
        let d2 = tmp.join("two");
        let sub = d1.join("nested");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(&d2).unwrap();
        let f1 = d1.join("same.txt");
        let f2 = d2.join("same.txt");
        let f3 = sub.join("inner.txt");
        std::fs::write(&f1, b"first").unwrap();
        std::fs::write(&f2, b"second").unwrap();
        std::fs::write(&f3, b"nested").unwrap();

        let mut shelf = ShelfStore::load(&tmp);
        assert_eq!(shelf.add_paths(&[d1, f2]), 2);
        let zip_path = tmp.join("rec.zip");
        let packed = shelf.quick_zip(&zip_path).unwrap();
        assert_eq!(packed, 3);
        let file = std::fs::File::open(&zip_path).unwrap();
        let archive = zip::ZipArchive::new(file).unwrap();
        assert_eq!(archive.len(), 3);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
