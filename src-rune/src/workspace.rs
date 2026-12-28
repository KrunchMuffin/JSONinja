use super::*;
use crate::storage::{self, Preferences};
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult};
use serde_json::Value;
use std::{
    ops::{Deref, DerefMut},
    time::{Duration, Instant},
};

/// The panel that lists our other apps
pub const MORE_APPS: &str = "More apps";

pub(super) struct State {
    // On X11 clipboard ownership lasts only as long as the handle.
    clipboard: Option<arboard::Clipboard>,
    pub active: Document,
    focused_editor: Option<usize>,
    pub tabs: Vec<Document>,
    #[cfg(not(target_os = "macos"))]
    pub menubar: rune_kit::MenubarState,
    pub prefs: Preferences,
    pub panel: &'static str,
    pub color: TextEdit,
    pub token: usize,
    pub persistent: bool,
    pub updates: updates::Updates,
    pub more: more_apps::MoreApps,
    pub installing: bool,
    pub exporting: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    next_id: usize,
}
impl Deref for State {
    type Target = Document;
    fn deref(&self) -> &Document {
        &self.active
    }
}
impl DerefMut for State {
    fn deref_mut(&mut self) -> &mut Document {
        &mut self.active
    }
}
pub fn confirm(msg: &str) -> bool {
    MessageDialog::new()
        .set_title("JSONinja")
        .set_description(msg)
        .set_buttons(MessageButtons::OkCancel)
        .show()
        == MessageDialogResult::Ok
}
pub fn chooser() -> FileDialog {
    FileDialog::new()
        .add_filter(
            "JSON documents",
            &["json", "jsonc", "json5", "jsonl", "ndjson"],
        )
        .add_filter("All files", &["*"])
}
/// Files up to this size may be read into memory when they cannot be mapped.
const WHOLE: u64 = 128 << 20;
fn modified(path: &Path) -> Option<std::time::SystemTime> {
    path.metadata().ok()?.modified().ok()
}

