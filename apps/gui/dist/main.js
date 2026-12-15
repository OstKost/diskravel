/* Diskravel desktop GUI frontend: plain Canvas + Tauri commands. */
"use strict";

const invoke = window.__TAURI__.core.invoke;
const listen = window.__TAURI__.event.listen;

const $ = (id) => document.getElementById(id);

/* --------------------------------------------------------------------- i18n */

let messages = {};
let fallbackMessages = {};
let currentLang = "en";

const QUICK_LABEL_KEYS = {
  Home: "quick.home",
  Downloads: "quick.downloads",
  Documents: "quick.documents",
  Desktop: "quick.desktop",
  Projects: "quick.projects",
  "Library caches": "quick.caches",
};

function lookup(source, key) {
  return String(key)
    .split(".")
    .reduce((value, part) => (value && typeof value === "object" ? value[part] : undefined), source);
}

function t(key, vars = {}) {
  const template = lookup(messages, key) ?? lookup(fallbackMessages, key) ?? key;
  return String(template).replace(/\{(\w+)\}/g, (match, name) =>
    Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : match,
  );
}

function applyStaticTranslations() {
  for (const element of document.querySelectorAll("[data-i18n]")) {
    element.textContent = t(element.dataset.i18n);
  }
  for (const element of document.querySelectorAll("[data-i18n-title]")) {
    element.title = t(element.dataset.i18nTitle);
  }
  for (const element of document.querySelectorAll("[data-i18n-placeholder]")) {
    element.placeholder = t(element.dataset.i18nPlaceholder);
  }
  for (const element of document.querySelectorAll("[data-i18n-aria-label]")) {
    element.setAttribute("aria-label", t(element.dataset.i18nAriaLabel));
  }
}

function syncLanguageSwitch() {
  for (const button of document.querySelectorAll("[data-lang-choice]")) {
    button.setAttribute("aria-pressed", String(button.dataset.langChoice === currentLang));
  }
}

async function loadLocale(lang) {
  const response = await fetch(`locales/${lang}.json`, { cache: "no-store" });
  if (!response.ok) throw new Error(`cannot load locales/${lang}.json (${response.status})`);
  const loaded = await response.json();
  if (!loaded || typeof loaded !== "object") throw new Error(`invalid locale ${lang}`);
  return loaded;
}

async function setLanguage(lang, { persist = true, rerender = true } = {}) {
  const next = lang === "ru" ? "ru" : "en";
  try {
    fallbackMessages = await loadLocale("en");
    messages = next === "en" ? fallbackMessages : await loadLocale(next);
    currentLang = next;
  } catch (error) {
    toast(String(error), "error");
    return;
  }
  if (persist) localStorage.setItem("diskravel-lang", currentLang);
  document.documentElement.lang = currentLang;
  syncLanguageSwitch();
  applyStaticTranslations();
  if (rerender && state.report && state.currentPath) renderBrowser();
  if (rerender && !$("screen-scan").classList.contains("hidden")) {
    $("scan-title").textContent = t("scan.title");
  }
}

const state = {
  report: null,
  nodes: new Map(), // path -> { node, parentPath }
  rootPath: null,
  currentPath: null,
  selectedPath: null,
  marked: new Set(),
  entries: [],
  sortKey: "size",
  sortOrder: "desc",
  layout: "list",
  query: "",
  caseSensitive: false,
  globalSearch: false,
  filters: { kind: "all", minSize: 0, ext: "", hidden: "all", symlink: "all" },
  zoom: { scale: 1, x: 0, y: 0 },
  rects: [],
  view: "mosaic",
  hoverPath: null,
  radial: null,
  dots: null,
  dragging: null,
  hover: null,
  plan: null,
  deleteTargets: [],
  deletePermanent: false,
  scanning: false,
  liveRenderTimer: null,
  liveLimit: 30,
  liveBatches: new Set(),
  livePending: new Map(),
  liveNext: 1,
  streamComplete: true,
  scanGeneration: 0,
};

let paletteCache = null;
let paletteTheme = null;

function token(name, fallback = "") {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || fallback;
}

/** Chart colours come from the theme tokens, never from local literals. */
function chartPalette() {
  const theme = document.documentElement.dataset.theme;
  if (paletteCache && paletteTheme === theme) return paletteCache;
  paletteCache = Array.from({ length: 12 }, (_, index) =>
    token(`--chart-${index + 1}`, "currentColor"),
  );
  paletteTheme = theme;
  return paletteCache;
}

/* ------------------------------------------------------------------ helpers */

function human(bytes) {
  const units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
  let value = Number(bytes) || 0;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return unit === 0 ? `${Math.round(value)} B` : `${value.toFixed(1)} ${units[unit]}`;
}

function formatDate(unix) {
  if (!unix) return "—";
  return new Date(unix * 1000).toLocaleString();
}

function baseName(path) {
  const parts = String(path).split(/[\\/]/).filter(Boolean);
  return parts.length ? parts[parts.length - 1] : path;
}

function directoryName(node) {
  if (!node) return "";
  return node.depth === 0 ? baseName(node.path) : node.name;
}

function colorFor(node) {
  const key = node.kind === "directory" ? "dir:" + node.name : "ext:" + extension(node.name);
  let hash = 0;
  for (let i = 0; i < key.length; i += 1) hash = (hash * 31 + key.charCodeAt(i)) >>> 0;
  const palette = chartPalette();
  return palette[hash % palette.length];
}

function extension(name) {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

function showScreen(name) {
  for (const id of ["screen-start", "screen-scan", "screen-browser"]) {
    $(id).classList.toggle("hidden", id !== `screen-${name}`);
  }
  $("breadcrumb").innerHTML = "";
  if (name === "browser") renderBreadcrumb();
}

let toastTimer = null;
function toast(message, kind = "") {
  const element = $("toast");
  element.textContent = message;
  element.className = `toast ${kind}`.trim();
  element.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => element.classList.add("hidden"), 4800);
}

/* -------------------------------------------------------------------- theme */

function applyTheme(theme) {
  const next = theme === "light" ? "light" : "dark";
  document.documentElement.dataset.theme = next;
  localStorage.setItem("diskravel-theme", next);
  paletteCache = null;
  for (const button of document.querySelectorAll("[data-theme-choice]")) {
    button.setAttribute("aria-pressed", String(button.dataset.themeChoice === next));
  }
  if (state.report) drawView();
}

function toggleTheme() {
  applyTheme(document.documentElement.dataset.theme === "dark" ? "light" : "dark");
}

/* ------------------------------------------------------------------- views */

const VIEWS = ["mosaic", "folders", "radial", "dots"];

function syncViewSwitch() {
  for (const button of document.querySelectorAll("[data-view-choice]")) {
    button.setAttribute("aria-pressed", String(button.dataset.viewChoice === state.view));
  }
  $("canvas-wrap").dataset.view = state.view;
}

function setView(view, { persist = true } = {}) {
  if (!VIEWS.includes(view)) return;
  state.view = view;
  state.hoverPath = null;
  syncViewSwitch();
  if (persist) saveUiPreferences();
  $("tooltip").classList.add("hidden");
  drawView();
}

function cycleView() {
  const index = VIEWS.indexOf(state.view);
  setView(VIEWS[(index + 1) % VIEWS.length]);
}

/* -------------------------------------------------------------- list / grid */

const GRID_BATCH = 120;
let gridEntries = [];
let gridRendered = 0;
let gridObserver = null;
let gridSentinel = null;

function syncLayoutSwitch() {
  for (const button of document.querySelectorAll("[data-list-choice]")) {
    button.setAttribute("aria-pressed", String(button.dataset.listChoice === state.layout));
  }
}

function setLayout(layout, { persist = true } = {}) {
  if (layout !== "list" && layout !== "grid") return;
  state.layout = layout;
  syncLayoutSwitch();
  if (persist) saveUiPreferences();
  const scroll = $("file-list").scrollTop;
  renderList(state.entries);
  $("file-list").scrollTop = scroll;
}

function toggleLayout() {
  setLayout(state.layout === "grid" ? "list" : "grid");
}

function gridColumns() {
  const container = $("file-list");
  if (state.layout !== "grid") return 1;
  const columns = getComputedStyle(container).gridTemplateColumns;
  return Math.max(1, columns.split(" ").filter(Boolean).length);
}

/* ------------------------------------------------------------- ui preferences */

function loadUiPreferences() {
  try {
    const saved = JSON.parse(localStorage.getItem("diskravel-ui") || "{}");
    if (saved.sortKey) state.sortKey = saved.sortKey;
    if (saved.sortOrder === "asc" || saved.sortOrder === "desc") state.sortOrder = saved.sortOrder;
    if (saved.view === "treemap") state.view = "mosaic";
    else if (["mosaic", "folders", "radial", "dots"].includes(saved.view)) state.view = saved.view;
    if (saved.layout === "grid" || saved.layout === "list") state.layout = saved.layout;
    if (saved.filters && typeof saved.filters === "object") {
      state.filters = { ...state.filters, ...saved.filters };
    }
  } catch {
    /* corrupted preferences are simply ignored */
  }
}

function saveUiPreferences() {
  localStorage.setItem(
    "diskravel-ui",
    JSON.stringify({
      sortKey: state.sortKey,
      sortOrder: state.sortOrder,
      view: state.view,
      layout: state.layout,
      filters: state.filters,
    }),
  );
}

function syncPreferenceControls() {
  $("sort-key").value = state.sortKey;
  $("btn-order").textContent = state.sortOrder === "asc" ? "↑" : "↓";
  $("filter-kind").value = state.filters.kind;
  $("filter-size").value = String(state.filters.minSize);
  $("filter-ext").value = state.filters.ext;
  $("filter-hidden").value = state.filters.hidden;
  $("filter-symlink").value = state.filters.symlink;
}

