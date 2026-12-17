'use strict';
// Widget card serialization for the Raycast Widget API (mode: "widget").
//
// A card is one Node `{t, p, c}` (the same shape as the view render tree): the top-level template
// (`Widget.Charts`, `Widget.Gauges`, `Widget.List`, `Widget.Media`, `Widget.Stats`, `Widget.Status`,
// `Widget.Timer`), its item/empty-state children and its card `ActionPanel`; each item carries its
// own `ActionPanel`. Action nodes have a stable opaque `p._id` the host sends back in `action`.
const React = require('react');
const bridge = require('./bridge');

const TEMPLATES = new Set([
  'Widget.Charts', 'Widget.Gauges', 'Widget.List', 'Widget.Media', 'Widget.Stats', 'Widget.Status', 'Widget.Timer',
]);
const ITEM_TYPE = {
  'Widget.Charts': 'Widget.Charts.Item',
  'Widget.Gauges': 'Widget.Gauges.Item',
  'Widget.List': 'Widget.List.Item',
  'Widget.Stats': 'Widget.Stats.Item',
};
const MAX_ITEMS = 12;
const MAX_CHART_POINTS = 120;
const UNSUPPORTED_ACTIONS = new Set(['Action.Push', 'Action.SubmitForm', 'Action.PickDate']);
// Callback/command actions that work in a widget (Raycast's documented subset).
const SUPPORTED_ACTIONS = new Set([
  'Action', 'Action.OpenInBrowser', 'Action.CopyToClipboard', 'Action.Open', 'Action.Paste', 'Action.ShowInFinder',
]);

function isText(inst) { return inst && inst.type === '#text'; }
function isWhitespaceText(inst) { return isText(inst) && String((inst.props && inst.props.text) || '').trim() === ''; }
function contentChildren(inst) { return (inst.children || []).filter((c) => !isWhitespaceText(c)); }
function isPlainObject(v) { return v !== null && typeof v === 'object' && !Array.isArray(v) && !(v instanceof Date); }

function cleanValue(v, depth = 0) {
  if (v === null) return null;
  const t = typeof v;
  if (t === 'string' || t === 'boolean') return v;
  if (t === 'number') return Number.isFinite(v) ? v : undefined;
  if (t === 'undefined' || t === 'function' || t === 'symbol' || t === 'bigint') return undefined;
  if (v instanceof Date) {
    const ms = v.getTime();
    return Number.isFinite(ms) ? ms : undefined;
  }
  if (React.isValidElement(v)) return undefined;
  if (depth > 8) return undefined;
  if (Array.isArray(v)) {
    const out = [];
    for (const x of v) {
      const c = cleanValue(x, depth + 1);
      if (c !== undefined) out.push(c);
    }
    return out;
  }
  if (t === 'object') {
    const out = {};
    for (const [k, x] of Object.entries(v)) {
      if (k === '$$typeof') continue;
      const c = cleanValue(x, depth + 1);
      if (c !== undefined) {
        if (k === '__proto__') Object.defineProperty(out, k, { value: c, enumerable: true, writable: true, configurable: true });
        else out[k] = c;
      }
    }
    return out;
  }
  return undefined;
}

function sanitizeProps(inst, skipKeys = []) {
  const skip = new Set(skipKeys);
  const out = {};
  for (const [k, v] of Object.entries(inst.props || {})) {
    if (k === 'children' || k === 'key' || k === 'ref' || k === '_id' || skip.has(k)) continue;
    if (typeof v === 'function' || React.isValidElement(v)) continue;
    const c = cleanValue(v);
    if (c !== undefined) out[k] = c;
  }
  return out;
}

