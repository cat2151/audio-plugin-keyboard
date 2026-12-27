//! The layouts kept to be chosen again: one file each in `layouts\` beside `layout-auto.toml`,
//! named `YYYY-MM-DD_hh-mm-ss_NNN.toml` by when it was kept, in the text of
//! `layout-auto.toml`. A layout already kept is not kept again. A file may carry `name` and
//! `pinned` above the layout.
use super::{Layout, file};
use std::{
    fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

pub(in crate::keyboard) const DIRECTORY: &str = "layouts";

pub(in crate::keyboard) struct Entry {
    /// The file's name without `.toml`.
    pub timestamp: String,
    pub path: PathBuf,
    pub snapshot: Result<Snapshot, String>,
}

pub(in crate::keyboard) struct Snapshot {
    pub name: Option<String>,
    pub pinned: bool,
    /// The file's text without `name` and `pinned`.
    pub layout: toml::Table,
}

impl Entry {
    pub fn name(&self) -> Option<&str> {
        self.snapshot.as_ref().ok()?.name.as_deref()
    }

    pub fn pinned(&self) -> bool {
        self.snapshot.as_ref().is_ok_and(|snapshot| snapshot.pinned)
    }
}

impl Snapshot {
    pub fn layout(&self) -> Result<Layout, String> {
        file::read_table(self.layout.clone())
    }
}

fn snapshot(text: &str) -> io::Result<Snapshot> {
    let mut layout: toml::Table = toml::from_str(text).map_err(io::Error::other)?;
    let name = layout.remove("name").and_then(|value| match value {
        toml::Value::String(name) if !name.trim().is_empty() => Some(name),
        _ => None,
    });
    let pinned = layout.remove("pinned") == Some(toml::Value::Boolean(true));
    Ok(Snapshot {
        name,
        pinned,
        layout,
    })
}

/// The kept layouts, newest first; a file that does not read is listed with its error.
pub(in crate::keyboard) fn entries(directory: &Path) -> Result<Vec<Entry>, String> {
    let mut paths = snapshots(directory).map_err(|error| at(directory, error))?;
    paths.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    Ok(paths
        .into_iter()
        .map(|(_, path)| Entry {
            timestamp: (path.file_stem().unwrap_or_default())
                .to_string_lossy()
                .into(),
            snapshot: fs::read_to_string(&path)
                .and_then(|text| snapshot(&text))
                .map_err(|error| at(&path, error)),
            path,
        })
        .collect())
}

/// Keeps `layout` unless it is kept already.
pub(super) fn save(directory: &Path, layout: &Layout) -> Result<(), String> {
    save_text(
        directory,
        &crate::history::timestamp(),
        &file::write(layout),
        None,
    )
    .map_err(|error| at(directory, error))
}

/// Keeps `layout` named `name`; when it is kept already, that file gets the name.
pub(super) fn name_layout(directory: &Path, layout: &Layout, name: &str) -> Result<(), String> {
    let text = file::write(layout);
    save_text(directory, &crate::history::timestamp(), &text, Some(name))
        .map_err(|error| at(directory, error))
}

/// The oldest of `entries` (newest first) that holds `layout`.
pub(super) fn original_entry<'a>(entries: &'a [Entry], layout: &Layout) -> Option<&'a Entry> {
    let snapshot = snapshot(&file::write(layout)).ok()?;
    entries
        .iter()
        .rev()
        .find(|entry| (entry.snapshot.as_ref()).is_ok_and(|saved| saved.layout == snapshot.layout))
}

/// Names `entry` `name`; an empty name takes its name away.
pub(in crate::keyboard) fn rename(
    directory: &Path,
    entry: &Entry,
    name: &str,
) -> Result<(), String> {
    let _lock = lock(directory).map_err(|error| at(directory, error))?;
    let current = fs::read_to_string(&entry.path).map_err(|error| at(&entry.path, error))?;
    replace_name(&entry.path, &current, name).map_err(|error| at(&entry.path, error))
}

pub(in crate::keyboard) fn set_pinned(
    directory: &Path,
    entry: &Entry,
    pinned: bool,
) -> Result<(), String> {
    let _lock = lock(directory).map_err(|error| at(directory, error))?;
    let current = fs::read_to_string(&entry.path).map_err(|error| at(&entry.path, error))?;
    with_metadata(&current, "pinned", pinned.into(), !pinned)
        .and_then(|updated| replace(&entry.path, &current, &updated))
        .map_err(|error| at(&entry.path, error))
}

/// Held while the directory is read and written, so two apps do not number one file.
fn lock(directory: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(directory)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(directory.join(".lock"))?;
    lock.lock()?;
    Ok(lock)
}

