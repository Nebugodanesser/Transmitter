use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

pub const MAX_UPLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;

pub type SharedModel = Arc<Mutex<Model>>;

/// A random path token that keeps the phone page unguessable on a shared
/// network. Sixteen hex characters are short enough for a small QR code and
/// still give plenty of entropy for a temporary session.
pub fn random_token() -> String {
    let uuid = glib::uuid_string_random();
    let token: String = uuid
        .chars()
        .filter(|character| *character != '-')
        .take(16)
        .collect();
    if token.len() == 16 {
        token.to_ascii_lowercase()
    } else {
        // `uuid_string_random` always returns a full UUID; this is only a
        // defensive fallback for a highly unusual build.
        format!("{:016x}", std::process::id())
    }
}

#[derive(Debug, Clone)]
pub enum ShareKind {
    File { path: PathBuf, size: u64 },
    Text { text: String },
}

#[derive(Debug, Clone)]
pub struct ShareItem {
    pub id: u64,
    pub kind: ShareKind,
}

impl ShareItem {
    pub fn is_file(&self) -> bool {
        matches!(self.kind, ShareKind::File { .. })
    }

    pub fn file_path(&self) -> Option<&Path> {
        match &self.kind {
            ShareKind::File { path, .. } => Some(path),
            ShareKind::Text { .. } => None,
        }
    }

    pub fn size(&self) -> Option<u64> {
        match &self.kind {
            ShareKind::File { size, .. } => Some(*size),
            ShareKind::Text { text } => Some(text.len() as u64),
        }
    }

