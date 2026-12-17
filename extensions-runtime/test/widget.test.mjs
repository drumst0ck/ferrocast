// T8 / S5: the Raycast Widget API in the sidecar runtime: templates, serialization, loading gate,
// item action ids, limits/clamping, action dispatch and auto-run feedback restrictions. Driven over
// stdio like the app does. Run: `npm test` (after `npm run build`).
import test from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';
import { fileURLToPath } from 'node:url';

const runtime = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../dist/runtime.js');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const children = new Set();
const dirs = new Set();

test.afterEach(() => {
  for (const c of children) c.kill('SIGKILL');
  children.clear();
  for (const d of dirs) {
    try { fs.rmSync(d, { recursive: true, force: true }); } catch { /* already gone */ }
  }
  dirs.clear();
});

/** Start a fixture widget; `answer(method, params)` replies to host calls. */
async function start(source, { widget = 'demo', prefs = {}, env = {}, answers = {}, settle = 350, launch = true, waitMessage = true } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'fc-widget-'));
  dirs.add(dir);
  const entry = path.join(dir, `${widget}.js`);
  fs.writeFileSync(entry, source);
  const child = spawn(process.execPath, [runtime], { env: { PATH: process.env.PATH, ...env }, stdio: ['pipe', 'pipe', 'pipe'] });
  children.add(child);
  const h = { dir, widgets: [], errors: [], calls: [], toasts: [], huds: [], msgs: [], stderr: [], exited: false, send: null, tree: null };
  const send = (m) => child.stdin.write(JSON.stringify(m) + '\n');
  h.send = send;
  readline.createInterface({ input: child.stderr }).on('line', (l) => h.stderr.push(l));
  readline.createInterface({ input: child.stdout }).on('line', (line) => {
    if (!line.trim()) return;
    const m = JSON.parse(line);
    h.msgs.push(m);
    if (m.type === 'widget') {
      h.widgets.push(m);
      h.tree = m.tree;
    } else if (m.type === 'widgetError') h.errors.push(m);
    else if (m.type === 'toast') h.toasts.push(m);
    else if (m.type === 'hud') h.huds.push(m);
    else if (m.type === 'exit') h.exited = true;
    else if (m.type === 'call') {
      h.calls.push({ method: m.method, params: m.params });
      Promise.resolve()
        .then(() => (typeof answers[m.method] === 'function' ? answers[m.method](m.params) : answers[m.method]))
        .then((value) => send({ type: 'result', id: m.id, value: value ?? null, error: null }))
        .catch((e) => send({ type: 'result', id: m.id, value: null, error: e.message }));
    }
  });
  h.stop = () => child.kill('SIGKILL');
  h.count = () => h.msgs.length;
  h.waitFor = async (pred, timeout = 4000) => {
    const end = Date.now() + timeout;
    while (Date.now() < end && !pred()) await sleep(25);
    if (!pred()) throw new Error(`timeout waiting for condition; msgs=${JSON.stringify(h.msgs)} stderr=${h.stderr.join('\n')}`);
    await sleep(80);
  };
  h.settle = async (ms = settle, timeout = 5000) => {
    const end = Date.now() + timeout;
    let n = h.count();
    let quiet = Date.now();
    while (Date.now() < end) {
      await sleep(40);
      const now = h.count();
      if (now !== n) { n = now; quiet = Date.now(); }
      else if (Date.now() - quiet >= ms) return;
    }
  };
  h.log = () => (fs.existsSync(path.join(dir, 'log')) ? fs.readFileSync(path.join(dir, 'log'), 'utf8') : '');
  if (launch) {
    send({
      type: 'launch', entry, extension: 'fx', command: widget, widget, title: 'Demo', mode: 'widget', arguments: {}, preferences: prefs,
      environment: {
        extensionName: 'fx', commandName: widget, supportPath: path.join(dir, 'support'), assetsPath: dir, isDevelopment: false,
        raycastVersion: '1.0.0', launchType: 'userInitiated',
      },
    });
    if (waitMessage) {
      const end = Date.now() + 5000;
      while (Date.now() < end && h.msgs.length === 0) await sleep(25);
    }
    await h.settle(settle);
  }
  return h;
}

const HEAD = `const api = require('@raycast/api'); const React = require('react'); const h = React.createElement;\n`;
const find = (n, t) => (n && n.t === t ? n : n && n.c ? n.c.map((c) => find(c, t)).find(Boolean) : undefined);
const all = (n, t, out = []) => {
  if (n && n.t === t) out.push(n);
  for (const c of (n && n.c) || []) all(c, t, out);
  return out;
};
const direct = (n, t) => ((n && n.c) || []).filter((c) => c.t === t);
const actionsOf = (n, out = []) => {
  if (n && (n.t === 'Action' || n.t.startsWith('Action.'))) out.push(n);
  for (const c of (n && n.c) || []) actionsOf(c, out);
  return out;
};
const widgetTree = (h) => h.widgets[h.widgets.length - 1].tree;