/* ------------------------------------------------------------------ recents */

function loadRecents() {
  try {
    const value = JSON.parse(localStorage.getItem("diskravel-recents") || "[]");
    return Array.isArray(value) ? value : [];
  } catch {
    return [];
  }
}

function saveRecent(path, size) {
  const recents = loadRecents().filter((entry) => entry.path !== path);
  recents.unshift({ path, size, when: Date.now() });
  localStorage.setItem("diskravel-recents", JSON.stringify(recents.slice(0, 6)));
  renderRecents();
}

function renderRecents() {
  const container = $("recent-list");
  container.replaceChildren();
  const recents = loadRecents();
  if (!recents.length) {
    const empty = document.createElement("p");
    empty.className = "muted tiny";
    empty.textContent = t("start.no_recents");
    container.append(empty);
    return;
  }
  for (const entry of recents) {
    const button = document.createElement("div");
    button.className = "recent";
    const path = document.createElement("span");
    path.textContent = entry.path;
    const size = document.createElement("span");
    size.className = "muted";
    size.textContent = human(entry.size);
    button.append(path, size);
    button.addEventListener("click", () => startScan(entry.path));
    container.append(button);
  }
}

/* -------------------------------------------------------------------- scan */

function scanOptions() {
  const depth = $("opt-depth").value;
  const workers = $("opt-workers").value;
  return {
    followSymlinks: $("opt-follow").checked,
    crossFilesystems: $("opt-cross").checked,
    includeHidden: $("opt-hidden").checked,
    maxDepth: depth === "" ? null : Number(depth),
    workers: workers === "" ? null : Number(workers),
  };
}

async function startScan(path) {
  path = String(path || "").trim();
  if (!path) {
    toast(t("scan.enter_path"), "error");
    return;
  }
  if (state.scanning) return;
  state.scanning = true;
  const scanId = String(++state.scanGeneration);
  state.streamComplete = true;
  state.liveBatches.clear();
  state.livePending.clear();
  state.liveNext = 1;
  $("scan-incomplete").classList.add("hidden");
  state.liveLimit = 30;
  setScanControls();
  const root = { path, name: baseName(path), kind: "directory", size: 0,
    apparent_size: 0, files: 0, dirs: 0, depth: 0, children: [] };
  setReport({ roots: [root], cancelled: false, totals: { size: 0, files: 0, dirs: 0, issues: 0 } });
  $("live-summary").textContent = t("scan.waiting");
  $("btn-live-cancel").disabled = false;
  showScreen("browser");
  $("scan-title").textContent = t("scan.title");
  $("scan-path").textContent = path;
  $("scan-files").textContent = "0";
  $("scan-bytes").textContent = "0 B";
  $("scan-speed").textContent = "0";
  $("scan-errors").textContent = "0";
  $("scan-current").textContent = "";
  $("btn-cancel").disabled = false;
  try {
    const report = await invoke("scan", { path, scanId, options: scanOptions() });
    const received = await waitForLiveBatches(report.batches);
    const scrollTop = $("file-list").scrollTop;
    state.streamComplete = report.stream_complete && received;
    state.report.cancelled = report.cancelled;
    if (state.streamComplete) state.report.totals = report.totals;
    $("scan-stopped").classList.toggle("hidden", !report.cancelled);
    $("scan-incomplete").classList.toggle("hidden", state.streamComplete);
    state.scanning = false;
    setScanControls();
    renderBrowser();
    $("file-list").scrollTop = scrollTop;
    saveRecent(path, state.report.totals.size);
    showScreen("browser");
    toast(
      t(report.cancelled ? "scan.stopped_toast" : "scan.toast", {
        files: state.report.totals.files.toLocaleString(),
        size: human(state.report.totals.size),
      }),
      report.cancelled ? "info" : "success",
    );
  } catch (error) {
    state.scanning = false;
    setScanControls();
    showScreen("start");
    toast(String(error), "error");
  }
}

function updateProgress(progress) {
  if (state.scanning) {
    if (state.report) state.report.totals.issues = Number(progress.errors || 0);
    $("live-summary").textContent = $("btn-live-cancel").disabled ? t("scan.cancelling") :
      (progress.phase === "finalizing" || progress.phase === "finished") ? t("scan.finalizing") :
      t("scan.live", { files: Number(progress.filesScanned || 0).toLocaleString(), size: human(progress.bytesScanned || 0) });
  }
  $("scan-files").textContent = Number(progress.filesScanned || 0).toLocaleString();
  $("scan-bytes").textContent = human(progress.bytesScanned || 0);
  $("scan-speed").textContent = Math.round(progress.filesPerSecond || 0).toLocaleString();
  $("scan-errors").textContent = Number(progress.errors || 0).toLocaleString();
  $("scan-current").textContent = progress.currentPath || "";
  if ($("btn-cancel").disabled || progress.cancelled) $("scan-title").textContent = t("scan.cancelling");
  else if (progress.phase === "finalizing") $("scan-title").textContent = t("scan.finalizing");
  else $("scan-title").textContent = t("scan.title");
}

function setScanControls() {
  $("live-status").classList.toggle("hidden", !state.scanning);
  for (const selector of ["#btn-trash", "#btn-permanent", "#btn-rescan", "[data-export]"]) {
    document.querySelectorAll(selector).forEach((el) => {
      el.disabled = state.scanning || (!state.streamComplete && (selector === "#btn-trash" || selector === "#btn-permanent"));
    });
  }
}

