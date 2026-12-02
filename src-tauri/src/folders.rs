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

/// How deep under the root folder cars' folders are looked for (the root's own folders are
/// level 1), e.g. "root/2025/March/B999EXP" is level 3.
const MAX_DEPTH: usize = 4;

/// When a folder was created, or last changed where the system does not record creation.
fn created(path: &Path) -> Option<std::time::SystemTime> {
    let meta = fs::metadata(path).ok()?;
    meta.created().or_else(|_| meta.modified()).ok()
}

/// The car's folder under `root`: a folder named like the plate in capitals, or matching it once
/// spaces, dashes and letter case are ignored ("B 999 EXP"). Folders inside the root's folders
/// are searched too (e.g. one folder per year), and when several have the car's name, the one
/// created last is chosen.
fn find_car_folder(root: &Path, plate: &str) -> Option<PathBuf> {
    let wanted = folder_name(plate);
    if wanted.is_empty() {
        return None;
    }
    let mut found: Vec<PathBuf> = Vec::new();
    let mut pending = vec![(root.to_path_buf(), 0)];
    while let Some((folder, depth)) = pending.pop() {
        let Ok(entries) = fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let matches = path.file_name().is_some_and(|name| folder_name(&name.to_string_lossy()) == wanted);
            if matches {
                // A car's folder is not searched inside.
                found.push(path);
            } else if depth + 1 < MAX_DEPTH {
                pending.push((path, depth + 1));
            }
        }
    }
    found.into_iter().max_by_key(|path| created(path))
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

    #[test]
    fn of_several_folders_with_the_car_s_name_the_newest_is_chosen() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("2024").join("B999EXP")).unwrap();
        // Created later, deeper down and with spaces in its name.
        std::thread::sleep(std::time::Duration::from_millis(50));
        fs::create_dir_all(root.path().join("2025").join("Martie").join("B 999 EXP")).unwrap();
        // Too deep to be searched.
        std::thread::sleep(std::time::Duration::from_millis(50));
        fs::create_dir_all(root.path().join("a").join("b").join("c").join("d").join("B999EXP")).unwrap();

        assert_eq!(
            find_car_folder(root.path(), "B999EXP"),
            Some(root.path().join("2025").join("Martie").join("B 999 EXP"))
        );
    }
}