test('Widget API surface exposes the seven templates, item components and enum constants', async () => {
  const r = await start(HEAD + `
    const W = api.Widget;
    module.exports = function () {
      const checks = {
        templates: ['Charts', 'Gauges', 'List', 'Media', 'Stats', 'Status', 'Timer', 'EmptyState'].map((n) => typeof W[n]),
        items: [W.Charts && W.Charts.Item, W.Gauges && W.Gauges.Item, W.List && W.List.Item, W.Stats && W.Stats.Item].map((c) => typeof c),
        layouts: [W.List && W.List.Layout && W.List.Layout.Tiles, W.List && W.List.Layout && W.List.Layout.Rows],
        variants: [W.Gauges && W.Gauges.Variant && W.Gauges.Variant.Ring, W.Gauges && W.Gauges.Variant && W.Gauges.Variant.Dial],
      };
      return h(W.Status, { isLoading: false, title: JSON.stringify(checks) });
    };`);
  r.stop();
  assert.deepEqual(r.errors, []);
  const checks = JSON.parse(find(widgetTree(r), 'Widget.Status').p.title);
  assert.deepEqual(checks.templates, Array(8).fill('function'));
  assert.deepEqual(checks.items, Array(4).fill('function'));
  assert.deepEqual(checks.layouts, ['tiles', 'rows']);
  assert.deepEqual(checks.variants, ['ring', 'dial']);
});

test('Widget.List serializes layout, empty state, item props, actions and caps items at 12', async () => {
  const r = await start(HEAD + `
    module.exports = function () {
      const items = [
        h(api.Widget.List.Item, { key: 'a', id: 'a', title: 'A', subtitle: { value: 'sub', color: api.Color.Red },
          icon: { source: 'icon:star', tintColor: api.Color.Blue, tooltip: 'star' },
          accessories: [{ text: 'plain' }, { icon: 'icon:clock', tooltip: 'when' }],
          actions: h(api.ActionPanel, null,
            h(api.Action.CopyToClipboard, { title: 'Copy', content: 'x', shortcut: { modifiers: ['cmd', 'shift'], key: 'c' }, onCopy: () => {} })) }),
        h(api.Widget.List.Item, { key: 'b', id: 'b', title: 'B' }),
      ];
      for (let i = 2; i < 14; i++) items.push(h(api.Widget.List.Item, { key: String(i), title: 'Item ' + i }));
      return h(api.Widget.List, { isLoading: false, layout: api.Widget.List.Layout.Rows,
        actions: h(api.ActionPanel, null, h(api.Action, { title: 'Card Action', onAction: () => {} })) },
        h(api.Widget.EmptyState, { title: 'No items', subtitle: 'Nothing here' }),
        ...items);
    };`);
  r.stop();
  assert.deepEqual(r.errors, []);
  const card = widgetTree(r);
  assert.equal(card.t, 'Widget.List');
  assert.equal(card.p.isLoading, false);
  assert.equal(card.p.layout, 'rows');
  assert.equal(card.p.actions, undefined, 'actions travel as ActionPanel nodes, not props');
  assert.equal(direct(card, 'Widget.EmptyState').length, 1);
  assert.deepEqual(direct(card, 'Widget.EmptyState')[0].p, { title: 'No items', subtitle: 'Nothing here' });
  assert.equal(direct(card, 'Widget.List.Item').length, 12, 'more than 12 items are capped');
  const items = direct(card, 'Widget.List.Item');
  const a = items[0];
  assert.equal(a.p.id, 'a');
  assert.equal(a.p.title, 'A');
  assert.deepEqual(a.p.subtitle, { value: 'sub', color: '#FF453A' });
  assert.deepEqual(a.p.icon, { source: 'icon:star', tintColor: '#0A84FF', tooltip: 'star' });
  assert.deepEqual(a.p.accessories, [{ text: 'plain' }, { icon: 'icon:clock', tooltip: 'when' }]);
  const copy = find(a, 'Action.CopyToClipboard');
  assert.equal(typeof copy.p._id, 'string');
  assert.equal(copy.p.content, 'x');
  assert.deepEqual(copy.p.shortcut, { modifiers: ['cmd', 'shift'], key: 'c' });
  assert.equal(copy.p.onCopy, undefined, 'callbacks never travel in props');
  const cardAction = actionsOf(direct(card, 'ActionPanel')[0])[0];
  assert.equal(cardAction.t, 'Action');
  assert.equal(cardAction.p.title, 'Card Action');
  assert.equal(typeof cardAction.p._id, 'string');
  assert.equal(find(items[1], 'ActionPanel'), undefined);
});

test('Widget.List defaults layout to tiles and accepts string layout and Widget.Text subtitle', async () => {
  const r = await start(HEAD + `
    module.exports = function () {
      return h(api.Widget.List, { isLoading: false },
        h(api.Widget.List.Item, { title: 'A', subtitle: 'plain' }),
        h(api.Widget.List.Item, { title: 'B', subtitle: { value: 'colored', color: api.Color.Green } }));
    };`);
  r.stop();
  const card = widgetTree(r);
  assert.equal(card.p.layout, 'tiles');
  assert.equal(direct(card, 'Widget.List.Item')[0].p.subtitle, 'plain');
  assert.deepEqual(direct(card, 'Widget.List.Item')[1].p.subtitle, { value: 'colored', color: '#30D158' });
});

