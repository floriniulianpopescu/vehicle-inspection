//! Each car can have a folder of its own on the computer (photos, documents), named by its plate
//! inside one root folder chosen in Settings. The car's window opens it.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::data::AppError;

type Result<T> = std::result::Result<T, AppError>;

const SETTINGS_FILE: &str = "folders-settings.json";

#[derive(Serialize, Deserialize, Default)]
struct Settings {
    /// The folder holding one folder per car.
    root: Option<String>,
}

fn settings_path(app: &AppHandle) -> Result<PathBuf> {
    let directory = app.path().app_data_dir().map_err(|e| AppError::from_message(e.to_string()))?;
    Ok(directory.join(SETTINGS_FILE))
}

fn load(app: &AppHandle) -> Settings {
    settings_path(app)
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save(app: &AppHandle, settings: &Settings) -> Result<()> {
    let path = settings_path(app)?;
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory).map_err(|e| AppError::from_message(e.to_string()))?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(|e| AppError::from_message(e.to_string()))?;
    fs::write(path, text).map_err(|e| AppError::from_message(e.to_string()))
}

/// The chosen root folder, if any.
pub fn root(app: &AppHandle) -> Option<String> {
    load(app).root
}

/// Lets staff choose the root folder; returns it, or nothing if they cancelled.
pub fn choose_root(app: &AppHandle) -> Result<Option<String>> {
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return Ok(None);
    };
    let folder = folder.into_path().map_err(|e| AppError::from_message(e.to_string()))?;
    let folder = folder.to_string_lossy().to_string();
    save(app, &Settings { root: Some(folder.clone()) })?;
    Ok(Some(folder))
}

pub fn clear_root(app: &AppHandle) -> Result<()> {
    save(app, &Settings::default())
}

/// The plate as folders are named: capitals and digits only, "b-999 exp" becomes "B999EXP".
fn folder_name(plate: &str) -> String {
    plate.chars().filter(char::is_ascii_alphanumeric).flat_map(char::to_uppercase).collect()
}

/// The car's folder inside `root`: the one named exactly like the plate in capitals, or else one
/// whose name matches once spaces, dashes and letter case are ignored ("B 999 EXP").
fn find_car_folder(root: &Path, plate: &str) -> Option<PathBuf> {
    let wanted = folder_name(plate);
    if wanted.is_empty() {
        return None;
    }
    let exact = root.join(&wanted);
    if exact.is_dir() {
        return Some(exact);
    }
    fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.is_dir()
                && path.file_name().is_some_and(|name| folder_name(&name.to_string_lossy()) == wanted)
        })
}

/// Opens the car's folder in the file manager. "folder_root_not_set" when no root folder was
/// chosen, "folder_missing" when the car has no folder there.
pub fn open_car_folder(app: &AppHandle, plate: &str) -> Result<()> {
    let root = root(app).ok_or_else(|| AppError::code("folder_root_not_set"))?;
    let folder = find_car_folder(Path::new(&root), plate).ok_or_else(|| AppError::code("folder_missing"))?;
    app.opener()
        .open_path(folder.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::from_message(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_named_like_the_plate_is_found() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("B999EXP")).unwrap();
        fs::create_dir(root.path().join("CJ 12 ABC")).unwrap();
        fs::write(root.path().join("B1AAA"), "a file, not a folder").unwrap();

        assert_eq!(find_car_folder(root.path(), "B999EXP"), Some(root.path().join("B999EXP")));
        assert_eq!(find_car_folder(root.path(), "b 999-exp"), Some(root.path().join("B999EXP")));
        // Named with spaces on disk.
        assert_eq!(find_car_folder(root.path(), "CJ12ABC"), Some(root.path().join("CJ 12 ABC")));
        assert_eq!(find_car_folder(root.path(), "B1AAA"), None);
        assert_eq!(find_car_folder(root.path(), "B2BBB"), None);
        assert_eq!(find_car_folder(root.path(), "  "), None);
    }
}
