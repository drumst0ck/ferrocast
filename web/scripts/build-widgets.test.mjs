import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { inflateRawSync } from 'node:zlib';
import { afterAll, describe, expect, it } from 'vitest';
import { buildWidgets } from './build-widgets.mjs';

const webRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repoRoot = resolve(webRoot, '..');
const catalog = JSON.parse(readFileSync(join(webRoot, 'src/data/widgets.json'), 'utf8')).widgets;
const scratch = mkdtempSync(join(tmpdir(), 'widgets-build-'));
afterAll(() => rmSync(scratch, { recursive: true, force: true }));

function readZip(buf) {
  let eocd = -1;
  for (let i = buf.length - 22; i >= 0; i--) {
    if (buf.readUInt32LE(i) === 0x06054b50) { eocd = i; break; }
  }
  if (eocd < 0) throw new Error('not a zip: EOCD not found');
  const count = buf.readUInt16LE(eocd + 10);
  const cdOffset = buf.readUInt32LE(eocd + 16);
  const entries = new Map();
  let p = cdOffset;
  for (let n = 0; n < count; n++) {
    if (buf.readUInt32LE(p) !== 0x02014b50) throw new Error('bad central directory header');
    const method = buf.readUInt16LE(p + 10);
    const compSize = buf.readUInt32LE(p + 20);
    const nameLen = buf.readUInt16LE(p + 28);
    const extraLen = buf.readUInt16LE(p + 30);
    const commentLen = buf.readUInt16LE(p + 32);
    const localOffset = buf.readUInt32LE(p + 42);
    const name = buf.toString('utf8', p + 46, p + 46 + nameLen);
    if (buf.readUInt32LE(localOffset) !== 0x04034b50) throw new Error('bad local header');
    const lNameLen = buf.readUInt16LE(localOffset + 26);
    const lExtraLen = buf.readUInt16LE(localOffset + 28);
    const start = localOffset + 30 + lNameLen + lExtraLen;
    const raw = buf.subarray(start, start + compSize);
    const data = method === 8 ? inflateRawSync(raw) : method === 0 ? Buffer.from(raw) : null;
    if (!data) throw new Error(`unsupported zip method ${method}`);
    entries.set(name, data);
    p += 46 + nameLen + extraLen + commentLen;
  }
  return entries;
}

describe('widget packages and zips', () => {
  it('builds deterministic zips for every catalog widget with the expected files', () => {
    const outA = join(scratch, 'a');
    const outB = join(scratch, 'b');
    const first = buildWidgets({ outDir: outA });
    const second = buildWidgets({ outDir: outB });
    expect(first.map((w) => w.slug)).toEqual(catalog.map((w) => w.slug));
    for (const w of catalog) {
      const a = readFileSync(join(outA, `${w.slug}.zip`));
      const b = readFileSync(join(outB, `${w.slug}.zip`));
      expect(a.equals(b), `${w.slug} deterministic`).toBe(true);
      expect(a.length).toBeLessThan(80_000);
      expect(readFileSync(join(outA, `${w.slug}.png`)).equals(readFileSync(join(repoRoot, 'widgets', w.slug, 'icon.png')))).toBe(true);
      const zip = readZip(a);
      const names = [...zip.keys()];
      expect(names, w.slug).toEqual([...names].sort());
      for (const required of ['package.json', `${w.entry}.js`, 'icon.png', `src/widgets/${w.entry}.tsx`]) {
        expect(zip.has(required), `${w.slug}: ${required}`).toBe(true);
      }
      const pkg = JSON.parse(zip.get('package.json').toString('utf8'));
      expect(pkg.name).toBe(w.slug);
      expect(pkg.icon).toBe('icon.png');
      expect(pkg.author).toBe('ferrocast');
      expect(pkg.license).toBe('MIT');
      expect(pkg.widgets).toHaveLength(1);
      expect(pkg.widgets[0].name).toBe(w.entry);
      if (w.interval === null) expect(pkg.widgets[0].interval).toBeUndefined();
      else expect(pkg.widgets[0].interval).toBe(w.interval);
      expect(zip.get(`${w.entry}.js`).equals(readFileSync(join(repoRoot, 'widgets', w.slug, `${w.entry}.js`)))).toBe(true);
      expect(zip.get(`src/widgets/${w.entry}.tsx`).equals(readFileSync(join(repoRoot, 'widgets', w.slug, 'src', 'widgets', `${w.entry}.tsx`)))).toBe(true);
      const jsPath = join(repoRoot, 'widgets', w.slug, `${w.entry}.js`);
      expect(execFileSync(process.execPath, ['--check', jsPath]).length).toBe(0);
    }
  });

  it('keeps the committed public zips in sync with the build', () => {
    const out = join(scratch, 'committed');
    buildWidgets({ outDir: out });
    for (const w of catalog) {
      const committed = join(webRoot, 'public', 'widgets', `${w.slug}.zip`);
      expect(existsSync(committed), committed).toBe(true);
      expect(readFileSync(committed).equals(readFileSync(join(out, `${w.slug}.zip`))), w.slug).toBe(true);
      expect(existsSync(join(webRoot, 'public', 'widgets', `${w.slug}.png`)), w.slug).toBe(true);
    }
  });

  it('refuses a widget whose compiled entry or manifest is missing', () => {
    const widgetsRoot = join(scratch, 'widgets');
    const slug = 'broken-widget';
    const dir = join(widgetsRoot, slug);
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, 'package.json'), JSON.stringify({
      name: slug, widgets: [{ name: 'broken', title: 'Broken', description: 'Broken widget' }],
    }));
    const badCatalog = [{
      slug, entry: 'broken', title: 'Broken', description: 'x'.repeat(130), category: 'Test',
      templates: ['List'], author: 'ferrocast', version: '1.0.0', interval: null,
      network: [], preferences: [], sourcePath: `widgets/${slug}`, icon: `/widgets/${slug}.png`,
      theme: 'system', accent: '#f0535f',
    }];
    expect(() => buildWidgets({ widgetsRoot, outDir: join(scratch, 'broken-out'), catalog: badCatalog })).toThrow(/broken\.js/);
  });
});
