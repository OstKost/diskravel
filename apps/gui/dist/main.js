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
  if ($("btn-lang")) $("btn-lang").textContent = currentLang === "ru" ? "EN" : "RU";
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
  query: "",
  caseSensitive: false,
  globalSearch: false,
  filters: { kind: "all", minSize: 0, ext: "", hidden: "all", symlink: "all" },
  zoom: { scale: 1, x: 0, y: 0 },
  layout: [],
  dragging: null,
  hoverPath: null,
  plan: null,
  deleteTargets: [],
  deletePermanent: false,
};

const PALETTE = [
  "#22d3ee", "#38bdf8", "#818cf8", "#a78bfa", "#f472b6",
  "#fb7185", "#fbbf24", "#34d399", "#2dd4bf", "#60a5fa",
  "#c084fc", "#f97316",
];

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
  return PALETTE[hash % PALETTE.length];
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
  document.documentElement.dataset.theme = theme;
  localStorage.setItem("diskravel-theme", theme);
}

function toggleTheme() {
  applyTheme(document.documentElement.dataset.theme === "dark" ? "light" : "dark");
  if (state.report) drawTreemap();
}

/* ------------------------------------------------------------- ui preferences */

function loadUiPreferences() {
  try {
    const saved = JSON.parse(localStorage.getItem("diskravel-ui") || "{}");
    if (saved.sortKey) state.sortKey = saved.sortKey;
    if (saved.sortOrder === "asc" || saved.sortOrder === "desc") state.sortOrder = saved.sortOrder;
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
  showScreen("scan");
  $("scan-title").textContent = t("scan.title");
  $("scan-path").textContent = path;
  $("scan-files").textContent = "0";
  $("scan-bytes").textContent = "0 B";
  $("scan-speed").textContent = "0";
  $("scan-errors").textContent = "0";
  $("scan-current").textContent = "";
  try {
    const report = await invoke("scan", { path, options: scanOptions() });
    setReport(report);
    saveRecent(path, report.totals.size);
    showScreen("browser");
    toast(
      t("scan.toast", {
        files: report.totals.files.toLocaleString(),
        size: human(report.totals.size),
      }),
      "success",
    );
  } catch (error) {
    showScreen("start");
    toast(String(error), "error");
  }
}

function updateProgress(progress) {
  if ($("screen-scan").classList.contains("hidden")) return;
  $("scan-files").textContent = Number(progress.filesScanned || 0).toLocaleString();
  $("scan-bytes").textContent = human(progress.bytesScanned || 0);
  $("scan-speed").textContent = Math.round(progress.filesPerSecond || 0).toLocaleString();
  $("scan-errors").textContent = Number(progress.errors || 0).toLocaleString();
  $("scan-current").textContent = progress.currentPath || "";
  if (progress.cancelled) $("scan-title").textContent = t("scan.cancelling");
}

function setReport(report) {
  state.report = report;
  state.nodes.clear();
  state.marked.clear();
  state.selectedPath = null;
  state.query = "";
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
  const entries = visibleEntries();
  state.entries = entries;
  if (state.selectedPath && !state.nodes.has(state.selectedPath)) state.selectedPath = null;

  $("center-title").textContent = state.query && state.globalSearch
    ? t("browser.search_title", { count: entries.length })
    : t("browser.entries_title", { path: state.currentPath, count: entries.length });
  $("list-title").textContent = state.query && state.globalSearch
    ? t("browser.search_results")
    : directoryName(current) || t("browser.contents");
  $("list-count").textContent = `${entries.length} / ${(current?.children || []).length}`;

  renderList(entries);
  renderDetails();
  renderMarkBar();
  drawTreemap();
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

function renderList(entries) {
  const container = $("file-list");
  container.replaceChildren();

  if (!entries.length) {
    const empty = document.createElement("p");
    empty.className = "muted tiny";
    empty.style.padding = "14px";
    empty.textContent = t("browser.empty_list");
    container.append(empty);
    return;
  }

  for (const node of entries) {
    const row = document.createElement("div");
    row.className = "row";
    row.setAttribute("role", "option");
    row.dataset.path = node.path;
    if (node.path === state.selectedPath) row.classList.add("selected");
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

  const selected = container.querySelector(".row.selected");
  if (selected) selected.scrollIntoView({ block: "nearest" });
}

function selectNode(path, scroll = true) {
  state.selectedPath = path;
  for (const row of $("file-list").querySelectorAll(".row")) {
    row.classList.toggle("selected", row.dataset.path === path);
  }
  if (scroll) {
    const row = $("file-list").querySelector(`.row[data-path="${cssEscape(path)}"]`);
    if (row) row.scrollIntoView({ block: "nearest" });
  }
  renderDetails();
  drawTreemap();
}

function cssEscape(value) {
  return window.CSS && CSS.escape ? CSS.escape(value) : String(value).replace(/"/g, '\\"');
}

function navigateTo(path, selectPath) {
  if (!state.nodes.has(path)) return;
  state.currentPath = path;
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
  renderList(state.entries);
  renderMarkBar();
  renderDetails();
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

function drawTreemap() {
  if (!state.report) return;
  const { canvas, width, height, ratio } = resetCanvasSize();
  const context = canvas.getContext("2d");
  context.setTransform(ratio, 0, 0, ratio, 0, 0);
  context.clearRect(0, 0, width, height);

  const entries = state.entries
    .filter((node) => node.size > 0)
    .sort((a, b) => b.size - a.size);

  state.layout = [];
  partition(entries, 0, 0, width, height, state.layout);
  $("empty-map").classList.toggle("hidden", entries.length > 0);

  context.save();
  context.translate(state.zoom.x, state.zoom.y);
  context.scale(state.zoom.scale, state.zoom.scale);
  const borderColor =
    getComputedStyle(document.documentElement).getPropertyValue("--bg").trim() || "#0b1120";

  for (const rect of state.layout) {
    const color = colorFor(rect);
    context.globalAlpha = 0.82;
    context.fillStyle = color;
    context.fillRect(rect.x, rect.y, rect.w, rect.h);
    context.globalAlpha = 1;
    context.strokeStyle = borderColor;
    context.lineWidth = 1;
    context.strokeRect(rect.x + 0.5, rect.y + 0.5, Math.max(0, rect.w - 1), Math.max(0, rect.h - 1));

    if (rect.path === state.selectedPath) {
      context.strokeStyle = "#f8fafc";
      context.lineWidth = 2.5;
      context.strokeRect(rect.x + 1.5, rect.y + 1.5, Math.max(0, rect.w - 3), Math.max(0, rect.h - 3));
    } else if (state.marked.has(rect.path)) {
      context.strokeStyle = "#fbbf24";
      context.lineWidth = 2;
      context.strokeRect(rect.x + 1.5, rect.y + 1.5, Math.max(0, rect.w - 3), Math.max(0, rect.h - 3));
    }

    if (rect.w > 64 && rect.h > 30) {
      context.save();
      context.beginPath();
      context.rect(rect.x + 3, rect.y + 2, rect.w - 6, rect.h - 4);
      context.clip();
      context.fillStyle = "rgba(2, 6, 23, 0.82)";
      const name = rect.name || baseName(rect.path);
      context.font = "600 12px ui-monospace, Menlo, monospace";
      context.fillText(truncate(context, name, rect.w - 10), rect.x + 6, rect.y + 17);
      if (rect.h > 44) {
        context.font = "11px ui-monospace, Menlo, monospace";
        context.fillText(human(rect.size), rect.x + 6, rect.y + 32);
      }
      context.restore();
    }
  }

  context.restore();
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
  for (let i = state.layout.length - 1; i >= 0; i -= 1) {
    const rect = state.layout[i];
    if (x >= rect.x && x <= rect.x + rect.w && y >= rect.y && y <= rect.y + rect.h) return rect;
  }
  return null;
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
  $("btn-cancel").addEventListener("click", () => invoke("cancel_scan"));
  $("btn-theme").addEventListener("click", toggleTheme);
  $("btn-lang").addEventListener("click", () => {
    setLanguage(currentLang === "ru" ? "en" : "ru");
  });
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
    renderList(state.entries);
    renderMarkBar();
    renderDetails();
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
    if (state.dragging) {
      const dx = event.clientX - state.dragging.x;
      const dy = event.clientY - state.dragging.y;
      if (Math.abs(dx) + Math.abs(dy) > 3) state.dragging.moved = true;
      state.zoom.x = state.dragging.originX + dx;
      state.zoom.y = state.dragging.originY + dy;
      drawTreemap();
      return;
    }
    const point = canvasPoint(event);
    const rect = hitTest(point.baseX, point.baseY);
    const tooltip = $("tooltip");
    if (!rect) {
      tooltip.classList.add("hidden");
      return;
    }
    tooltip.textContent = t("toast.tooltip", {
      path: rect.path,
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
  });

  canvas.addEventListener("mousedown", (event) => {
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
    if (!dragging || dragging.moved) return;
    const point = canvasPoint(event);
    const rect = hitTest(point.baseX, point.baseY);
    if (rect) selectNode(rect.path, true);
  });

  canvas.addEventListener("dblclick", (event) => {
    const point = canvasPoint(event);
    const rect = hitTest(point.baseX, point.baseY);
    if (rect) openNode(rect);
  });

  canvas.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      const point = canvasPoint(event);
      const factor = event.deltaY < 0 ? 1.15 : 0.87;
      const next = Math.min(8, Math.max(1, state.zoom.scale * factor));
      state.zoom.x = point.x - point.baseX * next;
      state.zoom.y = point.y - point.baseY * next;
      state.zoom.scale = next;
      drawTreemap();
    },
    { passive: false },
  );

  document.addEventListener("keydown", handleKey);
  window.addEventListener("resize", () => state.report && drawTreemap());

  if (window.ResizeObserver) {
    new ResizeObserver(() => state.report && drawTreemap()).observe($("canvas-wrap"));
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
    case "ArrowDown":
      event.preventDefault();
      moveSelection(1);
      break;
    case "k":
    case "ArrowUp":
      event.preventDefault();
      moveSelection(-1);
      break;
    case "g":
      if (state.entries.length) selectNode(state.entries[0].path, true);
      break;
    case "G":
      if (state.entries.length) selectNode(state.entries[state.entries.length - 1].path, true);
      break;
    case "Enter":
    case "ArrowRight":
    case "l": {
      const node = selectedOrCurrent();
      if (node) openNode(node);
      break;
    }
    case "Backspace":
    case "ArrowLeft":
    case "h":
      event.preventDefault();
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
    await listen("scan-progress", (event) => updateProgress(event.payload || {}));
  } catch (error) {
    toast(t("toast.bridge_unavailable", { error }), "error");
  }
}

document.addEventListener("DOMContentLoaded", init);