test('Widget.Charts normalizes points, gaps, ranges, reference lines, timed points and 120-point limit', async () => {
  const r = await start(HEAD + `
    const many = Array.from({ length: 130 }, (_, i) => i);
    module.exports = function () {
      const items = [
        h(api.Widget.Charts.Item, { id: 'plain', title: 'Plain', points: [1, NaN, Infinity, null, 4, 5], min: 10, max: 5,
          referenceLine: 7, start: 100, end: 200, color: api.Color.Blue, accessories: [{ text: '42' }] }),
        h(api.Widget.Charts.Item, { id: 'bounded', title: 'Bounded', points: [1, 2], min: 0, max: 100, referenceLine: 200 }),
        h(api.Widget.Charts.Item, { id: 'bad-times', title: 'Bad Times', points: [{ time: 1000, value: 1 }, { time: 2000, value: 2 }], start: 500, end: 100 }),
        h(api.Widget.Charts.Item, { id: 'timed', title: 'Timed', points: [
          { time: new Date(5000), value: 6 },
          { time: 2000, value: NaN },
          { time: new Date(1000), value: 2 },
          { time: new Date(3000), value: null },
        ], start: new Date(1000), end: 4000, min: 0, max: 10, referenceLine: -1 }),
        h(api.Widget.Charts.Item, { id: 'start-only', title: 'Start Only', points: [{ time: 1000, value: 1 }, { time: 2000, value: 2 }], start: new Date(500) }),
        h(api.Widget.Charts.Item, { id: 'many', title: 'Many', points: many }),
      ];
      for (let i = 0; i < 7; i++) items.push(h(api.Widget.Charts.Item, { key: i, title: 'Extra ' + i, points: [1, 2] }));
      return h(api.Widget.Charts, { isLoading: false,
        actions: h(api.ActionPanel, null, h(api.Action.CopyToClipboard, { title: 'Copy', content: 'chart' })) }, ...items);
    };`);
  r.stop();
  assert.deepEqual(r.errors, []);
  const card = widgetTree(r);
  assert.equal(card.t, 'Widget.Charts');
  assert.equal(card.p.isLoading, false);
  const items = direct(card, 'Widget.Charts.Item');
  assert.equal(items.length, 12, 'charts cap at 12');
  const byId = Object.fromEntries(items.map((n) => [n.p.id, n]));

  const plain = byId.plain;
  assert.deepEqual(plain.p.points, [1, null, 4, 5], 'NaN/Infinity dropped, null gap kept');
  assert.equal(plain.p.min, undefined, 'min >= max leaves both out');
  assert.equal(plain.p.max, undefined);
  assert.equal(plain.p.referenceLine, 7, 'without min/max the range stretches to include the reference line');
  assert.equal(plain.p.start, undefined, 'start/end only apply to timed points');
  assert.equal(plain.p.end, undefined);
  assert.equal(plain.p.color, '#0A84FF');
  assert.deepEqual(plain.p.accessories, [{ text: '42' }]);

  const bounded = byId.bounded;
  assert.equal(bounded.p.min, 0);
  assert.equal(bounded.p.max, 100);
  assert.equal(bounded.p.referenceLine, undefined, 'referenceLine outside min/max is left out');

  const badTimes = byId['bad-times'];
  assert.equal(badTimes.p.start, undefined, 'start not before end leaves both out');
  assert.equal(badTimes.p.end, undefined);
  assert.deepEqual(badTimes.p.points, [{ time: 1000, value: 1 }, { time: 2000, value: 2 }]);

  const timed = byId.timed;
  assert.equal(timed.p.start, 1000);
  assert.equal(timed.p.end, 4000);
  assert.equal(timed.p.referenceLine, undefined, 'referenceLine below min is left out');
  assert.equal(timed.p.min, 0);
  assert.equal(timed.p.max, 10);
  assert.deepEqual(timed.p.points, [
    { time: 1000, value: 2 },
    { time: 3000, value: null },
  ], 'timed points sorted, NaN dropped, null gap kept, out-of-range readings left out, dates as epoch ms');

  assert.equal(byId['start-only'].p.start, 500);
  assert.equal(byId['start-only'].p.end, undefined);
  assert.equal(byId.many.p.points.length, 120, 'last 120 valid numbers drawn');
  assert.equal(byId.many.p.points[0], 10);
  assert.equal(byId.many.p.points[119], 129);
});

