/*
 * Pure radial geometry for the Diskravel GUI.
 *
 * The module is renderer-agnostic: it turns a list of sized entries into
 * sunburst wedges or a dot-matrix and is unit-tested with `node --test`
 * (`apps/gui/tests/radial-layout.test.cjs`).
 */
(function (root, factory) {
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.DiskravelRadial = factory();
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  const TAU = Math.PI * 2;

  function sizeOf(items) {
    return items.reduce((sum, item) => sum + Math.max(0, Number(item.size) || 0), 0);
  }

  function withChildren(sector) {
    return Array.isArray(sector.children) ? sector.children : [];
  }

  /**
   * Split siblings into proportional wedges inside `[start, end]`.
   *
   * Tiny siblings are folded into a synthetic "other" entry, and very large
   * directories are capped at `maxChildren` (again into "other") so a 10k-node
   * directory never produces 10k wedges.
   */
  function splitSiblings(items, start, end, options = {}) {
    const minAngle = options.minAngle ?? 0.008;
    const maxChildren = Math.max(1, options.maxChildren ?? 48);
    const gap = options.gap ?? 0.006;
    const otherLabel = options.otherLabel ?? "Other";

    const filtered = items
      .filter((item) => Number(item.size) > 0)
      .slice()
      .sort((a, b) => Number(b.size) - Number(a.size));

    let list = filtered;
    let aggregated = 0;
    let aggregatedCount = 0;
    if (filtered.length > maxChildren) {
      const tail = filtered.slice(maxChildren - 1);
      list = filtered.slice(0, maxChildren - 1);
      aggregated = sizeOf(tail);
      aggregatedCount = tail.length;
    }
    if (!list.length) return { sectors: [], aggregated, aggregatedCount };

    const span = Math.max(0, end - start);
    const total = sizeOf(list);
    if (total <= 0 || span <= 0) return { sectors: [], aggregated, aggregatedCount };

    const big = [];
    const small = [];
    for (const item of list) {
      const raw = (span * Math.max(0, Number(item.size) || 0)) / total;
      if (raw < minAngle) small.push(item);
      else big.push(item);
    }
    // Keep at least one wedge so a single small entry still renders.
    let wedges = list;
    if (small.length && big.length) {
      const otherSize = sizeOf(small);
      aggregated += otherSize;
      aggregatedCount += small.length;
      wedges = big.concat([
        { name: otherLabel, size: otherSize, kind: "other", other: true, children: [] },
      ]);
    }

    const total2 = sizeOf(wedges);
    let cursor = start;
    const sectors = wedges.map((item) => {
      const raw = (span * Math.max(0, Number(item.size) || 0)) / total2;
      const a0 = cursor;
      cursor += raw;
      const a1 = cursor;
      const pad = Math.min(raw * 0.08, gap);
      return {
        ...item,
        size: Number(item.size) || 0,
        rawA0: a0,
        rawA1: a1,
        a0: a0 + pad,
        a1: Math.max(a0 + pad, a1 - pad),
      };
    });
    return { sectors, aggregated, aggregatedCount };
  }

  /**
   * Build a sunburst: ring 0 holds the direct entries, deeper rings reveal
   * directory children. Every returned sector carries its path and radius so
   * the Canvas hit-test can reuse the same objects as the list selection.
   */
  function layoutSunburst(entries, options = {}) {
    const width = options.width ?? 800;
    const height = options.height ?? 600;
    const cx = options.cx ?? width / 2;
    const cy = options.cy ?? height / 2;
    const margin = options.margin ?? Math.max(28, Math.min(width, height) * 0.055);
    const maxRadius = options.maxRadius ?? Math.max(40, Math.min(width, height) / 2 - margin);
    const innerRatio = options.innerRatio ?? 0.22;
    const innerRadius = Math.max(18, maxRadius * innerRatio);
    const ringCount = Math.max(1, options.rings ?? 4);
    const ringStep = Math.max(1, (maxRadius - innerRadius) / ringCount);
    const startAngle = options.startAngle ?? -Math.PI / 2;
    const maxSectors = options.maxSectors ?? 720;
    const maxChildren = options.maxChildren ?? 40;
    const minAngle = options.minAngle ?? 0.009;
    const otherLabel = options.otherLabel ?? "Other";

    const sectors = [];
    const budget = { left: maxSectors, aggregated: 0, aggregatedCount: 0 };

    function build(items, a0, a1, depth, parentPath) {
      if (depth >= ringCount || budget.left <= 0 || a1 <= a0) return;
      const split = splitSiblings(items, a0, a1, {
        minAngle,
        maxChildren,
        gap: options.gap ?? 0.006,
        otherLabel,
      });
      budget.aggregated += split.aggregated;
      budget.aggregatedCount += split.aggregatedCount;
      for (const wedge of split.sectors) {
        if (budget.left <= 0) break;
        const r0 = innerRadius + ringStep * depth;
        const r1 = r0 + ringStep;
        sectors.push({
          id: wedge.id === undefined ? null : wedge.id,
          path: wedge.path || null,
          name: wedge.name,
          size: wedge.size,
          files: wedge.files || 0,
          kind: wedge.kind || "other",
          other: Boolean(wedge.other),
          depth,
          parentPath,
          a0: wedge.a0,
          a1: wedge.a1,
          rawA0: wedge.rawA0,
          rawA1: wedge.rawA1,
          r0,
          r1,
        });
        budget.left -= 1;
        const children = withChildren(wedge).filter((child) => Number(child.size) > 0);
        if (children.length && depth + 1 < ringCount && !wedge.other) {
          build(children, wedge.rawA0, wedge.rawA1, depth + 1, wedge.path || parentPath);
        }
      }
    }

    build(entries, startAngle, startAngle + TAU, 0, null);

    return {
      kind: "sunburst",
      cx,
      cy,
      innerRadius,
      maxRadius,
      ringStep,
      ringCount,
      startAngle,
      sectors,
      aggregated: budget.aggregated,
      aggregatedCount: budget.aggregatedCount,
      total: sizeOf(entries),
    };
  }

  /** Normalise an angle into the layout's `[startAngle, startAngle + TAU)` range. */
  function normalizeAngle(angle, startAngle) {
    let value = angle;
    while (value < startAngle) value += TAU;
    while (value >= startAngle + TAU) value -= TAU;
    return value;
  }

  /** Hit-test a point against the deepest sunburst wedge under it. */
  function sectorAt(layout, x, y) {
    const dx = x - layout.cx;
    const dy = y - layout.cy;
    const radius = Math.hypot(dx, dy);
    if (radius < layout.innerRadius || radius > layout.maxRadius + 0.5) return null;
    const angle = normalizeAngle(Math.atan2(dy, dx), layout.startAngle);
    for (let index = layout.sectors.length - 1; index >= 0; index -= 1) {
      const sector = layout.sectors[index];
      if (radius < sector.r0 || radius > sector.r1) continue;
      if (angle < sector.a0 || angle > sector.a1) continue;
      return sector;
    }
    return null;
  }

  /**
   * Dot-matrix variant: emits up to `maxDots` dots whose counts follow entry
   * sizes, filled ring by ring from the centre outwards. Each dot keeps a
   * reference to its entry so hover/click behaves exactly like the sunburst.
   */
  function layoutDots(entries, options = {}) {
    const width = options.width ?? 800;
    const height = options.height ?? 600;
    const cx = options.cx ?? width / 2;
    const cy = options.cy ?? height / 2;
    const margin = options.margin ?? Math.max(30, Math.min(width, height) * 0.06);
    const maxRadius = options.maxRadius ?? Math.max(40, Math.min(width, height) / 2 - margin);
    const innerRatio = options.innerRatio ?? 0.16;
    const innerRadius = Math.max(14, maxRadius * innerRatio);
    const spacing = options.spacing ?? 11;
    const targetDots = Math.max(24, options.targetDots ?? 1400);
    const maxDots = Math.max(24, options.maxDots ?? 3200);
    const startAngle = options.startAngle ?? -Math.PI / 2;
    const dotRadius = Math.max(1.6, Math.min(options.dotRadius ?? 4.4, spacing * 0.38));

    const usable = entries.filter((entry) => Number(entry.size) > 0);
    const total = sizeOf(usable);
    if (!total || !usable.length) {
      return { kind: "dots", cx, cy, innerRadius, maxRadius, dotRadius, dots: [], rings: 0, total: 0 };
    }

    const unit = total / targetDots;
    let counts = usable.map((entry) => Math.max(1, Math.round(entry.size / unit)));
    let countTotal = counts.reduce((sum, count) => sum + count, 0);
    if (countTotal > maxDots) {
      const factor = maxDots / countTotal;
      counts = counts.map((count) => Math.max(1, Math.floor(count * factor)));
      countTotal = counts.reduce((sum, count) => sum + count, 0);
      while (countTotal > maxDots) {
        const index = counts.indexOf(Math.max(...counts));
        counts[index] -= 1;
        countTotal -= 1;
      }
    }

    const order = [];
    counts.forEach((count, entryIndex) => {
      for (let i = 0; i < count; i += 1) order.push(entryIndex);
    });

    const dots = [];
    let radius = innerRadius + dotRadius;
    let cursor = 0;
    let rings = 0;
    while (cursor < order.length && radius <= maxRadius) {
      const capacity = Math.max(6, Math.floor((TAU * radius) / spacing));
      const step = TAU / capacity;
      for (let slot = 0; slot < capacity && cursor < order.length; slot += 1) {
        const angle = startAngle + (slot + 0.5) * step;
        dots.push({
          x: cx + Math.cos(angle) * radius,
          y: cy + Math.sin(angle) * radius,
          radius: dotRadius,
          angle,
          ring: rings,
          entryIndex: order[cursor],
          entry: usable[order[cursor]],
        });
        cursor += 1;
      }
      radius += spacing;
      rings += 1;
    }

    return {
      kind: "dots",
      cx,
      cy,
      innerRadius,
      maxRadius,
      spacing,
      dotRadius,
      dots,
      rings,
      total,
      entries: usable,
    };
  }

  /** Nearest dot within the hover radius, if any. */
  function dotAt(layout, x, y) {
    const threshold = layout.dotRadius + Math.max(4, layout.spacing * 0.45);
    let best = null;
    let bestDistance = threshold * threshold;
    for (const dot of layout.dots) {
      const dx = x - dot.x;
      const dy = y - dot.y;
      const distance = dx * dx + dy * dy;
      if (distance <= bestDistance) {
        best = dot;
        bestDistance = distance;
      }
    }
    return best;
  }

  return {
    TAU,
    splitSiblings,
    layoutSunburst,
    sectorAt,
    layoutDots,
    dotAt,
  };
});
