use reqwest::Url;

/// Pulls the first http(s) URL out of shared text and cleans trailing punctuation.
pub fn extract(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let start = lower.find("http://").or_else(|| lower.find("https://"))?;
    let rest = &text[start..];
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
        .unwrap_or(rest.len());
    Some(rest[..end].trim_end_matches(['.', ',', ')', ']', '}', '"', '\'', '!', '?']).to_string())
}

fn host_is(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

fn spotify_id(value: &str) -> bool {
    (16..=32).contains(&value.len()) && value.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Returns a clean, canonical URL, or None when the link isn't a supported page.
pub fn normalize(raw: &str) -> Option<String> {
    let mut input = extract(raw.trim()).unwrap_or_else(|| raw.trim().to_string());
    if input.is_empty() {
        return None;
    }
    if !input.to_ascii_lowercase().starts_with("http") {
        input = format!("https://{input}");
    }
    let url = Url::parse(&input).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let path = url.path();
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    if host_is(&host, "youtu.be") {
        let id = segments.first()?;
        return Some(format!("https://www.youtube.com/watch?v={id}"));
    }

    if host_is(&host, "youtube.com") {
        match segments.first().copied() {
            Some("shorts") | Some("live") => {
                let id = segments.get(1)?;
                Some(format!("https://www.youtube.com/watch?v={id}"))
            }
            Some("watch") => url
                .query_pairs()
                .find(|(key, _)| key.eq_ignore_ascii_case("v"))
                .map(|(_, value)| format!("https://www.youtube.com/watch?v={value}")),
            _ => None,
        }
    } else if host_is(&host, "instagram.com") {
        let kind = segments.first().copied()?;
        let id = segments.get(1)?;
        let supported = matches!(kind, "reel" | "reels" | "p" | "tv");
        (supported && *id != "audio").then(|| format!("https://www.instagram.com/{kind}/{id}/"))
    } else if host_is(&host, "open.spotify.com")
        || host_is(&host, "play.spotify.com")
        || host_is(&host, "spotify.com")
    {
        let track = segments.iter().position(|s| s.eq_ignore_ascii_case("track"))?;
        let id = segments.get(track + 1)?;
        spotify_id(id).then(|| format!("https://open.spotify.com/track/{id}"))
    } else {
        None
    }
}

pub fn is_spotify(url: &str) -> bool {
    url.starts_with("https://open.spotify.com/track/")
}

/// Instagram /p/ posts can contain photos; reels and IGTV are video only.
pub fn is_instagram_post(url: &str) -> bool {
    Url::parse(url)
        .ok()
        .and_then(|url| {
            let host = url.host_str()?.to_ascii_lowercase();
            Some(host_is(&host, "instagram.com") && url.path().starts_with("/p/"))
        })
        .unwrap_or(false)
}

pub fn instagram_shortcode(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let segments: Vec<&str> = url.path().split('/').filter(|s| !s.is_empty()).collect();
    segments.get(1).map(|id| id.to_string())
}

pub fn source(url: &str) -> &'static str {
    let lower = url.to_ascii_lowercase();
    if lower.contains("youtu") {
        "YouTube"
    } else if lower.contains("instagram") {
        "Instagram"
    } else if lower.contains("spotify") {
        "Spotify"
    } else {
        "Link"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_links() {
        assert_eq!(
            normalize("https://youtu.be/dQw4w9WgXcQ?si=abc").as_deref(),
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
        );
        assert_eq!(
            normalize("https://m.youtube.com/watch?v=abc123&t=42s").as_deref(),
            Some("https://www.youtube.com/watch?v=abc123")
        );
        assert_eq!(
            normalize("https://www.instagram.com/reel/XYZ_1/?igsh=abc").as_deref(),
            Some("https://www.instagram.com/reel/XYZ_1/")
        );
        assert_eq!(
            normalize("instagram.com/p/ABC/").as_deref(),
            Some("https://www.instagram.com/p/ABC/")
        );
        assert_eq!(
            normalize("https://open.spotify.com/intl-de/track/4cOdK2wGLETKBW3PvgPWqT?si=x")
                .as_deref(),
            Some("https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT")
        );
    }

    #[test]
    fn rejects_unsupported_links() {
        assert_eq!(normalize("https://vimeo.com/12345"), None);
        assert_eq!(normalize("https://www.youtube.com/feed/subscriptions"), None);
        assert_eq!(normalize("https://www.instagram.com/explore/"), None);
        assert_eq!(
            normalize("https://open.spotify.com/album/1ATL5GLyefJaxhQzSPVrLX"),
            None
        );
    }

    #[test]
    fn photo_posts_are_detected() {
        assert!(is_instagram_post("https://www.instagram.com/p/ABC/"));
        assert!(!is_instagram_post("https://www.instagram.com/reel/XYZ_1/"));
        assert_eq!(
            instagram_shortcode("https://www.instagram.com/p/ABC/").as_deref(),
            Some("ABC")
        );
    }

    #[test]
    fn extracts_links_from_text() {
        assert_eq!(
            extract("Check this out https://youtu.be/dQw4w9WgXcQ, so good").as_deref(),
            Some("https://youtu.be/dQw4w9WgXcQ")
        );
    }
}
