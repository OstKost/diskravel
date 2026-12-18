/* Diskravel desktop GUI frontend: plain Canvas + Tauri commands. */
"use strict";

const invoke = window.__TAURI__.core.invoke;
const listen = window.__TAURI__.event.listen;

const $ = (id) => (typeof document !== "undefined" && typeof document.getElementById === "function" ? document.getElementById(id) : null);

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
  if (rerender && state.report && state.currentId !== null) renderBrowser();
  if (rerender) syncScanWarnings();
  if (rerender && !$("screen-scan").classList.contains("hidden")) {
    $("scan-title").textContent = t("scan.title");
  }
}

const state = {
  report: null,
  // EntryId (numeric, including 0) -> { id, node, parentId, provisional? }
  nodes: new Map(),
  rootId: null,
  roots: [],
  rootProvisional: false,
  provisionalRootId: null,
  currentId: null,
  selectedId: null,
  marked: new Set(), // EntryId values
  entries: [],
  allEntries: [],
  listLimit: 200,
  tileLimit: 120,
  pageSignature: null,
  treeVersion: 0,
  entriesCache: null,
  radialCache: null,
  sizeCache: null,
  filterExtCache: { raw: null, list: [] },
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
  hoverId: null,
  radial: null,
  dots: null,
  dragging: null,
  hover: null,
  deleteDialog: null,
  deletePreviewToken: 0,
  refreshTimer: null,
  scanning: false,
  listenersReady: false,
  liveRenderTimer: null,
  liveLimit: 30,
  liveBatches: new Set(),
  livePending: new Map(),
  liveNext: 1,
  liveRecoveryRequired: false,
  liveRecoveryFailed: false,
  liveRecoveryPromise: null,
  liveWaitMs: 5000,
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
  state.hoverId = null;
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
const LIST_BATCH = 200;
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

function isEntryId(value) {
  return typeof value === "number" && Number.isInteger(value) && value >= 0;
}

function currentScanId() {
  return String(state.scanGeneration);
}

function isStaleScan(scanId) {
  return String(scanId) !== String(state.scanGeneration);
}

function markLiveMalformed() {
  state.liveRecoveryRequired = true;
  state.livePending.clear();
}

function invalidateEntriesCache() {
  state.treeVersion += 1;
  state.entriesCache = null;
  state.radialCache = null;
  state.sizeCache = null;
}

function validEntryNode(node) {
  if (!node || typeof node !== "object") return false;
  if (!isEntryId(node.id)) return false;
  if (typeof node.path !== "string" || !node.path) return false;
  if (typeof node.name !== "string") return false;
  if (!["file", "directory", "symlink", "other"].includes(node.kind)) return false;
  for (const field of ["size", "apparent_size", "files"]) {
    if (!Number.isFinite(Number(node[field]))) return false;
  }
  return true;
}

/** Apply one EntryId-addressed update to a tree-shaped container. */
function applyTreeUpdate(tree, update) {
  if (!update || typeof update !== "object") return false;
  if (update.type === "issue") {
    if (update.issue !== null && update.issue !== undefined && typeof update.issue !== "object") {
      return false;
    }
    if (update.id === null) return true; // issue without a surviving entry
    if (!isEntryId(update.id)) return false;
    const record = tree.nodes.get(update.id);
    if (!record) return false;
    record.node.issue = update.issue === undefined ? null : update.issue;
    record.node.skipped = Boolean(update.skipped);
    return true;
  }
  if (update.type !== "entry") return false;
  if (typeof update.root !== "boolean") return false;
  if (!validEntryNode(update.node)) return false;
  const node = update.node;

  if (update.root) {
    if (update.parent !== null && update.parent !== undefined) return false;
    const existing = tree.rootId === null ? null : tree.nodes.get(tree.rootId);
    if (tree.rootId !== null && !tree.rootProvisional) return false;
    const oldProvisionalId = tree.provisionalRootId;
    if (tree.rootProvisional && oldProvisionalId !== null && oldProvisionalId !== node.id) {
      tree.nodes.delete(oldProvisionalId);
      if (tree === state) {
        if (state.currentId === oldProvisionalId) state.currentId = node.id;
        if (state.selectedId === oldProvisionalId) state.selectedId = node.id;
      }
    }
    const stored = { ...node, children: [] };
    if (tree.nodes.has(stored.id) && !(existing && existing.provisional)) return false;
    tree.nodes.set(stored.id, { id: stored.id, node: stored, parentId: null, provisional: false });
    tree.rootId = stored.id;
    tree.roots = [stored];
    tree.rootProvisional = false;
    tree.provisionalRootId = null;
    if (tree === state) {
      if (state.currentId === null || state.currentId === undefined || state.currentId === oldProvisionalId) {
        state.currentId = stored.id;
      }
      if (state.selectedId === null || state.selectedId === undefined) state.selectedId = null;
      if (state.report) state.report.roots = tree.roots;
    }
    return true;
  }

  if (!isEntryId(update.parent)) return false;
  const parentId = update.parent;
  if (tree.nodes.has(node.id)) return false;
  const parentRecord = tree.nodes.get(parentId);
  if (!parentRecord || parentRecord.provisional) return false;
  if (parentRecord.node.kind !== "directory") return false;

  const stored = { ...node, children: [] };
  const record = { id: stored.id, node: stored, parentId, provisional: false };
  tree.nodes.set(stored.id, record);
  parentRecord.node.children.push(stored);

  const size = Number(stored.size) || 0;
  const apparent = Number(stored.apparent_size) || 0;
  const files = Number(stored.files) || 0;
  const dirs = (Number(stored.dirs) || 0) + (stored.kind === "directory" ? 1 : 0);
  let cursor = parentId;
  while (cursor !== null && cursor !== undefined) {
    const item = tree.nodes.get(cursor);
    if (!item) return false;
    item.node.size = (Number(item.node.size) || 0) + size;
    item.node.apparent_size = (Number(item.node.apparent_size) || 0) + apparent;
    item.node.files = (Number(item.node.files) || 0) + files;
    item.node.dirs = (Number(item.node.dirs) || 0) + dirs;
    cursor = item.parentId;
  }
  return true;
}

function syncTotalsFromRoot() {
  const root = state.rootId === null || state.rootId === undefined
    ? null
    : state.nodes.get(state.rootId)?.node;
  if (!root || !state.report || !state.report.totals) return;
  Object.assign(state.report.totals, {
    size: Number(root.size) || 0,
    files: Number(root.files) || 0,
    dirs: Number(root.dirs) || 0,
  });
}

function syncScanWarnings() {
  const warning = $("scan-incomplete");
  if (!warning) return;
  const show = !state.scanning && !state.streamComplete && Boolean(state.report);
  warning.textContent = t(state.liveRecoveryFailed ? "scan.recovery_failed" : "scan.incomplete");
  warning.classList.toggle("hidden", !show);
}

function scheduleLiveRender() {
  if (state.liveRenderTimer) return;
  const scanId = currentScanId();
  state.liveRenderTimer = setTimeout(() => {
    state.liveRenderTimer = null;
    if (!state.scanning || isStaleScan(scanId)) return;
    const list = $("file-list");
    if (!list) return;
    const scrollTop = list.scrollTop;
    renderBrowser();
    list.scrollTop = scrollTop;
  }, 250);
}

async function startScan(path) {
  path = String(path || "");
  if (!path.trim()) {
    toast(t("scan.enter_path"), "error");
    return;
  }
  if (!state.listenersReady) {
    toast(t("scan.not_ready"), "error");
    return;
  }
  if (state.scanning) return;
  closeDeleteModal();
  if (state.liveRenderTimer) {
    clearTimeout(state.liveRenderTimer);
    state.liveRenderTimer = null;
  }
  if (state.refreshTimer) {
    clearTimeout(state.refreshTimer);
    state.refreshTimer = null;
  }
  state.scanning = true;
  const scanId = String(++state.scanGeneration);
  state.streamComplete = true;
  state.liveBatches.clear();
  state.livePending.clear();
  state.liveNext = 1;
  state.liveRecoveryRequired = false;
  state.liveRecoveryFailed = false;
  state.liveRecoveryPromise = null;
  state.liveLimit = 30;
  state.listLimit = 200;
  state.pageSignature = null;
  state.tileLimit = 120;
  const root = {
    id: 0, path, name: baseName(path), kind: "directory", size: 0,
    apparent_size: 0, files: 0, dirs: 0, depth: 0, children: [],
    modified_unix: null, hidden: false, symlink: false,
    skipped: false, hard_link_duplicate: false, issue: null,
  };
  setReport({ roots: [root], cancelled: false, totals: { size: 0, apparent_size: 0, files: 0, dirs: 0, issues: 0 } });
  state.rootProvisional = true;
  state.provisionalRootId = root.id;
  const provisional = state.nodes.get(root.id);
  if (provisional) provisional.provisional = true;
  const warning = $("scan-incomplete");
  if (warning) warning.classList.add("hidden");
  setScanControls();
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
    if (isStaleScan(scanId)) return;
    const received = await waitForLiveBatches(report && report.batches, scanId);
    if (isStaleScan(scanId)) return;
    const emptyCancellation = report?.cancelled && report.entry_count === 0;
    const needsRecovery = !emptyCancellation && Boolean(
      state.liveRecoveryRequired ||
      !report ||
      !report.stream_complete ||
      !received ||
      state.rootProvisional ||
      !isEntryId(state.rootId) ||
      !state.nodes.has(state.rootId) ||
      (Number.isInteger(report.entry_count) && report.entry_count !== state.nodes.size),
    );
    let recovered = false;
    if (needsRecovery) {
      $("live-summary").textContent = t("scan.recovering");
      state.livePending.clear();
      const outcome = await recoverScan(scanId, { expectedEntries: report?.entry_count });
      if (outcome.stale || isStaleScan(scanId)) return;
      recovered = Boolean(outcome.ok);
    }
    if (isStaleScan(scanId)) return;
    if (needsRecovery && !recovered) {
      state.liveRecoveryFailed = true;
      state.streamComplete = false;
    } else {
      state.streamComplete = Boolean(emptyCancellation || (needsRecovery ? recovered : report?.stream_complete && received));
      if (state.streamComplete) {
        state.liveRecoveryFailed = false;
        if (report && report.totals) state.report.totals = report.totals;
        else syncTotalsFromRoot();
      }
    }
    state.report.cancelled = Boolean(report && report.cancelled);
    $("scan-stopped").classList.toggle("hidden", !state.report.cancelled);
    if (state.liveRenderTimer) {
      clearTimeout(state.liveRenderTimer);
      state.liveRenderTimer = null;
    }
    state.scanning = false;
    setScanControls();
    syncScanWarnings();
    invalidateEntriesCache();
    const scrollTop = $("file-list").scrollTop;
    renderBrowser();
    $("file-list").scrollTop = scrollTop;
    saveRecent(path, state.report.totals.size);
    showScreen("browser");
    if (!state.streamComplete || state.liveRecoveryFailed) {
      toast(t("scan.recovery_failed"), "error");
    } else {
      toast(
        t(state.report.cancelled ? "scan.stopped_toast" : "scan.toast", {
          files: Number(state.report.totals.files || 0).toLocaleString(),
          size: human(state.report.totals.size),
        }),
        state.report.cancelled ? "info" : "success",
      );
    }
  } catch (error) {
    if (isStaleScan(scanId)) return;
    state.scanning = false;
    if (state.liveRenderTimer) {
      clearTimeout(state.liveRenderTimer);
      state.liveRenderTimer = null;
    }
    setScanControls();
    showScreen("start");
    toast(String(error && error.message ? error.message : error), "error");
  }
}

