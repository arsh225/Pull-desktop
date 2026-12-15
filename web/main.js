const { invoke, convertFileSrc } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);

const ui = {
  url: $("url"),
  clear: $("clearBtn"),
  paste: $("pasteBtn"),
  probeStatus: $("probeStatus"),
  probeLed: $("probeLed"),
  probeText: $("probeText"),
  preview: $("preview"),
  previewThumb: $("previewThumb"),
  previewTitle: $("previewTitle"),
  previewMeta: $("previewMeta"),
  formats: [...document.querySelectorAll(".format")],
  photoFormat: $("photoFormat"),
  formatNote: $("formatNote"),
  qualityLabel: $("qualityLabel"),
  qualityUnit: $("qualityUnit"),
  qualities: $("qualities"),
  destBtn: $("destBtn"),
  destPath: $("destPath"),
  pullBtn: $("pullBtn"),
  ctaMeta: $("ctaMeta"),
  progressPanel: $("progressPanel"),
  progressTitle: $("progressTitle"),
  progressPct: $("progressPct"),
  progressBar: $("progressBar"),
  progressLine: $("progressLine"),
  cancelBtn: $("cancelBtn"),
  resultPanel: $("resultPanel"),
  resultTitle: $("resultTitle"),
  resultMeta: $("resultMeta"),
  openFolderBtn: $("openFolderBtn"),
  dismissResult: $("dismissResult"),
  libraryList: $("libraryList"),
  libraryEmpty: $("libraryEmpty"),
  libraryMeta: $("libraryMeta"),
  refreshLibrary: $("refreshLibrary"),
  filters: [...document.querySelectorAll(".filter")],
  countAll: $("countAll"),
  countVideo: $("countVideo"),
  countAudio: $("countAudio"),
  countPhoto: $("countPhoto"),
  engineBadge: $("engineBadge"),
  engineLed: $("engineLed"),
  engineText: $("engineText"),
  settingsBtn: $("settingsBtn"),
  settingsDialog: $("settingsDialog"),
  ytdlpState: $("ytdlpState"),
  ytdlpPath: $("ytdlpPath"),
  ffmpegState: $("ffmpegState"),
  ffmpegPath: $("ffmpegPath"),
  cookiesState: $("cookiesState"),
  cookiesPath: $("cookiesPath"),
  folderPath: $("folderPath"),
  installYtdlp: $("installYtdlp"),
  chooseYtdlp: $("chooseYtdlp"),
  chooseFfmpeg: $("chooseFfmpeg"),
  chooseCookies: $("chooseCookies"),
  removeCookies: $("removeCookies"),
  chooseFolder: $("chooseFolder"),
  settingsVersion: $("settingsVersion"),
};

const state = {
  settings: { downloadDir: "", cookiesPath: "", ytdlpPath: "", ffmpegPath: "" },
  tools: null,
  info: null,
  format: "video",
  qualities: { video: "Best", audio: "320", photo: "Original" },
  library: [],
  filter: "all",
  busy: false,
  probeSeq: 0,
};

const QUALITY_OPTIONS = {
  video: ["Best", "1080p", "720p", "480p", "360p"],
  audio: ["320", "256", "192", "128"],
  photo: ["Original"],
};

const FORMAT_NOTES = {
  video: "Videos keep sound and land as MP4.",
  audio: "Audio is converted to MP3 at the quality above.",
  photo: "Carousel posts save every photo.",
};

function errText(error) {
  return typeof error === "string" ? error : error?.message || String(error);
}

function looksLikePhoto(url) {
  return /instagram\.com\/p\//i.test(url.trim());
}