/// Keeps `text` as kept at `stamp`, numbered after the files of the same second, unless a
/// file holds the same layout: that one is kept, and named with `name`.
fn save_text(directory: &Path, stamp: &str, text: &str, name: Option<&str>) -> io::Result<()> {
    let content = snapshot(text)?.layout;
    let _lock = lock(directory)?;
    let mut paths = snapshots(directory)?;
    paths.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let mut sequence = 0;
    for ((existing_stamp, index), path) in paths {
        if existing_stamp == stamp {
            sequence = sequence.max(index);
        }
        let saved = fs::read_to_string(&path)?;
        if snapshot(&saved).is_ok_and(|saved| saved.layout == content) {
            if let Some(name) = name {
                replace_name(&path, &saved, name)?;
            }
            return Ok(());
        }
    }
    let next = sequence
        .checked_add(1)
        .ok_or_else(|| io::Error::other("layout history sequence overflow"))?;
    let path = directory.join(format!("{stamp}_{next:03}.toml"));
    let named;
    let text = if let Some(name) = name {
        named = with_name(text, name)?;
        &named
    } else {
        text
    };
    publish(&path, text.as_bytes(), |temporary| {
        fs::hard_link(temporary, &path)
    })
}

/// Writes `bytes` to a file of its own beside `path`, then `publish` puts it at `path`, so
/// `path` never holds a part of them.
fn publish(
    path: &Path,
    bytes: &[u8],
    publish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let parent = path.parent().unwrap_or(Path::new("."));
    let temporary = parent.join(format!(
        ".layout-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut file = (fs::OpenOptions::new().write(true).create_new(true)).open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        publish(&temporary)
    })();
    let _ = fs::remove_file(&temporary);
    result
}

fn replace_name(path: &Path, text: &str, name: &str) -> io::Result<()> {
    let updated = with_name(text, name)?;
    replace(path, text, &updated)
}

fn replace(path: &Path, text: &str, updated: &str) -> io::Result<()> {
    if updated != text {
        publish(path, updated.as_bytes(), |temporary| {
            rename_over(temporary, path)
        })?;
    }
    Ok(())
}

/// Windows denies replacing a file while another process, such as a virus scanner, holds it
/// open, which it does for some hundred milliseconds after the file is written.
fn rename_over(from: &Path, to: &Path) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match fs::rename(from, to) {
            Err(error)
                if error.kind() == ErrorKind::PermissionDenied && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            result => return result,
        }
    }
}

fn with_name(text: &str, name: &str) -> io::Result<String> {
    with_metadata(text, "name", name.into(), name.is_empty())
}

/// `text` with the top-level `key` set to `value` in place, the rest of the text as it was;
/// an absent key stays absent when `omit_if_absent`.
fn with_metadata(
    text: &str,
    key: &str,
    value: toml::Value,
    omit_if_absent: bool,
) -> io::Result<String> {
    let fields: std::collections::BTreeMap<String, toml::Spanned<toml::Value>> =
        toml::from_str(text).map_err(io::Error::other)?;
    if let Some(old) = fields.get(key) {
        if std::mem::discriminant(old.get_ref()) != std::mem::discriminant(&value) {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                crate::i18n::render(
                    "layout_wrong_type",
                    &[("key", key.into()), ("type", value.type_str().into())],
                ),
            ));
        }
        if old.get_ref() == &value {
            return Ok(text.into());
        }
        let mut updated = text.to_owned();
        updated.replace_range(old.span(), &value.to_string());
        Ok(updated)
    } else if omit_if_absent {
        Ok(text.into())
    } else {
        Ok(format!("{key} = {value}\n{text}"))
    }
}

type SnapshotPath = ((String, u32), PathBuf);

/// The files named as kept layouts, by their time and number.
fn snapshots(directory: &Path) -> io::Result<Vec<SnapshotPath>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(vec![]),
        Err(error) => return Err(error),
    };
    let mut paths = vec![];
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some((stamp, index)) = (name.to_str())
            .and_then(|name| name.strip_suffix(".toml"))
            .and_then(|name| name.rsplit_once('_'))
        else {
            continue;
        };
        let Ok(sequence) = index.parse() else {
            continue;
        };
        if stamp.len() == 19 && index == format!("{sequence:03}") && entry.file_type()?.is_file() {
            paths.push(((stamp.into(), sequence), entry.path()));
        }
    }
    Ok(paths)
}

fn at(path: &Path, error: io::Error) -> String {
    format!("{}: {error}", path.display())
}

#[cfg(test)]
mod tests;
