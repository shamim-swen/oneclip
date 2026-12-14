//! Tiny `key=value` settings file: `~/Library/Application Support/OneClip/settings.txt`.

use std::{collections::BTreeMap, path::PathBuf};

pub fn data_dir() -> PathBuf {
    let dir = match std::env::var("ONECLIP_DATA_DIR") {
        Ok(d) => PathBuf::from(d),
        Err(_) => dirs::data_dir().unwrap_or_else(|| ".".into()).join("OneClip"),
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn path() -> PathBuf {
    data_dir().join("settings.txt")
}

fn read_all() -> BTreeMap<String, String> {
    std::fs::read_to_string(path())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

fn get(key: &str) -> Option<bool> {
    read_all().get(key).map(|v| v == "1")
}

fn set(key: &str, on: bool) {
    let mut all = read_all();
    all.insert(key.into(), if on { "1" } else { "0" }.into());
    let body: String = all.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    let _ = std::fs::write(path(), body);
}

/// Auto-paste is on unless the user turned it off.
pub fn load_auto_paste() -> bool {
    get("auto_paste").unwrap_or(true)
}

pub fn save_auto_paste(on: bool) {
    set("auto_paste", on)
}

/// `None` = never chosen (first launch).
pub fn load_launch_at_login() -> Option<bool> {
    get("launch_at_login")
}

pub fn save_launch_at_login(on: bool) {
    set("launch_at_login", on)
}