function updateProgress(progress) {
  if (state.scanning) {
    if (state.report && state.report.totals) state.report.totals.issues = Number(progress.errors || 0);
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
  const liveStatus = $("live-status");
  if (liveStatus) liveStatus.classList.toggle("hidden", !state.scanning);
  for (const selector of ["#btn-trash", "#btn-permanent", "#btn-rescan", "[data-export]"]) {
    document.querySelectorAll(selector).forEach((el) => {
      const deletion = selector === "#btn-trash" || selector === "#btn-permanent";
      el.disabled = state.scanning ||
        (deletion && (state.rootProvisional || !state.streamComplete || state.liveRecoveryFailed));
    });
  }
}

async function waitForLiveBatches(count, scanId = currentScanId()) {
  const target = Math.max(0, Number(count) || 0);
  const deadline = Date.now() + (Number(state.liveWaitMs) || 0);
  while (
    state.scanning &&
    !isStaleScan(scanId) &&
    !state.liveRecoveryRequired &&
    state.liveBatches.size < target &&
    Date.now() < deadline
  ) {
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  if (isStaleScan(scanId)) return false;
  return state.liveBatches.size >= target;
}

function applyLiveEntries(updates) {
  if (!state.scanning) return false;
  if (!Array.isArray(updates)) {
    markLiveMalformed();
    return false;
  }
  for (const update of updates) {
    if (!applyTreeUpdate(state, update)) {
      markLiveMalformed();
      return false;
    }
  }
  syncTotalsFromRoot();
  invalidateEntriesCache();
  scheduleLiveRender();
  return true;
}

function receiveLiveBatch(payload) {
  if (!state.scanning || state.liveRecoveryRequired || !payload || typeof payload !== "object") return;
  if (String(payload.scanId) !== currentScanId()) return;
  const sequence = payload.sequence;
  if (!Number.isInteger(sequence) || sequence < 1 || sequence - state.liveNext > 64) {
    markLiveMalformed();
    return;
  }
  if (sequence < state.liveNext || state.liveBatches.has(sequence) || state.livePending.has(sequence)) return;
  if (!Array.isArray(payload.updates)) {
    markLiveMalformed();
    return;
  }
  state.livePending.set(sequence, payload.updates);
  while (state.livePending.has(state.liveNext)) {
    const updates = state.livePending.get(state.liveNext);
    state.livePending.delete(state.liveNext);
    const appliedSequence = state.liveNext;
    state.liveNext += 1;
    state.liveBatches.add(appliedSequence);
    if (!applyLiveEntries(updates)) break;
  }
}

async function recoverScan(scanId, { expectedEntries } = {}) {
  if (isStaleScan(scanId)) return { stale: true, ok: false };
  if (state.liveRecoveryPromise) return state.liveRecoveryPromise;
  const promise = (async () => {
    const previousCurrent = state.currentId;
    const previousSelected = state.selectedId;
    const previousMarked = new Set(state.marked);
    const fresh = {
      nodes: new Map(),
      rootId: null,
      roots: [],
      rootProvisional: false,
      provisionalRootId: null,
    };
    let offset = 0;
    const summary = $("live-summary");
    if (summary) summary.textContent = t("scan.recovering");
    try {
      while (true) {
        if (isStaleScan(scanId)) return { stale: true, ok: false };
        const page = await invoke("list_scan_entries", { scanId, offset });
        if (isStaleScan(scanId)) return { stale: true, ok: false };
        if (!page || typeof page !== "object" || !Array.isArray(page.updates)) {
          throw new Error("malformed recovery response");
        }
        if (!Object.prototype.hasOwnProperty.call(page, "nextOffset")) {
          throw new Error("malformed recovery response");
        }
        if (page.updates.length > 512) throw new Error("recovery page too large");
        for (const update of page.updates) {
          if (!applyTreeUpdate(fresh, update)) throw new Error("malformed recovery update");
        }
        const next = page.nextOffset;
        if (next === null) break;
        if (page.updates.length === 0 || next !== offset + page.updates.length) {
          throw new Error("invalid recovery offset");
        }
        offset = next;
      }
      if (fresh.rootId === null || !fresh.nodes.has(fresh.rootId)) {
        throw new Error("recovery returned no root");
      }
      if (Number.isInteger(expectedEntries) && fresh.nodes.size !== expectedEntries) {
        throw new Error("incomplete recovery result");
      }
      if (isStaleScan(scanId)) return { stale: true, ok: false };
      state.nodes = fresh.nodes;
      state.rootId = fresh.rootId;
      state.roots = fresh.roots;
      state.rootProvisional = false;
      state.provisionalRootId = null;
      if (state.report) state.report.roots = fresh.roots;
      state.currentId = previousCurrent !== null && previousCurrent !== undefined && fresh.nodes.has(previousCurrent)
        ? previousCurrent
        : fresh.rootId;
      state.selectedId = previousSelected !== null && previousSelected !== undefined && fresh.nodes.has(previousSelected)
        ? previousSelected
        : null;
      state.marked = new Set([...previousMarked].filter((id) => fresh.nodes.has(id)));
      state.liveRecoveryRequired = false;
      state.liveRecoveryFailed = false;
      invalidateEntriesCache();
      syncTotalsFromRoot();
      return { stale: false, ok: true };
    } catch (error) {
      if (isStaleScan(scanId)) return { stale: true, ok: false };
      state.liveRecoveryFailed = true;
      state.liveRecoveryRequired = true;
      return { stale: false, ok: false, error: String(error?.message ?? error) };
    } finally {
      if (state.liveRecoveryPromise === promise) state.liveRecoveryPromise = null;
    }
  })();
  state.liveRecoveryPromise = promise;
  try {
    return await promise;
  } finally {
    if (state.liveRecoveryPromise === promise) state.liveRecoveryPromise = null;
  }
}

function setReport(report) {
  state.report = report;
  const stopped = $("scan-stopped");
  if (stopped) stopped.classList.toggle("hidden", !report.cancelled);
  state.nodes.clear();
  state.roots = [];
  state.rootId = null;
  state.rootProvisional = false;
  state.provisionalRootId = null;
  state.marked.clear();
  state.selectedId = null;
  state.query = "";
  state.hoverId = null;
  const search = $("search-input");
  if (search) search.value = "";
  for (const root of report.roots || []) {
    if (!isEntryId(root.id)) root.id = 0;
    indexNodes(root, null, state.roots);
  }
  state.rootId = state.roots.length ? state.roots[0].id : null;
  state.currentId = state.rootId;
  resetZoom();
  invalidateEntriesCache();
  renderBrowser();
}

function indexNodes(node, parentId, roots = null) {
  if (!node || !isEntryId(node.id)) return;
  if (!Array.isArray(node.children)) node.children = [];
  state.nodes.set(node.id, { id: node.id, node, parentId: parentId === undefined ? null : parentId });
  if (roots) roots.push(node);
  for (const child of node.children) indexNodes(child, node.id);
}

/* -------------------------------------------------------------- browsing */

function currentNode() {
  if (state.currentId === null || state.currentId === undefined) return null;
  return state.nodes.get(state.currentId)?.node || null;
}

function parentIdOf(id) {
  if (id === null || id === undefined) return null;
  return state.nodes.get(id)?.parentId ?? null;
}

function matchesName(node) {
  if (!state.query) return true;
  const name = String(node.name ?? "");
  const haystack = state.caseSensitive ? name : name.toLowerCase();
  const needle = state.caseSensitive ? state.query : state.query.toLowerCase();
  return haystack.includes(needle);
}

let filterExtCacheRaw = null;
let filterExtCacheList = [];

function parsedExtensions() {
  const raw = String(state.filters.ext || "").trim();
  if (filterExtCacheRaw === raw) return filterExtCacheList;
  filterExtCacheRaw = raw;
  filterExtCacheList = raw
    ? raw
        .split(/[,\s]+/)
        .map((value) => value.replace(/^\./, "").toLowerCase())
        .filter(Boolean)
    : [];
  return filterExtCacheList;
}

function passesFilters(node) {
  const filters = state.filters;
  if (filters.kind !== "all" && node.kind !== filters.kind) return false;
  if ((Number(node.size) || 0) < Number(filters.minSize)) return false;
  const wanted = parsedExtensions();
  if (wanted.length && !wanted.includes(extension(String(node.name ?? "")))) return false;
  if (filters.hidden === "hide" && node.hidden) return false;
  if (filters.hidden === "only" && !node.hidden) return false;
  if (filters.symlink === "hide" && node.symlink) return false;
  if (filters.symlink === "only" && !node.symlink) return false;
  return true;
}

let nameCollator = null;

function compareNames(a, b) {
  if (!nameCollator && typeof Intl !== "undefined" && Intl.Collator) {
    nameCollator = new Intl.Collator();
  }
  return nameCollator
    ? nameCollator.compare(String(a ?? ""), String(b ?? ""))
    : String(a ?? "").localeCompare(String(b ?? ""));
}

function sortNodes(nodes) {
  const compare = {
    size: (a, b) => (Number(a.size) || 0) - (Number(b.size) || 0),
    name: (a, b) => compareNames(a.name, b.name),
    modified: (a, b) => (a.modified_unix || 0) - (b.modified_unix || 0),
    files: (a, b) => (a.files || 0) - (b.files || 0),
    depth: (a, b) => (a.depth || 0) - (b.depth || 0),
  }[state.sortKey] || ((a, b) => (Number(a.size) || 0) - (Number(b.size) || 0));

  nodes.sort((a, b) => {
    const primary = compare(a, b);
    const tie = primary === 0 ? compareNames(a.name, b.name) : primary;
    return state.sortOrder === "asc" ? tie : -tie;
  });
}

function entriesCacheKey() {
  const filters = state.filters;
  return [
    state.treeVersion,
    state.currentId,
    state.query,
    state.caseSensitive ? 1 : 0,
    state.globalSearch ? 1 : 0,
    filters.kind,
    filters.minSize,
    filters.ext,
    filters.hidden,
    filters.symlink,
    state.sortKey,
    state.sortOrder,
  ].join("\u0000");
}

function visibleEntries() {
  const current = currentNode();
  if (!current) return [];
  const key = entriesCacheKey();
  if (state.entriesCache && state.entriesCache.key === key) {
    return state.entriesCache.entries;
  }

  let nodes;
  if (state.query && state.globalSearch) {
    nodes = [];
    for (const record of state.nodes.values()) {
      if (record.parentId === null || record.parentId === undefined) continue; // skip roots
      const node = record.node;
      if (!matchesName(node) || !passesFilters(node)) continue;
      nodes.push(node);
    }
  } else {
    nodes = [];
    for (const child of current.children || []) {
      const node = state.nodes.get(child.id)?.node || child;
      if (!node) continue;
      if (!matchesName(node) || !passesFilters(node)) continue;
      nodes.push(node);
    }
  }
  sortNodes(nodes);
  state.entriesCache = { key, entries: nodes };
  return nodes;
}

function renderBrowser() {
  if (!state.report || state.currentId === null) return;
  renderBreadcrumb();
  const current = currentNode();
  const allEntries = visibleEntries();
  const signature = entriesCacheKey() + "\u0000" + (state.scanning ? "live" : "done");
  if (signature !== state.pageSignature) {
    state.pageSignature = signature;
    state.tileLimit = 120;
    state.listLimit = LIST_BATCH;
  }
  const entries = state.scanning ? allEntries.slice(0, state.liveLimit) : allEntries;
  $("btn-live-more").classList.toggle("hidden", !state.scanning || entries.length >= allEntries.length);
  state.allEntries = allEntries;
  state.entries = entries;
  if (state.selectedId !== null && !state.nodes.has(state.selectedId)) state.selectedId = null;

  $("center-title").textContent = state.query && state.globalSearch
    ? t("browser.search_title", { count: entries.length })
    : t("browser.entries_title", { path: current?.path || "", count: entries.length });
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
  if (state.rootId === null || state.currentId === null) return;

  const chain = [];
  const seen = new Set();
  let cursor = state.currentId;
  while (cursor !== null && cursor !== undefined && !seen.has(cursor)) {
    seen.add(cursor);
    const record = state.nodes.get(cursor);
    if (!record) break;
    chain.push({ id: record.id, node: record.node });
    cursor = record.parentId ?? null;
  }
  chain.reverse();
  if (!chain.length) return;

  chain.forEach((part, index) => {
    if (index > 0) {
      const separatorElement = document.createElement("span");
      separatorElement.className = "sep";
      separatorElement.textContent = "›";
      container.append(separatorElement);
    }
    const button = document.createElement("button");
    button.textContent = part.id === state.rootId
      ? (baseName(part.node.path) || part.node.name || part.node.path)
      : part.node.name;
    button.title = part.node.path;
    button.addEventListener("click", () => navigateTo(part.id, null));
    container.append(button);
  });
}

/** An EntryId that exists in the visible list for the current selection. */
function selectedListId(entries = state.entries) {
  if (state.selectedId === null || state.selectedId === undefined) return null;
  if (entries.some((node) => node.id === state.selectedId)) return state.selectedId;
  let parent = parentIdOf(state.selectedId);
  while (parent !== null && parent !== undefined) {
    if (entries.some((node) => node.id === parent)) return parent;
    parent = parentIdOf(parent);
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
  card.dataset.id = String(node.id);
  card.setAttribute("role", "option");
  card.setAttribute("aria-selected", String(node.id === selectedRow));
  card.title = `${node.name}\n${node.path}`;
  if (node.id === selectedRow) card.classList.add("selected");
  if (state.marked.has(node.id)) card.classList.add("marked");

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
  mark.textContent = state.marked.has(node.id) ? "●" : "○";
  mark.addEventListener("click", (event) => {
    event.stopPropagation();
    toggleMark(node.id);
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
  card.addEventListener("click", () => selectNode(node.id, false));
  card.addEventListener("dblclick", () => openNode(node));
  return card;
}

function updateLoadMoreButton(total = state.layout === "grid" ? gridEntries.length : listEntries.length) {
  const button = typeof document !== "undefined" && typeof document.getElementById === "function"
    ? $("btn-list-more")
    : null;
  if (!button) return;
  const shown = state.layout === "grid" ? gridRendered : listRendered;
  const remaining = Math.max(0, total - shown);
  button.classList.toggle("hidden", remaining === 0);
  button.disabled = remaining === 0;
  button.textContent = remaining
    ? t("browser.show_more_count", { count: remaining.toLocaleString() })
    : t("browser.show_more");
}

function appendGridBatch(selectedRow = selectedListId()) {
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
    updateLoadMoreButton(gridEntries.length);
    return;
  }
  observeGridSentinel();
  updateLoadMoreButton(gridEntries.length);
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

function createRow(node, selectedRow) {
  const row = document.createElement("div");
  row.className = "row";
  row.setAttribute("role", "option");
  row.dataset.id = String(node.id);
  row.setAttribute("aria-selected", String(node.id === selectedRow));
  if (node.id === selectedRow) row.classList.add("selected");
  if (state.marked.has(node.id)) row.classList.add("marked");

  const icon = document.createElement("span");
  icon.className = "icon";
  icon.textContent = state.marked.has(node.id)
    ? "●"
    : node.kind === "directory"
      ? "▸"
      : node.symlink
        ? "⤷"
        : "·";
  icon.title = t("mark.tooltip");
  icon.addEventListener("click", (event) => {
    event.stopPropagation();
    toggleMark(node.id);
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
  row.addEventListener("click", () => selectNode(node.id, false));
  row.addEventListener("dblclick", () => openNode(node));
  return row;
}

function renderRows(entries, selectedRow) {
  const container = $("file-list");
  const fragment = document.createDocumentFragment();
  for (const node of entries) {
    fragment.append(createRow(node, selectedRow));
  }
  container.append(fragment);
}

function renderFolderStrip(entries) {
  const strip = $("folder-strip");
  const head = document.querySelector(".folder-strip-head");
  strip.replaceChildren();
  let folderCount = 0;
  const folders = [];
  for (const node of entries) {
    if (node.kind !== "directory") continue;
    folderCount += 1;
    if (folders.length < 8) folders.push(node);
  }
  if (head) head.classList.toggle("hidden", folderCount === 0);
  $("folder-count").textContent = folderCount
    ? t("browser.items", { count: folderCount })
    : "";
  for (const folder of folders) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "folder-pill";
    button.dataset.id = String(folder.id);
    button.title = folder.path;
    if (state.marked.has(folder.id)) button.classList.add("marked");
    const name = document.createElement("span");
    name.className = "pill-name";
    name.textContent = folder.name;
    const count = document.createElement("span");
    count.className = "pill-count";
    count.textContent = String((folder.children || []).length);
    button.append(name, count);
    button.addEventListener("click", () => navigateTo(folder.id, null));
    strip.append(button);
  }
}

let listEntries = [];
let listRendered = 0;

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
  listEntries = [];
  listRendered = 0;
  container.classList.toggle("grid", state.layout === "grid");
  container.replaceChildren();
  const selectedRow = selectedListId(entries);

  if (!entries.length) {
    const empty = document.createElement("p");
    empty.className = "muted tiny";
    empty.style.padding = "14px";
    empty.textContent = t("browser.empty_list");
    container.append(empty);
    updateLoadMoreButton(0);
    return;
  }

  if (state.layout === "grid") {
    gridEntries = entries.slice();
    gridSentinel = document.createElement("div");
    gridSentinel.className = "grid-sentinel";
    container.append(gridSentinel);
    appendGridBatch(selectedRow);
    const selectedIndex = entries.findIndex((node) => node.id === selectedRow);
    ensureGridRendered(selectedIndex);
  } else {
    listEntries = entries;
    listRendered = Math.min(entries.length, LIST_BATCH);
    renderRows(listEntries.slice(0, listRendered), selectedRow);
    updateLoadMoreButton(entries.length);
    const selectedIndex = entries.findIndex((node) => node.id === selectedRow);
    if (selectedRow !== null && selectedIndex >= listRendered) ensureListRendered(selectedIndex);
  }

  const selected = container.querySelector(".row.selected, .card.selected");
  if (selected) selected.scrollIntoView({ block: "nearest" });
  container.scrollTop = scroll;
}

function ensureListRendered(index) {
  if (state.layout !== "list" || index < 0) return;
  const selectedRow = selectedListId();
  while (listRendered <= index && listRendered < listEntries.length) {
    const start = listRendered;
    const end = Math.min(listEntries.length, start + LIST_BATCH);
    renderRows(listEntries.slice(start, end), selectedRow);
    listRendered = end;
  }
  updateLoadMoreButton(listEntries.length);
}

function ensureGridRendered(index) {
  if (state.layout !== "grid" || index < 0) return;
  let guard = 0;
  while (gridSentinel && gridRendered <= index && guard < 1000) {
    appendGridBatch();
    guard += 1;
  }
}

function loadMoreList() {
  if (state.layout === "grid") {
    appendGridBatch(selectedListId());
    return;
  }
  if (listRendered >= listEntries.length) {
    updateLoadMoreButton(listEntries.length);
    return;
  }
  const selectedRow = selectedListId();
  const start = listRendered;
  const end = Math.min(listEntries.length, start + LIST_BATCH);
  renderRows(listEntries.slice(start, end), selectedRow);
  listRendered = end;
  updateLoadMoreButton(listEntries.length);
}

function dataId(element) {
  if (!element || element.dataset?.id === undefined) return null;
  const value = Number(element.dataset.id);
  return Number.isInteger(value) && value >= 0 ? value : null;
}

function updateListDecorations() {
  const selectedRow = selectedListId();
  for (const item of $("file-list").querySelectorAll(".row, .card")) {
    const id = dataId(item);
    item.classList.toggle("selected", id === selectedRow);
    item.classList.toggle("marked", id !== null && state.marked.has(id));
    if (item.classList.contains("card")) {
      item.setAttribute("aria-selected", String(id === selectedRow));
      const mark = item.querySelector(".card-mark");
      if (mark) mark.textContent = state.marked.has(id) ? "●" : "○";
    } else {
      const icon = item.querySelector(".icon");
      if (icon && id !== null) {
        const node = state.nodes.get(id)?.node;
        if (node) {
          icon.textContent = state.marked.has(id)
            ? "●"
            : node.kind === "directory"
              ? "▸"
              : node.symlink
                ? "⤷"
                : "·";
        }
      }
    }
  }
  for (const pill of $("folder-strip").querySelectorAll(".folder-pill")) {
    const id = dataId(pill);
    pill.classList.toggle("marked", id !== null && state.marked.has(id));
  }
}

function updateTileDecorations() {
  const board = typeof document !== "undefined" && typeof document.getElementById === "function"
    ? $("tile-board")
    : null;
  if (!board || typeof board.querySelectorAll !== "function") return;
  const selectedRow = selectedListId();
  for (const card of board.querySelectorAll(".card")) {
    const id = dataId(card);
    card.classList.toggle("selected", id === selectedRow);
    card.classList.toggle("marked", id !== null && state.marked.has(id));
    card.setAttribute("aria-selected", String(id === selectedRow));
    const mark = card.querySelector(".card-mark");
    if (mark) mark.textContent = state.marked.has(id) ? "●" : "○";
  }
}

function selectNode(id, scroll = true) {
  if (id === null || id === undefined) return;
  state.selectedId = id;
  const selectedRow = selectedListId();
  if (selectedRow !== null) {
    const index = state.entries.findIndex((node) => node.id === selectedRow);
    if (state.layout === "grid") ensureGridRendered(index);
    else ensureListRendered(index);
  }
  updateListDecorations();
  updateTileDecorations();
  if (scroll && selectedRow !== null) {
    const row = $("file-list").querySelector(
      `.row[data-id="${cssEscape(String(selectedRow))}"], .card[data-id="${cssEscape(String(selectedRow))}"]`,
    );
    if (row && row.scrollIntoView) row.scrollIntoView({ block: "nearest" });
  }
  renderDetails();
  drawView();
}

function cssEscape(value) {
  return window.CSS && CSS.escape ? CSS.escape(value) : String(value).replace(/"/g, '\\"');
}

function navigateTo(id, selectId) {
  if (!state.nodes.has(id)) return;
  state.hoverId = null;
  state.currentId = id;
  if (state.scanning) {
    const target = state.nodes.get(id)?.node;
    if (target) invoke("prioritize_scan", { path: target.path }).catch(() => {});
  }
  state.liveLimit = 30;
  state.selectedId = selectId === null || selectId === undefined ? null : selectId;
  resetZoom();
  renderBrowser();
}

function openNode(node) {
  const target = node && state.nodes.get(node.id)?.node ? state.nodes.get(node.id).node : node;
  if (!target || target.kind !== "directory") {
    toast(t("toast.only_dirs"), "");
    return;
  }
  navigateTo(target.id, null);
}

function goUp() {
  const parent = parentIdOf(state.currentId);
  if (parent === null || parent === undefined) {
    toast(t("toast.at_root"), "");
    return;
  }
  const previous = state.currentId;
  navigateTo(parent, previous);
}

function resetZoom() {
  state.zoom = { scale: 1, x: 0, y: 0 };
}

/* ----------------------------------------------------------------- details */

function selectedOrCurrent() {
  if (state.selectedId !== null && state.selectedId !== undefined) {
    const selected = state.nodes.get(state.selectedId)?.node;
    if (selected) return selected;
  }
  return currentNode();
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
    [t("details.files"), Number(node.files || 0).toLocaleString()],
    [t("details.directories"), Number(node.dirs || 0).toLocaleString()],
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

  $("btn-mark").textContent = t(state.marked.has(node.id) ? "details.unmark" : "details.mark");
  $("btn-open").disabled = node.kind !== "directory";

  const totals = state.report.totals;
  $("totals-line").textContent = t("details.totals", {
    size: human(totals.size),
    files: Number(totals.files || 0).toLocaleString(),
    dirs: Number(totals.dirs || 0).toLocaleString(),
    issues: Number(totals.issues || 0).toLocaleString(),
  });
}

function toggleMark(id) {
  if (id === null || id === undefined) return;
  if (!state.nodes.has(id)) return;
  if (state.marked.has(id)) state.marked.delete(id);
  else state.marked.add(id);
  updateListDecorations();
  updateTileDecorations();
  renderMarkBar();
  renderDetails();
  drawView();
}

function markedSize() {
  let total = 0;
  for (const id of state.marked) total += Number(state.nodes.get(id)?.node.size) || 0;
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
  return node && isEntryId(node.id) ? [node.id] : [];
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

function sizeSortedEntries(entries) {
  if (state.sizeCache && state.sizeCache.source === entries) return state.sizeCache.entries;
  const sorted = entries
    .filter((node) => (Number(node.size) || 0) > 0)
    .sort((a, b) => (Number(b.size) || 0) - (Number(a.size) || 0));
  state.sizeCache = { source: entries, entries: sorted };
  return sorted;
}

function drawTreemap() {
  if (!state.report) return;
  const { canvas, width, height, ratio } = resetCanvasSize();
  const context = canvas.getContext("2d");
  context.setTransform(ratio, 0, 0, ratio, 0, 0);
  context.clearRect(0, 0, width, height);

  const entries = sizeSortedEntries(state.entries);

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
  const selectedInView = state.rects.some((rect) => rect.id === state.selectedId);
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
    const selected = rect.id === state.selectedId;
    const marked = isEntryId(rect.id) && state.marked.has(rect.id);
    const hovered = rect.id === state.hoverId;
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

let tileSource = null;
let tileRenderedLimit = 0;
let tileRenderedLang = null;
let tileChildrenVersion = -1;
let tileChildrenCache = new Map();

function previewChildren(node) {
  if (tileChildrenVersion !== state.treeVersion) {
    tileChildrenVersion = state.treeVersion;
    tileChildrenCache = new Map();
  }
  if (tileChildrenCache.has(node.id)) return tileChildrenCache.get(node.id);
  const children = (node.children || [])
    .filter((child) => (Number(child.size) || 0) > 0)
    .slice()
    .sort((a, b) => (Number(b.size) || 0) - (Number(a.size) || 0))
    .slice(0, 6);
  tileChildrenCache.set(node.id, children);
  return children;
}

function renderTileBoard() {
  const board = $("tile-board");
  const scroll = board.scrollTop;
  const source = state.entries;
  const entries = source.filter((node) => (Number(node.size) || 0) > 0);
  if (!entries.length) {
    tileSource = null;
    tileRenderedLimit = 0;
    tileRenderedLang = null;
    board.replaceChildren();
    $("empty-map").classList.add("hidden");
    const empty = document.createElement("p");
    empty.className = "muted tiny tile-empty";
    empty.textContent = t("browser.empty_list");
    board.append(empty);
    board.scrollTop = scroll;
    return;
  }
  if (
    tileSource === source &&
    tileRenderedLimit === state.tileLimit &&
    tileRenderedLang === currentLang &&
    board.children.length > 0
  ) {
    updateTileDecorations();
    board.scrollTop = scroll;
    return;
  }
  tileSource = source;
  tileRenderedLimit = state.tileLimit;
  tileRenderedLang = currentLang;
  board.replaceChildren();
  $("empty-map").classList.add("hidden");

  const selectedRow = selectedListId();
  const limit = Math.max(1, Number(state.tileLimit) || 120);
  const visible = entries.slice(0, limit);
  const fragment = document.createDocumentFragment();
  for (const node of visible) {
    const card = document.createElement("article");
    card.className = `card tile-card ${node.kind === "directory" ? "folder" : "file"} ${cardTone(node)}`;
    card.dataset.id = String(node.id);
    card.setAttribute("role", "option");
    card.setAttribute("aria-selected", String(node.id === selectedRow));
    card.title = `${node.name}\n${node.path}`;
    if (node.id === selectedRow) card.classList.add("selected");
    if (state.marked.has(node.id)) card.classList.add("marked");

    const top = document.createElement("div");
    top.className = "card-top";
    const icon = document.createElement("span");
    icon.className = "card-icon";
    icon.textContent = fileGlyph(node);
    const mark = document.createElement("button");
    mark.type = "button";
    mark.className = "card-mark";
    mark.textContent = state.marked.has(node.id) ? "●" : "○";
    mark.title = t("mark.tooltip");
    mark.setAttribute("aria-label", t("mark.tooltip"));
    mark.addEventListener("click", (event) => {
      event.stopPropagation();
      toggleMark(node.id);
    });
    top.append(icon, mark);

    const name = document.createElement("div");
    name.className = "card-name";
    name.textContent = node.name;

    const preview = document.createElement("div");
    preview.className = "tile-preview";
    if (node.kind === "directory") {
      const children = previewChildren(node);
      if (children.length) {
        children.forEach((child, index) => {
          const segment = document.createElement("span");
          segment.className = miniTone(index);
          segment.style.flexGrow = String(Math.max(1, Number(child.size) || 0));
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
    files.textContent = t("browser.files_count", { count: Number(node.files || 0).toLocaleString() });
    const date = document.createElement("span");
    date.className = "tile-date";
    date.textContent = shortDate(node.modified_unix);
    stats.append(size, files, date);

    card.append(top, name, preview, stats);
    card.addEventListener("click", () => selectNode(node.id, false));
    card.addEventListener("dblclick", () => openNode(node));
    fragment.append(card);
  }
  board.append(fragment);

  const remaining = entries.length - visible.length;
  if (remaining > 0) {
    const more = document.createElement("button");
    more.type = "button";
    more.className = "ghost small tile-more";
    more.textContent = t("browser.show_more_count", { count: remaining.toLocaleString() });
    more.addEventListener("click", () => {
      state.tileLimit = (Number(state.tileLimit) || 120) + 120;
      renderTileBoard();
    });
    board.append(more);
  }
  board.scrollTop = scroll;
}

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
  const source = state.entries;
  if (state.radialCache && state.radialCache.source === source) {
    return state.radialCache.entries;
  }
  const entries = sizeSortedEntries(source);
  const result = state.query && state.globalSearch
    ? entries
    : entries.map((node) => radialEntry(node, 0));
  state.radialCache = { source, entries: result };
  return result;
}

function radialEntry(node, depth) {
  const children =
    depth < 2 && Array.isArray(node.children)
      ? node.children
          .filter((child) => (Number(child.size) || 0) > 0 && passesFilters(child) && matchesName(child))
          .slice()
          .sort((a, b) => (Number(b.size) || 0) - (Number(a.size) || 0))
          .slice(0, 28)
          .map((child) => radialEntry(child, depth + 1))
      : [];
  return {
    id: node.id,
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
    if (isEntryId(sector.id) && sector.id === state.selectedId) {
      context.strokeStyle = selectedColor;
      context.lineWidth = 2.5;
      context.stroke();
    } else if (isEntryId(sector.id) && state.marked.has(sector.id)) {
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
    const selected = isEntryId(dot.entry.id) && dot.entry.id === state.selectedId;
    const marked = isEntryId(dot.entry.id) && state.marked.has(dot.entry.id);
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
  if (state.scanning) {
    toast(t("scan.busy"));
    return;
  }
  if (!state.streamComplete || state.liveRecoveryFailed) {
    toast(t(state.liveRecoveryFailed ? "scan.recovery_failed" : "scan.incomplete"));
    return;
  }
  const targets = deleteTargets();
  if (state.rootProvisional || !targets.length) {
    toast(t("delete.select_first"), "error");
    return;
  }
  const scanId = currentScanId();
  const generation = String(state.scanGeneration);
  const token = ++state.deletePreviewToken;
  try {
    const plan = await invoke("preview_delete", { scanId, entryIds: targets, permanent });
    if (token !== state.deletePreviewToken || isStaleScan(generation) || state.scanning) return;
    if (!state.streamComplete || state.liveRecoveryFailed) return;
    const canConfirm = plan.blocked === 0 && plan.executable;
    state.deleteDialog = { scanId, entryIds: targets.slice(), permanent, canConfirm };
    renderDeleteModal(plan, permanent);
    $("delete-modal").classList.remove("hidden");
  } catch (error) {
    if (token === state.deletePreviewToken) {
      toast(String(error && error.message ? error.message : error), "error");
    }
  }
}

function closeDeleteModal() {
  state.deletePreviewToken += 1;
  state.deleteDialog = null;
  const modal = $("delete-modal");
  if (modal) modal.classList.add("hidden");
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
  const dialog = state.deleteDialog;
  if (!dialog || !dialog.entryIds?.length) return;
  if (isStaleScan(dialog.scanId) || state.scanning || !state.streamComplete) {
    toast(t("delete.scan_changed"), "error");
    closeDeleteModal();
    return;
  }
  if (!dryRun && !dialog.canConfirm) return;
  const confirmation = $("phrase-input") ? $("phrase-input").value : null;
  $("btn-delete-confirm").disabled = true;
  $("btn-dry-run").disabled = true;
  try {
    const outcome = await invoke("delete", {
      scanId: dialog.scanId,
      entryIds: dialog.entryIds.slice(),
      permanent: dialog.permanent,
      dryRun,
      confirmation,
      journal: null,
    });
    if (isStaleScan(dialog.scanId)) return;
    if (state.deleteDialog === dialog) {
      renderDeleteResults(outcome);
      if (dryRun) {
        $("btn-delete-confirm").disabled = !dialog.canConfirm;
        $("btn-dry-run").disabled = false;
      } else {
        setTimeout(() => {
          if (state.deleteDialog === dialog) closeDeleteModal();
        }, 1600);
      }
    }
    if (!dryRun) {
      const stats = deleteStats(outcome);
      const failures = outcome.results.filter(
        (result) => result.status === "failed" || result.status === "blocked",
      ).length;
      if (failures) toast(t("delete.failed_targets", { count: failures }), "error");
      else toast(t("delete.removed_toast", { count: stats.count }), "success");
      refreshAfterDelete(outcome, dialog);
    }
  } catch (error) {
    toast(String(error && error.message ? error.message : error), "error");
    if (state.deleteDialog === dialog) {
      $("btn-delete-confirm").disabled = !dialog.canConfirm;
      $("btn-dry-run").disabled = false;
    }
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
}

function refreshAfterDelete(outcome, dialog) {
  const rootNode = state.rootId !== null ? state.nodes.get(state.rootId)?.node : null;
  const removedRoot = dialog.entryIds.includes(state.rootId) && outcome.results.some(
    (result) => result.path === rootNode?.path && (result.status === "trashed" || result.status === "deleted"),
  );
  if (removedRoot || !rootNode) {
    setTimeout(() => showScreen("start"), 1400);
    return;
  }
  const rootPath = rootNode.path;
  const deletedScanId = dialog.scanId;
  if (state.refreshTimer) clearTimeout(state.refreshTimer);
  state.refreshTimer = setTimeout(() => {
    state.refreshTimer = null;
    if (isStaleScan(deletedScanId) || state.scanning) return;
    startScan(rootPath);
  }, 700);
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
  const currentIndex = state.entries.findIndex((node) => node.id === state.selectedId);
  let next = currentIndex < 0 ? (delta > 0 ? 0 : state.entries.length - 1) : currentIndex + delta;
  next = Math.max(0, Math.min(state.entries.length - 1, next));
  selectNode(state.entries[next].id, true);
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
  const listMore = $("btn-list-more");
  if (listMore) listMore.addEventListener("click", loadMoreList);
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
    const root = state.rootId !== null ? state.nodes.get(state.rootId)?.node : null;
    if (root && root.path) startScan(root.path);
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
    updateTileDecorations();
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
    if (node) toggleMark(node.id);
  });
  document.querySelectorAll("[data-export]").forEach((button) => {
    button.addEventListener("click", () => exportAs(button.dataset.export));
  });

  $("btn-delete-close").addEventListener("click", closeDeleteModal);
  $("btn-delete-cancel").addEventListener("click", closeDeleteModal);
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
    const hovered = rect && isEntryId(rect.id) ? rect.id : null;
    if (state.view === "mosaic" && state.hoverId !== hovered) {
      state.hoverId = hovered;
      drawView();
    }
    if (!rect) {
      tooltip.classList.add("hidden");
      return;
    }
    const hoveredNode = isEntryId(rect.id) ? state.nodes.get(rect.id)?.node : null;
    tooltip.textContent = t("toast.tooltip", {
      path: (hoveredNode && hoveredNode.path) || rect.path || t("view.other"),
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
    if (state.hoverId !== null && state.hoverId !== undefined) {
      state.hoverId = null;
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
    if (rect && isEntryId(rect.id)) selectNode(rect.id, true);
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
      closeDeleteModal();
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
      if (state.entries.length) selectNode(state.entries[0].id, true);
      break;
    case "G":
      if (state.entries.length) selectNode(state.entries[state.entries.length - 1].id, true);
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
      if (state.selectedId !== null && state.selectedId !== undefined) toggleMark(state.selectedId);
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

async function setupScanEventListeners() {
  await listen("scan-progress", (event) => {
    const payload = event.payload || {};
    if (state.scanning && String(payload.scanId) === currentScanId()) {
      updateProgress(payload.progress || {});
    }
  });
  await listen("scan-entries", (event) => {
    receiveLiveBatch(event.payload || {});
  });
}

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

  const scanButton = $("btn-scan");
  state.listenersReady = false;
  if (scanButton) scanButton.disabled = true;
  try {
    await setupScanEventListeners();
    state.listenersReady = true;
    if (scanButton) scanButton.disabled = false;
  } catch (error) {
    state.listenersReady = false;
    if (scanButton) scanButton.disabled = true;
    toast(t("toast.bridge_unavailable", { error }), "error");
  }
  setScanControls();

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
  } catch (error) {
    toast(t("toast.bridge_unavailable", { error }), "error");
  }
}

document.addEventListener("DOMContentLoaded", init);
