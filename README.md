# Pull for desktop

**Reels in, files out.**
Paste a YouTube, Instagram, or Spotify link, choose MP4, MP3, or JPG, and the file lands in your Downloads folder. Same app as [Pull for Android](../pull-app) — rebuilt for macOS and Windows with Tauri and Rust.

<p align="center">
  <img src="screenshots/pull.png" alt="Pull, empty" width="49%"/>
  <img src="screenshots/video.png" alt="YouTube link loaded" width="49%"/>
</p>
<p align="center">
  <img src="screenshots/progress.png" alt="Downloading" width="49%"/>
  <img src="screenshots/done.png" alt="Download complete" width="49%"/>
</p>
<p align="center">
  <img src="screenshots/photos.png" alt="Instagram photo carousel" width="49%"/>
  <img src="screenshots/dark.png" alt="Dark mode, following the system" width="49%"/>
</p>
<p align="center">
  <img src="screenshots/settings.png" alt="Settings" width="72%"/>
</p>

---

## Why Pull exists

You see a Reel, a Short, or a photo carousel you want to keep. You don't want a screen recording, a watermark, or a website full of pop-ups.

Pull is the shortest path from link to file: paste, pick a format, hit Pull. Extraction runs on your machine with **yt-dlp** and **FFmpeg**. No account, no cloud, no ads, no telemetry.

---

## Designed to feel intentional

| Aspect | Choice |
|--------|--------|
| **Color** | Warm paper `#F4F1E8`, deep ink `#14130F`, signal orange `#E8471C` |
| **Type** | Archivo for UI, JetBrains Mono for technical bits |
| **Mode** | Automatic light and dark, following the system setting |
| **Layout** | Two panes: pull on the left, your library on the right |
| **Surface** | Static HTML/CSS/JS in the app's WebView — no bundler, no framework |

The same palette and type scale as the Android app, so both feel like one product. Dark mode has no toggle; it follows macOS or Windows.

---

## How it works

### 1. Paste a link
The field accepts YouTube videos, Shorts, Instagram Reels, Instagram `/p/` photo posts, and Spotify track links. Pull reads the title, author, thumbnail, and duration before you commit — Instagram photo posts show how many images the carousel holds.

**Instagram photos** use Instagram's own media API with cookies you import in Settings. Carousels save every image; video children inside a mixed carousel are skipped. Without cookies, Instagram often answers with a login page — Pull says so instead of failing silently.

**Spotify** streams are DRM-protected. Pull reads the track's public embed metadata (title, artists, artwork) and downloads the best matching YouTube result. It is a match, not a copy of the Spotify stream.

### 2. Choose format and quality
| Format | Qualities |
|--------|-----------|
| **MP4** (video + audio) | Best · 1080p · 720p · 480p · 360p |
| **MP3** (audio) | 320 · 256 · 192 · 128 kbps |
| **JPG** (Instagram photos) | Original |

### 3. Pull
yt-dlp runs as a child process. Pull streams its progress lines into the progress bar, shows ETA, and can cancel mid-download. Merging and MP3 conversion use FFmpeg.

### 4. Find your file
Files land in `Downloads/Pull` by default — change it in Settings. The library pane lists recent files with thumbnails, sizes, and dates. Click a file to open it, or the folder icon to reveal it in Finder or Explorer.

### 5. The engine
Pull looks for yt-dlp in three places, in order: the path you chose in Settings, its own `bin/` folder in app data, then `PATH`. **Settings → Install for me** downloads the official yt-dlp binary from GitHub into app data, so the app works even when Finder's minimal `PATH` doesn't include Homebrew.

FFmpeg isn't bundled. If it's missing, MP3 and high-resolution merges explain what to install (`brew install ffmpeg`, `winget install Gyan.FFmpeg`) or let you point at an existing binary.

---

## Install

No installer is published yet. Build it locally:

```bash
cd pull-desktop

# Prerequisites: Rust (cargo), plus Tauri's system deps
# macOS: xcode-select --install
# Windows: WebView2 (preinstalled on Windows 11) + MSVC build tools

cargo install tauri-cli
cargo tauri build
```

The app bundle lands in `src-tauri/target/release/bundle/`. For development:

```bash
cargo tauri dev
```

**Status:** verified on macOS (Apple Silicon). The Windows build uses the same code with the `yt-dlp.exe` artifact but has not been run on Windows yet.

---

## Privacy

**Pull collects nothing.** No accounts, no analytics, no crash reporting. Network calls happen only when you:

1. Paste a link — the page you named is read for metadata and media
2. Use an Instagram photo post — the post is fetched from `instagram.com` with cookies you imported
3. Paste a Spotify link — the public embed page is read for the track's title and artist
4. Tap **Install for me** — one HTTPS request to GitHub for the latest yt-dlp release

Cookies stay in the file you picked; Pull reads it, never copies or uploads it. Settings live in the app's config folder, downloads in your chosen folder.

---

## Credits

- **yt-dlp** — the extraction engine ([github.com/yt-dlp/yt-dlp](https://github.com/yt-dlp/yt-dlp))
- **FFmpeg** — media conversion ([ffmpeg.org](https://ffmpeg.org/))
- **Tauri** — the desktop shell ([tauri.app](https://tauri.app/))
- **Archivo** + **JetBrains Mono** — fonts (Google Fonts / JetBrains)

---

## License

MIT — use it, modify it, share it. See [LICENSE](LICENSE).
