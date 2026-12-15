use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;

use crate::links;
use crate::net::client;
use crate::settings;

#[derive(Default)]
pub struct Active {
    busy: AtomicBool,
    child: tokio::sync::Mutex<Option<tokio::process::Child>>,
}

struct BusyGuard<'a>(&'a AtomicBool);

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    ytdlp: Option<String>,
    ytdlp_version: Option<String>,
    ffmpeg: Option<String>,
    ffmpeg_version: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    kind: &'static str,
    title: String,
    uploader: Option<String>,
    duration: u64,
    thumbnail: Option<String>,
    heights: Vec<u64>,
    photo_count: usize,
    source: &'static str,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    percent: f32,
    eta: Option<u64>,
    line: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    name: String,
    path: String,
    size: u64,
    modified: u64,
    image: bool,
    video: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Done {
    title: String,
    files: Vec<FileInfo>,
}

fn exe_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let file = exe_name(name);
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join(&file))
            .find(|candidate| candidate.is_file())
    })
}

fn bin_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_local_data_dir()
        .ok()
        .map(|dir| dir.join("bin"))
}

fn resolve(app: &AppHandle, configured: Option<String>, name: &str) -> Option<PathBuf> {
    if let Some(path) = configured.filter(|path| !path.is_empty()) {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(path) = bin_dir(app).map(|dir| dir.join(exe_name(name))) {
        if path.is_file() {
            return Some(path);
        }
    }
    find_on_path(name)
}

fn ytdlp(app: &AppHandle) -> Option<PathBuf> {
    resolve(app, settings::load(app).ytdlp_path, "yt-dlp")
}

fn ffmpeg(app: &AppHandle) -> Option<PathBuf> {
    resolve(app, settings::load(app).ffmpeg_path, "ffmpeg")
}

async fn version(path: &Path) -> Option<String> {
    let output = Command::new(path)
        .arg("--version")
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let first = text.lines().next()?.trim();
    (!first.is_empty()).then(|| first.chars().take(80).collect())
}

#[tauri::command]
pub async fn tool_status(app: AppHandle) -> ToolStatus {
    let ytdlp = ytdlp(&app);
    let ffmpeg = ffmpeg(&app);
    let ytdlp_version = match ytdlp.as_deref() {
        Some(path) => version(path).await,
        None => None,
    };
    let ffmpeg_version = match ffmpeg.as_deref() {
        Some(path) => version(path).await,
        None => None,
    };
    ToolStatus {
        ytdlp: ytdlp.map(|path| path.to_string_lossy().to_string()),
        ytdlp_version,
        ffmpeg: ffmpeg.map(|path| path.to_string_lossy().to_string()),
        ffmpeg_version,
    }
}

/// Smallest setup step: fetch the official yt-dlp binary into app data.
#[tauri::command]
pub async fn install_ytdlp(app: AppHandle) -> Result<String, String> {
    let dir = bin_dir(&app).ok_or("No app data folder available.")?;
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|err| err.to_string())?;

    let url = if cfg!(windows) {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
    } else if cfg!(target_arch = "aarch64") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_aarch64"
    } else {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
    };

    let response = client()?
        .get(url)
        .send()
        .await
        .map_err(|err| format!("Couldn't reach GitHub: {err}"))?;
    if !response.status().is_success() {
        return Err(format!("GitHub returned HTTP {}.", response.status().as_u16()));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|err| format!("Couldn't read the download: {err}"))?;
    if bytes.len() < 1_000_000 {
        return Err("The yt-dlp download looked incomplete. Try again.".into());
    }

    let target = dir.join(exe_name("yt-dlp"));
    let temp = target.with_extension("part");
    tokio::fs::write(&temp, &bytes)
        .await
        .map_err(|err| err.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o755))
            .map_err(|err| err.to_string())?;
    }
    tokio::fs::rename(&temp, &target)
        .await
        .map_err(|err| err.to_string())?;
    Ok(target.to_string_lossy().to_string())
}

pub async fn spotify_lookup(url: &str) -> Result<Probe, String> {
    let id = url.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    let response = client()?
        .get(format!("https://open.spotify.com/embed/track/{id}"))
        .send()
        .await
        .map_err(|err| format!("Couldn't reach Spotify: {err}"))?;
    let html = response.text().await.unwrap_or_default();
    parse_spotify(&html)
}

