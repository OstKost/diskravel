const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const path = require("node:path");

const context = vm.createContext({
  window: { __TAURI__: { core: { invoke() {} }, event: { listen() {} } } },
  document: { addEventListener() {} },
  setTimeout() { return 1; },
  clearTimeout() {},
});
vm.runInContext(fs.readFileSync(path.join(__dirname, "../dist/main.js"), "utf8"), context);
vm.runInContext(`
  state.scanning = true;
  state.report = { roots: [], totals: {} };
  state.rootPath = "/root";
  state.currentPath = "/root";
  const node = (path, kind, size = 0) => ({ path, name: path.split('/').pop(), kind,
    size, apparent_size: size, files: kind === 'file' ? 1 : 0, dirs: 0, children: [] });
  applyLiveEntries([
    { type: 'entry', root: true, node: node('/root', 'directory') },
    { type: 'entry', parent: '/root', node: node('/root/a', 'directory') },
    { type: 'entry', parent: '/root/a', node: node('/root/a/file', 'file', 42) },
    { type: 'issue', path: '/root/a', skipped: true, issue: {kind: 'io', message: 'denied'} },
  ]);
`, context);
assert.equal(vm.runInContext("state.nodes.get('/root').node.size", context), 42);
assert.equal(vm.runInContext("state.nodes.get('/root/a').node.files", context), 1);
assert.equal(vm.runInContext("state.report.totals.dirs", context), 1);
assert.equal(vm.runInContext("state.nodes.get('/root/a').node.issue.message", context), "denied");
vm.runInContext(`
  state.scanGeneration = 2;
  receiveLiveBatch({ scanId: '1', sequence: 1, updates: [] });
  receiveLiveBatch({ scanId: '2', sequence: 2, updates: [
    { type: 'entry', parent: '/root', node: node('/root/late', 'file', 5) },
  ] });
`, context);
assert.equal(vm.runInContext("state.nodes.has('/root/late')", context), false);
vm.runInContext("receiveLiveBatch({ scanId: '2', sequence: 1, updates: [] })", context);
assert.equal(vm.runInContext("state.nodes.get('/root').node.size", context), 47);
assert.equal(vm.runInContext("state.liveBatches.size", context), 2);
