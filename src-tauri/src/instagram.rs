use std::path::{Path, PathBuf};

use reqwest::header::{HeaderMap, HeaderValue, COOKIE, ORIGIN, REFERER, USER_AGENT};
use serde_json::Value;

use crate::net::{client, USER_AGENT as UA};

/// yt-dlp's Instagram extractor only understands videos, so photo posts are read
/// straight from the web media endpoint with the imported cookies.
const MEDIA_API: &str = "https://www.instagram.com/api/v1/media";
const APP_ID: &str = "936619743392459";
const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub struct Post {
    pub title: String,
    pub uploader: Option<String>,
    pub images: Vec<String>,
    pub thumbnail: Option<String>,
}

fn cookie_header_from(content: &str) -> String {
    content
        .lines()
        .map(|line| line.trim().trim_start_matches("#HttpOnly_"))
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 7 || !parts[0].trim_end_matches('.').ends_with("instagram.com") {
                return None;
            }
            Some(format!("{}={}", parts[5], parts[6]))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn read_cookies(cookies: Option<&Path>) -> Result<String, String> {
    let path = cookies.ok_or("Instagram photo posts need a logged-in session. Add cookies in Settings.")?;
    let body = std::fs::read_to_string(path)
        .map_err(|_| "Couldn't read the cookies file. Pick it again in Settings.")?;
    let header = cookie_header_from(&body);
    if header.is_empty() {
        return Err("That cookies file has no Instagram session. Export it again.".into());
    }
    Ok(header)
}

fn csrf_token(cookie_header: &str) -> Option<&str> {
    cookie_header
        .split("; ")
        .find_map(|pair| pair.strip_prefix("csrftoken="))
}

/// Instagram shortcodes are base64url numbers.
pub fn media_id(shortcode: &str) -> Result<u128, String> {
    if shortcode.is_empty() || shortcode.len() > 21 {
        return Err("That isn't a valid Instagram post id.".into());
    }
    let mut value: u128 = 0;
    for byte in shortcode.bytes() {
        let digit = ALPHABET
            .iter()
            .position(|candidate| *candidate == byte)
            .ok_or("That isn't a valid Instagram post id.")? as u128;
        value = value * 64 + digit;
    }
    Ok(value)
}

pub async fn fetch(url: &str, cookies: Option<&Path>) -> Result<Post, String> {
    let shortcode =
        crate::links::instagram_shortcode(url).ok_or("That link isn't an Instagram post.")?;
    let media_id = media_id(&shortcode)?;
    let cookie_header = read_cookies(cookies)?;

    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(UA));
    headers.insert("X-IG-App-ID", HeaderValue::from_static(APP_ID));
    headers.insert("X-ASBD-ID", HeaderValue::from_static("359341"));
    headers.insert("X-IG-WWW-Claim", HeaderValue::from_static("0"));
    headers.insert("X-IG-Max-Touch-Points", HeaderValue::from_static("0"));
    headers.insert("X-Requested-With", HeaderValue::from_static("XMLHttpRequest"));
    // Instagram serves the web shell unless the request looks like its own API call.
    headers.insert(ORIGIN, HeaderValue::from_static("https://www.instagram.com"));
    headers.insert("Sec-Fetch-Dest", HeaderValue::from_static("empty"));
    headers.insert("Sec-Fetch-Mode", HeaderValue::from_static("cors"));
    headers.insert("Sec-Fetch-Site", HeaderValue::from_static("same-site"));
    headers.insert(REFERER, HeaderValue::from_static("https://www.instagram.com/"));
    headers.insert(
        COOKIE,
        HeaderValue::from_str(&cookie_header).map_err(|_| "The cookies file is malformed.")?,
    );
    if let Some(token) = csrf_token(&cookie_header) {
        if let Ok(value) = HeaderValue::from_str(token) {
            headers.insert("X-CSRFToken", value);
        }
    }

    let response = client()?
        .get(format!("{MEDIA_API}/{media_id}/info/"))
        .headers(headers)
        .send()
        .await
        .map_err(|err| format!("Couldn't reach Instagram: {err}"))?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();

    if !status.is_success() {
        if status.as_u16() == 401
            || status.as_u16() == 403
            || body.contains("require_login")
            || body.contains("login_required")
        {
            return Err("Instagram needs a fresh login. Update cookies in Settings.".into());
        }
        return Err(format!("Instagram returned HTTP {}.", status.as_u16()));
    }
    if !body.trim_start().starts_with('{') {
        return Err("Instagram sent a login page instead of the post. Update cookies in Settings.".into());
    }

    parse(&body)
}

pub fn parse(body: &str) -> Result<Post, String> {
    let root: Value = serde_json::from_str(body).map_err(|_| "Instagram sent an unreadable post.")?;
    let item = root["items"]
        .get(0)
        .ok_or("Instagram sent an empty post. Check the post and your cookies.")?;

    let nodes: Vec<&Value> = match item.get("carousel_media").and_then(Value::as_array) {
        Some(children) => children.iter().collect(),
        None => vec![item],
    };

    let images: Vec<String> = nodes
        .iter()
        .filter(|node| node.get("video_versions").is_none())
        .filter_map(|node| {
            node.get("image_versions2")?
                .get("candidates")?
                .get(0)?
                .get("url")?
                .as_str()
                .filter(|url| !url.is_empty())
                .map(str::to_string)
        })
        .collect();
    if images.is_empty() {
        return Err("That Instagram post is a video. Pick MP4 instead.".into());
    }

    let caption = item["caption"]["text"].as_str().unwrap_or("").trim();
    let username = item["user"]["username"]
        .as_str()
        .filter(|name| !name.is_empty());
    let title = caption
        .lines()
        .find(|line| !line.trim().is_empty())
        .map(|line| line.trim().chars().take(160).collect::<String>())
        .or_else(|| username.map(|name| format!("Instagram photo by @{name}")))
        .unwrap_or_else(|| "Instagram photo".to_string());

    Ok(Post {
        thumbnail: images.first().cloned(),
        title,
        uploader: username.map(str::to_string),
        images,
    })
}