test('Widget.Gauges clamps fractions, omits non-finite readings, defaults variant and caps at 12', async () => {
  const r = await start(HEAD + `
    module.exports = function () {
      const items = [
        h(api.Widget.Gauges.Item, { id: 'cpu', title: 'CPU', subtitle: '12% user', fraction: 1.7, value: '171%',
          icon: { source: 'icon:cpu', tintColor: api.Color.Orange }, color: api.Color.Red, isStale: true, tooltip: 'old',
          actions: h(api.ActionPanel, null, h(api.Action.CopyToClipboard, { title: 'Copy', content: 'cpu' })) }),
        h(api.Widget.Gauges.Item, { id: 'low', title: 'Low', fraction: -0.2 }),
        h(api.Widget.Gauges.Item, { id: 'nan', title: 'NaN', fraction: NaN }),
        h(api.Widget.Gauges.Item, { id: 'inf', title: 'Inf', fraction: Infinity }),
      ];
      for (let i = 0; i < 10; i++) items.push(h(api.Widget.Gauges.Item, { key: i, title: 'G ' + i, fraction: 0.5 }));
      return h(api.Widget.Gauges, { isLoading: false, variant: 'dial',
        actions: h(api.ActionPanel, null, h(api.Action, { title: 'Refresh', onAction: () => {} })) },
        h(api.Widget.EmptyState, { title: 'No gauges' }), ...items);
    };`);
  r.stop();
  assert.deepEqual(r.errors, []);
  const card = widgetTree(r);
  assert.equal(card.t, 'Widget.Gauges');
  assert.equal(card.p.variant, 'dial');
  assert.equal(direct(card, 'Widget.EmptyState').length, 1);
  assert.equal(direct(card, 'Widget.Gauges.Item').length, 12);
  const byId = Object.fromEntries(direct(card, 'Widget.Gauges.Item').map((n) => [n.p.id, n]));
  assert.equal(byId.cpu.p.fraction, 1);
  assert.equal(byId.cpu.p.title, 'CPU');
  assert.equal(byId.cpu.p.subtitle, '12% user');
  assert.equal(byId.cpu.p.value, '171%');
  assert.equal(byId.cpu.p.isStale, true);
  assert.equal(byId.cpu.p.tooltip, 'old');
  assert.equal(byId.cpu.p.color, '#FF453A');
  assert.deepEqual(byId.cpu.p.icon, { source: 'icon:cpu', tintColor: '#FF9F0A' });
  assert.equal(byId.low.p.fraction, 0);
  assert.equal(byId.nan.p.fraction, undefined);
  assert.equal(byId.inf.p.fraction, undefined);
  assert.equal(typeof find(byId.cpu, 'Action.CopyToClipboard').p._id, 'string');
});

test('Widget.Media serializes the media object and appends playback actions with stable ids', async () => {
  const r = await start(HEAD + `
    module.exports = function () {
      return h(api.Widget.Media, {
        isLoading: false,
        media: {
          title: 'Song', artist: 'Artist', artwork: { source: 'cover.png', tintColor: api.Color.Green },
          duration: 200, position: 42, observedAt: new Date(1700000000000), isPlaying: true, appIcon: 'icon:Music',
        },
        actions: h(api.ActionPanel, null, h(api.Action, { title: 'Open Player', onAction: () => {} })),
        onTogglePlayback: () => {},
        onNext: () => {},
        onPrevious: () => {},
      }, h(api.Widget.EmptyState, { title: 'Nothing playing', subtitle: 'Play something' }));
    };`);
  r.stop();
  assert.deepEqual(r.errors, []);
  const card = widgetTree(r);
  assert.equal(card.t, 'Widget.Media');
  assert.deepEqual(card.p.media, {
    title: 'Song', artist: 'Artist', artwork: { source: 'cover.png', tintColor: '#30D158' },
    duration: 200, position: 42, observedAt: 1700000000000, isPlaying: true, appIcon: 'icon:Music',
  });
  assert.equal(card.p.onTogglePlayback, undefined);
  assert.equal(card.p.onNext, undefined);
  assert.equal(card.p.onPrevious, undefined);
  assert.equal(direct(card, 'Widget.EmptyState').length, 1);
  const panel = direct(card, 'ActionPanel')[0];
  const acts = actionsOf(panel);
  assert.deepEqual(acts.map((n) => n.t), ['Action', 'Action.TogglePlayback', 'Action.NextTrack', 'Action.PreviousTrack']);
  assert.deepEqual(acts.map((n) => n.p.title), ['Open Player', 'Pause', 'Next Track', 'Previous Track']);
  assert.deepEqual(acts[1].p.shortcut, { modifiers: ['cmd'], key: 'p' });
  assert.deepEqual(acts[2].p.shortcut, { modifiers: ['opt'], key: 'arrowRight' });
  assert.deepEqual(acts[3].p.shortcut, { modifiers: ['opt'], key: 'arrowLeft' });
  for (const a of acts) assert.equal(typeof a.p._id, 'string');
});

test('Widget.Status and Widget.Timer serialize their props, dates as epoch ms and empty states', async () => {
  const status = await start(HEAD + `
    module.exports = function () {
      return h(api.Widget.Status, { isLoading: false, title: 'All good', subtitle: 'Checked now',
        actions: h(api.ActionPanel, null, h(api.Action.OpenInBrowser, { title: 'Status', url: 'https://status.test' })) });
    };`);
  status.stop();
  assert.deepEqual(status.errors, []);
  const s = widgetTree(status);
  assert.equal(s.t, 'Widget.Status');
  assert.equal(s.p.title, 'All good');
  assert.equal(s.p.subtitle, 'Checked now');
  assert.equal(typeof find(s, 'Action.OpenInBrowser').p._id, 'string');

  const timer = await start(HEAD + `
    module.exports = function () {
      return h(api.Widget.Timer, { isLoading: false, title: 'Focus', subtitle: 'Write docs',
        endsAt: new Date(1700000060000), startedAt: 1700000000000, pausedAt: new Date(1700000010000),
        duration: 60000, color: api.Color.Red,
        actions: h(api.ActionPanel, null, h(api.Action, { title: 'Start', onAction: () => {} })) },
        h(api.Widget.EmptyState, { title: 'Ready?', subtitle: 'Start a session' }));
    };`);
  timer.stop();
  assert.deepEqual(timer.errors, []);
  const t = widgetTree(timer);
  assert.equal(t.t, 'Widget.Timer');
  assert.equal(t.p.title, 'Focus');
  assert.equal(t.p.subtitle, 'Write docs');
  assert.equal(t.p.endsAt, 1700000060000);
  assert.equal(t.p.startedAt, 1700000000000);
  assert.equal(t.p.pausedAt, 1700000010000);
  assert.equal(t.p.duration, 60000);
  assert.equal(t.p.color, '#FF453A');
  assert.equal(direct(t, 'Widget.EmptyState').length, 1);
  assert.deepEqual(direct(t, 'Widget.EmptyState')[0].p, { title: 'Ready?', subtitle: 'Start a session' });
});

