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

/// How deep under the root folder cars' photos are looked for (the root's own folders are level
/// 1): "root/Poze/2025/Martie/12/B999EXP" is level 5.
const MAX_DEPTH: usize = 6;

const MONTHS: [&str; 12] = [
    "ianuarie", "februarie", "martie", "aprilie", "mai", "iunie", "iulie", "august", "septembrie",
    "octombrie", "noiembrie", "decembrie",
];

/// What a folder's name says about when it is from: a year ("2025"), a Romanian month
/// ("Martie", "03 Martie") or a day or month number ("12", "03"). Folders are searched newest
/// first by this, so the latest photos are found without reading every year.
fn date_rank(name: &str) -> Option<u32> {
    let lower = name.trim().to_lowercase();
    if let Some(month) = MONTHS.iter().position(|month| lower.contains(month)) {
        return Some(month as u32 + 1);
    }
    let digits: String = lower.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() != lower.len() {
        return None;
    }
    digits.parse().ok()
}

/// When a folder was created, or last changed where the system does not record creation.
fn created(path: &Path) -> Option<std::time::SystemTime> {
    let meta = fs::metadata(path).ok()?;
    meta.created().or_else(|_| meta.modified()).ok()
}

/// Whether a file or folder name stands for the car: its name with spaces, dashes and letter
/// case ignored contains the plate ("B999EXP 2.jpg", "b-999-exp").
fn names_car(name: &str, wanted: &str, is_file: bool) -> bool {
    if is_file {
        let stem = Path::new(name).file_stem().map_or(name.into(), |stem| stem.to_string_lossy());
        folder_name(&stem).contains(wanted)
    } else {
        folder_name(name) == wanted
    }
}

/// The folder to open for the car under `root`, the newest first: the folder holding photos
/// named with the plate ("root/Poze/2025/Martie/12" with "B999EXP.jpg" in it), or a folder named
/// like the plate. Folders named by year, month and day are searched newest first; others by
/// when they were created.
fn find_car_folder(root: &Path, plate: &str) -> Option<PathBuf> {
    let wanted = folder_name(plate);
    if wanted.is_empty() {
        return None;
    }
    search(root, &wanted, 0)
}

fn search(folder: &Path, wanted: &str, depth: usize) -> Option<PathBuf> {
    let mut folders = Vec::new();
    for entry in fs::read_dir(folder).ok()?.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if names_car(&name, wanted, false) {
                return Some(path);
            }
            folders.push((date_rank(&name), created(&path), path));
        } else if names_car(&name, wanted, true) {
            // A photo of the car: open the folder it is in.
            return Some(folder.to_path_buf());
        }
    }
    if depth + 1 >= MAX_DEPTH {
        return None;
    }
    // Newest first: by the date in the name, then by when the folder was created.
    folders.sort_by_key(|(rank, created, _)| std::cmp::Reverse((*rank, *created)));
    folders.into_iter().find_map(|(_, _, path)| search(&path, wanted, depth + 1))
}

/// Opens the car's folder (or the folder with its photos) in the file manager.
/// "folder_root_not_set" when no root folder was chosen, "folder_missing" when nothing for the
/// car was found there.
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
    fn a_folder_named_like_the_plate_is_found() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("B999EXP")).unwrap();
        fs::create_dir(root.path().join("CJ 12 ABC")).unwrap();

        assert_eq!(find_car_folder(root.path(), "B999EXP"), Some(root.path().join("B999EXP")));
        assert_eq!(find_car_folder(root.path(), "b 999-exp"), Some(root.path().join("B999EXP")));
        // Named with spaces on disk.
        assert_eq!(find_car_folder(root.path(), "CJ12ABC"), Some(root.path().join("CJ 12 ABC")));
        assert_eq!(find_car_folder(root.path(), "B2BBB"), None);
        assert_eq!(find_car_folder(root.path(), "  "), None);
    }

    fn photo(root: &Path, folders: &[&str], file: &str) {
        let folder = folders.iter().fold(root.to_path_buf(), |path, part| path.join(part));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(file), "photo").unwrap();
    }

    #[test]
    fn the_newest_day_with_photos_of_the_car_is_opened() {
        let root = tempfile::tempdir().unwrap();
        let r = root.path();
        photo(r, &["Poze", "2024", "Decembrie", "30"], "B999EXP.jpg");
        photo(r, &["Poze", "2025", "Martie", "3"], "B999EXP (2).jpg");
        photo(r, &["Poze", "2025", "Aprilie", "12"], "b-999-exp 1.JPG");
        photo(r, &["Poze", "2025", "Aprilie", "12"], "CJ12ABC.jpg");
        // A later day, but other cars only.
        photo(r, &["Poze", "2025", "Aprilie", "28"], "B111AAA.jpg");
        photo(r, &["Poze", "2025", "Ianuarie", "5"], "B999EXP.jpg");

        let day = |parts: &[&str]| parts.iter().fold(r.to_path_buf(), |path, part| path.join(part));
        assert_eq!(find_car_folder(r, "B999EXP"), Some(day(&["Poze", "2025", "Aprilie", "12"])));
        assert_eq!(find_car_folder(r, "B111AAA"), Some(day(&["Poze", "2025", "Aprilie", "28"])));
        assert_eq!(find_car_folder(r, "B222BBB"), None);
    }

    #[test]
    fn months_and_days_are_read_from_the_folder_names() {
        assert_eq!(date_rank("2025"), Some(2025));
        assert_eq!(date_rank("Martie"), Some(3));
        assert_eq!(date_rank("03 Martie"), Some(3));
        assert_eq!(date_rank("decembrie 2025"), Some(12));
        assert_eq!(date_rank("12"), Some(12));
        assert_eq!(date_rank("Poze"), None);
        assert_eq!(date_rank("12a"), None);
    }

    #[test]
    fn of_several_folders_with_the_car_s_name_the_newest_is_chosen() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("2024").join("B999EXP")).unwrap();
        fs::create_dir_all(root.path().join("2025").join("Martie").join("B 999 EXP")).unwrap();

        assert_eq!(
            find_car_folder(root.path(), "B999EXP"),
            Some(root.path().join("2025").join("Martie").join("B 999 EXP"))
        );
    }
}