function requireString(inst, prop, label) {
  const v = inst.props ? inst.props[prop] : undefined;
  if (v === undefined || v === null) throw new Error(`${label} is missing required prop "${prop}"`);
  if (typeof v !== 'string') throw new Error(`${label} prop "${prop}" must be a string`);
  return v;
}
function optionalString(inst, prop, label) {
  const v = inst.props ? inst.props[prop] : undefined;
  if (v === undefined || v === null) return undefined;
  if (typeof v !== 'string') throw new Error(`${label} prop "${prop}" must be a string`);
  return v;
}
function finiteNumber(v) { return typeof v === 'number' && Number.isFinite(v) ? v : undefined; }
function epochMs(v) {
  if (v instanceof Date) {
    const ms = v.getTime();
    return Number.isFinite(ms) ? ms : undefined;
  }
  return finiteNumber(v);
}
function clampFraction(v, label) {
  if (v === undefined || v === null) return undefined;
  if (typeof v !== 'number') throw new Error(`${label} prop "fraction" must be a number`);
  if (!Number.isFinite(v)) return undefined; // NaN / Infinity: no reading
  return Math.min(1, Math.max(0, v));
}

function normalizeChartPoints(raw, label) {
  if (!Array.isArray(raw)) throw new Error(`${label} is missing required prop "points"`);
  let plain = false;
  let timed = false;
  for (const x of raw) {
    if (x === null || typeof x === 'number') plain = true;
    else if (isPlainObject(x)) timed = true;
    else throw new Error(`${label} has an invalid point (expected a number, null or { time, value })`);
  }
  if (plain && timed) throw new Error(`${label} cannot mix plain and timed points`);

  if (!timed) {
    const arr = [];
    for (const x of raw) {
      if (x === null) arr.push(null);
      else if (typeof x === 'number') {
        if (Number.isFinite(x)) arr.push(x); // NaN / Infinity are left out; the line joins around them
      } else throw new Error(`${label} has an invalid point`);
    }
    let valid = arr.reduce((n, x) => n + (x === null ? 0 : 1), 0);
    let drop = valid - MAX_CHART_POINTS;
    let i = 0;
    while (drop > 0 && i < arr.length) {
      if (arr[i] === null) i += 1;
      else { arr.splice(i, 1); drop -= 1; }
    }
    return { points: arr, timed: false };
  }

  const points = [];
  for (const x of raw) {
    if (!isPlainObject(x)) throw new Error(`${label} has an invalid timed point`);
    const time = epochMs(x.time);
    if (time === undefined) throw new Error(`${label} point "time" must be a valid Date or number`);
    if (x.value === null) {
      points.push({ time, value: null });
      continue;
    }
    if (typeof x.value !== 'number') throw new Error(`${label} point "value" must be a number or null`);
    if (!Number.isFinite(x.value)) continue; // NaN / Infinity reading is left out
    points.push({ time, value: x.value });
  }
  points.sort((a, b) => a.time - b.time);
  return { points, timed: true };
}

function thinTimedPoints(points) {
  const valid = points.filter((p) => p.value !== null);
  if (valid.length <= MAX_CHART_POINTS) return points;
  const minT = valid[0].time;
  const maxT = valid[valid.length - 1].time;
  const buckets = new Map();
  const count = 60;
  for (const p of valid) {
    const idx = maxT === minT ? 0 : Math.min(count - 1, Math.floor(((p.time - minT) / (maxT - minT)) * count));
    let b = buckets.get(idx);
    if (!b) buckets.set(idx, (b = { min: p, max: p }));
    else {
      if (p.value < b.min.value) b.min = p;
      if (p.value > b.max.value) b.max = p;
    }
  }
  const out = [];
  for (const [, b] of [...buckets.entries()].sort((a, b) => a[0] - b[0])) {
    if (b.min === b.max) out.push(b.min);
    else if (b.min.time <= b.max.time) out.push(b.min, b.max);
    else out.push(b.max, b.min);
  }
  return out.slice(0, MAX_CHART_POINTS);
}

function panelHasActions(inst) {
  for (const ch of contentChildren(inst)) {
    if (ch.type === 'ActionPanel' || ch.type === 'ActionPanel.Section' || ch.type === 'ActionPanel.Submenu') {
      if (panelHasActions(ch)) return true;
    } else if (ch.type === 'Action' || ch.type.startsWith('Action.')) return true;
  }
  return false;
}

