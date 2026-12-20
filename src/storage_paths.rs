//! Persistent application data and disposable, regenerable files have separate roots.
use std::path::PathBuf;

pub fn directory() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|p| !p.is_empty())
        .map(|root| PathBuf::from(root).join("audio-plugin-keyboard"))
}

pub fn cache_directory() -> Option<PathBuf> {
    directory().map(|root| root.join("cache"))
}