test('Widget.Stats serializes items, clamps fractions and caps at 12', async () => {
  const r = await start(HEAD + `
    module.exports = function () {
      const items = [
        h(api.Widget.Stats.Item, { id: 'steps', title: 'Steps', value: '8,214', fraction: 0.82, color: api.Color.Blue,
          isStale: true, tooltip: '15 minutes ago',
          actions: h(api.ActionPanel, null, h(api.Action.CopyToClipboard, { title: 'Copy', content: '8214' })) }),
        h(api.Widget.Stats.Item, { id: 'over', title: 'Over', value: '2', fraction: 2.5 }),
        h(api.Widget.Stats.Item, { id: 'neg', title: 'Neg', value: '-1', fraction: -1 }),
        h(api.Widget.Stats.Item, { id: 'nan', title: 'NaN', value: '?', fraction: NaN }),
      ];
      for (let i = 0; i < 9; i++) items.push(h(api.Widget.Stats.Item, { key: i, title: 'S' + i, value: String(i) }));
      return h(api.Widget.Stats, { isLoading: false }, h(api.Widget.EmptyState, { title: 'No stats' }), ...items);
    };`);
  r.stop();
  assert.deepEqual(r.errors, []);
  const card = widgetTree(r);
  assert.equal(card.t, 'Widget.Stats');
  assert.equal(direct(card, 'Widget.Stats.Item').length, 12);
  const byId = Object.fromEntries(direct(card, 'Widget.Stats.Item').map((n) => [n.p.id, n]));
  assert.equal(byId.steps.p.title, 'Steps');
  assert.equal(byId.steps.p.value, '8,214');
  assert.equal(byId.steps.p.fraction, 0.82);
  assert.equal(byId.steps.p.isStale, true);
  assert.equal(byId.steps.p.tooltip, '15 minutes ago');
  assert.equal(byId.over.p.fraction, 1);
  assert.equal(byId.neg.p.fraction, 0);
  assert.equal(byId.nan.p.fraction, undefined);
  assert.equal(typeof find(byId.steps, 'Action.CopyToClipboard').p._id, 'string');
});

test('isLoading gates the widget message: nothing is sent while true, complete card on false, then live updates', async () => {
  const r = await start(HEAD + `
    module.exports = function () {
      const [loading, setLoading] = React.useState(true);
      const [title, setTitle] = React.useState('one');
      React.useEffect(() => { const t = setTimeout(() => setLoading(false), 500); return () => clearTimeout(t); }, []);
      React.useEffect(() => {
        if (loading) return undefined;
        const t = setTimeout(() => setTitle('two'), 250);
        return () => clearTimeout(t);
      }, [loading]);
      return h(api.Widget.Status, { isLoading: loading, title });
    };`, { settle: 200, waitMessage: false });
  assert.equal(r.widgets.length, 0, 'no widget message while isLoading is true');
  await r.waitFor(() => r.widgets.length >= 1, 4000);
  assert.equal(widgetTree(r).p.title, 'one');
  assert.equal(widgetTree(r).p.isLoading, false);
  await r.waitFor(() => r.widgets.length >= 2, 4000);
  r.stop();
  assert.equal(widgetTree(r).p.title, 'two', 'live updates keep flushing after completion');
  assert.deepEqual(r.errors, []);
});

test('a template without isLoading fails the render with a clear widget error', async () => {
  const r = await start(HEAD + `
    module.exports = function () { return h(api.Widget.Status, { title: 'missing loading' }); };`);
  await r.waitFor(() => r.errors.length >= 1);
  r.stop();
  assert.equal(r.widgets.length, 0);
  assert.match(r.errors[0].message, /isLoading/);
  assert.equal(r.errors[0].widget, 'demo');
});

test('item actions require an id and duplicate item ids fail the render', async () => {
  const noId = await start(HEAD + `
    module.exports = function () {
      return h(api.Widget.List, { isLoading: false },
        h(api.Widget.List.Item, { title: 'A', actions: h(api.ActionPanel, null, h(api.Action, { title: 'Go', onAction: () => {} })) }));
    };`);
  await noId.waitFor(() => noId.errors.length >= 1);
  noId.stop();
  assert.equal(noId.widgets.length, 0);
  assert.match(noId.errors[0].message, /id/i);
  assert.match(noId.errors[0].message, /actions/i);

  const dup = await start(HEAD + `
    module.exports = function () {
      return h(api.Widget.List, { isLoading: false },
        h(api.Widget.List.Item, { id: 'same', title: 'A', actions: h(api.ActionPanel, null, h(api.Action, { title: 'A', onAction: () => {} })) }),
        h(api.Widget.List.Item, { id: 'same', title: 'B', actions: h(api.ActionPanel, null, h(api.Action, { title: 'B', onAction: () => {} })) }));
    };`);
  await dup.waitFor(() => dup.errors.length >= 1);
  dup.stop();
  assert.equal(dup.widgets.length, 0);
  assert.match(dup.errors[0].message, /duplicate/i);
  assert.match(dup.errors[0].message, /same/);
});