async function waitForLiveBatches(count) {
  const deadline = Date.now() + 5000;
  while (state.liveBatches.size < count && Date.now() < deadline) {
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  return state.liveBatches.size === count;
}

function applyLiveEntries(updates) {
  if (!state.scanning) return;
  for (const update of updates) {
    if (update.type === "issue") {
      const item = state.nodes.get(update.path)?.node;
      if (item) { item.issue = update.issue; item.skipped = update.skipped; }
      continue;
    }
    const node = update.node;
    if (update.root) {
      if (state.rootPath !== node.path) {
        state.report.roots = [node];
        state.nodes.clear();
        state.rootPath = node.path;
        state.currentPath = node.path;
      } else {
        state.report.roots = [node];
      }
      state.nodes.set(node.path, { node, parentPath: null });
      continue;
    }
    const parent = state.nodes.get(update.parent)?.node;
    if (!parent || state.nodes.has(node.path)) continue;
    parent.children.push(node);
    state.nodes.set(node.path, { node, parentPath: update.parent });
    let path = update.parent;
    while (path) {
      const item = state.nodes.get(path);
      if (!item) break;
      item.node.size += node.size;
      item.node.apparent_size += node.apparent_size;
      item.node.files += node.files;
      item.node.dirs += node.kind === "directory" ? 1 : 0;
      path = item.parentPath;
    }
  }
  const root = state.nodes.get(state.rootPath)?.node;
  if (root) Object.assign(state.report.totals, { size: root.size, files: root.files, dirs: root.dirs });
  if (!state.liveRenderTimer) state.liveRenderTimer = setTimeout(() => {
    state.liveRenderTimer = null;
    if (!state.scanning) return;
    const scrollTop = $("file-list").scrollTop;
    renderBrowser();
    $("file-list").scrollTop = scrollTop;
  }, 250);
}

function receiveLiveBatch(payload) {
  if (!state.scanning || payload.scanId !== String(state.scanGeneration) || !Number.isInteger(payload.sequence) || payload.sequence < state.liveNext) return;
  state.livePending.set(payload.sequence, payload.updates || []);
  while (state.livePending.has(state.liveNext)) {
    applyLiveEntries(state.livePending.get(state.liveNext));
    state.livePending.delete(state.liveNext);
    state.liveBatches.add(state.liveNext++);
  }
}

function setReport(report) {
  state.report = report;
  $("scan-stopped").classList.toggle("hidden", !report.cancelled);
  state.nodes.clear();
  state.marked.clear();
  state.selectedPath = null;
  state.query = "";
  state.hoverPath = null;
  $("search-input").value = "";
  for (const root of report.roots) indexNodes(root, null);
  state.rootPath = report.roots.length ? report.roots[0].path : null;
  state.currentPath = state.rootPath;
  resetZoom();
  renderBrowser();
}

function indexNodes(node, parentPath) {
  state.nodes.set(node.path, { node, parentPath });
  for (const child of node.children || []) indexNodes(child, node.path);
}

/* -------------------------------------------------------------- browsing */

function currentNode() {
  return state.nodes.get(state.currentPath)?.node || null;
}

function parentPathOf(path) {
  return state.nodes.get(path)?.parentPath || null;
}

function matchesName(node) {
  if (!state.query) return true;
  const haystack = state.caseSensitive ? node.name : node.name.toLowerCase();
  const needle = state.caseSensitive ? state.query : state.query.toLowerCase();
  return haystack.includes(needle);
}

function passesFilters(node) {
  const filters = state.filters;
  if (filters.kind !== "all" && node.kind !== filters.kind) return false;
  if (node.size < Number(filters.minSize)) return false;
  if (filters.ext.trim()) {
    const wanted = filters.ext
      .split(/[,\s]+/)
      .map((value) => value.replace(/^\./, "").toLowerCase())
      .filter(Boolean);
    if (wanted.length && !wanted.includes(extension(node.name))) return false;
  }
  if (filters.hidden === "hide" && node.hidden) return false;
  if (filters.hidden === "only" && !node.hidden) return false;
  if (filters.symlink === "hide" && node.symlink) return false;
  if (filters.symlink === "only" && !node.symlink) return false;
  return true;
}

function sortNodes(nodes) {
  const compare = {
    size: (a, b) => a.size - b.size,
    name: (a, b) => a.name.localeCompare(b.name),
    modified: (a, b) => (a.modified_unix || 0) - (b.modified_unix || 0),
    files: (a, b) => (a.files || 0) - (b.files || 0),
    depth: (a, b) => (a.depth || 0) - (b.depth || 0),
  }[state.sortKey] || ((a, b) => a.size - b.size);

  nodes.sort((a, b) => {
    const primary = compare(a, b);
    const tie = primary === 0 ? a.name.localeCompare(b.name) : primary;
    return state.sortOrder === "asc" ? tie : -tie;
  });
}

function visibleEntries() {
  const current = currentNode();
  if (!current) return [];

  let nodes;
  if (state.query && state.globalSearch) {
    nodes = [];
    for (const { node, parentPath } of state.nodes.values()) {
      if (!parentPath) continue; // skip the scan root itself
      if (!matchesName(node)) continue;
      nodes.push(node);
    }
  } else {
    nodes = (current.children || [])
      .map((child) => state.nodes.get(child.path)?.node)
      .filter(Boolean)
      .filter(matchesName);
  }
  nodes = nodes.filter(passesFilters);
  sortNodes(nodes);
  return nodes;
}

function renderBrowser() {
  if (!state.report || !state.currentPath) return;
  renderBreadcrumb();
  const current = currentNode();
  const allEntries = visibleEntries();
  const entries = state.scanning ? allEntries.slice(0, state.liveLimit) : allEntries;
  $("btn-live-more").classList.toggle("hidden", !state.scanning || entries.length >= allEntries.length);
  state.entries = entries;
  if (state.selectedPath && !state.nodes.has(state.selectedPath)) state.selectedPath = null;

  $("center-title").textContent = state.query && state.globalSearch
    ? t("browser.search_title", { count: entries.length })
    : t("browser.entries_title", { path: state.currentPath, count: entries.length });
  $("list-title").textContent = state.query && state.globalSearch
    ? t("browser.search_results")
    : directoryName(current) || t("browser.contents");
  $("list-count").textContent = `${entries.length} / ${allEntries.length}`;

  renderFolderStrip(entries);
  renderList(entries);
  renderDetails();
  renderMarkBar();
  drawView();
}

function renderBreadcrumb() {
  const container = $("breadcrumb");
  container.replaceChildren();
  if (!state.rootPath || !state.currentPath) return;

  const parts = [{ label: baseName(state.rootPath) || state.rootPath, path: state.rootPath }];
  const separator = state.rootPath.includes("\\") ? "\\" : "/";
  const relative = state.currentPath
    .slice(state.rootPath.length)
    .split(/[\\/]/)
    .filter(Boolean);
  let accumulated = state.rootPath.replace(/[\\/]$/, "");
  for (const segment of relative) {
    accumulated += separator + segment;
    parts.push({ label: segment, path: accumulated });
  }

  parts.forEach((part, index) => {
    if (index > 0) {
      const separatorElement = document.createElement("span");
      separatorElement.className = "sep";
      separatorElement.textContent = "›";
      container.append(separatorElement);
    }
    const button = document.createElement("button");
    button.textContent = part.label;
    button.title = part.path;
    button.addEventListener("click", () => navigateTo(part.path, null));
    container.append(button);
  });
}

/** An entry path that exists in the visible list for the current selection. */
function selectedListPath(entries = state.entries) {
  if (!state.selectedPath) return null;
  if (entries.some((node) => node.path === state.selectedPath)) return state.selectedPath;
  let parent = parentPathOf(state.selectedPath);
  while (parent) {
    if (entries.some((node) => node.path === parent)) return parent;
    parent = parentPathOf(parent);
  }
  return null;
}

function hashString(value) {
  let hash = 0;
  for (let index = 0; index < value.length; index += 1) {
    hash = (hash * 31 + value.charCodeAt(index)) >>> 0;
  }
  return hash;
}

function fileGlyph(node) {
  if (node.kind === "directory") return "▸";
  if (node.symlink) return "⤷";
  const ext = extension(node.name);
  if (["png", "jpg", "jpeg", "gif", "webp", "svg", "heic", "avif"].includes(ext)) return "◧";
  if (["mp4", "mov", "mkv", "webm", "avi"].includes(ext)) return "▶";
  if (["mp3", "wav", "flac", "aac", "m4a"].includes(ext)) return "♪";
  if (["zip", "tar", "gz", "bz2", "7z", "rar", "dmg", "iso"].includes(ext)) return "▣";
  if (["rs", "js", "ts", "tsx", "jsx", "py", "go", "java", "c", "cpp", "h", "css", "html", "json"].includes(ext)) {
    return "⌘";
  }
  if (["md", "txt", "pdf", "doc", "docx", "rtf"].includes(ext)) return "▤";
  return "·";
}

function shortDate(unix) {
  if (!unix) return "—";
  return new Date(unix * 1000).toLocaleDateString(currentLang === "ru" ? "ru-RU" : "en-US", {
    month: "short",
    day: "numeric",
  });
}

function cardTone(node) {
  const key = node.kind === "directory" ? "dir:" + node.name : "ext:" + extension(node.name);
  return `tone-${(hashString(key) % 6) + 1}`;
}

function createCard(node, selectedRow) {
  const card = document.createElement("article");
  card.className = `card ${node.kind === "directory" ? "folder" : "file"} ${cardTone(node)}`;
  card.dataset.path = node.path;
  card.setAttribute("role", "option");
  card.setAttribute("aria-selected", String(node.path === selectedRow));
  card.title = `${node.name}\n${node.path}`;
  if (node.path === selectedRow) card.classList.add("selected");
  if (state.marked.has(node.path)) card.classList.add("marked");

  const top = document.createElement("div");
  top.className = "card-top";
  const icon = document.createElement("span");
  icon.className = "card-icon";
  icon.textContent = fileGlyph(node);
  icon.setAttribute("aria-hidden", "true");

  const mark = document.createElement("button");
  mark.type = "button";
  mark.className = "card-mark";
  mark.title = t("mark.tooltip");
  mark.setAttribute("aria-label", t("mark.tooltip"));
  mark.textContent = state.marked.has(node.path) ? "●" : "○";
  mark.addEventListener("click", (event) => {
    event.stopPropagation();
    toggleMark(node.path);
  });
  top.append(icon, mark);

  const name = document.createElement("span");
  name.className = "card-name";
  name.textContent = node.name;

  const meta = document.createElement("div");
  meta.className = "card-meta";
  const size = document.createElement("span");
  size.className = "card-size";
  size.textContent = human(node.size);
  const date = document.createElement("span");
  date.className = "card-date";
  date.textContent = shortDate(node.modified_unix);
  meta.append(size, date);

  card.append(top, name, meta);
  card.addEventListener("click", () => selectNode(node.path, false));
  card.addEventListener("dblclick", () => openNode(node));
  return card;
}

function appendGridBatch(selectedRow = selectedListPath()) {
  if (!gridSentinel) return;
  const next = Math.min(gridEntries.length, gridRendered + GRID_BATCH);
  const fragment = document.createDocumentFragment();
  for (let index = gridRendered; index < next; index += 1) {
    fragment.append(createCard(gridEntries[index], selectedRow));
  }
  gridSentinel.before(fragment);
  gridRendered = next;

  if (gridRendered >= gridEntries.length) {
    if (gridObserver) {
      gridObserver.disconnect();
      gridObserver = null;
    }
    gridSentinel.remove();
    gridSentinel = null;
    return;
  }
  observeGridSentinel();
}

function observeGridSentinel() {
  if (gridObserver || !gridSentinel || !("IntersectionObserver" in window)) return;
  gridObserver = new IntersectionObserver(
    (records) => {
      if (records.some((record) => record.isIntersecting)) appendGridBatch();
    },
    { root: $("file-list"), rootMargin: "420px" },
  );
  gridObserver.observe(gridSentinel);
}

function renderRows(entries, selectedRow) {
  const container = $("file-list");
  for (const node of entries) {
    const row = document.createElement("div");
    row.className = "row";
    row.setAttribute("role", "option");
    row.dataset.path = node.path;
    if (node.path === selectedRow) row.classList.add("selected");
    if (state.marked.has(node.path)) row.classList.add("marked");

    const icon = document.createElement("span");
    icon.className = "icon";
    icon.textContent = state.marked.has(node.path)
      ? "●"
      : node.kind === "directory"
        ? "▸"
        : node.symlink
          ? "⤷"
          : "·";
    icon.title = t("mark.tooltip");
    icon.addEventListener("click", (event) => {
      event.stopPropagation();
      toggleMark(node.path);
    });

    const name = document.createElement("span");
    name.className = "name";
    name.textContent = node.name;
    if (state.query && state.globalSearch) {
      const sub = document.createElement("span");
      sub.className = "sub";
      sub.textContent = node.path;
      name.append(sub);
    }

    const size = document.createElement("span");
    size.className = "size";
    size.textContent = human(node.size);

    row.append(icon, name, size);
    row.addEventListener("click", () => selectNode(node.path, false));
    row.addEventListener("dblclick", () => openNode(node));
    container.append(row);
  }
}

function renderFolderStrip(entries) {
  const strip = $("folder-strip");
  const head = document.querySelector(".folder-strip-head");
  strip.replaceChildren();
  const folders = entries.filter((node) => node.kind === "directory");
  if (head) head.classList.toggle("hidden", folders.length === 0);
  $("folder-count").textContent = folders.length
    ? t("browser.items", { count: folders.length })
    : "";
  for (const folder of folders.slice(0, 8)) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "folder-pill";
    button.title = folder.path;
    if (state.marked.has(folder.path)) button.classList.add("marked");
    const name = document.createElement("span");
    name.className = "pill-name";
    name.textContent = folder.name;
    const count = document.createElement("span");
    count.className = "pill-count";
    count.textContent = String((folder.children || []).length);
    button.append(name, count);
    button.addEventListener("click", () => navigateTo(folder.path, null));
    strip.append(button);
  }
}

