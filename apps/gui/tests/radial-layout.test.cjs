/* Unit tests for the pure radial layout engine (run with `node --test`). */
"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const path = require("node:path");

const {
  TAU,
  splitSiblings,
  layoutSunburst,
  sectorAt,
  layoutDots,
  dotAt,
} = require(path.join(__dirname, "..", "dist", "radial.js"));

function entries(sizes) {
  return sizes.map((size, index) => ({
    path: `/demo/${index}`,
    name: `entry-${index}`,
    size,
    kind: "file",
    files: 1,
    children: [],
  }));
}

test("sibling wedges are proportional and cover the full circle", () => {
  const { sectors } = splitSiblings(entries([4, 2, 1, 1]), 0, TAU, { gap: 0 });
  assert.equal(sectors.length, 4);
  const spans = sectors.map((sector) => sector.rawA1 - sector.rawA0);
  assert.ok(Math.abs(spans.reduce((sum, span) => sum + span, 0) - TAU) < 1e-9);
  assert.ok(Math.abs(spans[0] / spans[1] - 2) < 1e-9);
  assert.ok(Math.abs(spans[0] / spans[2] - 4) < 1e-9);
  assert.ok(Math.abs(sectors[3].rawA1 - TAU) < 1e-9);
});

test("tiny siblings collapse into one other wedge with the summed size", () => {
  const items = entries([1000, ...Array(40).fill(1)]);
  const { sectors, aggregated } = splitSiblings(items, 0, TAU, { minAngle: 0.06 });
  const other = sectors[sectors.length - 1];
  assert.equal(other.other, true);
  assert.equal(other.name, "Other");
  assert.equal(other.size, 40);
  assert.equal(aggregated, 40);
  assert.ok(sectors.length < items.length);
});

test("huge directories are capped and aggregated", () => {
  const items = entries(Array.from({ length: 10000 }, (_, index) => index + 1));
  const { sectors, aggregated } = splitSiblings(items, 0, TAU, { maxChildren: 50 });
  assert.ok(sectors.length <= 50);
  assert.ok(aggregated > 0);
  assert.ok(sectors.length < items.length);
});

test("sunburst exposes nested directory rings with growing radii", () => {
  const directory = {
    path: "/demo/dir",
    name: "dir",
    size: 100,
    kind: "directory",
    files: 4,
    children: entries([40, 30, 20, 10]).map((child) => ({
      ...child,
      path: `/demo/dir/${child.name}`,
    })),
  };
  const layout = layoutSunburst([directory, ...entries([50, 25])], {
    width: 800,
    height: 800,
    rings: 4,
  });
  const depthOne = layout.sectors.filter((sector) => sector.depth === 1);
  assert.ok(depthOne.length >= 4, "children should form an outer ring");
  for (const sector of depthOne) {
    assert.ok(sector.r0 > layout.innerRadius);
    assert.ok(sector.r1 > sector.r0);
  }
  assert.ok(layout.sectors.some((sector) => sector.depth === 0));
});

test("10k entries lay out quickly and stay under the sector budget", () => {
  const items = Array.from({ length: 10000 }, (_, index) => ({
    path: `/big/${index}`,
    name: `node-${index}`,
    size: 1 + ((index * 37) % 500),
    kind: index % 5 === 0 ? "directory" : "file",
    files: 1,
    children: index % 5 === 0 ? entries([2, 3, 5]) : [],
  }));
  const started = process.hrtime.bigint();
  const layout = layoutSunburst(items, { width: 900, height: 700, rings: 3, maxSectors: 600 });
  const millis = Number(process.hrtime.bigint() - started) / 1e6;
  assert.ok(layout.sectors.length <= 600);
  assert.ok(layout.aggregated > 0);
  assert.ok(millis < 250, `layout took ${millis.toFixed(1)} ms`);
});

test("sector hit-testing resolves the wedge under a point", () => {
  const items = entries([60, 30, 10]);
  const layout = layoutSunburst(items, { width: 600, height: 600, rings: 2 });
  const sector = layout.sectors[0];
  const angle = (sector.a0 + sector.a1) / 2;
  const radius = (sector.r0 + sector.r1) / 2;
  const hit = sectorAt(
    layout,
    layout.cx + Math.cos(angle) * radius,
    layout.cy + Math.sin(angle) * radius,
  );
  assert.ok(hit);
  assert.equal(hit.path, sector.path);
  assert.equal(sectorAt(layout, layout.cx, layout.cy), null);
});

test("dot matrix is bounded, ordered by rings and keeps entry references", () => {
  const items = entries([600, 300, 100]);
  const layout = layoutDots(items, { width: 700, height: 700, targetDots: 900, maxDots: 1000 });
  assert.ok(layout.dots.length > 100);
  assert.ok(layout.dots.length <= 1000);
  assert.ok(layout.rings > 3);
  const firstRing = layout.dots.filter((dot) => dot.ring === 0).length;
  assert.ok(firstRing > 0);
  assert.ok(layout.dots.every((dot) => dot.entry && dot.entry.size > 0));
  const bigDots = layout.dots.filter((dot) => dot.entry.path === "/demo/0").length;
  const smallDots = layout.dots.filter((dot) => dot.entry.path === "/demo/2").length;
  assert.ok(bigDots > smallDots);
  const dot = layout.dots[10];
  const hit = dotAt(layout, dot.x, dot.y);
  assert.equal(hit.entry.path, dot.entry.path);
});

test("dot matrix caps pathological input", () => {
  const items = entries(Array.from({ length: 5000 }, () => 1));
  const layout = layoutDots(items, { width: 600, height: 600, maxDots: 500 });
  assert.ok(layout.dots.length <= 500);
});
