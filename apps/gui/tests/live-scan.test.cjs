const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const path = require("node:path");

const MAIN_JS = fs.readFileSync(path.join(__dirname, "../dist/main.js"), "utf8");
const EN_LOCALE = JSON.parse(
  fs.readFileSync(path.join(__dirname, "../dist/locales/en.json"), "utf8"),
);

const entry = (id, parent, pathValue, kind, size = 0, files = 0) => ({
  type: "entry",
  root: parent === null,
  parent,
  node: {
    id,
    path: pathValue,
    name: pathValue.split("/").pop() || pathValue,
    kind,
    size,
    apparent_size: size,
    files,
    dirs: 0,
    depth: parent === null ? 0 : 1,
    modified_unix: null,
    hidden: false,
    symlink: false,
    skipped: false,
    hard_link_duplicate: false,
    issue: null,
    children: [],
  },
});

const issue = (id, message = "denied") => ({
  type: "issue",
  id,
  skipped: true,
  issue: id === null ? null : { kind: "Io", message },
});

function makeCoreContext() {
  let handler = null;
  const calls = [];
  const context = vm.createContext({
    window: {
      __TAURI__: {
        core: {
          invoke(command, args) {
            calls.push({ command, args });
            return handler ? handler(command, args) : Promise.resolve({});
          },
        },
        event: { listen() {} },
      },
    },
    document: { addEventListener() {} },
    setTimeout() { return 1; },
    clearTimeout() {},
    console,
    Intl,
    Date,
    Math,
    Promise,
    Set,
    Map,
    Number,
    String,
    Boolean,
    Array,
    Object,
    JSON,
    Error,
  });
  vm.runInContext(MAIN_JS, context);
  return {
    context,
    calls,
    setHandler(next) { handler = next; },
  };
}