pub async fn download(
    post: &Post,
    dir: &Path,
    on_progress: impl Fn(f32),
) -> Result<Vec<PathBuf>, String> {
    let client = client()?;
    let mut files = Vec::with_capacity(post.images.len());
    for (index, source) in post.images.iter().enumerate() {
        on_progress(index as f32 * 100.0 / post.images.len() as f32);
        let response = client
            .get(source)
            .header(REFERER, "https://www.instagram.com/")
            .send()
            .await
            .map_err(|err| format!("Couldn't download the photo: {err}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "Instagram returned HTTP {} for the photo.",
                response.status().as_u16()
            ));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|err| format!("Couldn't read the photo: {err}"))?;
        if bytes.is_empty() {
            return Err("Instagram sent an empty photo.".into());
        }

        let extension = match bytes.as_ref() {
            [0x89, b'P', ..] => "png",
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
            _ => "jpg",
        };
        let base = sanitize(&post.title);
        let name = if index == 0 {
            format!("{base}.{extension}")
        } else {
            format!("{base} {}.{extension}", index + 1)
        };
        let target = unique_path(dir, &name);
        tokio::fs::write(&target, &bytes)
            .await
            .map_err(|err| format!("Couldn't save the photo: {err}"))?;
        files.push(target);
        on_progress((index + 1) as f32 * 100.0 / post.images.len() as f32);
    }
    if files.is_empty() {
        return Err("Instagram didn't return any photos.".into());
    }
    Ok(files)
}

fn sanitize(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches(['.', ' ']).chars().take(84).collect::<String>();
    if trimmed.is_empty() {
        "Instagram photo".to_string()
    } else {
        trimmed
    }
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    if !path.exists() {
        return path;
    }
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("photo");
    let extension = path.extension().and_then(|s| s.to_str()).unwrap_or("jpg");
    for index in 2..1000 {
        let candidate = dir.join(format!("{stem} ({index}).{extension}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{}.{extension}", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcode_converts_to_media_id() {
        assert_eq!(media_id("BQ0eAlwhDrw").unwrap(), 1455920561485265648);
        assert_eq!(media_id("aye83DjauH").unwrap(), 482584233761418119);
        assert!(media_id("bad!code").is_err());
    }

    #[test]
    fn cookies_parse_netscape_rows() {
        let header = cookie_header_from(
            "# Netscape HTTP Cookie File\n\
             #HttpOnly_.instagram.com\tTRUE\t/\tTRUE\t0\tsessionid\tabc123\n\
             .instagram.com\tTRUE\t/\tTRUE\t0\tcsrftoken\ttok456\n\
             .youtube.com\tTRUE\t/\tTRUE\t0\tSID\tignore\n",
        );
        assert_eq!(header, "sessionid=abc123; csrftoken=tok456");
    }

    #[test]
    fn titles_become_safe_file_names() {
        assert_eq!(sanitize("a/b:c*?\"<>|  d"), "a b c d");
        assert_eq!(sanitize("..."), "Instagram photo");
    }

    #[test]
    fn photo_posts_parse_and_skip_video_children() {
        let body = r#"{"items":[{"caption":{"text":"First line\nsecond"},
          "user":{"username":"nasa"},
          "carousel_media":[
            {"image_versions2":{"candidates":[{"url":"https://img/1.jpg"}]}},
            {"video_versions":[{"url":"https://vid/1.mp4"}]},
            {"image_versions2":{"candidates":[{"url":"https://img/2.jpg"}]}}
          ]}]}"#;
        let post = parse(body).unwrap();
        assert_eq!(post.title, "First line");
        assert_eq!(post.uploader.as_deref(), Some("nasa"));
        assert_eq!(post.images, vec!["https://img/1.jpg", "https://img/2.jpg"]);
    }

    #[test]
    fn video_only_posts_are_rejected() {
        let body = r#"{"items":[{"video_versions":[{"url":"https://vid/1.mp4"}]}]}"#;
        assert!(parse(body).is_err());
    }

    /// Live check against a real carousel. Run with cookies:
    /// PULL_TEST_COOKIES=~/Downloads/www.instagram.com_cookies.txt cargo test live_instagram -- --ignored
    #[tokio::test]
    #[ignore]
    async fn live_instagram_photo_download() {
        let cookies = std::env::var("PULL_TEST_COOKIES").expect("set PULL_TEST_COOKIES");
        let post = fetch(
            "https://www.instagram.com/p/DDzsR0AJsy1/",
            Some(Path::new(&cookies)),
        )
        .await
        .expect("fetch post");
        assert_eq!(post.images.len(), 3);

        let dir = std::env::temp_dir().join(format!("pull-photo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files = download(&post, &dir, |_| {}).await.expect("download photos");
        assert_eq!(files.len(), 3);
        for file in &files {
            let bytes = std::fs::read(file).unwrap();
            assert!(bytes.starts_with(&[0xFF, 0xD8]), "{file:?} is not a JPEG");
        }
        assert!(files[0].to_string_lossy().ends_with(".jpg"));
        assert!(files[2].to_string_lossy().ends_with(" 3.jpg"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