fn parse_spotify(html: &str) -> Result<Probe, String> {
    let marker = "id=\"__NEXT_DATA__\"";
    let start = html.find(marker).ok_or("Couldn't read that Spotify track.")?;
    let start = html[start..].find('>').map(|offset| start + offset + 1).ok_or("Couldn't read that Spotify track.")?;
    let end = html[start..].find("</script>").map(|offset| start + offset).ok_or("Couldn't read that Spotify track.")?;
    let root: serde_json::Value =
        serde_json::from_str(&html[start..end]).map_err(|_| "Couldn't read that Spotify track.")?;
    let entity = &root["props"]["pageProps"]["state"]["data"]["entity"];
    let title = entity["name"]
        .as_str()
        .ok_or("Couldn't read that Spotify track.")?;
    let artists: Vec<&str> = entity["artists"]
        .as_array()
        .map(|list| list.iter().filter_map(|artist| artist["name"].as_str()).collect())
        .unwrap_or_default();
    let uploader = (!artists.is_empty()).then(|| artists.join(", "));
    let thumbnail = entity["visualIdentity"]["image"]
        .get(0)
        .and_then(|image| image["url"].as_str())
        .map(str::to_string);
    let duration = entity["duration"].as_f64().unwrap_or(0.0) / 1000.0;

    Ok(Probe {
        kind: "video",
        title: title.to_string(),
        uploader,
        duration: duration as u64,
        thumbnail,
        heights: Vec::new(),
        photo_count: 0,
        source: "Spotify",
    })
}

#[tauri::command]
pub async fn probe(app: AppHandle, url: String) -> Result<Probe, String> {
    let url = links::normalize(&url)
        .ok_or("That doesn't look like a YouTube, Instagram, or Spotify link.")?;

    if links::is_spotify(&url) {
        return spotify_lookup(&url).await;
    }

    if links::is_instagram_post(&url) {
        let post = crate::instagram::fetch(&url, settings::cookies_file(&app).as_deref()).await?;
        return Ok(Probe {
            kind: "photo",
            title: post.title.clone(),
            uploader: post.uploader.clone(),
            duration: 0,
            thumbnail: post.thumbnail.clone(),
            heights: Vec::new(),
            photo_count: post.images.len(),
            source: "Instagram",
        });
    }

    let ytdlp = ytdlp(&app).ok_or("yt-dlp isn't installed yet. Open Settings to add it.")?;
    let mut command = Command::new(ytdlp);
    command.args(["--no-warnings", "--no-playlist", "-J"]);
    if let Some(cookies) = settings::cookies_file(&app) {
        command.arg("--cookies").arg(cookies);
    }
    command.arg("--").arg(&url);
    command.kill_on_drop(true);

    let output = tokio::time::timeout(Duration::from_secs(60), command.output())
        .await
        .map_err(|_| "The site took too long to answer.")?
        .map_err(|err| format!("Couldn't run yt-dlp: {err}"))?;
    if !output.status.success() {
        return Err(ytdlp_error(&String::from_utf8_lossy(&output.stderr)));
    }
    let root: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|_| "yt-dlp sent an unreadable answer.")?;

    let heights = video_heights(&root);
    Ok(Probe {
        kind: "video",
        title: root["title"]
            .as_str()
            .or_else(|| root["fulltitle"].as_str())
            .unwrap_or("Untitled")
            .to_string(),
        uploader: root["uploader"]
            .as_str()
            .or_else(|| root["channel"].as_str())
            .map(str::to_string),
        duration: root["duration"].as_f64().unwrap_or(0.0) as u64,
        thumbnail: root["thumbnail"].as_str().map(str::to_string),
        heights,
        photo_count: 0,
        source: links::source(&url),
    })
}

fn video_heights(root: &serde_json::Value) -> Vec<u64> {
    let mut heights: Vec<u64> = root["formats"]
        .as_array()
        .map(|formats| {
            formats
                .iter()
                .filter(|format| format["vcodec"].as_str().is_some_and(|codec| codec != "none"))
                .filter_map(|format| format["height"].as_u64())
                .filter(|height| *height >= 144)
                .collect()
        })
        .unwrap_or_default();
    if heights.is_empty() {
        if let Some(height) = root["height"].as_u64() {
            heights.push(height);
        }
    }
    heights.sort_unstable_by(|a, b| b.cmp(a));
    heights.dedup();
    heights
}

fn ytdlp_error(stderr: &str) -> String {
    let line = stderr
        .lines()
        .rev()
        .find(|line| line.contains("ERROR:"))
        .or_else(|| stderr.lines().rev().find(|line| !line.trim().is_empty()))
        .unwrap_or("The download failed.");
    line.trim()
        .trim_start_matches("ERROR:")
        .trim()
        .chars()
        .take(240)
        .collect()
}