function validateItemId(inst, templateType, label, seenIds) {
  const raw = inst.props ? inst.props.id : undefined;
  if (raw !== undefined && raw !== null && typeof raw !== 'string') {
    throw new Error(`${label} prop "id" must be a string`);
  }
  const actionPanels = contentChildren(inst).filter((c) => c.type === 'ActionPanel');
  const hasActions = actionPanels.some((p) => panelHasActions(p));
  if (hasActions && (!raw || raw.length === 0)) {
    throw new Error(`${label} requires an "id" when it has actions`);
  }
  if (typeof raw === 'string' && raw.length > 0) {
    if (seenIds.has(raw)) throw new Error(`Duplicate item id "${raw}" in ${templateType}`);
    seenIds.add(raw);
  }
  return raw;
}

function serializeEmptyState(inst) {
  const label = 'Widget.EmptyState';
  const title = requireString(inst, 'title', label);
  const p = sanitizeProps(inst);
  p.title = title;
  const children = contentChildren(inst);
  if (children.length > 0) throw new Error(`${label} does not support children`);
  return { t: 'Widget.EmptyState', p, c: [] };
}

function serializeAction(inst, scope, rel, state) {
  const type = inst.type;
  if (UNSUPPORTED_ACTIONS.has(type) || !SUPPORTED_ACTIONS.has(type)) {
    throw new Error(`${type} is not supported in widgets. Launch a command for that.`);
  }
  const p = sanitizeProps(inst, ['children', 'actions']);
  const id = `${scope}:${rel}`;
  if (state.actions.has(id)) throw new Error(`Duplicate widget action id "${id}"`);
  p._id = id;
  state.actions.set(id, { kind: 'action', inst });
  return { t: type, p, c: [] };
}

function serializePanelChildren(children, scope, basePath, state, label) {
  const out = [];
  const list = children.filter((c) => !isWhitespaceText(c));
  list.forEach((ch, i) => {
    const rel = basePath ? `${basePath}.${i}` : String(i);
    if (isText(ch)) throw new Error(`${label}: unsupported text in ActionPanel`);
    if (ch.type === 'ActionPanel.Section') {
      const p = sanitizeProps(ch, ['children', 'actions']);
      const c = serializePanelChildren(contentChildren(ch), scope, rel, state, label);
      out.push({ t: 'ActionPanel.Section', p, c });
    } else if (ch.type === 'ActionPanel.Submenu') {
      const p = sanitizeProps(ch, ['children', 'actions']);
      const c = serializePanelChildren(contentChildren(ch), scope, rel, state, label);
      out.push({ t: 'ActionPanel.Submenu', p, c });
    } else if (ch.type === 'ActionPanel') {
      out.push(...serializePanelChildren(contentChildren(ch), scope, `${rel}`, state, label));
    } else if (ch.type === 'Action' || ch.type.startsWith('Action.')) {
      out.push(serializeAction(ch, scope, rel, state));
    } else {
      throw new Error(`${label}: unsupported ActionPanel child ${ch.type}`);
    }
  });
  return out;
}

function serializeActionPanel(panel, scope, state, label) {
  const p = sanitizeProps(panel, ['children', 'actions']);
  const c = serializePanelChildren(contentChildren(panel), scope, '', state, label);
  return { t: 'ActionPanel', p, c };
}

function serializeItemActions(inst, id, state, label) {
  const panels = contentChildren(inst).filter((c) => c.type === 'ActionPanel');
  const others = contentChildren(inst).filter((c) => c.type !== 'ActionPanel');
  if (others.length > 0) throw new Error(`${label} does not support child ${others[0].type || 'unknown'}`);
  if (panels.length > 1) throw new Error(`${label} has more than one ActionPanel`);
  if (panels.length === 0) return [];
  return [serializeActionPanel(panels[0], `item:${id}`, state, label)];
}