function renderList(entries) {
  const container = $("file-list");
  const scroll = container.scrollTop;
  if (gridObserver) {
    gridObserver.disconnect();
    gridObserver = null;
  }
  gridSentinel = null;
  gridEntries = [];
  gridRendered = 0;
  container.classList.toggle("grid", state.layout === "grid");
  container.replaceChildren();
  const selectedRow = selectedListPath(entries);

  if (!entries.length) {
    const empty = document.createElement("p");
    empty.className = "muted tiny";
    empty.style.padding = "14px";
    empty.textContent = t("browser.empty_list");
    container.append(empty);
    return;
  }

  if (state.layout === "grid") {
    gridEntries = entries.slice();
    gridSentinel = document.createElement("div");
    gridSentinel.className = "grid-sentinel";
    container.append(gridSentinel);
    if ("IntersectionObserver" in window) {
      appendGridBatch(selectedRow);
    } else {
      while (gridSentinel) appendGridBatch(selectedRow);
    }
  } else {
    renderRows(entries, selectedRow);
  }

  if (state.layout === "grid" && selectedRow) {
    ensureGridRendered(entries.findIndex((node) => node.path === selectedRow));
  }
  const selected = container.querySelector(".row.selected, .card.selected");
  if (selected) selected.scrollIntoView({ block: "nearest" });
  container.scrollTop = scroll;
}

function ensureGridRendered(index) {
  if (state.layout !== "grid" || index < 0) return;
  let guard = 0;
  while (gridSentinel && gridRendered <= index && guard < 100) {
    appendGridBatch();
    guard += 1;
  }
}

function updateListDecorations() {
  const selectedRow = selectedListPath();
  for (const item of $("file-list").querySelectorAll(".row, .card")) {
    item.classList.toggle("selected", item.dataset.path === selectedRow);
    item.classList.toggle("marked", state.marked.has(item.dataset.path));
    if (item.classList.contains("card")) {
      item.setAttribute("aria-selected", String(item.dataset.path === selectedRow));
      const mark = item.querySelector(".card-mark");
      if (mark) mark.textContent = state.marked.has(item.dataset.path) ? "●" : "○";
    }
  }
}

function selectNode(path, scroll = true) {
  state.selectedPath = path;
  const selectedRow = selectedListPath();
  if (state.layout === "grid" && selectedRow) {
    ensureGridRendered(state.entries.findIndex((node) => node.path === selectedRow));
  }
  for (const item of $("file-list").querySelectorAll(".row, .card")) {
    item.classList.toggle("selected", item.dataset.path === selectedRow);
  }
  if (scroll && selectedRow) {
    const row = $("file-list").querySelector(
      `.row[data-path="${cssEscape(selectedRow)}"], .card[data-path="${cssEscape(selectedRow)}"]`,
    );
    if (row) row.scrollIntoView({ block: "nearest" });
  }
  renderDetails();
  drawView();
}

