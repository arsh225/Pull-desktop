use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub download_dir: Option<String>,
    pub cookies_path: Option<String>,
    pub ytdlp_path: Option<String>,
    pub ffmpeg_path: Option<String>,
}

fn file(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join("settings.json"))
}

pub fn load(app: &AppHandle) -> Settings {
    file(app)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|body| serde_json::from_str(&body).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let path = file(app).ok_or("No config folder available.")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let body = serde_json::to_vec_pretty(settings).map_err(|err| err.to_string())?;
    std::fs::write(path, body).map_err(|err| err.to_string())
}

pub fn download_dir(app: &AppHandle) -> PathBuf {
    if let Some(dir) = load(app).download_dir.filter(|dir| !dir.is_empty()) {
        return PathBuf::from(dir);
    }
    app.path()
        .download_dir()
        .map(|dir| dir.join("Pull"))
        .unwrap_or_else(|_| PathBuf::from("Pull"))
}

pub fn cookies_file(app: &AppHandle) -> Option<PathBuf> {
    load(app)
        .cookies_path
        .filter(|path| Path::new(path).is_file())
        .map(PathBuf::from)
}

pub fn ensure_download_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = download_dir(app);
    std::fs::create_dir_all(&dir).map_err(|err| format!("Couldn't use {}: {err}", dir.display()))?;
    Ok(dir)
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> serde_json::Value {
    let mut settings = serde_json::to_value(load(&app)).unwrap_or_default();
    settings["downloadDir"] = serde_json::json!(download_dir(&app).to_string_lossy());
    settings
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    save(&app, &settings)
}

#[tauri::command]
pub async fn pick_directory(app: AppHandle) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |path| {
        let _ = tx.send(path);
    });
    rx.await
        .ok()
        .flatten()
        .and_then(|path| path.into_path().ok())
        .map(|path| path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn pick_file(app: AppHandle, title: String) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title(title)
        .pick_file(move |path| {
            let _ = tx.send(path);
        });
    rx.await
        .ok()
        .flatten()
        .and_then(|path| path.into_path().ok())
        .map(|path| path.to_string_lossy().to_string())
}