function serializeChartItem(inst, state, seenIds) {
  const title = requireString(inst, 'title', 'Widget.Charts.Item');
  const label = `Widget.Charts.Item "${title}"`;
  const id = validateItemId(inst, 'Widget.Charts', label, seenIds);
  const normalized = normalizeChartPoints(inst.props.points, label);
  const p = sanitizeProps(inst, ['actions', 'points', 'min', 'max', 'referenceLine', 'start', 'end']);

  let min = finiteNumber(inst.props.min);
  let max = finiteNumber(inst.props.max);
  if (min !== undefined && max !== undefined && !(min < max)) { min = undefined; max = undefined; }
  if (min !== undefined) p.min = min;
  if (max !== undefined) p.max = max;
  let referenceLine = finiteNumber(inst.props.referenceLine);
  if (referenceLine !== undefined && min !== undefined && referenceLine < min) referenceLine = undefined;
  if (referenceLine !== undefined && max !== undefined && referenceLine > max) referenceLine = undefined;
  if (referenceLine !== undefined) p.referenceLine = referenceLine;

  if (!normalized.timed) {
    p.points = normalized.points;
    delete p.start;
    delete p.end;
  } else {
    let start = epochMs(inst.props.start);
    let end = epochMs(inst.props.end);
    if (start !== undefined && end !== undefined && !(start < end)) { start = undefined; end = undefined; }
    let points = normalized.points;
    if (start !== undefined) {
      p.start = start;
      points = points.filter((pt) => pt.time >= start);
    }
    if (end !== undefined) {
      p.end = end;
      points = points.filter((pt) => pt.time <= end);
    }
    p.points = thinTimedPoints(points);
  }
  if (id !== undefined) p.id = id;
  return { t: 'Widget.Charts.Item', p, c: serializeItemActions(inst, id, state, label) };
}

function serializeGaugeItem(inst, state, seenIds) {
  const title = requireString(inst, 'title', 'Widget.Gauges.Item');
  const label = `Widget.Gauges.Item "${title}"`;
  const id = validateItemId(inst, 'Widget.Gauges', label, seenIds);
  const p = sanitizeProps(inst, ['actions', 'fraction']);
  p.title = title;
  const fraction = clampFraction(inst.props.fraction, label);
  if (fraction !== undefined) p.fraction = fraction;
  else delete p.fraction;
  if (id !== undefined) p.id = id;
  return { t: 'Widget.Gauges.Item', p, c: serializeItemActions(inst, id, state, label) };
}

function serializeListSubtitle(raw, label) {
  if (raw === undefined || raw === null) return undefined;
  if (typeof raw === 'string') return raw;
  if (isPlainObject(raw)) {
    const c = cleanValue(raw);
    if (c && typeof c === 'object' && typeof c.value === 'string') return c;
  }
  throw new Error(`${label} prop "subtitle" must be a string or { value, color }`);
}

function serializeListItem(inst, state, seenIds) {
  const title = requireString(inst, 'title', 'Widget.List.Item');
  const label = `Widget.List.Item "${title}"`;
  const id = validateItemId(inst, 'Widget.List', label, seenIds);
  const p = sanitizeProps(inst, ['actions', 'subtitle']);
  p.title = title;
  const subtitle = serializeListSubtitle(inst.props.subtitle, label);
  if (subtitle !== undefined) p.subtitle = subtitle;
  if (id !== undefined) p.id = id;
  return { t: 'Widget.List.Item', p, c: serializeItemActions(inst, id, state, label) };
}

function serializeStatItem(inst, state, seenIds) {
  const title = requireString(inst, 'title', 'Widget.Stats.Item');
  const label = `Widget.Stats.Item "${title}"`;
  requireString(inst, 'value', label);
  const id = validateItemId(inst, 'Widget.Stats', label, seenIds);
  const p = sanitizeProps(inst, ['actions', 'fraction']);
  p.title = title;
  const fraction = clampFraction(inst.props.fraction, label);
  if (fraction !== undefined) p.fraction = fraction;
  else delete p.fraction;
  if (id !== undefined) p.id = id;
  return { t: 'Widget.Stats.Item', p, c: serializeItemActions(inst, id, state, label) };
}