function cssEscape(value) {
  return window.CSS && CSS.escape ? CSS.escape(value) : String(value).replace(/"/g, '\\"');
}

function navigateTo(path, selectPath) {
  if (!state.nodes.has(path)) return;
  state.hoverPath = null;
  state.currentPath = path;
  if (state.scanning) invoke("prioritize_scan", { path }).catch(() => {});
  state.liveLimit = 30;
  state.selectedPath = selectPath || null;
  resetZoom();
  renderBrowser();
}

function openNode(node) {
  if (!node || node.kind !== "directory") {
    toast(t("toast.only_dirs"), "");
    return;
  }
  navigateTo(node.path, null);
}

function goUp() {
  const parent = parentPathOf(state.currentPath);
  if (!parent) {
    toast(t("toast.at_root"), "");
    return;
  }
  const previous = state.currentPath;
  navigateTo(parent, previous);
}

function resetZoom() {
  state.zoom = { scale: 1, x: 0, y: 0 };
}

/* ----------------------------------------------------------------- details */

function selectedOrCurrent() {
  return state.nodes.get(state.selectedPath)?.node || currentNode();
}

function renderDetails() {
  const node = selectedOrCurrent();
  if (!node) return;
  $("detail-name").textContent = node.depth === 0 ? node.path : node.name;
  $("detail-kind").textContent =
    t(`kind.${node.kind}`) + (node.skipped ? t("details.skipped_suffix") : "");
  $("detail-path").textContent = node.path;

  const rows = [
    [t("details.size_on_disk"), human(node.size)],
    [t("details.apparent_size"), human(node.apparent_size)],
    [t("details.files"), (node.files || 0).toLocaleString()],
    [t("details.directories"), (node.dirs || 0).toLocaleString()],
    [t("details.depth"), String(node.depth)],
    [t("details.modified"), formatDate(node.modified_unix)],
    [t("details.hidden"), t(node.hidden ? "details.yes" : "details.no")],
    [t("details.symlink"), t(node.symlink ? "details.yes" : "details.no")],
    [
      t("details.hard_link_duplicate"),
      t(node.hard_link_duplicate ? "details.yes" : "details.no"),
    ],
    [t("details.skipped"), t(node.skipped ? "details.yes" : "details.no")],
  ];
  if (node.issue) rows.push([t("details.issue"), `${node.issue.kind}: ${node.issue.message}`]);

  const meta = $("detail-meta");
  meta.replaceChildren();
  for (const [label, value] of rows) {
    const dt = document.createElement("dt");
    dt.textContent = label;
    const dd = document.createElement("dd");
    dd.textContent = value;
    meta.append(dt, dd);
  }

  const issues = $("detail-issues");
  if (node.issue) {
    issues.textContent = `${node.issue.kind}: ${node.issue.message}`;
    issues.classList.remove("hidden");
  } else {
    issues.classList.add("hidden");
  }

  $("btn-mark").textContent = t(state.marked.has(node.path) ? "details.unmark" : "details.mark");
  $("btn-open").disabled = node.kind !== "directory";

  const totals = state.report.totals;
  $("totals-line").textContent = t("details.totals", {
    size: human(totals.size),
    files: totals.files.toLocaleString(),
    dirs: totals.dirs.toLocaleString(),
    issues: totals.issues.toLocaleString(),
  });
}

function toggleMark(path) {
  if (!path) return;
  if (state.marked.has(path)) state.marked.delete(path);
  else state.marked.add(path);
  updateListDecorations();
  renderMarkBar();
  renderDetails();
  drawView();
}

function markedSize() {
  let total = 0;
  for (const path of state.marked) total += state.nodes.get(path)?.node.size || 0;
  return total;
}

function renderMarkBar() {
  $("mark-count").textContent = state.marked.size;
  $("mark-size").textContent = human(markedSize());
  $("btn-clear-marks").disabled = state.marked.size === 0;
  const badge = $("list-marked");
  if (badge) {
    badge.textContent = state.marked.size ? `● ${state.marked.size}` : "";
    badge.classList.toggle("hidden", state.marked.size === 0);
  }
}

function deleteTargets() {
  if (state.marked.size) return [...state.marked];
  const node = selectedOrCurrent();
  return node ? [node.path] : [];
}

/* ----------------------------------------------------------------- treemap */

function partition(items, x, y, width, height, out) {
  if (!items.length || width <= 0 || height <= 0) return;
  if (items.length === 1) {
    out.push({ ...items[0], x, y, w: width, h: height });
    return;
  }
  const total = items.reduce((sum, item) => sum + item.size, 0);
  if (total <= 0) return;

  let accumulated = 0;
  let split = 1;
  for (let i = 0; i < items.length - 1; i += 1) {
    accumulated += items[i].size;
    split = i + 1;
    if (accumulated >= total / 2) break;
  }
  const first = items.slice(0, split);
  const second = items.slice(split);
  if (!second.length) {
    out.push({ ...items[0], x, y, w: width, h: height });
    return;
  }
  const firstTotal = first.reduce((sum, item) => sum + item.size, 0);
  const ratio = Math.min(0.98, Math.max(0.02, firstTotal / total));

  if (width >= height) {
    partition(first, x, y, width * ratio, height, out);
    partition(second, x + width * ratio, y, width * (1 - ratio), height, out);
  } else {
    partition(first, x, y, width, height * ratio, out);
    partition(second, x, y + height * ratio, width, height * (1 - ratio), out);
  }
}

function resetCanvasSize() {
  const canvas = $("treemap");
  const wrap = $("canvas-wrap");
  const ratio = window.devicePixelRatio || 1;
  const width = Math.max(1, wrap.clientWidth);
  const height = Math.max(1, wrap.clientHeight);
  canvas.width = Math.floor(width * ratio);
  canvas.height = Math.floor(height * ratio);
  canvas.style.width = `${width}px`;
  canvas.style.height = `${height}px`;
  return { canvas, width, height, ratio };
}

function roundRectPath(context, x, y, width, height, radius) {
  const r = Math.max(0, Math.min(radius, width / 2, height / 2));
  context.beginPath();
  context.moveTo(x + r, y);
  context.arcTo(x + width, y, x + width, y + height, r);
  context.arcTo(x + width, y + height, x, y + height, r);
  context.arcTo(x, y + height, x, y, r);
  context.arcTo(x, y, x + width, y, r);
  context.closePath();
}

function drawTreemap() {
  if (!state.report) return;
  const { canvas, width, height, ratio } = resetCanvasSize();
  const context = canvas.getContext("2d");
  context.setTransform(ratio, 0, 0, ratio, 0, 0);
  context.clearRect(0, 0, width, height);

  const entries = state.entries
    .filter((node) => node.size > 0)
    .sort((a, b) => b.size - a.size);

  state.rects = [];
  partition(entries, 0, 0, width, height, state.rects);
  $("empty-map").textContent = t("browser.empty_map");
  $("empty-map").classList.toggle("hidden", entries.length > 0);

  context.save();
  context.translate(state.zoom.x, state.zoom.y);
  context.scale(state.zoom.scale, state.zoom.scale);

  const surface = token("--tile-surface", token("--panel-2", "#0d1830"));
  const highlight = token("--border-highlight", "rgba(255,255,255,0.12)");
  const selectedColor = token("--chart-selected");
  const markedColor = token("--chart-marked");
  const labelColor = token("--text");
  const muted = token("--muted");
  const sans = token("--sans", "sans-serif");
  const mono = token("--mono", "monospace");
  const selectedInView = state.rects.some((rect) => rect.path === state.selectedPath);
  const tint = document.documentElement.dataset.theme === "light" ? 0.24 : 0.34;
  const gap = 3;

  for (const rect of state.rects) {
    if (rect.w <= 0 || rect.h <= 0) continue;
    const color = colorFor(rect);
    const inset = Math.min(gap, rect.w * 0.18, rect.h * 0.18);
    const x = rect.x + inset / 2;
    const y = rect.y + inset / 2;
    const w = Math.max(1, rect.w - inset);
    const h = Math.max(1, rect.h - inset);
    const radius = Math.min(11, w / 4, h / 4);
    const selected = rect.path === state.selectedPath;
    const marked = state.marked.has(rect.path);
    const hovered = rect.path === state.hoverPath;
    const dimmed = selectedInView && !selected && !marked ? 0.72 : 1;

    context.save();
    context.globalAlpha = dimmed;
    context.fillStyle = surface;
    roundRectPath(context, x, y, w, h, radius);
    context.fill();
    context.globalAlpha = (selected ? tint + 0.06 : hovered ? tint + 0.08 : tint) * dimmed;
    context.fillStyle = color;
    context.fill();
    context.globalAlpha = dimmed;
    context.strokeStyle = color;
    context.lineWidth = hovered ? 1.6 : 1;
    context.stroke();
    // Glass highlight along the top edge.
    context.globalAlpha = 0.55;
    context.strokeStyle = highlight;
    context.beginPath();
    context.moveTo(x + radius, y + 1);
    context.lineTo(x + w - radius, y + 1);
    context.stroke();
    context.restore();

    if (marked) {
      context.save();
      context.fillStyle = markedColor;
      context.beginPath();
      context.arc(x + w - 8, y + 8, 3.2, 0, Math.PI * 2);
      context.fill();
      context.restore();
    }

    if (selected || hovered) {
      context.save();
      context.shadowColor = color;
      context.shadowBlur = selected ? 18 : 12;
      context.strokeStyle = selected ? selectedColor : color;
      context.lineWidth = selected ? 2.4 : 1.5;
      roundRectPath(context, x + 1, y + 1, w - 2, h - 2, Math.max(0, radius - 1));
      context.stroke();
      context.restore();
    }

    if (w > 76 && h > 34) {
      context.save();
      const name = rect.name || baseName(rect.path);
      context.font = `600 12px ${sans}`;
      const maxText = Math.max(28, w - 26);
      const shown = truncate(context, name, maxText);
      const nameWidth = context.measureText(shown).width;
      context.font = `10px ${mono}`;
      const sizeText = human(rect.size);
      const sizeWidth = context.measureText(sizeText).width;
      const pillWidth = Math.min(w - 12, Math.max(nameWidth, sizeWidth) + 16);
      const pillHeight = h > 52 ? 38 : 24;
      const px = Math.min(x + 6, x + w - pillWidth - 6);
      const py = Math.min(y + 6, y + h - pillHeight - 6);
      context.globalAlpha = 0.7;
      context.fillStyle = token("--surface-inset", "rgba(4,10,22,0.55)");
      roundRectPath(context, px, py, pillWidth, pillHeight, 8);
      context.fill();
      context.globalAlpha = 1;
      context.textBaseline = "middle";
      context.fillStyle = labelColor;
      context.font = `600 12px ${sans}`;
      context.fillText(truncate(context, name, pillWidth - 14), px + 8, py + (h > 52 ? 13 : 12));
      if (h > 52) {
        context.fillStyle = muted;
        context.font = `10px ${mono}`;
        context.fillText(human(rect.size), px + 8, py + 27);
      }
      context.restore();
    }
  }

  context.restore();
}

/* ------------------------------------------------------------- folder tiles */

function miniTone(index) {
  return `mini-tone-${(index % 6) + 1}`;
}

function renderTileBoard() {
  const board = $("tile-board");
  const scroll = board.scrollTop;
  board.replaceChildren();
  $("empty-map").classList.add("hidden");
  const entries = state.entries.filter((node) => node.size > 0);
  if (!entries.length) {
    const empty = document.createElement("p");
    empty.className = "muted tiny tile-empty";
    empty.textContent = t("browser.empty_list");
    board.append(empty);
    board.scrollTop = scroll;
    return;
  }

  const selectedRow = selectedListPath();
  entries.forEach((node) => {
    const card = document.createElement("article");
    card.className = `card tile-card ${node.kind === "directory" ? "folder" : "file"} ${cardTone(node)}`;
    card.dataset.path = node.path;
    card.setAttribute("role", "option");
    card.setAttribute("aria-selected", String(node.path === selectedRow));
    card.title = `${node.name}\n${node.path}`;
    if (node.path === selectedRow) card.classList.add("selected");
    if (state.marked.has(node.path)) card.classList.add("marked");

    const top = document.createElement("div");
    top.className = "card-top";
    const icon = document.createElement("span");
    icon.className = "card-icon";
    icon.textContent = fileGlyph(node);
    const mark = document.createElement("button");
    mark.type = "button";
    mark.className = "card-mark";
    mark.textContent = state.marked.has(node.path) ? "●" : "○";
    mark.title = t("mark.tooltip");
    mark.setAttribute("aria-label", t("mark.tooltip"));
    mark.addEventListener("click", (event) => {
      event.stopPropagation();
      toggleMark(node.path);
    });
    top.append(icon, mark);

    const name = document.createElement("div");
    name.className = "card-name";
    name.textContent = node.name;

    const preview = document.createElement("div");
    preview.className = "tile-preview";
    if (node.kind === "directory") {
      const children = (node.children || [])
        .filter((child) => child.size > 0)
        .slice()
        .sort((a, b) => b.size - a.size)
        .slice(0, 6);
      if (children.length) {
        children.forEach((child, index) => {
          const segment = document.createElement("span");
          segment.className = miniTone(index);
          segment.style.flexGrow = String(Math.max(1, child.size));
          segment.title = `${child.name} · ${human(child.size)}`;
          preview.append(segment);
        });
      } else {
        const segment = document.createElement("span");
        segment.className = "mini-tone-2";
        segment.style.flexGrow = "1";
        preview.append(segment);
      }
    } else {
      const segment = document.createElement("span");
      segment.className = miniTone(hashString(extension(node.name)));
      segment.style.flexGrow = "1";
      preview.append(segment);
    }

    const stats = document.createElement("div");
    stats.className = "tile-stats";
    const size = document.createElement("strong");
    size.textContent = human(node.size);
    const files = document.createElement("span");
    files.textContent = t("browser.files_count", { count: (node.files || 0).toLocaleString() });
    const date = document.createElement("span");
    date.className = "tile-date";
    date.textContent = shortDate(node.modified_unix);
    stats.append(size, files, date);

    card.append(top, name, preview, stats);
    card.addEventListener("click", () => selectNode(node.path, false));
    card.addEventListener("dblclick", () => openNode(node));
    board.append(card);
  });
  board.scrollTop = scroll;
}

/* ------------------------------------------------------------ radial views */

function drawView() {
  if (!state.report) return;
  const folders = state.view === "folders";
  $("tile-board").classList.toggle("hidden", !folders);
  $("treemap").classList.toggle("hidden", folders);
  $("btn-zoom-reset").classList.toggle("hidden", state.view !== "mosaic");
  $("tooltip").classList.add("hidden");
  if (folders) {
    renderTileBoard();
    return;
  }
  if (state.view === "radial") drawRadial();
  else if (state.view === "dots") drawDots();
  else drawTreemap();
}

function radialEntries() {
  const entries = state.entries
    .filter((node) => node.size > 0)
    .slice()
    .sort((a, b) => b.size - a.size);
  if (state.query && state.globalSearch) return entries;
  return entries.map((node) => radialEntry(node, 0));
}

function radialEntry(node, depth) {
  const children =
    depth < 2 && Array.isArray(node.children)
      ? node.children
          .filter((child) => child.size > 0 && passesFilters(child) && matchesName(child))
          .sort((a, b) => b.size - a.size)
          .slice(0, 28)
          .map((child) => radialEntry(child, depth + 1))
      : [];
  return {
    path: node.path,
    name: node.name,
    size: node.size,
    files: node.files || 0,
    kind: node.kind,
    children,
  };
}

function wedgePath(context, sector, layout) {
  context.beginPath();
  context.arc(layout.cx, layout.cy, sector.r1, sector.a0, sector.a1, false);
  context.arc(layout.cx, layout.cy, sector.r0, sector.a1, sector.a0, true);
  context.closePath();
}

function drawRadialGrid(context, layout, width) {
  const grid = token("--radial-grid", "transparent");
  const guide = token("--radial-guide", "transparent");
  context.save();
  context.strokeStyle = grid;
  context.lineWidth = 1;
  for (let ring = 1; ring <= layout.ringCount; ring += 1) {
    const radius = layout.innerRadius + layout.ringStep * ring;
    context.beginPath();
    context.arc(layout.cx, layout.cy, radius, 0, Math.PI * 2);
    context.stroke();
  }
  context.strokeStyle = guide;
  const spokes = width < 520 ? 12 : 24;
  for (let index = 0; index < spokes; index += 1) {
    const angle = layout.startAngle + (index / spokes) * Math.PI * 2;
    context.beginPath();
    context.moveTo(
      layout.cx + Math.cos(angle) * layout.innerRadius,
      layout.cy + Math.sin(angle) * layout.innerRadius,
    );
    context.lineTo(
      layout.cx + Math.cos(angle) * layout.maxRadius,
      layout.cy + Math.sin(angle) * layout.maxRadius,
    );
    context.stroke();
  }
  context.restore();
}

function drawRadialCenter(context, layout) {
  const current = currentNode();
  const centerName = directoryName(current) || t("view.center");
  const centerFill = token("--radial-center", "transparent");
  const centerRing = token("--radial-center-ring", "transparent");
  const label = token("--radial-label");
  const muted = token("--radial-muted");
  const sans = token("--sans", "sans-serif");
  const mono = token("--mono", "monospace");

  context.save();
  context.beginPath();
  context.arc(layout.cx, layout.cy, layout.innerRadius * 0.94, 0, Math.PI * 2);
  context.fillStyle = centerFill;
  context.fill();
  context.strokeStyle = centerRing;
  context.lineWidth = 1.5;
  context.stroke();
  context.textAlign = "center";
  context.textBaseline = "middle";
  context.fillStyle = label;
  context.font = `600 13px ${sans}`;
  context.fillText(truncate(context, centerName, layout.innerRadius * 1.45), layout.cx, layout.cy - 5);
  context.fillStyle = muted;
  context.font = `11px ${mono}`;
  context.fillText(human(layout.total), layout.cx, layout.cy + 13);
  context.restore();
}

function drawSectorLabels(context, layout) {
  const label = token("--radial-label");
  const muted = token("--radial-muted");
  const sans = token("--sans", "sans-serif");
  const mono = token("--mono", "monospace");
  const candidates = layout.sectors
    .filter((sector) => sector.depth === 0 && sector.path && sector.a1 - sector.a0 > 0.22)
    .sort((a, b) => b.size - a.size)
    .slice(0, 7);

  for (const sector of candidates) {
    const mid = (sector.a0 + sector.a1) / 2;
    const radius = (sector.r0 + sector.r1) * 0.62;
    const maxWidth = Math.max(40, (sector.a1 - sector.a0) * radius * 0.88);
    context.save();
    context.translate(layout.cx, layout.cy);
    context.rotate(mid);
    let x = radius;
    if (mid > Math.PI / 2 || mid < -Math.PI / 2) {
      context.rotate(Math.PI);
      x = -radius;
    }
    context.textAlign = "center";
    context.textBaseline = "middle";
    context.fillStyle = label;
    context.font = `600 12px ${sans}`;
    context.fillText(truncate(context, sector.name, maxWidth), x, -7);
    context.fillStyle = muted;
    context.font = `10px ${mono}`;
    context.fillText(human(sector.size), x, 8);
    context.restore();
  }
}

function drawRadial() {
  const { canvas, width, height, ratio } = resetCanvasSize();
  const context = canvas.getContext("2d");
  context.setTransform(ratio, 0, 0, ratio, 0, 0);
  context.clearRect(0, 0, width, height);

  const entries = radialEntries();
  $("empty-map").textContent = t("view.empty");
  $("empty-map").classList.toggle("hidden", entries.length > 0);
  if (!entries.length) {
    state.radial = null;
    return;
  }

  const layout = window.DiskravelRadial.layoutSunburst(entries, {
    width,
    height,
    rings: 4,
    minAngle: 0.012,
    maxSectors: 650,
    maxChildren: 40,
    otherLabel: t("view.other"),
  });
  state.radial = layout;
  drawRadialGrid(context, layout, width);

  const selectedColor = token("--chart-selected");
  const markedColor = token("--chart-marked");
  for (const sector of layout.sectors) {
    const color = colorFor(sector);
    wedgePath(context, sector, layout);
    context.globalAlpha = Math.max(0.55, 0.95 - sector.depth * 0.12);
    context.fillStyle = color;
    context.fill();
    context.globalAlpha = 1;
    if (sector.path && sector.path === state.selectedPath) {
      context.strokeStyle = selectedColor;
      context.lineWidth = 2.5;
      context.stroke();
    } else if (sector.path && state.marked.has(sector.path)) {
      context.strokeStyle = markedColor;
      context.lineWidth = 2;
      context.stroke();
    }
  }

  drawSectorLabels(context, layout);
  drawRadialCenter(context, layout);

  if (layout.aggregatedCount > 0) {
    context.save();
    context.fillStyle = token("--radial-muted");
    context.font = `10px ${token("--mono", "monospace")}`;
    context.textAlign = "left";
    context.textBaseline = "bottom";
    context.fillText(
      t("view.aggregated", { count: layout.aggregatedCount }),
      14,
      height - 12,
    );
    context.restore();
  }
}

function drawDots() {
  const { canvas, width, height, ratio } = resetCanvasSize();
  const context = canvas.getContext("2d");
  context.setTransform(ratio, 0, 0, ratio, 0, 0);
  context.clearRect(0, 0, width, height);

  const entries = radialEntries().map((entry) => ({ ...entry, children: [] }));
  $("empty-map").textContent = t("view.empty");
  $("empty-map").classList.toggle("hidden", entries.length > 0);
  if (!entries.length) {
    state.dots = null;
    return;
  }

  const layout = window.DiskravelRadial.layoutDots(entries, {
    width,
    height,
    targetDots: width < 600 ? 800 : 1500,
    maxDots: 3000,
    spacing: width < 600 ? 9 : 11.5,
    dotRadius: 4.2,
  });
  state.dots = layout;

  const grid = token("--radial-grid", "transparent");
  context.save();
  context.strokeStyle = grid;
  context.lineWidth = 1;
  for (let ring = 0; ring < 7; ring += 1) {
    const radius = layout.innerRadius + ((layout.maxRadius - layout.innerRadius) / 7) * ring;
    context.beginPath();
    context.arc(layout.cx, layout.cy, radius, 0, Math.PI * 2);
    context.stroke();
  }
  context.restore();

  const selectedColor = token("--chart-selected");
  const markedColor = token("--chart-marked");
  for (const dot of layout.dots) {
    const color = colorFor(dot.entry);
    const selected = dot.entry.path === state.selectedPath;
    const marked = state.marked.has(dot.entry.path);
    context.globalAlpha = selected || marked ? 0.28 : 0.16;
    context.fillStyle = color;
    context.beginPath();
    context.arc(dot.x, dot.y, dot.radius * 2.1, 0, Math.PI * 2);
    context.fill();
    context.globalAlpha = 0.95;
    context.beginPath();
    context.arc(dot.x, dot.y, dot.radius, 0, Math.PI * 2);
    context.fill();
    context.globalAlpha = 1;
    if (selected || marked) {
      context.beginPath();
      context.arc(dot.x, dot.y, dot.radius + 2.2, 0, Math.PI * 2);
      context.strokeStyle = selected ? selectedColor : markedColor;
      context.lineWidth = 1.8;
      context.stroke();
    }
  }

  drawRadialCenter(context, layout);
}

function truncate(context, text, maxWidth) {
  if (context.measureText(text).width <= maxWidth) return text;
  let low = 0;
  let high = text.length;
  while (low < high) {
    const middle = Math.floor((low + high + 1) / 2);
    if (context.measureText(text.slice(0, middle) + "…").width <= maxWidth) low = middle;
    else high = middle - 1;
  }
  return text.slice(0, low) + "…";
}

function canvasPoint(event) {
  const rect = $("treemap").getBoundingClientRect();
  const x = event.clientX - rect.left;
  const y = event.clientY - rect.top;
  return { x, y, baseX: (x - state.zoom.x) / state.zoom.scale, baseY: (y - state.zoom.y) / state.zoom.scale };
}

function hitTest(x, y) {
  for (let i = state.rects.length - 1; i >= 0; i -= 1) {
    const rect = state.rects[i];
    if (x >= rect.x && x <= rect.x + rect.w && y >= rect.y && y <= rect.y + rect.h) return rect;
  }
  return null;
}

/** Resolve the entry under the pointer for the active chart mode. */
function hitTestPoint(point) {
  const radial = window.DiskravelRadial;
  if (state.view === "radial") {
    return state.radial && radial ? radial.sectorAt(state.radial, point.x, point.y) : null;
  }
  if (state.view === "dots") {
    if (!state.dots || !radial) return null;
    const dot = radial.dotAt(state.dots, point.x, point.y);
    return dot ? dot.entry : null;
  }
  return hitTest(point.baseX, point.baseY);
}

/* -------------------------------------------------------------- delete flow */

function deleteStats(outcome) {
  const removed = outcome.results.filter(
    (result) => result.status === "trashed" || result.status === "deleted",
  );
  return {
    count: removed.length,
    bytes: removed.reduce((sum, result) => sum + (result.size || 0), 0),
  };
}

async function openDelete(permanent) {
  if (state.scanning || !state.streamComplete) { toast(t(state.scanning ? "scan.busy" : "scan.incomplete")); return; }
  const targets = deleteTargets();
  if (!targets.length) {
    toast(t("delete.select_first"), "error");
    return;
  }
  try {
    const plan = await invoke("preview_delete", { paths: targets, permanent });
    state.plan = plan;
    state.deleteTargets = targets;
    state.deletePermanent = permanent;
    renderDeleteModal(plan, permanent);
    $("delete-modal").classList.remove("hidden");
  } catch (error) {
    toast(String(error), "error");
  }
}

function renderDeleteModal(plan, permanent) {
  $("delete-title").textContent = t(permanent ? "delete.permanent_title" : "delete.trash_title");
  $("delete-results").classList.add("hidden");
  $("delete-results").replaceChildren();

  const body = $("delete-body");
  body.replaceChildren();

  if (permanent) {
    const warning = document.createElement("div");
    warning.className = "warning-box";
    warning.textContent = t("delete.warning_permanent");
    body.append(warning);
  }

  const summary = document.createElement("div");
  summary.className = "delete-summary";
  const risks = plan.targets.map((target) => target.risk);
  const highest = ["low", "medium", "high", "critical"].filter((risk) => risks.includes(risk)).pop() || "low";
  for (const [label, value] of [
    [t("delete.total_size"), human(plan.total_size)],
    [t("delete.files_dirs"), `${plan.total_files} / ${plan.total_dirs}`],
    [t("delete.highest_risk"), t(`risk.${highest}`)],
  ]) {
    const stat = document.createElement("div");
    stat.className = "stat";
    const caption = document.createElement("span");
    caption.textContent = label;
    const strong = document.createElement("strong");
    strong.textContent = value;
    stat.append(caption, strong);
    summary.append(stat);
  }
  body.append(summary);

  const list = document.createElement("div");
  list.className = "delete-list";
  for (const target of plan.targets) {
    const item = document.createElement("div");
    item.className = "delete-item";
    if (target.blocked) item.classList.add("blocked");
    const path = document.createElement("span");
    path.textContent = target.path;
    const size = document.createElement("span");
    size.textContent = target.blocked ? t("delete.blocked") : human(target.size);
    item.append(path, size);
    list.append(item);
    if (target.blocked) {
      const reason = document.createElement("div");
      reason.className = "tiny";
      reason.style.color = "var(--danger)";
      reason.textContent = `⛔ ${target.blocked}`;
      list.append(reason);
    }
    for (const warning of target.warnings || []) {
      const note = document.createElement("div");
      note.className = "tiny muted";
      note.textContent = `⚠ ${warning}`;
      list.append(note);
    }
  }
  body.append(list);

  if (plan.requires_phrase) {
    const phrase = document.createElement("div");
    phrase.className = "phrase";
    const label = document.createElement("p");
    label.className = "tiny";
    label.textContent = t("delete.phrase_label", { phrase: plan.phrase });
    const input = document.createElement("input");
    input.id = "phrase-input";
    input.placeholder = plan.phrase;
    input.autocomplete = "off";
    phrase.append(label, input);
    body.append(phrase);
  }

  const confirm = $("btn-delete-confirm");
  confirm.disabled = plan.blocked > 0 || !plan.executable;
  confirm.textContent = t(permanent ? "delete.delete_permanent" : "delete.move_trash");
  $("btn-dry-run").disabled = false;
}

async function runDelete(dryRun) {
  const confirmation = $("phrase-input") ? $("phrase-input").value : null;
  $("btn-delete-confirm").disabled = true;
  $("btn-dry-run").disabled = true;
  try {
    const outcome = await invoke("delete", {
      paths: state.deleteTargets,
      permanent: state.deletePermanent,
      dryRun,
      confirmation,
      journal: null,
    });
    renderDeleteResults(outcome);
    if (!dryRun) {
      const stats = deleteStats(outcome);
      const failures = outcome.results.filter(
        (result) => result.status === "failed" || result.status === "blocked",
      ).length;
      if (failures) toast(t("delete.failed_targets", { count: failures }), "error");
      else toast(t("delete.removed_toast", { count: stats.count }), "success");
      await refreshAfterDelete(outcome);
    }
  } catch (error) {
    toast(String(error), "error");
    $("btn-delete-confirm").disabled = false;
    $("btn-dry-run").disabled = false;
  }
}

function renderDeleteResults(outcome) {
  const box = $("delete-results");
  box.replaceChildren();
  box.classList.remove("hidden");
  const stats = deleteStats(outcome);
  const title = document.createElement("strong");
  title.textContent = outcome.dry_run
    ? t("delete.dry_run_result", {
        count: outcome.results.length,
        size: human(outcome.total_size),
      })
    : t("delete.freed", {
        size: human(stats.bytes),
        count: stats.count,
      });
  box.append(title);
  for (const result of outcome.results) {
    const line = document.createElement("div");
    line.className = "delete-item";
    const path = document.createElement("span");
    path.textContent = result.path;
    const status = document.createElement("span");
    const statusLabel = t(`status.${result.status}`);
    status.textContent = result.message ? `${statusLabel} · ${result.message}` : statusLabel;
    line.append(path, status);
    box.append(line);
  }
  if (outcome.journal_error) {
    const error = document.createElement("p");
    error.className = "tiny";
    error.textContent = t("delete.journal_error", { error: outcome.journal_error });
    box.append(error);
  }
  $("btn-dry-run").disabled = false;
  $("btn-delete-confirm").disabled = false;
  if (!outcome.dry_run) {
    setTimeout(() => $("delete-modal").classList.add("hidden"), 1600);
  }
}

async function refreshAfterDelete(outcome) {
  const removedRoot = state.deleteTargets.includes(state.rootPath);
  if (removedRoot || !state.rootPath) {
    setTimeout(() => showScreen("start"), 1400);
    return;
  }
  setTimeout(() => startScan(state.rootPath), 700);
}

/* ------------------------------------------------------------------ export */

function download(name, content, type) {
  const blob = new Blob([content], { type });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = name;
  document.body.append(anchor);
  anchor.click();
  anchor.remove();
  setTimeout(() => URL.revokeObjectURL(url), 4000);
}

async function exportAs(format) {
  if (state.scanning) { toast(t("scan.busy")); return; }
  try {
    const content = await invoke("export_report", { format });
    const extension = { json: "json", csv: "csv", markdown: "md", html: "html" }[format] || "txt";
    const type = { json: "application/json", csv: "text/csv", markdown: "text/markdown", html: "text/html" }[format] || "text/plain";
    download(`diskravel-report.${extension}`, content, type);
    toast(t("toast.exported", { format }), "success");
  } catch (error) {
    toast(String(error), "error");
  }
}

/* --------------------------------------------------------------- navigation */

function moveSelection(delta) {
  if (!state.entries.length) return;
  const currentIndex = state.entries.findIndex((node) => node.path === state.selectedPath);
  let next = currentIndex < 0 ? (delta > 0 ? 0 : state.entries.length - 1) : currentIndex + delta;
  next = Math.max(0, Math.min(state.entries.length - 1, next));
  selectNode(state.entries[next].path, true);
}

function cycleSort() {
  const keys = ["size", "name", "modified", "files", "depth"];
  const index = keys.indexOf(state.sortKey);
  state.sortKey = keys[(index + 1) % keys.length];
  $("sort-key").value = state.sortKey;
  saveUiPreferences();
  renderBrowser();
}

function flipOrder() {
  state.sortOrder = state.sortOrder === "asc" ? "desc" : "asc";
  $("btn-order").textContent = state.sortOrder === "asc" ? "↑" : "↓";
  saveUiPreferences();
  renderBrowser();
}

/* -------------------------------------------------------------------- bind */

function bindEvents() {
  $("brand").addEventListener("click", () => showScreen("start"));
  $("btn-scan").addEventListener("click", () => startScan($("path-input").value));
  $("path-input").addEventListener("keydown", (event) => {
    if (event.key === "Enter") startScan($("path-input").value);
  });
  $("btn-cancel").addEventListener("click", async () => {
    $("btn-cancel").disabled = true;
    $("scan-title").textContent = t("scan.cancelling");
    try { await invoke("cancel_scan"); }
    catch (error) { $("btn-cancel").disabled = false; toast(String(error), "error"); }
  });
  $("btn-live-cancel").addEventListener("click", async () => {
    $("btn-live-cancel").disabled = true;
    $("live-summary").textContent = t("scan.cancelling");
    try {
      while (state.scanning && !(await invoke("cancel_scan"))) {
        await new Promise((resolve) => setTimeout(resolve, 100));
      }
    }
    catch (error) { $("btn-live-cancel").disabled = false; toast(String(error), "error"); }
  });
  $("btn-live-more").addEventListener("click", () => { state.liveLimit += 30; renderBrowser(); });
  for (const button of document.querySelectorAll("[data-theme-choice]")) {
    button.addEventListener("click", () => applyTheme(button.dataset.themeChoice));
  }
  for (const button of document.querySelectorAll("[data-lang-choice]")) {
    button.addEventListener("click", () => setLanguage(button.dataset.langChoice));
  }
  for (const button of document.querySelectorAll("[data-view-choice]")) {
    button.addEventListener("click", () => setView(button.dataset.viewChoice));
  }
  for (const button of document.querySelectorAll("[data-list-choice]")) {
    button.addEventListener("click", () => setLayout(button.dataset.listChoice));
  }
  $("btn-help").addEventListener("click", () => $("help-modal").classList.remove("hidden"));
  $("btn-help-close").addEventListener("click", () => $("help-modal").classList.add("hidden"));
  $("btn-rescan").addEventListener("click", () => {
    if (state.rootPath) startScan(state.rootPath);
    else showScreen("start");
  });

  $("search-input").addEventListener("input", (event) => {
    state.query = event.target.value.trim();
    renderBrowser();
  });
  $("search-case").addEventListener("change", (event) => {
    state.caseSensitive = event.target.checked;
    renderBrowser();
  });
  $("search-global").addEventListener("change", (event) => {
    state.globalSearch = event.target.checked;
    renderBrowser();
  });

  const filterBound = (id, key) => {
    $(id).addEventListener("input", (event) => {
      state.filters[key] = event.target.value;
      saveUiPreferences();
      renderBrowser();
    });
  };
  filterBound("filter-kind", "kind");
  filterBound("filter-size", "minSize");
  filterBound("filter-ext", "ext");
  filterBound("filter-hidden", "hidden");
  filterBound("filter-symlink", "symlink");
  $("btn-filter-reset").addEventListener("click", () => {
    state.filters = { kind: "all", minSize: 0, ext: "", hidden: "all", symlink: "all" };
    $("filter-kind").value = "all";
    $("filter-size").value = "0";
    $("filter-ext").value = "";
    $("filter-hidden").value = "all";
    $("filter-symlink").value = "all";
    saveUiPreferences();
    renderBrowser();
  });

  $("sort-key").addEventListener("change", (event) => {
    state.sortKey = event.target.value;
    saveUiPreferences();
    renderBrowser();
  });
  $("btn-order").addEventListener("click", flipOrder);
  $("btn-up").addEventListener("click", goUp);
  $("btn-zoom-reset").addEventListener("click", () => {
    resetZoom();
    drawTreemap();
  });
  $("btn-clear-marks").addEventListener("click", () => {
    state.marked.clear();
    updateListDecorations();
    renderMarkBar();
    renderDetails();
    drawView();
  });

  $("btn-trash").addEventListener("click", () => openDelete(false));
  $("btn-permanent").addEventListener("click", () => openDelete(true));
  $("btn-open").addEventListener("click", () => {
    const node = selectedOrCurrent();
    if (node) openNode(node);
  });
  $("btn-mark").addEventListener("click", () => {
    const node = selectedOrCurrent();
    if (node) toggleMark(node.path);
  });
  document.querySelectorAll("[data-export]").forEach((button) => {
    button.addEventListener("click", () => exportAs(button.dataset.export));
  });

  $("btn-delete-close").addEventListener("click", () => $("delete-modal").classList.add("hidden"));
  $("btn-delete-cancel").addEventListener("click", () => $("delete-modal").classList.add("hidden"));
  $("btn-dry-run").addEventListener("click", () => runDelete(true));
  $("btn-delete-confirm").addEventListener("click", () => runDelete(false));

  const canvas = $("treemap");
  canvas.addEventListener("mousemove", (event) => {
    if (state.dragging && state.view === "mosaic") {
      const dx = event.clientX - state.dragging.x;
      const dy = event.clientY - state.dragging.y;
      if (Math.abs(dx) + Math.abs(dy) > 3) state.dragging.moved = true;
      state.zoom.x = state.dragging.originX + dx;
      state.zoom.y = state.dragging.originY + dy;
      drawView();
      return;
    }
    const point = canvasPoint(event);
    const rect = hitTestPoint(point);
    const tooltip = $("tooltip");
    const hovered = rect?.path || null;
    if (state.view === "mosaic" && state.hoverPath !== hovered) {
      state.hoverPath = hovered;
      drawView();
    }
    if (!rect) {
      tooltip.classList.add("hidden");
      return;
    }
    tooltip.textContent = t("toast.tooltip", {
      path: rect.path || t("view.other"),
      size: human(rect.size),
      files: (rect.files || 0).toLocaleString(),
    });
    tooltip.classList.remove("hidden");
    const wrap = $("canvas-wrap");
    const x = Math.min(point.x + 14, wrap.clientWidth - tooltip.offsetWidth - 8);
    const y = Math.min(point.y + 14, wrap.clientHeight - tooltip.offsetHeight - 8);
    tooltip.style.left = `${Math.max(4, x)}px`;
    tooltip.style.top = `${Math.max(4, y)}px`;
  });

  canvas.addEventListener("mouseleave", () => {
    $("tooltip").classList.add("hidden");
    if (state.hoverPath) {
      state.hoverPath = null;
      if (state.view === "mosaic") drawView();
    }
  });

  canvas.addEventListener("mousedown", (event) => {
    if (state.view !== "mosaic") {
      state.dragging = null;
      return;
    }
    state.dragging = {
      x: event.clientX,
      y: event.clientY,
      originX: state.zoom.x,
      originY: state.zoom.y,
      moved: false,
    };
  });

  canvas.addEventListener("mouseup", (event) => {
    const dragging = state.dragging;
    state.dragging = null;
    if (dragging && dragging.moved) return;
    const point = canvasPoint(event);
    const rect = hitTestPoint(point);
    if (rect && rect.path) selectNode(rect.path, true);
  });

  canvas.addEventListener("dblclick", (event) => {
    const point = canvasPoint(event);
    const rect = hitTestPoint(point);
    if (rect) openNode(rect);
  });

  canvas.addEventListener(
    "wheel",
    (event) => {
      if (state.view !== "mosaic") return;
      event.preventDefault();
      const point = canvasPoint(event);
      const factor = event.deltaY < 0 ? 1.15 : 0.87;
      const next = Math.min(8, Math.max(1, state.zoom.scale * factor));
      state.zoom.x = point.x - point.baseX * next;
      state.zoom.y = point.y - point.baseY * next;
      state.zoom.scale = next;
      drawView();
    },
    { passive: false },
  );

  document.addEventListener("keydown", handleKey);
  window.addEventListener("resize", () => state.report && drawView());

  if (window.ResizeObserver) {
    new ResizeObserver(() => state.report && drawView()).observe($("canvas-wrap"));
  }
}

function handleKey(event) {
  const tag = (event.target.tagName || "").toLowerCase();
  const typing = tag === "input" || tag === "select" || tag === "textarea";

  if (event.key === "Escape") {
    if (!$("delete-modal").classList.contains("hidden")) {
      $("delete-modal").classList.add("hidden");
      return;
    }
    if (!$("help-modal").classList.contains("hidden")) {
      $("help-modal").classList.add("hidden");
      return;
    }
    if (typing) {
      event.target.blur();
      return;
    }
    if (state.query) {
      state.query = "";
      $("search-input").value = "";
      renderBrowser();
    }
    return;
  }

  if (typing || !$("delete-modal").classList.contains("hidden")) return;
  if ($("screen-browser").classList.contains("hidden")) {
    if (event.key === "?" || event.key === "F1") $("help-modal").classList.remove("hidden");
    return;
  }

  switch (event.key) {
    case "j":
    case "ArrowDown": {
      event.preventDefault();
      const step = state.layout === "grid" ? gridColumns() : 1;
      moveSelection(step);
      break;
    }
    case "k":
    case "ArrowUp": {
      event.preventDefault();
      const step = state.layout === "grid" ? gridColumns() : 1;
      moveSelection(-step);
      break;
    }
    case "g":
      if (state.entries.length) selectNode(state.entries[0].path, true);
      break;
    case "G":
      if (state.entries.length) selectNode(state.entries[state.entries.length - 1].path, true);
      break;
    case "Enter":
    case "l": {
      const node = selectedOrCurrent();
      if (node) openNode(node);
      break;
    }
    case "ArrowRight":
      event.preventDefault();
      if (state.layout === "grid") {
        moveSelection(1);
        break;
      }
      if (selectedOrCurrent()) openNode(selectedOrCurrent());
      break;
    case "Backspace":
    case "h":
      event.preventDefault();
      goUp();
      break;
    case "ArrowLeft":
      event.preventDefault();
      if (state.layout === "grid") {
        moveSelection(-1);
        break;
      }
      goUp();
      break;
    case " ":
      event.preventDefault();
      if (state.selectedPath) toggleMark(state.selectedPath);
      break;
    case "s":
      cycleSort();
      break;
    case "S":
      flipOrder();
      break;
    case "v":
    case "V":
      cycleView();
      break;
    case "m":
      toggleLayout();
      break;
    case "/":
      event.preventDefault();
      $("search-input").focus();
      $("search-input").select();
      break;
    case "d":
      openDelete(false);
      break;
    case "D":
      openDelete(true);
      break;
    case "e":
      exportAs("json");
      break;
    case "t":
      toggleTheme();
      break;
    case "0":
      resetZoom();
      drawTreemap();
      break;
    case "?":
    case "F1":
      $("help-modal").classList.remove("hidden");
      break;
    default:
      break;
  }
}

/* --------------------------------------------------------------------- init */

async function init() {
  const savedLang = localStorage.getItem("diskravel-lang");
  const preferredLang =
    savedLang || ((navigator.language || "").toLowerCase().startsWith("ru") ? "ru" : "en");
  await setLanguage(preferredLang, { persist: false, rerender: false });

  const savedTheme = localStorage.getItem("diskravel-theme");
  const preferred = window.matchMedia?.("(prefers-color-scheme: light)").matches ? "light" : "dark";
  applyTheme(savedTheme || preferred);
  loadUiPreferences();
  syncViewSwitch();
  syncLayoutSwitch();

  bindEvents();
  syncPreferenceControls();
  renderRecents();

  try {
    const initial = await invoke("initial_state");
    $("path-input").value = initial.cwd || initial.home || "";
    const container = $("quick-paths");
    container.replaceChildren();
    for (const quick of initial.quickPaths) {
      const button = document.createElement("button");
      button.className = "chip";
      button.textContent = QUICK_LABEL_KEYS[quick.label]
        ? t(QUICK_LABEL_KEYS[quick.label])
        : quick.label;
      button.title = quick.path;
      button.addEventListener("click", () => startScan(quick.path));
      container.append(button);
    }
    await listen("scan-progress", (event) => {
      const payload = event.payload || {};
      if (state.scanning && payload.scanId === String(state.scanGeneration)) updateProgress(payload.progress || {});
    });
    await listen("scan-entries", (event) => {
      receiveLiveBatch(event.payload || {});
    });
  } catch (error) {
    toast(t("toast.bridge_unavailable", { error }), "error");
  }
}

document.addEventListener("DOMContentLoaded", init);
