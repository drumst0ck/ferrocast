import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import widgetsData from '../../data/widgets.json';
import { GET as widgetsJson } from '../../pages/widgets.json';
import { GET as llms } from '../../pages/llms.txt';
import {
  allWidgets,
  downloadUrl,
  installUrl,
  sourceUrl,
  validateWidgets,
  widgetBySlug,
  widgetMeta,
  widgetsHubMeta,
} from './widgets';
import {
  widgetCategoriesEs,
  widgetDescriptionsEs,
  widgetTitlesEs,
  widgetsEsCopy,
  widgetsEsMeta,
} from '../../i18n/widgets-es';

const repoRoot = resolve(process.cwd(), '..');
const VOSEO = /\b(vos|tenés|podés|querés|hacé|andá|sos|decí|fijate)\b/i;

function expectBad(mutate: (d: any) => void) {
  const data = structuredClone(widgetsData) as any;
  mutate(data);
  expect(() => validateWidgets(data)).toThrow();
}

describe('widget catalog', () => {
  const widgets = allWidgets();

  it('lists the three curated widgets with unique slugs and titles', () => {
    expect(widgets).toHaveLength(3);
    expect(widgets.map((w) => w.slug)).toEqual(['hacker-news', 'crypto-charts', 'focus-timer']);
    expect(new Set(widgets.map((w) => w.slug)).size).toBe(3);
    expect(new Set(widgets.map((w) => w.title)).size).toBe(3);
    expect(new Set(widgets.map((w) => w.entry)).size).toBe(3);
    expect(new Set(widgets.map((w) => w.sourcePath)).size).toBe(3);
  });

  it('has descriptions, meta titles and Spanish copy within the site limits', () => {
    const titles = new Set<string>();
    for (const w of widgets) {
      expect(w.description.length, `${w.slug} description`).toBeGreaterThanOrEqual(120);
      expect(w.description.length, `${w.slug} description`).toBeLessThanOrEqual(155);
      const meta = widgetMeta(w);
      expect(meta.title.length, meta.title).toBeLessThanOrEqual(60);
      expect(meta.description, w.slug).toBe(w.description);
      expect(titleExists(titles, meta.title), meta.title).toBe(true);
      expect(widgetDescriptionsEs[w.slug], `${w.slug} es description`).toBeTruthy();
      expect(widgetDescriptionsEs[w.slug].length, `${w.slug} es description`).toBeGreaterThanOrEqual(120);
      expect(widgetDescriptionsEs[w.slug].length, `${w.slug} es description`).toBeLessThanOrEqual(155);
      expect(widgetTitlesEs[w.slug], `${w.slug} es title`).toBeTruthy();
      expect(widgetCategoriesEs[w.category], w.category).toBeTruthy();
      expect(widgetBySlug(w.slug)).toEqual(w);
    }
    const hub = widgetsHubMeta(widgets.length);
    expect(hub.title.length).toBeLessThanOrEqual(60);
    expect(hub.description.length).toBeGreaterThanOrEqual(120);
    expect(hub.description.length).toBeLessThanOrEqual(155);
    const esHub = widgetsEsMeta(widgets.length);
    expect(esHub.title.length).toBeLessThanOrEqual(60);
    expect(esHub.description.length).toBeGreaterThanOrEqual(120);
    expect(esHub.description.length).toBeLessThanOrEqual(155);
    const esBlobs = [
      esHub.description,
      ...Object.values(widgetDescriptionsEs),
      ...Object.values(widgetTitlesEs),
      ...Object.values(widgetsEsCopy),
    ].filter((v): v is string => typeof v === 'string');
    for (const text of esBlobs) expect(text).not.toMatch(VOSEO);
  });

  it('validates every catalog package on disk against its manifest and source', () => {
    for (const w of widgets) {
      expect(w.templates.length).toBeGreaterThan(0);
      expect(w.sourcePath).toBe(`widgets/${w.slug}`);
      const dir = resolve(repoRoot, w.sourcePath);
      expect(existsSync(dir), w.slug).toBe(true);
      const pkg = JSON.parse(readFileSync(resolve(dir, 'package.json'), 'utf8'));
      expect(pkg.name, w.slug).toBe(w.slug);
      expect(pkg.title, w.slug).toBe(w.title);
      expect(pkg.author, w.slug).toBe('ferrocast');
      expect(pkg.license, w.slug).toBe('MIT');
      expect(pkg.icon, w.slug).toBe('icon.png');
      expect(pkg.platforms, w.slug).toEqual(['macOS']);
      expect(Array.isArray(pkg.categories) && pkg.categories.length > 0, w.slug).toBe(true);
      expect(pkg.widgets, w.slug).toHaveLength(1);
      expect(pkg.widgets[0].name, w.slug).toBe(w.entry);
      expect(pkg.widgets[0].title, w.slug).toBe(w.title);
      expect(pkg.widgets[0].description, w.slug).toBe(w.description);
      if (w.interval === null) expect(pkg.widgets[0].interval, w.slug).toBeUndefined();
      else expect(pkg.widgets[0].interval, w.slug).toBe(w.interval);

      const jsPath = resolve(dir, `${w.entry}.js`);
      const tsxPath = resolve(dir, 'src', 'widgets', `${w.entry}.tsx`);
      expect(existsSync(jsPath), jsPath).toBe(true);
      expect(existsSync(tsxPath), tsxPath).toBe(true);
      expect(existsSync(resolve(dir, 'icon.png')), w.slug).toBe(true);
      const js = readFileSync(jsPath, 'utf8');
      expect(js.startsWith("'use strict';"), w.slug).toBe(true);
      const requires = [...js.matchAll(/require\(['"]([^'"]+)['"]\)/g)].map((m) => m[1]).sort();
      expect([...new Set(requires)], w.slug).toEqual(['@raycast/api', 'react']);
      expect(js, w.slug).toContain('exports.default');
      expect(js, w.slug).not.toMatch(/from ['"]@raycast/);
      expect(js, w.slug).not.toContain('ferrocast');
      expect(js, w.slug).not.toMatch(/<[A-Z][A-Za-z.]*[\s/>]/); // compiled JS, no JSX
    }
  });

  it('rejects malformed catalogs strictly', () => {
    expect(() => validateWidgets({})).toThrow();
    expect(() => validateWidgets({ widgets: [] })).toThrow();
    expectBad((d) => { d.widgets[1].slug = d.widgets[0].slug; });
    expectBad((d) => { d.widgets[1].entry = d.widgets[0].entry; });
    expectBad((d) => { d.widgets[0].description = 'too short'; });
    expectBad((d) => { d.widgets[0].description = 'x'.repeat(156); });
    expectBad((d) => { d.widgets[0].templates = ['Unknown']; });
    expectBad((d) => { d.widgets[0].templates = []; });
    expectBad((d) => { d.widgets[0].interval = '5s'; });
    expectBad((d) => { d.widgets[0].interval = '15x'; });
    expectBad((d) => { d.widgets[0].network = ['https://api.example.com/v1']; });
    expectBad((d) => { d.widgets[0].sourcePath = 'widgets/other'; });
    expectBad((d) => { d.widgets[0].author = ''; });
    expectBad((d) => { d.widgets[0].version = '1.0'; });
    expectBad((d) => { d.widgets[0].icon = '/icon.png'; });
    expectBad((d) => {
      d.widgets[0].preferences = [{ name: 'apiKey', type: 'bogus', title: 'Key', description: 'A key', required: false }];
    });
  });
});

function titleExists(seen: Set<string>, title: string): boolean {
  if (seen.has(title)) return false;
  seen.add(title);
  return true;
}

describe('widget URLs', () => {
  it('builds download, install and source URLs with encoding', () => {
    expect(downloadUrl('hacker-news')).toBe('https://ferrocast.app/widgets/hacker-news.zip');
    const zip = downloadUrl('crypto-charts');
    expect(zip).toBe('https://ferrocast.app/widgets/crypto-charts.zip');
    expect(installUrl('crypto-charts')).toBe(`ferrocast://widgets/install?url=${encodeURIComponent(zip)}`);
    expect(installUrl('crypto-charts')).toContain('https%3A%2F%2Fferrocast.app%2Fwidgets%2Fcrypto-charts.zip');
    expect(installUrl('focus-timer')).toBe(
      'ferrocast://widgets/install?url=https%3A%2F%2Fferrocast.app%2Fwidgets%2Ffocus-timer.zip',
    );
    expect(sourceUrl('focus-timer')).toBe(
      'https://github.com/drumst0ck/ferrocast/tree/master/widgets/focus-timer',
    );
    for (const slug of ['nope', '../etc', '']) {
      expect(() => downloadUrl(slug)).toThrow();
      expect(() => installUrl(slug)).toThrow();
      expect(() => sourceUrl(slug)).toThrow();
      expect(() => widgetBySlug(slug)).toThrow();
    }
  });
});

describe('widget endpoints and llms.txt', () => {
  it('serves the catalog as application/json with URLs and manifest metadata', async () => {
    const res = await widgetsJson();
    expect(res.headers.get('Content-Type')).toContain('application/json');
    const body = (await res.json()) as { widgets: any[] };
    expect(body.widgets).toHaveLength(3);
    for (const w of allWidgets()) {
      const item = body.widgets.find((x) => x.slug === w.slug);
      expect(item, w.slug).toBeTruthy();
      expect(item).toMatchObject({
        slug: w.slug,
        title: w.title,
        description: w.description,
        templates: w.templates,
        author: w.author,
        version: w.version,
        interval: w.interval,
        downloadUrl: downloadUrl(w.slug),
        installUrl: installUrl(w.slug),
        sourceUrl: sourceUrl(w.slug),
      });
      expect(item.manifest).toMatchObject({
        name: w.slug,
        title: w.title,
        author: 'ferrocast',
        license: 'MIT',
        icon: 'icon.png',
        widgets: [{ name: w.entry, title: w.title, description: w.description }],
      });
    }
  });

  it('mentions the widget repository, JSON catalog and every download in llms.txt', async () => {
    const text = await (await llms()).text();
    expect(text).toContain('https://ferrocast.app/widgets/');
    expect(text).toContain('https://ferrocast.app/es/widgets/');
    expect(text).toContain('https://ferrocast.app/widgets.json');
    expect(text).toContain('/docs/launcher/widgets/');
    for (const w of allWidgets()) {
      expect(text, w.slug).toContain(`https://ferrocast.app/widgets/${w.slug}.zip`);
      expect(text, w.slug).toContain(`https://ferrocast.app/widgets/${w.slug}/`);
    }
  });
});