impl Document {
    fn reset_search(&mut self) {
        self.selected = None;
        self.error = None;
        self.notice.clear();
        self.query.clear();
        self.field.replace_text("");
        self.hit = 0;
        self.search_at = None;
        self.pending_last = false;
        self.generation += 1;
    }
    pub fn fill(&mut self, text: String, codec: Codec) {
        self.records = None;
        self.edit_range = None;
        self.codec = codec;
        self.bytes = text.len() as u64;
        self.editor = TextEdit::default();
        self.editor.replace_text(text);
        self.warning = None;
        self.format = Format::named(&self.name);
        self.reset_search();
        self.tree = Tree::default();
        self.preview()
    }
    fn from_file(path: &Path, force: Option<usize>) -> Result<Self, String> {
        let path = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
        let mut d = Self::new();
        d.name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        d.format = Format::named(&d.name);
        d.path = Some(path.clone());
        d.modified = modified(&path);
        let len = path.metadata().map_err(|e| e.to_string())?.len();
        let mapped =
            force.is_none() && len >= 1 << 20 && matches!(d.format, Format::Json | Format::Lines);
        if mapped {
            match Records::load(&path, d.format == Format::Lines) {
                Ok((tree, Some(r))) => {
                    d.editor = TextEdit::default();
                    d.tree = tree;
                    d.records = Some(r);
                    d.bytes = len;
                    d.generation += 1;
                    return Ok(d);
                }
                Err(e) if len > WHOLE => return Err(e),
                _ => (),
            }
        }
        d.read_whole(&path, force, len)?;
        Ok(d)
    }
    fn read_whole(&mut self, path: &Path, force: Option<usize>, len: u64) -> Result<(), String> {
        let (text, codec) = storage::read(path, force)?;
        self.fill(text, codec);
        if force.is_none() && codec.encoding != 0 {
            self.warning =
                Some("Invalid UTF-8 · Showing Latin-1. Choose Encoding to reload.".into());
        }
        self.bytes = len;
        Ok(())
    }
    /// A mapped file with a structural error can only be repaired as source text.
    pub fn repair_mapped(&mut self) -> bool {
        let narrowed = self.records.as_ref().is_some_and(Records::narrowed);
        if self.editing || narrowed || self.bytes > WHOLE {
            return false;
        }
        let Some(path) = self.path.clone() else {
            return false;
        };
        self.read_whole(&path, None, self.bytes).is_ok()
    }
    pub fn preview(&mut self) {
        self.validate_at = None;
        if self.edit_range.is_some() {
            self.error = Some("Save a copy to apply this record, or cancel the edit.".into());
            return;
        }
        match formats::parse(&self.editor.text, &self.name) {
            Ok(p) => {
                self.reset_search();
                self.warning = p.warning;
                self.format = p.format;
                self.tree = p.tree;
                self.editing = false;
                self.narrowed = None;
                if self.panel.build().is_some() {
                    self.search()
                }
                self.sync_table()
            }
            Err(e) => {
                self.editing = true;
                self.error = Some(e)
            }
        }
    }
    pub fn validate(&mut self) {
        self.validate_at = None;
        if let Some(r) = &self.records
            && self.edit_range.is_none()
        {
            if let Some(e) = r.error() {
                self.error = Some(e.to_owned());
                return;
            }
            if r.bad() > 0 {
                self.error = Some(format!("{} unreadable records", r.bad()));
                return;
            }
            self.notice = if r.busy() {
                "Checking structure in the background…".into()
            } else {
                format!("Structure checked · {} records indexed", r.total())
            };
            return;
        }
        let result = if self.edit_range.is_some() {
            serde_json::from_str::<serde::de::IgnoredAny>(&self.editor.text)
                .map(|_| None)
                .map_err(|e| e.to_string())
        } else {
            formats::parse(&self.editor.text, &self.name).map(|p| {
                self.format = p.format;
                p.warning
            })
        };
        self.error = None;
        self.notice.clear();
        match result {
            Ok(Some(w)) => self.error = Some(w),
            Ok(None) => self.notice = format!("Valid {}", self.format.label()),
            Err(e) => self.error = Some(e),
        }
    }
    pub fn problem_range(&self) -> Option<std::ops::Range<usize>> {
        if self.error.is_none() || self.validate_at.is_some() {
            return None;
        }
        let src = &self.editor.text;
        if src.is_empty() {
            return None;
        }
        if matches!(self.format, Format::Five | Format::Comments)
            && let Err(e) = json5::from_str::<serde::de::IgnoredAny>(src)
            && let Some(p) = e.position()
        {
            let start = src
                .split_inclusive('\n')
                .take(p.line)
                .map(str::len)
                .sum::<usize>();
            let offset = src[start..]
                .chars()
                .take(p.column)
                .map(char::len_utf8)
                .sum::<usize>();
            let i = src.floor_char_boundary((start + offset).min(src.len() - 1));
            return Some(i..i + src[i..].chars().next()?.len_utf8());
        }
        let mut pos = 0;
        let e = if self.format == Format::Lines {
            let mut found = None;
            for l in src.split_inclusive('\n') {
                if !l.trim().is_empty()
                    && let Err(e) = serde_json::from_str::<Value>(l)
                {
                    found = Some(e);
                    break;
                }
                pos += l.len()
            }
            found?
        } else {
            let e = serde_json::from_str::<Value>(src).err()?;
            pos = src
                .split_inclusive('\n')
                .take(e.line().saturating_sub(1))
                .map(str::len)
                .sum();
            e
        };
        let i = src.floor_char_boundary((pos + e.column().saturating_sub(1)).min(src.len() - 1));
        Some(i..i + src[i..].chars().next()?.len_utf8())
    }
    pub fn locate_error(&mut self) {
        if let Some(range) = self.problem_range() {
            self.editor.set_selection(range.start, range.end)
        }
    }
    pub fn edit(&mut self) {
        self.search_at = None;
        if self.editing {
            return;
        }
        if let Some(r) = &self.records {
            let ordinal = r.start + self.tree.record_at(self.selected.unwrap_or(0));
            match r.record(ordinal, &self.query) {
                Ok((range, text)) => {
                    self.edit_range = Some(range);
                    self.editor = TextEdit::default();
                    self.editor.replace_text(text);
                    self.notice = "Editing a record · Save writes a new file".into()
                }
                Err(e) => {
                    self.error = Some(e);
                    return;
                }
            }
        }
        self.editing = true;
        self.error = None;
    }
    pub fn cancel_record(&mut self) {
        if self.dirty && !confirm("Discard this record edit?") {
            return;
        }
        self.edit_range = None;
        self.dirty = false;
        self.editing = false;
        self.error = None;
        self.notice.clear();
        self.validate_at = None;
    }
    pub fn changed(&mut self) {
        self.dirty = true;
        self.error = None;
        self.warning = None;
        self.notice.clear();
        self.validate_at = Some(Instant::now() + Duration::from_millis(320))
    }
    pub fn reflow(&mut self, pretty: bool) {
        if self.records.is_some() && !self.editing {
            self.edit()
        }
        if self.records.is_some() && !self.editing {
            return;
        }
        let kind = if self.edit_range.is_some() {
            if self.format == Format::Lines && pretty {
                self.error = Some("JSON Lines must stay on one line.".into());
                return;
            }
            Format::Json
        } else {
            match formats::parse(&self.editor.text, &self.name) {
                Ok(p) => p.format,
                Err(e) => {
                    self.error = Some(e);
                    return;
                }
            }
        };
        if matches!(kind, Format::Comments | Format::Five)
            && !confirm("Convert to plain JSON? This removes comments. Save to keep the change.")
        {
            return;
        }
        match formats::reflow(&self.editor.text, kind, pretty) {
            Ok(s) => {
                if s != self.editor.text {
                    self.editor.replace_text_recorded(s);
                    self.changed()
                }
                self.editing = true;
                self.validate()
            }
            Err(e) => self.error = Some(e),
        }
    }
    pub fn select(&mut self, id: usize) {
        if let Ok(hit) = self.tree.hits.binary_search(&id) {
            self.hit = hit
        }
        self.selected = Some(id);
        self.notice.clear();
        let lines = self.format == Format::Lines;
        self.tree.ensure_group(lines)
    }
    pub fn find_source(&mut self, reverse: bool, tx: &mut rune::Tx) {
        let needle = &self.source_find.text;
        if needle.is_empty() {
            return;
        }
        let src = &self.editor.text;
        let focus = self.editor.focus.min(src.len());
        let index = if reverse {
            let before = self.editor.anchor.min(focus);
            src[..before]
                .rfind(needle.as_str())
                .or_else(|| src.rfind(needle.as_str()))
        } else {
            src[focus..]
                .find(needle.as_str())
                .map(|x| x + focus)
                .or_else(|| src.find(needle.as_str()))
        };
        if let Some(i) = index {
            self.editor.set_selection(i, i + needle.len());
            tx.focus(format!("editor-{}", self.id), true);
            self.notice.clear()
        } else {
            self.notice = "No match in source".into()
        }
    }
    pub fn move_hit(&mut self, reverse: bool, tx: &mut rune::Tx) {
        if self.editing {
            self.find_source(reverse, tx);
            return;
        }
        if self.search_at.is_some() {
            self.search()
        }
        let n = self.tree.hits.len();
        if n == 0 {
            return;
        }
        let edge = self.selected.is_some()
            && ((reverse && self.hit == 0) || (!reverse && self.hit + 1 >= n));
        if edge
            && let Some(r) = self.records.as_ref()
            && !r.busy()
            && r.count() > r.limit
        {
            let start = if reverse {
                if r.start > 0 {
                    r.start.saturating_sub(r.limit)
                } else {
                    (r.count() - 1) / r.limit * r.limit
                }
            } else if r.start + r.limit < r.count() {
                r.start + r.limit
            } else {
                0
            };
            self.navigate(|_| start);
            if self.tree.hits.is_empty() {
                return;
            }
        }
        let n = self.tree.hits.len();
        self.hit = match (self.selected, reverse) {
            (None, true) => n - 1,
            (None, false) => 0,
            (Some(_), true) => (self.hit + n - 1) % n,
            (Some(_), false) => (self.hit + 1) % n,
        };
        let id = self.tree.hits[self.hit];
        self.selected = Some(id);
        self.scroll_to_node(id, tx)
    }
    pub(super) fn write(&mut self, target: &Path, utf8: bool) -> Result<(), String> {
        if let Some(r) = &self.records {
            if self.path.as_deref() == Some(target) {
                return Err("Choose a different filename for the copy.".into());
            }
            if let Some(range) = &self.edit_range {
                r.write_copy(target, range.clone(), &self.editor.text)?;
            } else {
                let mut src =
                    std::fs::File::open(self.path.as_ref().unwrap()).map_err(|e| e.to_string())?;
                storage::atomic(target, |out| std::io::copy(&mut src, out).map(|_| ()))
                    .map_err(|e| e.to_string())?;
            }
            let mut d = Document::from_file(target, None)?;
            d.id = self.id;
            d.panel = std::mem::take(&mut self.panel);
            d.table = std::mem::take(&mut self.table);
            *self = d;
            if self.panel.build().is_some() {
                self.search()
            }
            self.sync_table()
        } else {
            let mut c = self.codec;
            if utf8 {
                c.encoding = 0;
                c.bom = false
            }
            storage::save(target, &self.editor.text, c)?;
            self.codec = c;
            self.path = Some(target.to_owned());
            self.name = target
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            self.modified = modified(target);
            self.bytes = target.metadata().map(|m| m.len()).unwrap_or_default();
            self.dirty = false;
        }
        self.notice = "Saved".into();
        Ok(())
    }
}