function normalizeMedia(inst) {
  const m = inst.props.media;
  if (m === undefined || m === null) return undefined;
  if (typeof m !== 'object' || Array.isArray(m)) throw new Error('Widget.Media prop "media" must be an object');
  if (m.title === undefined || m.title === null) throw new Error('Widget.Media media is missing required prop "title"');
  if (typeof m.title !== 'string') throw new Error('Widget.Media media prop "title" must be a string');
  if (m.position === undefined || m.position === null) throw new Error('Widget.Media media is missing required prop "position"');
  if (typeof m.position !== 'number' || !Number.isFinite(m.position) || m.position < 0) {
    throw new Error('Widget.Media media prop "position" must be a finite number 0 or more');
  }
  if (m.observedAt === undefined || m.observedAt === null) throw new Error('Widget.Media media is missing required prop "observedAt"');
  const observedAt = epochMs(m.observedAt);
  if (observedAt === undefined) throw new Error('Widget.Media media prop "observedAt" must be a number (epoch ms) or Date');
  if (m.isPlaying === undefined || m.isPlaying === null) throw new Error('Widget.Media media is missing required prop "isPlaying"');
  if (typeof m.isPlaying !== 'boolean') throw new Error('Widget.Media media prop "isPlaying" must be a boolean');
  const out = { title: m.title, position: m.position, observedAt, isPlaying: m.isPlaying };
  if (m.artist !== undefined && m.artist !== null) {
    if (typeof m.artist !== 'string') throw new Error('Widget.Media media prop "artist" must be a string');
    out.artist = m.artist;
  }
  if (m.artwork !== undefined && m.artwork !== null) {
    const c = cleanValue(m.artwork);
    if (c !== undefined) out.artwork = c;
  }
  if (m.duration !== undefined && m.duration !== null) {
    if (typeof m.duration !== 'number' || !Number.isFinite(m.duration) || m.duration < 0) {
      throw new Error('Widget.Media media prop "duration" must be a finite number 0 or more');
    }
    out.duration = m.duration;
  }
  if (m.appIcon !== undefined && m.appIcon !== null) {
    const c = cleanValue(m.appIcon);
    if (c !== undefined) out.appIcon = c;
  }
  return out;
}