function fmtBytes(bytes) {
  if (!bytes) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(unit === 0 ? 0 : 1)} ${units[unit]}`;
}

function fmtDuration(seconds) {
  if (!seconds) return "";
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const secs = Math.floor(seconds % 60);
  return hours
    ? `${hours}:${String(minutes).padStart(2, "0")}:${String(secs).padStart(2, "0")}`
    : `${minutes}:${String(secs).padStart(2, "0")}`;
}

function shortPath(path) {
  if (!path) return "Choose a folder";
  return path.replace(/^\/Users\/[^/]+/, "~").replace(/^\/home\/[^/]+/, "~");
}

function setStatus(text, tone = "") {
  ui.probeText.textContent = text;
  ui.probeStatus.classList.remove("ready", "busy", "error");
  ui.probeLed.classList.remove("on", "warn");
  if (tone) ui.probeStatus.classList.add(tone);
  if (tone === "ready") ui.probeLed.classList.add("on");
  if (tone === "error") ui.probeLed.classList.add("warn");
}

function updatePullButton() {
  const ready = Boolean(ui.url.value.trim()) && !state.busy;
  ui.pullBtn.disabled = !ready;
  if (!state.busy) ui.ctaMeta.textContent = state.info ? "Ready" : "Paste a link";
}

function renderPreview() {
  if (!state.info) {
    ui.preview.classList.add("hidden");
    return;
  }
  const info = state.info;
  ui.preview.classList.remove("hidden");
  if (info.thumbnail) {
    ui.previewThumb.src = info.thumbnail;
    ui.previewThumb.alt = "";
    ui.previewThumb.classList.remove("hidden");
  } else {
    ui.previewThumb.removeAttribute("src");
    ui.previewThumb.classList.add("hidden");
  }
  ui.previewTitle.textContent = info.title || "Untitled";
  const bits = [info.source || "Link"];
  if (info.photoCount > 0) bits.push(`${info.photoCount} photo${info.photoCount === 1 ? "" : "s"}`);
  else if (info.duration) bits.push(fmtDuration(info.duration));
  if (info.uploader) bits.push(`@${info.uploader.replace(/^@/, "")}`);
  ui.previewMeta.textContent = bits.join(" · ");
}

function renderFormats() {
  ui.photoFormat.classList.toggle("hidden", state.info?.kind !== "photo" && !looksLikePhoto(ui.url.value));
  for (const button of ui.formats) {
    const format = button.dataset.format;
    const selected = format === state.format;
    button.classList.toggle("is-selected", selected);
    button.setAttribute("aria-pressed", String(selected));
    button.disabled = state.busy;
  }
  ui.formatNote.textContent = FORMAT_NOTES[state.format];
  ui.qualityLabel.textContent = state.format === "audio" ? "Bitrate" : "Quality";
  ui.qualityUnit.textContent = state.format === "audio" ? "kbps" : "";
}

function renderQualities() {
  const options = QUALITY_OPTIONS[state.format];
  const selected = state.qualities[state.format];
  ui.qualities.replaceChildren(
    ...options.map((option) => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "chip";
      button.textContent = option;
      button.disabled = state.busy;
      button.setAttribute("aria-pressed", String(option === selected));
      button.classList.toggle("is-selected", option === selected);
      button.addEventListener("click", () => {
        state.qualities[state.format] = option;
        renderQualities();
      });
      return button;
    }),
  );
}

function selectFormat(format) {
  if (state.busy) return;
  if (format === "photo" && ui.photoFormat.classList.contains("hidden")) return;
  state.format = format;
  renderFormats();
  renderQualities();
  updatePullButton();
}

let probeTimer = 0;

function scheduleProbe() {
  clearTimeout(probeTimer);
  probeTimer = setTimeout(probeNow, 550);
}

async function probeNow() {
  const url = ui.url.value.trim();
  ui.clear.classList.toggle("hidden", !url);
  if (!url) {
    state.info = null;
    renderPreview();
    renderFormats();
    updatePullButton();
    setStatus("Paste a link to begin");
    return;
  }
  if (state.busy) return;

  const seq = ++state.probeSeq;
  setStatus("Reading link…", "busy");
  try {
    const info = await invoke("probe", { url });
    if (seq !== state.probeSeq) return;
    state.info = info;
    if (info.kind === "photo") {
      state.format = "photo";
    } else if (state.format === "photo") {
      state.format = "video";
    }
    renderPreview();
    renderFormats();
    renderQualities();
    updatePullButton();
    const parts = ["Ready", info.source || "Link"];
    if (info.photoCount > 0) parts.push(`${info.photoCount} photo${info.photoCount === 1 ? "" : "s"}`);
    else if (info.duration) parts.push(fmtDuration(info.duration));
    setStatus(parts.join(" · "), "ready");
  } catch (error) {
    if (seq !== state.probeSeq) return;
    state.info = null;
    if (looksLikePhoto(url)) state.format = "photo";
    renderPreview();
    renderFormats();
    renderQualities();
    updatePullButton();
    setStatus(errText(error), "error");
  }
}

function setBusy(busy) {
  state.busy = busy;
  ui.url.disabled = busy;
  ui.paste.disabled = busy;
  ui.clear.disabled = busy;
  ui.destBtn.disabled = busy;
  ui.cancelBtn.disabled = false;
  renderFormats();
  renderQualities();
  updatePullButton();
}

function showProgress(title, percent, line) {
  ui.progressPanel.classList.remove("hidden");
  ui.progressTitle.textContent = title;
  ui.progressPct.textContent = `${Math.floor(percent)}%`;
  ui.progressBar.style.width = `${Math.min(100, Math.max(0, percent))}%`;
  ui.progressLine.textContent = line;
}

function hideProgress() {
  ui.progressPanel.classList.add("hidden");
  ui.progressBar.style.width = "0%";
}

function showResult(title, meta, tone = "ok") {
  ui.resultPanel.classList.remove("hidden");
  ui.resultPanel.classList.toggle("error", tone === "error");
  ui.resultPanel.querySelector(".result-mark").textContent = tone === "error" ? "!" : "✓";
  ui.resultTitle.textContent = title;
  ui.resultMeta.textContent = meta;
  ui.openFolderBtn.classList.toggle("hidden", tone === "error");
}

function hideResult() {
  ui.resultPanel.classList.add("hidden");
}

async function startPull() {
  const url = ui.url.value.trim();
  if (!url || state.busy) return;
  hideResult();
  setBusy(true);
  ui.ctaMeta.textContent = "Working";
  const title = state.info?.title || "Downloading";
  showProgress(title.length > 70 ? `${title.slice(0, 70)}…` : title, 0, "Starting…");

  try {
    const done = await invoke("start_download", {
      url,
      format: state.format,
      quality: state.qualities[state.format],
    });
    hideProgress();
    const total = done.files.reduce((sum, file) => sum + (file.size || 0), 0);
    const count = done.files.length;
    showResult(
      count > 1 ? `Saved ${count} files` : "Saved to your library",
      `${fmtBytes(total)} · ${shortPath(state.settings.downloadDir)}`,
    );
    ui.ctaMeta.textContent = "Done";
    await refreshLibrary();
  } catch (error) {
    hideProgress();
    const message = errText(error);
    if (/cancelled/i.test(message)) {
      setStatus("Cancelled", "");
      ui.ctaMeta.textContent = "Cancelled";
    } else {
      showResult("Pull failed", message, "error");
      setStatus(message, "error");
      ui.ctaMeta.textContent = "Failed";
    }
  } finally {
    setBusy(false);
  }
}

async function cancelPull() {
  ui.cancelBtn.disabled = true;
  ui.ctaMeta.textContent = "Cancelling";
  try {
    await invoke("cancel_download");
  } catch (error) {
    setStatus(errText(error), "error");
  }
}

function libraryFilter(file) {
  if (state.filter === "all") return true;
  if (state.filter === "photo") return file.image;
  if (state.filter === "video") return file.video;
  return !file.image && !file.video;
}

function renderLibrary() {
  const all = state.library;
  const videos = all.filter((file) => file.video).length;
  const photos = all.filter((file) => file.image).length;
  const audio = all.length - videos - photos;
  ui.countAll.textContent = all.length;
  ui.countVideo.textContent = videos;
  ui.countAudio.textContent = audio;
  ui.countPhoto.textContent = photos;
  ui.libraryMeta.textContent = `${all.length} file${all.length === 1 ? "" : "s"} · ${fmtBytes(
    all.reduce((sum, file) => sum + (file.size || 0), 0),
  )}`;

  const visible = all.filter(libraryFilter);
  ui.libraryEmpty.classList.toggle("hidden", visible.length > 0);
  ui.libraryEmpty.textContent = all.length ? "Nothing in this filter yet." : "Files you pull land here.";
  ui.libraryList.replaceChildren(
    ...visible.map((file) => {
      const row = document.createElement("div");
      row.className = "lib-item";

      const extension = (file.name.split(".").pop() || "").toUpperCase();
      let thumb;
      if (file.image) {
        thumb = document.createElement("img");
        thumb.className = "lib-thumb";
        thumb.src = convertFileSrc(file.path);
        thumb.alt = "";
        thumb.loading = "lazy";
      } else {
        thumb = document.createElement("div");
        thumb.className = "lib-thumb placeholder";
        thumb.textContent = extension.slice(0, 4);
      }

      const body = document.createElement("button");
      body.type = "button";
      body.className = "lib-body";
      body.title = `Open ${file.name}`;
      const name = document.createElement("p");
      name.className = "lib-title";
      name.textContent = file.name.replace(/\.[^.]+$/, "");
      const meta = document.createElement("p");
      meta.className = "lib-meta";
      const when = new Date(file.modified || Date.now());
      const date = when.toDateString() === new Date().toDateString()
        ? when.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
        : when.toLocaleDateString();
      meta.textContent = `${extension} · ${fmtBytes(file.size)} · ${date}`;
      body.append(name, meta);
      body.addEventListener("click", () => invoke("open_path", { path: file.path }).catch((error) => setStatus(errText(error), "error")));

      const reveal = document.createElement("button");
      reveal.type = "button";
      reveal.className = "lib-reveal";
      reveal.title = "Show in folder";
      reveal.setAttribute("aria-label", `Show ${file.name} in folder`);
      reveal.innerHTML =
        '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"/></svg>';
      reveal.addEventListener("click", () => invoke("reveal", { path: file.path }).catch((error) => setStatus(errText(error), "error")));

      row.append(thumb, body, reveal);
      return row;
    }),
  );
}

async function refreshLibrary() {
  try {
    state.library = await invoke("library");
    renderLibrary();
  } catch (error) {
    setStatus(errText(error), "error");
  }
}

function renderSettings() {
  ui.destPath.textContent = shortPath(state.settings.downloadDir);
  ui.destBtn.title = state.settings.downloadDir || "Change download folder";
  ui.folderPath.textContent = state.settings.downloadDir || "";
  ui.cookiesState.textContent = state.settings.cookiesPath ? "Added" : "Not added";
  ui.cookiesState.classList.toggle("ok", Boolean(state.settings.cookiesPath));
  ui.cookiesPath.textContent = state.settings.cookiesPath || "";
  ui.removeCookies.disabled = !state.settings.cookiesPath;
}

function renderTools() {
  const tools = state.tools;
  if (!tools) return;
  const hasYtdlp = Boolean(tools.ytdlp);
  ui.engineText.textContent = hasYtdlp ? "Engine ready" : "Engine setup needed";
  ui.engineLed.classList.toggle("on", hasYtdlp);
  ui.engineLed.classList.toggle("warn", !hasYtdlp);

  ui.ytdlpState.textContent = hasYtdlp ? tools.ytdlpVersion || "Installed" : "Not installed";
  ui.ytdlpState.classList.toggle("ok", hasYtdlp);
  ui.ytdlpState.classList.toggle("warn", !hasYtdlp);
  ui.ytdlpPath.textContent = tools.ytdlp || "";
  ui.installYtdlp.textContent = hasYtdlp ? "Update engine" : "Install for me";

  const hasFfmpeg = Boolean(tools.ffmpeg);
  ui.ffmpegState.textContent = hasFfmpeg ? "Installed" : "Not found";
  ui.ffmpegState.classList.toggle("ok", hasFfmpeg);
  ui.ffmpegState.classList.toggle("warn", !hasFfmpeg);
  ui.ffmpegPath.textContent = tools.ffmpeg || "";
}

async function refreshTools() {
  try {
    state.tools = await invoke("tool_status");
    renderTools();
  } catch (error) {
    setStatus(errText(error), "error");
  }
}

async function loadSettings() {
  try {
    state.settings = { ...state.settings, ...(await invoke("get_settings")) };
    renderSettings();
  } catch (error) {
    setStatus(errText(error), "error");
  }
}

async function persistSettings() {
  try {
    await invoke("save_settings", { settings: state.settings });
    renderSettings();
    await refreshTools();
  } catch (error) {
    setStatus(errText(error), "error");
  }
}

async function chooseFile(title, key) {
  try {
    const path = await invoke("pick_file", { title });
    if (!path) return;
    state.settings[key] = path;
    await persistSettings();
    if (key === "cookiesPath") setStatus("Cookies added · re-check the link to load photo posts", "");
  } catch (error) {
    setStatus(errText(error), "error");
  }
}

function bindEvents() {
  ui.url.addEventListener("input", () => {
    ui.clear.classList.toggle("hidden", !ui.url.value.trim());
    updatePullButton();
    scheduleProbe();
  });
  ui.url.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      clearTimeout(probeTimer);
      probeNow();
    }
  });
  ui.url.addEventListener("paste", () => scheduleProbe());
  ui.clear.addEventListener("click", () => {
    ui.url.value = "";
    state.info = null;
    state.format = "video";
    ui.clear.classList.add("hidden");
    renderPreview();
    renderFormats();
    renderQualities();
    updatePullButton();
    setStatus("Paste a link to begin");
    ui.url.focus();
  });
  ui.paste.addEventListener("click", async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (!text) return;
      ui.url.value = text.trim();
      ui.clear.classList.remove("hidden");
      await probeNow();
    } catch (error) {
      setStatus("Clipboard is empty or blocked. Paste with Cmd/Ctrl+V.", "error");
    }
  });
  for (const button of ui.formats) {
    button.addEventListener("click", () => selectFormat(button.dataset.format));
  }
  ui.pullBtn.addEventListener("click", startPull);
  ui.cancelBtn.addEventListener("click", cancelPull);
  ui.destBtn.addEventListener("click", () => openSettings());
  ui.settingsBtn.addEventListener("click", openSettings);
  ui.engineBadge.addEventListener("click", openSettings);
  ui.dismissResult.addEventListener("click", hideResult);
  ui.openFolderBtn.addEventListener("click", () => {
    if (state.settings.downloadDir) {
      invoke("open_path", { path: state.settings.downloadDir }).catch((error) => setStatus(errText(error), "error"));
    }
  });
  ui.refreshLibrary.addEventListener("click", refreshLibrary);
  for (const filter of ui.filters) {
    filter.addEventListener("click", () => {
      state.filter = filter.dataset.filter;
      for (const other of ui.filters) {
        other.classList.toggle("is-active", other === filter);
        other.setAttribute("aria-selected", String(other === filter));
      }
      renderLibrary();
    });
  }

  ui.installYtdlp.addEventListener("click", async () => {
    ui.installYtdlp.disabled = true;
    ui.installYtdlp.textContent = "Installing…";
    ui.ytdlpState.textContent = "Downloading from GitHub…";
    ui.ytdlpState.classList.remove("warn");
    try {
      await invoke("install_ytdlp");
      await refreshTools();
      setStatus("Engine ready", "ready");
    } catch (error) {
      ui.ytdlpState.textContent = errText(error);
      ui.ytdlpState.classList.add("warn");
    } finally {
      ui.installYtdlp.disabled = false;
      renderTools();
    }
  });
  ui.chooseYtdlp.addEventListener("click", () => chooseFile("Choose the yt-dlp binary", "ytdlpPath"));
  ui.chooseFfmpeg.addEventListener("click", () => chooseFile("Choose the ffmpeg binary", "ffmpegPath"));
  ui.chooseCookies.addEventListener("click", () => chooseFile("Choose cookies.txt", "cookiesPath"));
  ui.removeCookies.addEventListener("click", async () => {
    state.settings.cookiesPath = "";
    await persistSettings();
    setStatus("Cookies removed", "");
  });
  ui.chooseFolder.addEventListener("click", async () => {
    try {
      const path = await invoke("pick_directory");
      if (!path) return;
      state.settings.downloadDir = path;
      await persistSettings();
      await refreshLibrary();
    } catch (error) {
      setStatus(errText(error), "error");
    }
  });
  ui.settingsDialog.addEventListener("close", () => {
    refreshTools();
  });
}

async function openSettings() {
  if (!ui.settingsDialog.open) ui.settingsDialog.showModal();
  await refreshTools();
}

function init() {
  bindEvents();
  renderFormats();
  renderQualities();
  updatePullButton();
  renderSettings();
  ui.settingsVersion.textContent = "v0.1.0";

  listen("pull:progress", (event) => {
    const progress = event.payload || {};
    const percent = Number(progress.percent) || 0;
    const line = String(progress.line || "")
      .replace(/^\[download\]\s*/, "")
      .replace(/\s+/g, " ")
      .trim();
    const eta = progress.eta && !/ETA /i.test(line) ? ` · ETA ${fmtDuration(progress.eta)}` : "";
    showProgress(
      state.info?.title?.slice(0, 70) || "Downloading",
      percent,
      `${line || "Working"}${eta}`,
    );
  }).catch(() => {});

  Promise.allSettled([loadSettings(), refreshTools(), refreshLibrary()]).then(() => {
    updatePullButton();
  });
}

init();