test('required template/item props fail the render with a clear error', async () => {
  const cases = [
    [`h(api.Widget.List, { isLoading: false }, h(api.Widget.List.Item, { id: 'a' }))`, /title/],
    [`h(api.Widget.Charts, { isLoading: false }, h(api.Widget.Charts.Item, { id: 'a', title: 'A' }))`, /points/],
    [`h(api.Widget.Stats, { isLoading: false }, h(api.Widget.Stats.Item, { id: 'a', title: 'A' }))`, /value/],
    [`h(api.Widget.Media, { isLoading: false, media: { title: 'S', position: 1, observedAt: 1 } })`, /isPlaying/],
    [`h(api.Widget.List, { isLoading: false }, h(api.Widget.EmptyState, { subtitle: 'x' }))`, /title/],
  ];
  for (const [expr, re] of cases) {
    const r = await start(HEAD + `module.exports = function () { return ${expr}; };`);
    await r.waitFor(() => r.errors.length >= 1);
    r.stop();
    assert.equal(r.widgets.length, 0, expr);
    assert.match(r.errors[0].message, re, expr);
  }
});

test('unsupported widget actions (Push, SubmitForm, PickDate) fail the render with a clear error', async () => {
  const cases = [
    ['Push', `h(api.Action.Push, { title: 'Go', target: h(api.Detail, { markdown: 'x' }) })`],
    ['SubmitForm', `h(api.Action.SubmitForm, { title: 'Submit', onSubmit: () => {} })`],
    ['PickDate', `h(api.Action.PickDate, { title: 'Date' })`],
  ];
  for (const [name, action] of cases) {
    const r = await start(HEAD + `
      module.exports = function () {
        return h(api.Widget.Status, { isLoading: false, title: 'x', actions: h(api.ActionPanel, null, ${action}) });
      };`);
    await r.waitFor(() => r.errors.length >= 1);
    r.stop();
    assert.equal(r.widgets.length, 0, name);
    assert.match(r.errors[0].message, new RegExp(name));
    assert.match(r.errors[0].message, /not supported in widgets/i);
  }
});

test('widget actions dispatch card, item and submenu callbacks while the process is alive', async () => {
  const r = await start(HEAD + `
    const fs = require('fs'); const path = require('path');
    const log = (s) => fs.appendFileSync(path.join(__dirname, 'log'), s + ';');
    module.exports = function () {
      return h(api.Widget.List, { isLoading: false,
        actions: h(api.ActionPanel, null,
          h(api.Action, { title: 'Card', onAction: () => log('card') }),
          h(api.ActionPanel.Submenu, { title: 'More' }, h(api.Action, { title: 'Sub', onAction: () => log('submenu') }))) },
        h(api.Widget.List.Item, { id: 'i1', title: 'Item',
          actions: h(api.ActionPanel, null, h(api.Action, { title: 'Item Action', onAction: () => log('item') })) }));
    };`);
  const tree = widgetTree(r);
  const cardPanel = direct(tree, 'ActionPanel')[0];
  const cardAction = actionsOf(cardPanel).find((a) => a.p.title === 'Card');
  const submenu = find(cardPanel, 'ActionPanel.Submenu');
  assert.ok(submenu, 'submenu serialized');
  const subAction = actionsOf(submenu)[0];
  const itemPanel = direct(direct(tree, 'Widget.List.Item')[0], 'ActionPanel')[0];
  const itemAction = actionsOf(itemPanel)[0];
  for (const a of [cardAction, subAction, itemAction]) assert.equal(typeof a.p._id, 'string');

  r.send({ type: 'action', id: cardAction.p._id });
  await r.waitFor(() => r.log() === 'card;');
  r.send({ type: 'action', id: subAction.p._id });
  await r.waitFor(() => r.log() === 'card;submenu;');
  r.send({ type: 'action', id: itemAction.p._id });
  await r.waitFor(() => r.log() === 'card;submenu;item;');
  r.stop();
  assert.deepEqual(r.errors, []);
});

test('media playback callbacks dispatch through their synthetic actions', async () => {
  const r = await start(HEAD + `
    const fs = require('fs'); const path = require('path');
    const log = (s) => fs.appendFileSync(path.join(__dirname, 'log'), s + ';');
    module.exports = function () {
      return h(api.Widget.Media, {
        isLoading: false,
        media: { title: 'Track', position: 1, observedAt: 1000, isPlaying: false },
        onTogglePlayback: () => log('toggle'),
        onNext: () => log('next'),
        onPrevious: () => log('previous'),
      });
    };`);
  const tree = widgetTree(r);
  const panel = direct(tree, 'ActionPanel')[0];
  const acts = actionsOf(panel);
  assert.deepEqual(acts.map((a) => a.t), ['Action.TogglePlayback', 'Action.NextTrack', 'Action.PreviousTrack']);
  assert.equal(acts[0].p.title, 'Play');
  for (const a of acts) {
    r.send({ type: 'action', id: a.p._id });
    await sleep(120);
  }
  await r.waitFor(() => r.log() === 'toggle;next;previous;');
  r.stop();
  assert.deepEqual(r.errors, []);
});