function createFakeDom() {
  const elements = new Map();
  let timerId = 0;
  let invokeHandler = null;
  const calls = [];

  class ClassList {
    constructor(element) {
      this.element = element;
      this.classes = new Set();
    }
    add(...names) {
      for (const name of names) if (name) this.classes.add(name);
    }
    remove(...names) {
      for (const name of names) this.classes.delete(name);
    }
    toggle(name, force) {
      const next = force === undefined ? !this.classes.has(name) : Boolean(force);
      if (next) this.classes.add(name);
      else this.classes.delete(name);
      return next;
    }
    contains(name) {
      return this.classes.has(name);
    }
  }

  function matchesSelector(element, selector) {
    return selector.split(",").some((raw) => {
      let part = raw.trim();
      if (!part) return false;
      const dataMatch = part.match(/\[data-id="([^"]*)"\]/);
      if (dataMatch) {
        if (String(element.dataset.id) !== dataMatch[1]) return false;
        part = part.replace(/\[data-id="[^"]*"\]/, "");
      }
      const idMatch = part.match(/^#([\w-]+)/);
      if (idMatch) {
        if (element.id !== idMatch[1]) return false;
        part = part.replace(/^#[\w-]+/, "");
      }
      const attrMatch = part.match(/^\[([\w-]+)\]$/);
      if (attrMatch) return Object.prototype.hasOwnProperty.call(element, attrMatch[1]);
      const classes = part.match(/\.[\w-]+/g) || [];
      for (const name of classes) {
        if (!element.classList.contains(name.slice(1))) return false;
      }
      part = part.replace(/\.[\w-]+/g, "").trim();
      if (part && part !== "*" && element.tagName.toLowerCase() !== part.toLowerCase()) {
        return false;
      }
      return true;
    });
  }

  function collect(root, selector, out = []) {
    for (const child of root.childNodes) {
      if (!child || child.__fragment) continue;
      if (matchesSelector(child, selector)) out.push(child);
      collect(child, selector, out);
    }
    return out;
  }

  class FakeElement {
    constructor(tagName, id = "") {
      this.tagName = String(tagName || "div").toUpperCase();
      this.id = id;
      this.childNodes = [];
      this.parentNode = null;
      this.dataset = {};
      this.style = {};
      this.attributes = {};
      this.listeners = new Map();
      this.classList = new ClassList(this);
      this.textContent = "";
      this.value = "";
      this.checked = false;
      this.disabled = false;
      this.width = 0;
      this.height = 0;
      this.clientWidth = 800;
      this.clientHeight = 600;
      this.offsetWidth = 100;
      this.offsetHeight = 50;
      this.scrollTop = 0;
      this.title = "";
    }
    get className() {
      return [...this.classList.classes].join(" ");
    }
    set className(value) {
      this.classList.classes = new Set(String(value || "").split(/\s+/).filter(Boolean));
    }
    get children() {
      return this.childNodes.filter((node) => node && !node.__fragment);
    }
    set innerHTML(value) {
      if (!value) this.childNodes = [];
    }
    append(...nodes) {
      for (const node of nodes) {
        if (!node) continue;
        if (node.__fragment) {
          this.append(...node.childNodes);
        } else {
          if (node.parentNode) node.remove();
          node.parentNode = this;
          this.childNodes.push(node);
        }
      }
    }
    appendChild(node) {
      this.append(node);
      return node;
    }
    replaceChildren(...nodes) {
      for (const child of this.childNodes) child.parentNode = null;
      this.childNodes = [];
      this.append(...nodes);
    }
    before(node) {
      const parent = this.parentNode;
      if (!parent) return;
      const index = parent.childNodes.indexOf(this);
      const items = node.__fragment ? node.childNodes.slice() : [node];
      for (const item of items) {
        item.parentNode = parent;
      }
      parent.childNodes.splice(index, 0, ...items);
    }
    remove() {
      const parent = this.parentNode;
      if (!parent) return;
      parent.childNodes = parent.childNodes.filter((node) => node !== this);
      this.parentNode = null;
    }
    addEventListener(type, listener) {
      if (!this.listeners.has(type)) this.listeners.set(type, []);
      this.listeners.get(type).push(listener);
    }
    dispatch(type, event = {}) {
      for (const listener of this.listeners.get(type) || []) {
        listener({ target: this, stopPropagation() {}, preventDefault() {}, ...event });
      }
    }
    setAttribute(name, value) {
      this.attributes[name] = String(value);
    }
    getAttribute(name) {
      return this.attributes[name] ?? null;
    }
    querySelectorAll(selector) {
      return collect(this, selector);
    }
    querySelector(selector) {
      return collect(this, selector)[0] || null;
    }
    scrollIntoView() {}
    focus() {}
    blur() {}
    getBoundingClientRect() {
      return { left: 0, top: 0, width: 800, height: 600 };
    }
    getContext() {
      if (!this.context2d) {
        this.context2d = {
          setTransform() {}, clearRect() {}, save() {}, restore() {}, translate() {},
          scale() {}, beginPath() {}, moveTo() {}, lineTo() {}, arcTo() {}, closePath() {},
          fill() {}, stroke() {}, arc() {}, fillText() {}, strokeRect() {}, rect() {},
          measureText(text) { return { width: String(text).length * 6 }; },
        };
      }
      return this.context2d;
    }
  }

  function makeFragment() {
    return {
      __fragment: true,
      childNodes: [],
      append(...nodes) {
        for (const node of nodes) {
          if (!node) continue;
          if (node.__fragment) this.append(...node.childNodes);
          else this.childNodes.push(node);
        }
      },
    };
  }

  function getElement(id) {
    if (id === "phrase-input" && !elements.has(id)) return null;
    if (!elements.has(id)) {
      const tag = id === "treemap" ? "canvas" : id.endsWith("-input") || id === "path-input" ? "input" : "div";
      const element = new FakeElement(tag, id);
      elements.set(id, element);
      if (id === "path-input") element.value = "";
      if (id === "opt-depth" || id === "opt-workers") element.value = "";
      if (id === "opt-hidden") element.checked = true;
    }
    return elements.get(id);
  }

  const folderStripHead = new FakeElement("div");
  const document = {
    documentElement: new FakeElement("html"),
    body: new FakeElement("body"),
    getElementById(id) {
      if (id === "phrase-input") return elements.get(id) || null;
      return getElement(id);
    },
    createElement: (tag) => new FakeElement(tag),
    createDocumentFragment: makeFragment,
    addEventListener() {},
    querySelector(selector) {
      if (selector === ".folder-strip-head") return folderStripHead;
      if (selector.startsWith("#")) return getElement(selector.slice(1));
      return null;
    },
    querySelectorAll(selector) {
      if (selector.includes("#btn-trash")) return [getElement("btn-trash"), getElement("btn-permanent")];
      if (selector.includes("#btn-rescan")) return [getElement("btn-rescan")];
      if (selector === "[data-export]") return [];
      const parts = selector.split(",").map((part) => part.trim());
      if (parts.every((part) => part.startsWith("#"))) {
        return parts.map((part) => getElement(part.slice(1)));
      }
      return [];
    },
  };
  document.documentElement.dataset.theme = "dark";

  const localStorage = {
    store: new Map(),
    getItem(key) { return this.store.has(key) ? this.store.get(key) : null; },
    setItem(key, value) { this.store.set(key, String(value)); },
  };

  const window = {
    __TAURI__: {
      core: {
        invoke(command, args) {
          calls.push({ command, args });
          return invokeHandler ? invokeHandler(command, args) : Promise.resolve({});
        },
      },
      event: { listen() {} },
    },
    devicePixelRatio: 1,
    addEventListener() {},
    matchMedia: () => ({ matches: false }),
    CSS: { escape: (value) => String(value) },
  };

  const context = vm.createContext({
    window,
    document,
    localStorage,
    navigator: { language: "en-US" },
    getComputedStyle: () => ({ getPropertyValue: () => "" }),
    setTimeout() { timerId += 1; return timerId; },
    clearTimeout() {},
    fetch: async () => ({ ok: false, status: 404 }),
    console,
    Intl,
    Date,
    Math,
    Promise,
    Set,
    Map,
    Number,
    String,
    Boolean,
    Array,
    Object,
    JSON,
    Error,
  });
  vm.runInContext(MAIN_JS, context);
  vm.runInContext(`messages = ${JSON.stringify(EN_LOCALE)}; fallbackMessages = messages;`, context);
  return {
    context,
    calls,
    getElement,
    setHandler(next) { invokeHandler = next; },
  };
}

(async () => {
  // EntryId identity (including zero), incremental aggregation, and issue ids.
  {
    const { context } = makeCoreContext();
    vm.runInContext(`
      state.scanning = true;
      state.scanGeneration = 1;
      state.report = { roots: [], totals: { size: 0, files: 0, dirs: 0, issues: 0 } };
      state.recoveryDeferred = true;
    `, context);
    vm.runInContext(
      `applyLiveEntries(${JSON.stringify([
        entry(0, null, "/root", "directory"),
        entry(1, 0, "/root/a", "directory"),
        entry(2, 1, "/root/a/file", "file", 42, 1),
      ])})`,
      context,
    );
    assert.equal(vm.runInContext("applyTreeUpdate(state, " + JSON.stringify(issue(1)) + ")", context), true);
    assert.equal(vm.runInContext("state.rootId", context), 0);
    assert.equal(vm.runInContext("state.currentId", context), 0);
    assert.equal(vm.runInContext("state.nodes.get(0).node.size", context), 42);
    assert.equal(vm.runInContext("state.nodes.get(0).node.files", context), 1);
    assert.equal(vm.runInContext("state.nodes.get(0).node.dirs", context), 1);
    assert.equal(vm.runInContext("state.nodes.get(1).node.files", context), 1);
    assert.equal(vm.runInContext("state.report.totals.dirs", context), 1);
    assert.equal(vm.runInContext("state.nodes.get(1).node.issue.message", context), "denied");
    assert.equal(vm.runInContext("state.nodes.get(1).node.skipped", context), true);
    vm.runInContext("state.selectedId = 0; state.marked.add(0);", context);
    assert.equal(JSON.stringify(vm.runInContext("deleteTargets()", context)), "[0]");
  }

  // Out-of-order batches drain once the gap fills; stale scan ids/duplicates are ignored.
  {
    const { context } = makeCoreContext();
    vm.runInContext(`
      state.scanning = true;
      state.scanGeneration = 2;
      state.report = { roots: [], totals: { size: 0, files: 0, dirs: 0, issues: 0 } };
      state.recoveryDeferred = true;
    `, context);
    vm.runInContext(`
      receiveLiveBatch({ scanId: "1", sequence: 1, updates: [] });
      receiveLiveBatch({ scanId: "2", sequence: 2, updates: ${JSON.stringify([
        entry(2, 1, "/root/a/file", "file", 5, 1),
      ])} });
    `, context);
    assert.equal(vm.runInContext("state.nodes.size", context), 0);
    vm.runInContext(
      `receiveLiveBatch({ scanId: "2", sequence: 1, updates: ${JSON.stringify([
        entry(0, null, "/root", "directory"),
        entry(1, 0, "/root/a", "directory"),
      ])} });`,
      context,
    );
    assert.equal(vm.runInContext("state.nodes.get(0).node.size", context), 5);
    assert.equal(vm.runInContext("state.nodes.get(2).node.size", context), 5);
    assert.equal(vm.runInContext("state.liveBatches.size", context), 2);
    vm.runInContext(`
      receiveLiveBatch({ scanId: "2", sequence: 2, updates: ${JSON.stringify([
        entry(3, 0, "/root/late", "file", 99, 1),
      ])} });
      receiveLiveBatch({ scanId: "1", sequence: 3, updates: ${JSON.stringify([
        entry(3, 0, "/root/old", "file", 99, 1),
      ])} });
    `, context);
    assert.equal(vm.runInContext("state.nodes.has(3)", context), false);
    assert.equal(vm.runInContext("state.nodes.get(0).node.size", context), 5);
  }

  // Malformed/inconsistent updates flag recovery; null issue ids are tolerated.
  {
    const { context } = makeCoreContext();
    vm.runInContext(`
      state.scanning = true;
      state.scanGeneration = 3;
      state.report = { roots: [], totals: { size: 0, files: 0, dirs: 0, issues: 0 } };
      state.recoveryDeferred = true;
      applyLiveEntries(${JSON.stringify([
        entry(0, null, "/root", "directory"),
        entry(1, 0, "/root/a", "directory"),
      ])});
    `, context);
    const badCases = [
      { type: "entry", root: false, parent: "0", node: entry(4, 0, "/root/bad", "file", 1, 1).node },
      { type: "entry", root: false, parent: 99, node: entry(4, 0, "/root/bad", "file", 1, 1).node },
      { type: "entry", root: false, parent: 0, node: entry(1, 0, "/root/dup", "file", 1, 1).node },
      { type: "entry", root: true, parent: 0, node: entry(9, null, "/root", "directory").node },
      { type: "unknown" },
    ];
    for (const bad of badCases) {
      vm.runInContext("state.liveRecoveryRequired = false;", context);
      assert.equal(
        vm.runInContext(`applyLiveEntries(${JSON.stringify([bad])})`, context),
        false,
      );
      assert.equal(vm.runInContext("state.liveRecoveryRequired", context), true);
    }
    assert.equal(
      vm.runInContext("applyTreeUpdate(state, " + JSON.stringify(issue(404)) + ")", context),
      false,
    );
    assert.equal(
      vm.runInContext("applyTreeUpdate(state, " + JSON.stringify(issue(null)) + ")", context),
      true,
    );
  }

  // Recovery replays absolute own contributions into a fresh tree and preserves ids.
  {
    const { context, calls, setHandler } = makeCoreContext();
    vm.runInContext(`
      state.scanning = true;
      state.scanGeneration = 5;
      state.currentScanId = "5";
      state.recoveryDeferred = true;
      state.liveRecoveryRequired = true;
      state.report = { roots: [], cancelled: false, totals: { size: 0, files: 0, dirs: 0, issues: 0 } };
      state.nodes = new Map();
      state.rootId = null;
      applyLiveEntries(${JSON.stringify([
        entry(0, null, "/root", "directory"),
        entry(1, 0, "/root/a", "directory"),
        entry(2, 1, "/root/a/file", "file", 42, 1),
      ])});
      state.currentId = 1;
      state.selectedId = 2;
      state.marked = new Set([0, 2, 99]);
      state.recoveryDeferred = true;
      state.liveRecoveryRequired = true;
    `, context);
    calls.length = 0;
    setHandler((command, args) => {
      assert.equal(command, "list_scan_entries");
      if (args.offset === 0) {
        return Promise.resolve({
          updates: [
            entry(0, null, "/root", "directory"),
            entry(1, 0, "/root/a", "directory"),
            entry(2, 1, "/root/a/file", "file", 10, 1),
          ],
          nextOffset: 3,
        });
      }
      assert.equal(args.offset, 3);
      return Promise.resolve({
        updates: [
          issue(1),
          entry(3, 1, "/root/a/file2", "file", 7, 1),
          entry(4, 0, "/root/b", "file", 3, 1),
        ],
        nextOffset: null,
      });
    });
    const recovered = await vm.runInContext('recoverScan("5")', context);
    assert.equal(recovered.ok, true);
    assert.equal(calls.length, 2);
    assert.equal(JSON.stringify(calls[0].args), JSON.stringify({ scanId: "5", offset: 0 }));
    assert.equal(JSON.stringify(calls[1].args), JSON.stringify({ scanId: "5", offset: 3 }));
    assert.equal(vm.runInContext("state.nodes.get(0).node.size", context), 20);
    assert.equal(vm.runInContext("state.nodes.get(0).node.files", context), 3);
    assert.equal(vm.runInContext("state.nodes.get(1).node.size", context), 17);
    assert.equal(vm.runInContext("state.nodes.get(1).node.issue.message", context), "denied");
    assert.equal(vm.runInContext("state.currentId", context), 1);
    assert.equal(vm.runInContext("state.selectedId", context), 2);
    assert.equal(JSON.stringify(vm.runInContext("[...state.marked]", context)), "[0,2]");
    assert.equal(vm.runInContext("state.liveRecoveryFailed", context), false);
  }

  // Failed/stale recovery keeps partial data and reports failure or stale safely.
  {
    const { context, setHandler } = makeCoreContext();
    vm.runInContext(`
      state.scanning = true;
      state.scanGeneration = 6;
      state.currentScanId = "6";
      state.recoveryDeferred = true;
      state.report = { roots: [], cancelled: false, totals: { size: 0, files: 0, dirs: 0, issues: 0 } };
      applyLiveEntries(${JSON.stringify([
        entry(0, null, "/root", "directory"),
        entry(1, 0, "/root/file", "file", 9, 1),
      ])});
      state.currentId = 0;
      state.selectedId = 1;
      state.marked = new Set([1]);
      state.recoveryDeferred = true;
    `, context);
    setHandler(() => Promise.reject(new Error("stream offline")));
    const failed = await vm.runInContext('recoverScan("6")', context);
    assert.equal(failed.ok, false);
    assert.equal(failed.stale, false);
    assert.equal(vm.runInContext("state.liveRecoveryFailed", context), true);
    assert.equal(vm.runInContext("state.nodes.get(1).node.size", context), 9);
    assert.equal(vm.runInContext("state.currentId", context), 0);
    assert.equal(vm.runInContext("state.selectedId", context), 1);

    vm.runInContext(`
      state.scanGeneration = 7;
      state.currentScanId = "7";
      state.liveRecoveryFailed = false;
      state.liveRecoveryRequired = true;
    `, context);
    setHandler(() => Promise.resolve({
      updates: [entry(0, null, "/root", "directory")],
      nextOffset: null,
    }));
    const stale = await vm.runInContext('recoverScan("6")', context);
    assert.equal(stale.stale, true);
    assert.equal(stale.ok, false);
  }

  // Listener gate: startScan refuses until listeners are ready.
  {
    const env = createFakeDom();
    const { context, calls, setHandler } = env;
    let scanCalls = 0;
    setHandler((command) => {
      if (command === "scan") scanCalls += 1;
      return Promise.resolve({});
    });
    await vm.runInContext('startScan("/root")', context);
    assert.equal(scanCalls, 0);
    assert.equal(vm.runInContext("state.scanning", context), false);
  }

  // Complete live scan uses authoritative report totals and out-of-order batches.
  {
    const env = createFakeDom();
    const { context, calls, setHandler } = env;
    const live = vm.runInContext("receiveLiveBatch", context);
    setHandler((command, args) => {
      if (command === "scan") {
        live({ scanId: args.scanId, sequence: 2, updates: [
          entry(2, 1, "/root/a/file", "file", 10, 1),
        ] });
        live({ scanId: args.scanId, sequence: 1, updates: [
          entry(0, null, "/root", "directory"),
          entry(1, 0, "/root/a", "directory"),
        ] });
        return Promise.resolve({
          cancelled: false,
          batches: 2,
          stream_complete: true,
          totals: { size: 123, apparent_size: 123, files: 9, dirs: 4, issues: 2, skipped: 0 },
        });
      }
      return Promise.resolve({});
    });
    vm.runInContext(`
      state.listenersReady = true;
      state.liveWaitMs = 0;
      state.liveRecoveryFailed = false;
    `, context);
    await vm.runInContext('startScan("/root")', context);
    assert.equal(vm.runInContext("state.scanning", context), false);
    assert.equal(vm.runInContext("state.streamComplete", context), true);
    assert.equal(vm.runInContext("state.liveRecoveryFailed", context), false);
    assert.equal(vm.runInContext("state.report.totals.size", context), 123);
    assert.equal(vm.runInContext("state.nodes.get(0).node.size", context), 10);
    assert.equal(env.getElement("btn-trash").disabled, false);
    assert.equal(env.getElement("btn-permanent").disabled, false);
    assert.equal(env.getElement("scan-incomplete").classList.contains("hidden"), true);
    assert.equal(calls.filter((call) => call.command === "scan").length, 1);
  }

  // Missing/lost stream batches recover via list_scan_entries pages; authoritative totals win.
  {
    const env = createFakeDom();
    const { context, calls, setHandler } = env;
    const listOffsets = [];
    setHandler((command, args) => {
      if (command === "scan") {
        return Promise.resolve({
          cancelled: false,
          batches: 3,
          entry_count: 4,
          stream_complete: true,
          totals: { size: 999, apparent_size: 999, files: 5, dirs: 2, issues: 1, skipped: 0 },
        });
      }
      if (command === "list_scan_entries") {
        listOffsets.push(args.offset);
        if (args.offset === 0) {
          return Promise.resolve({
            updates: [
              entry(0, null, "/root", "directory"),
              entry(1, 0, "/root/a", "directory"),
              entry(2, 1, "/root/a/file", "file", 10, 1),
            ],
            nextOffset: 3,
          });
        }
        return Promise.resolve({
          updates: [issue(1), entry(3, 1, "/root/a/file2", "file", 5, 1)],
          nextOffset: null,
        });
      }
      return Promise.resolve({});
    });
    vm.runInContext(`
      state.listenersReady = true;
      state.liveWaitMs = 0;
      state.liveRecoveryFailed = false;
    `, context);
    await vm.runInContext('startScan("/root")', context);
    assert.equal(JSON.stringify(listOffsets), "[0,3]");
    assert.equal(vm.runInContext("state.streamComplete", context), true);
    assert.equal(vm.runInContext("state.liveRecoveryFailed", context), false);
    assert.equal(vm.runInContext("state.nodes.get(0).node.size", context), 15);
    assert.equal(vm.runInContext("state.report.totals.size", context), 999);
    assert.equal(env.getElement("scan-incomplete").classList.contains("hidden"), true);
    assert.ok(calls.some((call) => call.command === "list_scan_entries"));
  }

  // Failed recovery keeps partial UI, reports localized warning and disables deletion.
  {
    const env = createFakeDom();
    const { context, setHandler } = env;
    const live = vm.runInContext("receiveLiveBatch", context);
    setHandler((command, args) => {
      if (command === "scan") {
        live({ scanId: args.scanId, sequence: 1, updates: [
          entry(0, null, "/root", "directory"),
          entry(1, 0, "/root/file", "file", 7, 1),
        ] });
        return Promise.resolve({
          cancelled: false,
          batches: 1,
          stream_complete: false,
          totals: { size: 7, apparent_size: 7, files: 1, dirs: 4, issues: 0, skipped: 0 },
        });
      }
      if (command === "list_scan_entries") return Promise.reject(new Error("recovery failed"));
      return Promise.resolve({});
    });
    vm.runInContext(`
      state.listenersReady = true;
      state.liveWaitMs = 0;
      state.liveRecoveryFailed = false;
    `, context);
    await vm.runInContext('startScan("/root")', context);
    assert.equal(vm.runInContext("state.scanning", context), false);
    assert.equal(vm.runInContext("state.streamComplete", context), false);
    assert.equal(vm.runInContext("state.liveRecoveryFailed", context), true);
    assert.equal(vm.runInContext("state.nodes.get(1).node.size", context), 7);
    const warning = env.getElement("scan-incomplete");
    assert.equal(warning.classList.contains("hidden"), false);
    assert.equal(warning.textContent, EN_LOCALE.scan.recovery_failed);
    assert.equal(env.getElement("btn-trash").disabled, true);
    assert.equal(env.getElement("btn-permanent").disabled, true);
  }

  // Cancellation before the root arrives leaves no recoverable entries.
  {
    const env = createFakeDom();
    env.setHandler((command) => {
      assert.equal(command, "scan");
      return Promise.resolve({ cancelled: true, batches: 0, entry_count: 0, stream_complete: true });
    });
    vm.runInContext("state.listenersReady = true;", env.context);
    await vm.runInContext('startScan("/root")', env.context);
    assert.equal(env.getElement("scan-stopped").classList.contains("hidden"), false);
    assert.equal(env.getElement("scan-incomplete").classList.contains("hidden"), true);
    assert.equal(env.getElement("btn-trash").disabled, true);
  }

  // Delete contract: preview_delete/delete use scanId + EntryIds and dialog is bound to scan.
  {
    const env = createFakeDom();
    const { context, calls, setHandler } = env;
    vm.runInContext(`
      state.scanning = true;
      state.scanGeneration = 3;
      state.currentScanId = "3";
      state.report = { roots: [], cancelled: false, totals: { size: 10, files: 1, dirs: 1, issues: 0 } };
      state.recoveryDeferred = true;
      applyLiveEntries(${JSON.stringify([
        entry(0, null, "/root", "directory"),
        entry(1, 0, "/root/a", "directory"),
        entry(2, 1, "/root/a/file", "file", 10, 1),
      ])});
      state.scanning = false;
      state.listenersReady = true;
      state.streamComplete = true;
      state.liveRecoveryFailed = false;
      state.selectedId = 0;
      state.marked = new Set();
    `, context);
    const plan = {
      targets: [{ path: "/root", size: 10, risk: "low", blocked: null, warnings: [] }],
      total_size: 10,
      total_files: 1,
      total_dirs: 1,
      blocked: 0,
      executable: true,
      requires_phrase: false,
    };
    setHandler((command) => {
      if (command === "preview_delete") return Promise.resolve(plan);
      if (command === "delete") {
        return Promise.resolve({
          dry_run: false,
          total_size: 10,
          journal_error: null,
          results: [{ path: "/root", status: "deleted", size: 10 }],
        });
      }
      return Promise.resolve({});
    });
    await vm.runInContext("openDelete(false)", context);
    const preview = calls.find((call) => call.command === "preview_delete");
    assert.ok(preview);
    assert.equal(JSON.stringify(preview.args), JSON.stringify({ scanId: "3", entryIds: [0], permanent: false }));
    assert.equal("paths" in preview.args, false);
    assert.equal(env.getElement("delete-modal").classList.contains("hidden"), false);
    assert.equal(vm.runInContext("state.deleteDialog.scanId", context), "3");

    await vm.runInContext("runDelete(false)", context);
    const remove = calls.find((call) => call.command === "delete");
    assert.ok(remove);
    assert.equal(JSON.stringify(remove.args), JSON.stringify({
      scanId: "3",
      entryIds: [0],
      permanent: false,
      dryRun: false,
      confirmation: null,
      journal: null,
    }));
    assert.equal("paths" in remove.args, false);

    // A dialog previewed for scan 3 cannot execute after the scan generation changes.
    setHandler(() => Promise.resolve(plan));
    await vm.runInContext("openDelete(true)", context);
    const deletesBefore = calls.filter((call) => call.command === "delete").length;
    vm.runInContext("state.scanGeneration = 4;", context);
    await vm.runInContext("runDelete(false)", context);
    assert.equal(calls.filter((call) => call.command === "delete").length, deletesBefore);
    assert.equal(env.getElement("delete-modal").classList.contains("hidden"), true);
  }

  // Stale preview response is discarded after a scan restart/generation change.
  {
    const env = createFakeDom();
    const { context, setHandler } = env;
    vm.runInContext(`
      state.scanning = true;
      state.scanGeneration = 8;
      state.currentScanId = "8";
      state.report = { roots: [], cancelled: false, totals: { size: 1, files: 1, dirs: 0, issues: 0 } };
      state.recoveryDeferred = true;
      applyLiveEntries(${JSON.stringify([
        entry(0, null, "/root", "directory"),
        entry(1, 0, "/root/file", "file", 1, 1),
      ])});
      state.scanning = false;
      state.listenersReady = true;
      state.streamComplete = true;
      state.selectedId = 1;
      state.marked = new Set();
    `, context);
    env.getElement("delete-modal").classList.add("hidden");
    let resolvePreview;
    setHandler((command) => {
      if (command === "preview_delete") {
        return new Promise((resolve) => { resolvePreview = resolve; });
      }
      return Promise.resolve({});
    });
    const pending = vm.runInContext("openDelete(false)", context);
    vm.runInContext("state.scanGeneration = 9;", context);
    resolvePreview({
      targets: [{ path: "/root/file", size: 1, risk: "low", blocked: null, warnings: [] }],
      total_size: 1, total_files: 1, total_dirs: 0, blocked: 0, executable: true, requires_phrase: false,
    });
    await pending;
    assert.equal(vm.runInContext("state.deleteDialog", context), null);
    assert.equal(env.getElement("delete-modal").classList.contains("hidden"), true);
  }

  // Broad directory: bounded list/grid/tile rendering, explicit load more, ids/marking/filtering.
  {
    const env = createFakeDom();
    const { context } = env;
    const updates = [entry(0, null, "/root", "directory")];
    for (let index = 1; index <= 450; index += 1) {
      updates.push(entry(index, 0, `/root/file-${index}.txt`, "file", index, 1));
    }
    vm.runInContext(`
      state.scanning = true;
      state.scanGeneration = 11;
      state.currentScanId = "11";
      state.report = { roots: [], cancelled: false, totals: { size: 0, files: 0, dirs: 0, issues: 0 } };
      state.recoveryDeferred = true;
      applyLiveEntries(${JSON.stringify(updates)});
      state.scanning = false;
      state.listenersReady = true;
      state.streamComplete = true;
      state.liveRecoveryFailed = false;
      state.scanGeneration = 11;
      state.currentScanId = "11";
      state.currentId = 0;
      state.selectedId = null;
      state.layout = "list";
      renderBrowser();
    `, context);
    const fileList = env.getElement("file-list");
    const rows = () => fileList.querySelectorAll(".row");
    assert.equal(vm.runInContext("state.entries.length", context), 450);
    assert.equal(rows().length, 200);
    const more = env.getElement("btn-list-more");
    assert.equal(more.classList.contains("hidden"), false);
    assert.match(more.textContent, /250/);
    const same = vm.runInContext("visibleEntries() === visibleEntries()", context);
    assert.equal(same, true);

    vm.runInContext("loadMoreList()", context);
    assert.equal(rows().length, 400);
    assert.match(more.textContent, /50/);
    vm.runInContext("loadMoreList()", context);
    assert.equal(rows().length, 450);
    assert.equal(more.classList.contains("hidden"), true);

    // Marking and selection remain id-based (including selection at index 0/root id 0).
    vm.runInContext("toggleMark(5); selectNode(450, false);", context);
    assert.equal(vm.runInContext("state.marked.has(5)", context), true);
    assert.equal(fileList.querySelector('[data-id="5"]').classList.contains("marked"), true);
    assert.equal(vm.runInContext("state.selectedId", context), 450);
    assert.equal(rows()[0].classList.contains("selected"), true);

    // Filters/charts still work after bounding; folders tiles are bounded with load more.
    vm.runInContext(`
      state.filters.kind = "file";
      state.query = "file-44";
      renderBrowser();
      state.query = "";
      state.filters.kind = "all";
      state.view = "folders";
      renderBrowser();
    `, context);
    const board = env.getElement("tile-board");
    assert.equal(board.querySelectorAll(".card").length, 120);
    const tileMore = board.querySelector(".tile-more");
    assert.ok(tileMore);
    tileMore.dispatch("click");
    assert.equal(board.querySelectorAll(".card").length, 240);

    // Grid uses lazy batches plus the same explicit load-more control.
    vm.runInContext(`
      state.view = "mosaic";
      state.layout = "grid";
      state.pageSignature = null;
      renderBrowser();
    `, context);
    assert.equal(fileList.querySelectorAll(".card").length, 120);
    assert.equal(more.classList.contains("hidden"), false);
    vm.runInContext("loadMoreList()", context);
    assert.equal(fileList.querySelectorAll(".card").length, 240);
  }

  console.log("live-scan regression tests passed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