function serializeTemplate(inst, state) {
  const type = inst.type;
  const loading = inst.props ? inst.props.isLoading : undefined;
  if (loading === undefined || loading === null) throw new Error(`${type} is missing required prop "isLoading"`);
  if (typeof loading !== 'boolean') throw new Error(`${type} prop "isLoading" must be a boolean`);

  const skip = ['children', 'actions'];
  if (type === 'Widget.Gauges') skip.push('variant');
  if (type === 'Widget.List') skip.push('layout');
  if (type === 'Widget.Media') skip.push('media', 'onTogglePlayback', 'onNext', 'onPrevious');
  if (type === 'Widget.Timer') skip.push('endsAt', 'startedAt', 'pausedAt', 'duration');
  const p = sanitizeProps(inst, skip);
  p.isLoading = loading;

  if (type === 'Widget.Status') requireString(inst, 'title', 'Widget.Status');
  if (type === 'Widget.Timer') requireString(inst, 'title', 'Widget.Timer');
  if (type === 'Widget.Gauges') {
    const variant = inst.props.variant === undefined || inst.props.variant === null ? 'ring' : inst.props.variant;
    if (variant !== 'ring' && variant !== 'dial') throw new Error('Widget.Gauges variant must be "ring" or "dial"');
    p.variant = variant;
  }
  if (type === 'Widget.List') {
    const layout = inst.props.layout === undefined || inst.props.layout === null ? 'tiles' : inst.props.layout;
    if (layout !== 'tiles' && layout !== 'rows') throw new Error('Widget.List layout must be "tiles" or "rows"');
    p.layout = layout;
  }
  if (type === 'Widget.Media') {
    const media = normalizeMedia(inst);
    if (media !== undefined) p.media = media;
    else delete p.media;
  }
  if (type === 'Widget.Timer') {
    for (const key of ['endsAt', 'startedAt', 'pausedAt']) {
      const raw = inst.props[key];
      if (raw === undefined || raw === null) continue;
      const ms = epochMs(raw);
      if (ms !== undefined) p[key] = ms;
    }
    if (inst.props.duration !== undefined && inst.props.duration !== null) {
      const d = finiteNumber(inst.props.duration);
      if (d !== undefined) p.duration = d;
    }
  }

  const itemType = ITEM_TYPE[type];
  const seenIds = new Set();
  const children = [];
  let panelNode = null;
  let itemCount = 0;
  const mediaCallbacks = type === 'Widget.Media' ? [
    ['onTogglePlayback', 'Action.TogglePlayback', (media) => ((media && media.isPlaying) ? 'Pause' : 'Play'), 'media:toggle', { modifiers: ['cmd'], key: 'p' }],
    ['onNext', 'Action.NextTrack', () => 'Next Track', 'media:next', { modifiers: ['opt'], key: 'arrowRight' }],
    ['onPrevious', 'Action.PreviousTrack', () => 'Previous Track', 'media:previous', { modifiers: ['opt'], key: 'arrowLeft' }],
  ] : [];

  for (const ch of contentChildren(inst)) {
    if (isText(ch)) throw new Error(`${type} does not support text children`);
    if (ch.type === 'ActionPanel') {
      if (panelNode) throw new Error(`${type} has more than one ActionPanel`);
      panelNode = serializeActionPanel(ch, 'card', state, type);
      children.push(panelNode);
    } else if (ch.type === 'Widget.EmptyState') {
      if (type === 'Widget.Status') throw new Error('Widget.Status does not support Widget.EmptyState');
      children.push(serializeEmptyState(ch));
    } else if (itemType && ch.type === itemType) {
      itemCount += 1;
      if (itemCount > MAX_ITEMS) {
        bridge.log(`widget warning: ${type} has more than ${MAX_ITEMS} items; extra ones were dropped`);
        continue;
      }
      if (type === 'Widget.Charts') children.push(serializeChartItem(ch, state, seenIds));
      else if (type === 'Widget.Gauges') children.push(serializeGaugeItem(ch, state, seenIds));
      else if (type === 'Widget.List') children.push(serializeListItem(ch, state, seenIds));
      else if (type === 'Widget.Stats') children.push(serializeStatItem(ch, state, seenIds));
    } else {
      throw new Error(`${type} does not support child ${ch.type}`);
    }
  }

  if (type === 'Widget.Media') {
    const synthetic = [];
    const media = p.media;
    for (const [prop, actionType, titleOf, id, shortcut] of mediaCallbacks) {
      const fn = inst.props[prop];
      if (typeof fn !== 'function') continue;
      if (state.actions.has(id)) throw new Error(`Duplicate widget action id "${id}"`);
      state.actions.set(id, { kind: 'media', inst, prop });
      synthetic.push({ t: actionType, p: { _id: id, title: titleOf(media), shortcut }, c: [] });
    }
    if (synthetic.length > 0) {
      if (panelNode) panelNode.c.push(...synthetic);
      else children.push({ t: 'ActionPanel', p: {}, c: synthetic });
    }
  }

  return { t: type, p, c: children };
}

function serializeWidgetCard(rootChildren) {
  const nodes = (rootChildren || []).filter((n) => !isWhitespaceText(n));
  if (nodes.length !== 1) throw new Error('A widget must render exactly one top-level Widget template');
  const root = nodes[0];
  if (typeof root.type !== 'string' || !TEMPLATES.has(root.type)) {
    throw new Error(`A widget must render one of ${[...TEMPLATES].join(', ')} (got ${root.type || 'unknown'})`);
  }
  const state = { actions: new Map() };
  const tree = serializeTemplate(root, state);
  return { isLoading: root.props.isLoading, tree, actions: state.actions };
}

module.exports = { serializeWidgetCard, SUPPORTED_ACTIONS };