impl State {
    pub fn new() -> Self {
        Self {
            clipboard: None,
            active: Document::new(),
            focused_editor: None,
            tabs: vec![],
            #[cfg(not(target_os = "macos"))]
            menubar: rune_kit::MenubarState::new(),
            prefs: Default::default(),
            panel: "",
            token: 0,
            color: TextEdit::default(),
            persistent: false,
            updates: Default::default(),
            more: Default::default(),
            installing: false,
            exporting: None,
            next_id: 1,
        }
    }
    pub fn persist(&mut self) {
        if self.persistent
            && let Err(e) = self.prefs.store()
        {
            self.error = Some(e)
        }
    }
    fn remember(&mut self) {
        if let Some(p) = self.path.clone() {
            self.prefs.remember(p);
            self.persist()
        }
    }
    pub fn activate(&mut self, id: usize) {
        if let Some(i) = self.tabs.iter().position(|d| d.id == id) {
            std::mem::swap(&mut self.active, &mut self.tabs[i]);
            self.generation += 1;
        }
        self.panel = "";
    }
    fn insert(&mut self, mut d: Document) {
        d.id = self.next_id;
        self.next_id += 1;
        if self.prefs.expand && !d.editing {
            d.fold_all(false)
        }
        let previous = std::mem::replace(&mut self.active, d);
        if previous.id != 0
            || previous.dirty
            || previous.path.is_some()
            || (previous.editing && !previous.editor.text.is_empty())
        {
            self.tabs.push(previous)
        }
        self.panel = "";
        self.remember()
    }
    pub fn new_tab(&mut self) {
        let mut d = Document::new();
        d.name = format!("Untitled {}.json", self.next_id);
        d.fill(String::new(), Codec::default());
        d.error = None;
        self.insert(d)
    }
    pub fn paste_text(&mut self, text: String) {
        if self.path.is_some() || self.dirty || !self.editor.text.is_empty() {
            self.new_tab()
        }
        self.panel = "";
        self.fill(text, Codec::default());
        self.dirty = true;
    }
    fn clipboard(&mut self) -> Result<&mut arboard::Clipboard, arboard::Error> {
        if self.clipboard.is_none() {
            self.clipboard = Some(arboard::Clipboard::new()?);
        }
        Ok(self.clipboard.as_mut().unwrap())
    }
    pub fn paste(&mut self) {
        match self.clipboard().and_then(|c| c.get_text()) {
            Ok(text) => self.paste_text(text),
            Err(_) => {
                self.new_tab();
                self.notice = "Paste JSON in the editor".into()
            }
        }
    }
    pub fn load(&mut self, path: &Path) {
        if let Ok(p) = path.canonicalize() {
            if self.path.as_ref() == Some(&p) {
                self.panel = "";
                return;
            }
            if let Some(id) = self
                .tabs
                .iter()
                .find(|d| d.path.as_ref() == Some(&p))
                .map(|d| d.id)
            {
                self.activate(id);
                return;
            }
        }
        match Document::from_file(path, None) {
            Ok(d) => self.insert(d),
            Err(e) => self.error = Some(format!("{} · {e}", path.display())),
        }
    }
    pub fn open(&mut self) {
        if let Some(paths) = chooser().pick_files() {
            for p in paths {
                self.load(&p)
            }
        }
    }
    pub fn reload(&mut self, encoding: usize) {
        if self.path.is_none() {
            self.error = Some("Save a file before reloading its encoding.".into());
            return;
        }
        if self.dirty && !confirm("Discard unsaved changes and reload from disk?") {
            return;
        }
        let Some(p) = self.path.clone() else { return };
        if self.records.is_some()
            && !confirm(
                "Reloading with a different encoding reads the entire file into memory. Continue?",
            )
        {
            return;
        }
        match Document::from_file(&p, Some(encoding)) {
            Ok(mut d) => {
                d.id = self.id;
                self.active = d;
                self.panel = ""
            }
            Err(e) => self.error = Some(e),
        }
    }
    pub fn copy(&mut self, value: String) {
        match self.clipboard().and_then(|c| c.set_text(value)) {
            Ok(()) => self.notice = "Copied".into(),
            Err(e) => self.error = Some(e.to_string()),
        }
    }
    pub fn copy_path(&mut self) {
        if let Some(i) = self.selected {
            self.copy(self.tree.path(i))
        }
    }
    pub fn save(&mut self, as_new: bool, utf8: bool) -> bool {
        let choose = as_new || self.path.is_none() || self.records.is_some();
        let target = if choose {
            let mut dialog = chooser().set_file_name(&self.name);
            if let Some(dir) = self.path.as_deref().and_then(Path::parent) {
                dialog = dialog.set_directory(dir)
            }
            let Some(p) = dialog.save_file() else {
                return false;
            };
            p.canonicalize().unwrap_or(p)
        } else {
            self.path.clone().unwrap()
        };
        if self.tabs.iter().any(|d| d.path.as_ref() == Some(&target)) {
            self.error = Some("This file is open in another tab.".into());
            return false;
        }
        if self.path.as_ref() == Some(&target)
            && modified(&target) != self.modified
            && !confirm("The file changed on disk. Overwrite those changes?")
        {
            return false;
        }
        if self.editing {
            self.validate();
            if self.error.is_some()
                && !confirm("This document contains errors. Save the source anyway?")
            {
                return false;
            }
        }
        match self.write(&target, utf8) {
            Ok(()) => {
                self.remember();
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }
    fn consent(&mut self) -> bool {
        if !self.dirty {
            return true;
        }
        match MessageDialog::new()
            .set_title("Unsaved changes")
            .set_description(format!("Save changes to {}?", self.name))
            .set_buttons(MessageButtons::YesNoCancel)
            .show()
        {
            MessageDialogResult::Yes => self.save(false, false),
            MessageDialogResult::No => true,
            _ => false,
        }
    }
    pub fn export_or_format(&mut self, pretty: bool) {
        let Some(r) = self.active.records.as_ref() else {
            return self.reflow(pretty);
        };
        if self.editing {
            return self.reflow(pretty);
        }
        if self.format == Format::Lines {
            self.error = Some("JSON Lines keeps one record per line.".into());
            return;
        }
        if self.exporting.is_some() {
            self.error = Some("Wait for the current export to finish.".into());
            return;
        }
        let Some(path) = chooser()
            .set_title("Export the complete JSON document")
            .set_file_name(if pretty {
                "formatted.json"
            } else {
                "minified.json"
            })
            .save_file()
        else {
            return;
        };
        let path = path.canonicalize().unwrap_or(path);
        if self.path.as_ref() == Some(&path)
            || self.tabs.iter().any(|d| d.path.as_ref() == Some(&path))
        {
            self.error = Some("Choose a file that is not open.".into());
            return;
        }
        self.exporting = Some(r.export(path, pretty));
        self.error = None;
    }
    /// Close mapped files before the process ends. Windows can take minutes to finish a process
    /// whose file window touched an unreachable network drive, and would keep them locked.
    pub fn release_files(&mut self) {
        self.active.records = None;
        for d in &mut self.tabs {
            d.records = None
        }
        // Let the next launch, such as an update, start without waiting for this process to end.
        #[cfg(not(target_os = "macos"))]
        rune::release_instance();
    }
    pub fn allow_exit(&mut self) -> bool {
        if self.installing {
            return true;
        }
        if self.exporting.is_some() {
            self.error =
                Some("An export is in progress. Wait for it to finish before quitting.".into());
            return false;
        }
        let original = self.id;
        let ids = self
            .tabs
            .iter()
            .filter(|d| d.dirty)
            .map(|d| d.id)
            .collect::<Vec<_>>();
        if !self.consent() {
            return false;
        }
        for id in ids {
            self.activate(id);
            if !self.consent() {
                return false;
            }
        }
        self.activate(original);
        true
    }
    pub fn close(&mut self, id: usize) {
        let original = self.id;
        self.activate(id);
        if !self.consent() {
            return;
        }
        if let Some(d) = self.tabs.pop() {
            self.active = d;
            if original != id {
                self.activate(original)
            }
        } else {
            self.active = Document::new();
        }
        self.panel = "";
    }
    /// Whether there are other apps to show, and the user wants to see them
    pub fn shows_more_apps(&self) -> bool {
        self.prefs.more_apps && !self.more.entries.is_empty()
    }
    pub fn refresh_more_apps(&mut self) {
        if self.persistent && self.prefs.more_apps && self.prefs.auto_update {
            self.more.refresh()
        }
    }
    pub fn toggle_more_apps(&mut self) {
        self.prefs.more_apps = !self.prefs.more_apps;
        if self.panel == MORE_APPS {
            self.panel = ""
        }
        self.persist();
        self.refresh_more_apps()
    }
    pub fn toggle(&mut self, p: &'static str) {
        self.panel = if self.panel == p { "" } else { p };
        if self.panel == "Settings" {
            self.color
                .replace_text(self.prefs.colors[self.token].clone())
        }
    }
    pub fn poll(&mut self, now: f64, tx: &mut rune::Tx) -> bool {
        if self.installing {
            tx.request_quit();
            return true;
        }
        let mut changed = self.active.poll_doc(now, tx);
        if self.editing && self.panel.is_empty() {
            if self.focused_editor != Some(self.id) {
                if self.error.is_some() {
                    self.locate_error()
                }
                tx.focus(format!("editor-{}", self.id), false);
                self.focused_editor = Some(self.id);
                changed = true;
            }
        } else {
            self.focused_editor = None
        }
        if let Some(rx) = &self.exporting {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    tx.wake_after(Duration::from_millis(100))
                }
                result => {
                    self.exporting = None;
                    match result {
                        Ok(Ok(())) => self.notice = "Export saved".into(),
                        Ok(Err(e)) => self.error = Some(e),
                        Err(_) => self.error = Some("Export interrupted".into()),
                    }
                    changed = true;
                }
            }
        }
        let time = Instant::now();
        if self.validate_at.is_some_and(|t| time >= t) {
            self.validate();
            changed = true
        }
        if self.search_at.is_some_and(|t| time >= t) {
            self.search();
            changed = true
        }
        if self.validate_at.is_some() || self.search_at.is_some() {
            tx.wake_after(Duration::from_millis(65))
        }
        if self.updates.busy() {
            tx.wake_after(Duration::from_millis(180));
            changed |= self.updates.poll(&self.prefs.dismissed)
        }
        if self.more.busy() && !(self.prefs.more_apps && self.prefs.auto_update) {
            self.more.cancel()
        }
        if self.more.busy() {
            tx.wake_after(Duration::from_millis(180));
            changed |= self.more.poll()
        }
        changed
    }
    pub fn find_soon(&mut self) {
        self.search_at = Some(
            Instant::now() + Duration::from_millis(if self.records.is_some() { 500 } else { 130 }),
        )
    }
}