fn build_media_args(format: &str, quality: &str) -> Result<Vec<String>, String> {
    let digits = |value: &str| -> String { value.chars().filter(char::is_ascii_digit).collect() };
    match format {
        "video" => {
            let cap = digits(quality);
            let filter = if cap.is_empty() {
                "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b".to_string()
            } else {
                format!(
                    "bv*[height<={cap}][ext=mp4]+ba[ext=m4a]/b[height<={cap}][ext=mp4]/\
                     bv*[height<={cap}]+ba/b[height<={cap}]/b"
                )
            };
            Ok(vec![
                "-f".into(),
                filter,
                "--merge-output-format".into(),
                "mp4".into(),
            ])
        }
        "audio" => {
            let kbps = digits(quality);
            let kbps = if kbps.is_empty() { "320".to_string() } else { kbps };
            Ok(vec![
                "-f".into(),
                "ba/b".into(),
                "-x".into(),
                "--audio-format".into(),
                "mp3".into(),
                "--audio-quality".into(),
                format!("{kbps}K"),
            ])
        }
        _ => Err("Pick a video or audio format.".into()),
    }
}

fn parse_percent(line: &str) -> Option<f32> {
    let rest = line.trim_start().strip_prefix("[download]")?.trim_start();
    let value = rest.split('%').next()?.trim().trim_start_matches('~').trim();
    value.parse::<f32>().ok()
}

fn parse_eta(line: &str) -> Option<u64> {
    let rest = line.split("ETA ").nth(1)?.split_whitespace().next()?;
    let parts: Vec<u64> = rest
        .split(':')
        .filter_map(|part| part.parse::<u64>().ok())
        .collect();
    match parts.as_slice() {
        [seconds] => Some(*seconds),
        [minutes, seconds] => Some(minutes * 60 + seconds),
        [hours, minutes, seconds] => Some(hours * 3600 + minutes * 60 + seconds),
        _ => None,
    }
}

fn printed_path(line: &str) -> Option<PathBuf> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('[') {
        return None;
    }
    let path = PathBuf::from(line);
    (path.is_absolute() && path.is_file()).then_some(path)
}

fn file_info(path: &Path) -> Option<FileInfo> {
    let metadata = std::fs::metadata(path).ok()?;
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    Some(FileInfo {
        name: path.file_name()?.to_string_lossy().to_string(),
        path: path.to_string_lossy().to_string(),
        size: metadata.len(),
        modified: metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|delta| delta.as_millis() as u64)
            .unwrap_or(0),
        image: matches!(extension.as_str(), "jpg" | "jpeg" | "png" | "webp"),
        video: matches!(extension.as_str(), "mp4" | "mkv" | "webm" | "mov"),
    })
}

fn recent_files(dir: &Path, since: SystemTime) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let since = since.checked_sub(Duration::from_secs(2)).unwrap_or(since);
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            std::fs::metadata(path)
                .and_then(|meta| meta.modified())
                .map(|modified| modified >= since)
                .unwrap_or(false)
        })
        .collect();
    files.sort_by_key(|path| {
        std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH)
    });
    files
}