test('actions keep stable ids across live renders and removed actions are refused as stale', async () => {
  const r = await start(HEAD + `
    const fs = require('fs'); const path = require('path');
    const log = (s) => fs.appendFileSync(path.join(__dirname, 'log'), s);
    module.exports = function () {
      const [second, setSecond] = React.useState(false);
      React.useEffect(() => { const t = setTimeout(() => setSecond(true), 700); return () => clearTimeout(t); }, []);
      return h(api.Widget.List, { isLoading: false,
        actions: h(api.ActionPanel, null, h(api.Action, { title: 'Card', onAction: () => log('card') })) },
        h(api.Widget.List.Item, { id: second ? 'b' : 'a', title: second ? 'B' : 'A',
          actions: h(api.ActionPanel, null, h(api.Action, { title: 'Item', onAction: () => log(second ? 'b' : 'a') })) }));
    };`, { settle: 200 });
  const first = widgetTree(r);
  const cardId = actionsOf(direct(first, 'ActionPanel')[0])[0].p._id;
  const oldItemId = actionsOf(direct(direct(first, 'Widget.List.Item')[0], 'ActionPanel')[0])[0].p._id;
  await r.waitFor(() => r.widgets.length >= 2);
  const second = widgetTree(r);
  const cardId2 = actionsOf(direct(second, 'ActionPanel')[0])[0].p._id;
  assert.equal(cardId, cardId2, 'card action id is stable across updates');
  r.send({ type: 'action', id: cardId });
  await r.waitFor(() => r.log() === 'card');
  r.send({ type: 'action', id: oldItemId });
  await sleep(250);
  assert.equal(r.log(), 'card', 'action from a gone item is refused');
  const bNode = direct(second, 'Widget.List.Item').find((n) => n.p.id === 'b');
  const bId = actionsOf(direct(bNode, 'ActionPanel')[0])[0].p._id;
  r.send({ type: 'action', id: bId });
  await r.waitFor(() => r.log() === 'cardb');
  r.stop();
  assert.ok(r.stderr.some((l) => l.includes('stale action')));
});

test('host-call launchCommand/open/clipboard work from a widget action, including built-in actions', async () => {
  const r = await start(HEAD + `
    module.exports = function () {
      return h(api.Widget.Status, { isLoading: false, title: 'Host calls',
        actions: h(api.ActionPanel, null,
          h(api.Action, { title: 'Do Calls', onAction: async () => {
            await api.launchCommand({ name: 'target', type: api.LaunchType.UserInitiated, arguments: { a: '1' } });
            await api.open('https://example.test/x');
            await api.Clipboard.copy('hello');
          } }),
          h(api.Action.OpenInBrowser, { title: 'Browser', url: 'https://example.test/browser' }),
          h(api.Action.CopyToClipboard, { title: 'Copy It', content: 'copy-me' }),
          h(api.Action.Open, { title: 'Open File', target: '/tmp/file' })) });
    };`);
  const tree = widgetTree(r);
  const acts = Object.fromEntries(actionsOf(tree).map((a) => [a.p.title, a]));
  r.send({ type: 'action', id: acts['Do Calls'].p._id });
  await r.waitFor(() => r.calls.some((c) => c.method === 'clipboard.copy' && c.params.text === 'hello'));
  r.send({ type: 'action', id: acts.Browser.p._id });
  await r.waitFor(() => r.calls.some((c) => c.method === 'open' && c.params.target === 'https://example.test/browser'));
  r.send({ type: 'action', id: acts['Copy It'].p._id });
  await r.waitFor(() => r.calls.some((c) => c.method === 'clipboard.copy' && c.params.text === 'copy-me'));
  r.send({ type: 'action', id: acts['Open File'].p._id });
  await r.waitFor(() => r.calls.some((c) => c.method === 'open' && c.params.target === '/tmp/file'));
  r.stop();
  assert.deepEqual(r.errors, []);
  const launch = r.calls.find((c) => c.method === 'launchCommand');
  assert.equal(launch.params.name, 'target');
  assert.equal(launch.params.type, 'userInitiated');
  assert.deepEqual(launch.params.arguments, { a: '1' });
  assert.ok(r.calls.some((c) => c.method === 'open' && c.params.target === 'https://example.test/x'));
  assert.ok(r.huds.some((m) => m.title === 'Copied to Clipboard' && m.ownTitle === true));
});