    /// A short, human-friendly name. Files use their file name; text uses the
    /// first non-empty line, shortened so it fits in a row.
    pub fn display_name(&self, text_fallback: &str) -> String {
        match &self.kind {
            ShareKind::File { path, .. } => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string()),
            ShareKind::Text { text } => {
                let line = text
                    .lines()
                    .map(str::trim)
                    .find(|line| !line.is_empty())
                    .unwrap_or("");
                if line.is_empty() {
                    text_fallback.to_string()
                } else {
                    shorten(line, 64)
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum ReceivedKind {
    File { path: PathBuf, size: u64 },
    Text { text: String },
}

#[derive(Debug, Clone)]
pub struct ReceivedItem {
    pub kind: ReceivedKind,
}

impl ReceivedItem {
    pub fn is_file(&self) -> bool {
        matches!(self.kind, ReceivedKind::File { .. })
    }

    pub fn size(&self) -> Option<u64> {
        match &self.kind {
            ReceivedKind::File { size, .. } => Some(*size),
            ReceivedKind::Text { text } => Some(text.len() as u64),
        }
    }

    pub fn display_name(&self, text_fallback: &str) -> String {
        match &self.kind {
            ReceivedKind::File { path, .. } => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string()),
            ReceivedKind::Text { text } => {
                let line = text
                    .lines()
                    .map(str::trim)
                    .find(|line| !line.is_empty())
                    .unwrap_or("");
                if line.is_empty() {
                    text_fallback.to_string()
                } else {
                    shorten(line, 64)
                }
            }
        }
    }
}

#[derive(Debug)]
pub struct Model {
    pub token: String,
    pub base_url: String,
    pub downloads_dir: PathBuf,
    pub items: Vec<ShareItem>,
    pub received: Vec<ReceivedItem>,
    next_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddResult {
    Added(u64),
    Duplicate,
    Missing,
}

impl Model {
    pub fn new(token: String, downloads_dir: PathBuf) -> Self {
        Self {
            token,
            base_url: String::new(),
            downloads_dir,
            items: Vec::new(),
            received: Vec::new(),
            next_id: 1,
        }
    }

    pub fn shared(token: String, downloads_dir: PathBuf) -> SharedModel {
        Arc::new(Mutex::new(Self::new(token, downloads_dir)))
    }

    pub fn set_base_url(&mut self, url: String) {
        self.base_url = url;
    }

    pub fn add_file(&mut self, path: &Path) -> AddResult {
        let metadata = match fs::metadata(path) {
            Ok(metadata) if metadata.is_file() => metadata,
            _ => return AddResult::Missing,
        };
        let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if self
            .items
            .iter()
            .any(|item| item.file_path().is_some_and(|existing| existing == path))
        {
            return AddResult::Duplicate;
        }
        let id = self.take_id();
        self.items.push(ShareItem {
            id,
            kind: ShareKind::File {
                path,
                size: metadata.len(),
            },
        });
        AddResult::Added(id)
    }

    pub fn add_text(&mut self, text: &str) -> AddResult {
        let text = text.trim();
        if text.is_empty() {
            return AddResult::Missing;
        }
        if self.items.iter().any(
            |item| matches!(&item.kind, ShareKind::Text { text: existing } if existing == text),
        ) {
            return AddResult::Duplicate;
        }
        let id = self.take_id();
        self.items.push(ShareItem {
            id,
            kind: ShareKind::Text {
                text: text.to_string(),
            },
        });
        AddResult::Added(id)
    }

    pub fn remove_item(&mut self, id: u64) -> Option<ShareItem> {
        let index = self.items.iter().position(|item| item.id == id)?;
        Some(self.items.remove(index))
    }

    pub fn find_item(&self, id: u64) -> Option<&ShareItem> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn add_received_file(&mut self, path: PathBuf, size: u64) -> ReceivedItem {
        let item = ReceivedItem {
            kind: ReceivedKind::File { path, size },
        };
        self.received.insert(0, item.clone());
        item
    }

    pub fn add_received_text(&mut self, text: String) -> ReceivedItem {
        let item = ReceivedItem {
            kind: ReceivedKind::Text { text },
        };
        self.received.insert(0, item.clone());
        item
    }

    fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

pub fn lock(model: &SharedModel) -> MutexGuard<'_, Model> {
    model
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn shorten(text: &str, max_chars: usize) -> String {
    let mut result: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        result.push('…');
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("transmitter-model-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn files_are_added_and_deduplicated() {
        let dir = temp_dir("files");
        let path = dir.join("note.txt");
        fs::write(&path, b"hello").unwrap();
        let mut model = Model::new("token".into(), dir.clone());
        assert!(matches!(model.add_file(&path), AddResult::Added(_)));
        assert_eq!(model.add_file(&path), AddResult::Duplicate);
        assert_eq!(model.items.len(), 1);
        assert_eq!(model.items[0].size(), Some(5));
        assert_eq!(model.items[0].display_name("Text"), "note.txt");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_file_is_reported() {
        let dir = temp_dir("missing");
        let mut model = Model::new("token".into(), dir.clone());
        assert_eq!(
            model.add_file(&dir.join("does-not-exist")),
            AddResult::Missing
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn text_preview_uses_first_line() {
        let mut model = Model::new("token".into(), PathBuf::from("/tmp"));
        assert!(matches!(
            model.add_text("  first line\nsecond line  "),
            AddResult::Added(_)
        ));
        assert_eq!(
            model.items[0].display_name("Text"),
            "first line".to_string()
        );
        assert_eq!(
            model.add_text("first line\nsecond line"),
            AddResult::Duplicate
        );
        assert_eq!(model.add_text("   "), AddResult::Missing);
    }

    #[test]
    fn items_can_be_removed() {
        let mut model = Model::new("token".into(), PathBuf::from("/tmp"));
        let AddResult::Added(id) = model.add_text("hello") else {
            panic!("text was not added");
        };
        assert!(model.remove_item(id).is_some());
        assert!(model.find_item(id).is_none());
    }

    #[test]
    fn received_items_are_newest_first() {
        let mut model = Model::new("token".into(), PathBuf::from("/tmp"));
        model.add_received_text("one".into());
        model.add_received_text("two".into());
        assert_eq!(model.received.len(), 2);
        assert!(matches!(
            &model.received[0].kind,
            ReceivedKind::Text { text } if text == "two"
        ));
    }

    #[test]
    fn random_tokens_are_short_and_unique() {
        let first = random_token();
        let second = random_token();
        assert_eq!(first.len(), 16);
        assert!(first.chars().all(|character| character.is_ascii_hexdigit()));
        assert_ne!(first, second);
    }

    #[test]
    fn long_text_is_shortened() {
        let mut model = Model::new("token".into(), PathBuf::from("/tmp"));
        let long = "x".repeat(100);
        model.add_text(&long);
        let name = model.items[0].display_name("Text");
        assert!(name.ends_with('…'));
        assert_eq!(name.chars().count(), 65);
    }

    #[test]
    fn file_written_through_std_io_is_visible() {
        let dir = temp_dir("io");
        let path = dir.join("a.bin");
        let mut file = fs::File::create(&path).unwrap();
        file.write_all(b"abc").unwrap();
        drop(file);
        let mut model = Model::new("token".into(), dir.clone());
        assert!(matches!(model.add_file(&path), AddResult::Added(_)));
        let _ = fs::remove_dir_all(&dir);
    }
}