#[tauri::command]
pub async fn start_download(
    app: AppHandle,
    state: State<'_, Active>,
    url: String,
    format: String,
    quality: String,
) -> Result<Done, String> {
    let url = links::normalize(&url)
        .ok_or("That doesn't look like a YouTube, Instagram, or Spotify link.")?;
    if state.busy.swap(true, Ordering::SeqCst) {
        return Err("A download is already running.".into());
    }
    let _busy = BusyGuard(&state.busy);
    let dir = settings::ensure_download_dir(&app)?;
    let cookies = settings::cookies_file(&app);

    if format == "photo" {
        if !links::is_instagram_post(&url) {
            return Err("Photo downloads work on Instagram /p/ posts.".into());
        }
        let post = crate::instagram::fetch(&url, cookies.as_deref()).await?;
        let files = crate::instagram::download(&post, &dir, |percent| {
            let _ = app.emit(
                "pull:progress",
                Progress {
                    percent,
                    eta: None,
                    line: "Saving photos".into(),
                },
            );
        })
        .await?;
        let infos: Vec<FileInfo> = files.iter().filter_map(|path| file_info(path)).collect();
        return Ok(Done {
            title: post.title,
            files: infos,
        });
    }

    let ytdlp = ytdlp(&app).ok_or("yt-dlp isn't installed yet. Open Settings to add it.")?;
    if format == "audio" && ffmpeg(&app).is_none() {
        return Err("MP3 needs FFmpeg. Install it or set its path in Settings.".into());
    }

    let target = if links::is_spotify(&url) {
        let info = spotify_lookup(&url).await?;
        let artist = info.uploader.unwrap_or_default();
        if artist.is_empty() {
            format!("ytsearch1:{}", info.title)
        } else {
            format!("ytsearch1:{artist} - {}", info.title)
        }
    } else {
        url.clone()
    };

    let started = SystemTime::now();
    let mut command = Command::new(ytdlp);
    command
        .arg("--newline")
        .arg("--progress")
        .arg("--no-playlist")
        .arg("--no-mtime")
        .arg("--no-warnings")
        .arg("--print")
        .arg("after_move:filepath")
        .arg("-o")
        .arg(dir.join("%(title).80B.%(ext)s"));
    if let Some(cookies) = &cookies {
        command.arg("--cookies").arg(cookies);
    }
    if let Some(ffmpeg) = ffmpeg(&app) {
        let location = ffmpeg.parent().unwrap_or(&ffmpeg);
        command.arg("--ffmpeg-location").arg(location);
    }
    command.args(build_media_args(&format, &quality)?);
    command.arg("--").arg(&target);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    let mut child = command
        .spawn()
        .map_err(|err| format!("Couldn't start yt-dlp: {err}"))?;
    let stdout = child.stdout.take().ok_or("Couldn't read yt-dlp output.")?;
    let mut stderr = child.stderr.take().ok_or("Couldn't read yt-dlp errors.")?;
    *state.child.lock().await = Some(child);

    let errors = tokio::spawn(async move {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text).await;
        text
    });

    let mut lines = BufReader::new(stdout).lines();
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut last_percent = -1.0_f32;
    while let Ok(Some(line)) = lines.next_line().await {
        if let Some(percent) = parse_percent(&line) {
            if (percent - last_percent).abs() >= 0.5 || percent >= 100.0 {
                last_percent = percent;
                let _ = app.emit(
                    "pull:progress",
                    Progress {
                        percent,
                        eta: parse_eta(&line),
                        line: line.trim().to_string(),
                    },
                );
            }
        }
        if let Some(path) = printed_path(&line) {
            paths.push(path);
        }
    }

    let status = {
        let mut slot = state.child.lock().await;
        match slot.take() {
            Some(mut child) => child.wait().await.map_err(|err| err.to_string())?,
            None => return Err("Cancelled.".into()),
        }
    };
    let stderr = errors.await.unwrap_or_default();
    if !status.success() {
        return Err(ytdlp_error(&stderr));
    }

    paths.retain(|path| path.is_file());
    if paths.is_empty() {
        paths = recent_files(&dir, started);
    }
    if paths.is_empty() {
        return Err("The download finished, but no media file was found.".into());
    }
    let infos: Vec<FileInfo> = paths.iter().filter_map(|path| file_info(path)).collect();
    let title = infos
        .first()
        .map(|file| {
            Path::new(&file.name)
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_else(|| file.name.clone())
        })
        .unwrap_or_else(|| "Download".into());
    let _ = app.emit(
        "pull:progress",
        Progress {
            percent: 100.0,
            eta: Some(0),
            line: "Done".into(),
        },
    );
    Ok(Done { title, files: infos })
}

#[tauri::command]
pub async fn cancel_download(state: State<'_, Active>) -> Result<(), String> {
    if let Some(mut child) = state.child.lock().await.take() {
        let _ = child.start_kill();
        let _ = child.wait().await;
    }
    Ok(())
}

#[tauri::command]
pub fn library(app: AppHandle) -> Vec<FileInfo> {
    let dir = settings::download_dir(&app);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<FileInfo> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter_map(|path| file_info(&path))
        .collect();
    files.sort_by(|a, b| b.modified.cmp(&a.modified));
    files.truncate(120);
    files
}

#[tauri::command]
pub fn reveal(path: String) -> Result<(), String> {
    tauri_plugin_opener::reveal_item_in_dir(Path::new(&path)).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn open_path(path: String) -> Result<(), String> {
    tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_lines() {
        assert_eq!(parse_percent("[download]  12.3% of 40.00MiB at 1.2MiB/s ETA 00:31"), Some(12.3));
        assert_eq!(parse_percent("[download] 100% of 3.2MiB in 00:02"), Some(100.0));
        assert_eq!(parse_percent("[youtube] Extracting URL"), None);
    }

    #[test]
    fn parses_eta() {
        assert_eq!(parse_eta("ETA 00:31"), Some(31));
        assert_eq!(parse_eta("ETA 01:02:03"), Some(3723));
        assert_eq!(parse_eta("ETA Unknown"), None);
    }

    #[test]
    fn quality_flags_match_android() {
        let best = build_media_args("video", "Best").unwrap();
        assert!(best[1].starts_with("bv*[ext=mp4]"));
        let capped = build_media_args("video", "720p").unwrap();
        assert!(capped[1].contains("height<=720"));
        let audio = build_media_args("audio", "256").unwrap();
        assert_eq!(audio.last().unwrap(), "256K");
    }
}