test('auto-run feedback and setup calls throw the documented error during a run but work inside actions', async () => {
  const run = await start(HEAD + `
    module.exports = function () {
      const [out, setOut] = React.useState(null);
      React.useEffect(() => {
        (async () => {
          const results = {};
          const check = async (name, fn) => { try { await fn(); results[name] = 'ok'; } catch (e) { results[name] = e.message; } };
          await check('toast', () => api.showToast({ title: 't' }));
          await check('hud', () => api.showHUD('h'));
          await check('alert', () => api.confirmAlert({ title: 'a' }));
          await check('extPrefs', () => api.openExtensionPreferences());
          await check('cmdPrefs', () => api.openCommandPreferences());
          await check('launchUI', () => api.launchCommand({ name: 'ui' }));
          await check('launchBG', () => api.launchCommand({ name: 'bg', type: api.LaunchType.Background }));
          setOut(results);
        })();
      }, []);
      return h(api.Widget.Status, { isLoading: !out, title: out ? JSON.stringify(out) : 'loading' });
    };`);
  await run.waitFor(() => run.widgets.length >= 1);
  const out = JSON.parse(widgetTree(run).p.title);
  run.stop();
  assert.deepEqual(run.errors, []);
  for (const k of ['toast', 'hud', 'alert', 'launchUI']) {
    assert.match(out[k], /cannot open feedback or setup UI automatically/);
    assert.match(out[k], /widget action/);
  }
  assert.match(out.extPrefs, /cannot open feedback or setup UI automatically/);
  assert.match(out.cmdPrefs, /cannot open feedback or setup UI automatically/);
  assert.equal(out.launchBG, 'ok', 'background launches are allowed during a run');
  assert.equal(run.toasts.length, 0);
  assert.equal(run.huds.length, 0);
  assert.equal(run.calls.filter((c) => c.method === 'alert.confirm').length, 0);
  const launches = run.calls.filter((c) => c.method === 'launchCommand');
  assert.deepEqual(launches.map((c) => [c.params.name, c.params.type]), [['bg', 'background']]);

  const act = await start(HEAD + `
    module.exports = function () {
      return h(api.Widget.Status, {
        isLoading: false,
        title: 'Action',
        actions: h(api.ActionPanel, null,
          h(api.Action, {
            title: 'Feedback',
            onAction: async () => {
              await api.showToast({ title: 'toast-ok' });
              await api.showHUD('hud-ok');
              const ok = await api.confirmAlert({ title: 'Sure?', message: 'Yes' });
              await api.launchCommand({ name: 'ui', type: api.LaunchType.UserInitiated });
              try { await api.openExtensionPreferences(); } catch (e) { console.error('prefs-error:' + e.message); }
              return ok;
            },
          })),
      });
    };`, { answers: { 'alert.confirm': true } });
  const action = actionsOf(widgetTree(act))[0];
  act.send({ type: 'action', id: action.p._id });
  await act.waitFor(() => act.calls.some((c) => c.method === 'launchCommand'));
  await act.waitFor(() => act.toasts.length >= 1);
  act.stop();
  assert.deepEqual(act.errors, []);
  assert.ok(act.toasts.some((m) => m.title === 'toast-ok'));
  assert.ok(act.huds.some((m) => m.title === 'hud-ok'));
  assert.ok(act.calls.some((c) => c.method === 'alert.confirm'));
  assert.ok(act.calls.some((c) => c.method === 'launchCommand' && c.params.type === 'userInitiated'));
  assert.ok(act.stderr.some((l) => /prefs-error:not supported in Ferrocast yet: openExtensionPreferences/.test(l)), 'openExtensionPreferences is still unsupported but no longer rejected as automatic UI');
});

test('render, effect errors and unhandled rejections become widget errors without crashing the loop', async () => {
  const renderErr = await start(HEAD + `
    module.exports = function () { throw new Error('render boom'); };`);
  await renderErr.waitFor(() => renderErr.errors.length >= 1);
  renderErr.stop();
  assert.equal(renderErr.widgets.length, 0);
  assert.equal(renderErr.errors[0].message, 'render boom');
  assert.equal(renderErr.errors[0].widget, 'demo');

  const effectErr = await start(HEAD + `
    module.exports = function () {
      React.useEffect(() => { throw new Error('effect boom'); }, []);
      return h(api.Widget.Status, { isLoading: true, title: 'x' });
    };`);
  await effectErr.waitFor(() => effectErr.errors.length >= 1);
  effectErr.stop();
  assert.equal(effectErr.widgets.length, 0);
  assert.match(effectErr.errors[0].message, /effect boom/);

  const rejected = await start(HEAD + `
    module.exports = function () {
      React.useEffect(() => { Promise.reject(new Error('reject boom')); }, []);
      return h(api.Widget.Status, { isLoading: true, title: 'x' });
    };`);
  await rejected.waitFor(() => rejected.errors.length >= 1);
  rejected.stop();
  assert.equal(rejected.widgets.length, 0);
  assert.match(rejected.errors[0].message, /reject boom/);
});

test('Widget launch sets environment.launchType=background, commandName and props for the widget name', async () => {
  const r = await start(HEAD + `
    module.exports = function (props) {
      return h(api.Widget.Status, { isLoading: false, title: JSON.stringify({
        commandName: api.environment.commandName,
        launchType: api.environment.launchType,
        propsLaunchType: props.launchType,
        args: props.arguments,
        pref: api.getPreferenceValues().token,
      }) });
    };`, { widget: 'pull-requests', prefs: { token: 'abc' } });
  r.stop();
  assert.deepEqual(r.errors, []);
  assert.equal(r.widgets[0].widget, 'pull-requests');
  assert.deepEqual(JSON.parse(widgetTree(r).p.title), {
    commandName: 'pull-requests', launchType: 'background', propsLaunchType: 'background', args: {}, pref: 'abc',
  });
});
