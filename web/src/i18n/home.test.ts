import { describe, expect, it } from 'vitest';
import { en } from './home.en';
import { es } from './home.es';

/** Flatten to "path:type" (arrays keep their length) so any missing key, extra key or length drift shows up. */
function shape(v: unknown, path = ''): string[] {
  if (Array.isArray(v)) return [`${path}[len=${v.length}]`, ...v.flatMap((x, i) => shape(x, `${path}[${i}]`))];
  if (v && typeof v === 'object') return Object.entries(v).flatMap(([k, x]) => shape(x, path ? `${path}.${k}` : k));
  return [`${path}:${typeof v}`];
}
const placeholders = (s: string) => (s.match(/\{\w+\}/g) ?? []).sort().join(',');
function walk(a: unknown, b: unknown, path: string, out: string[]) {
  if (typeof a === 'string' && typeof b === 'string') { if (placeholders(a) !== placeholders(b)) out.push(path); return; }
  if (Array.isArray(a) && Array.isArray(b)) { a.forEach((x, i) => walk(x, b[i], `${path}[${i}]`, out)); return; }
  if (a && b && typeof a === 'object' && typeof b === 'object') for (const k of Object.keys(a)) walk((a as any)[k], (b as any)[k], `${path}.${k}`, out);
}

describe('home copy', () => {
  it('English and Spanish have identical key sets and array lengths', () => {
    expect(shape(es)).toEqual(shape(en));
  });
  it('uses the same {placeholders} in both languages', () => {
    const bad: string[] = [];
    walk(en, es, '', bad);
    expect(bad).toEqual([]);
  });
  it('has meta descriptions that fit 140-155 characters once filled', () => {
    for (const t of [en, es]) {
      const d = t.meta.description.replace('{pairs}', '275').replace('{tools}', '26');
      expect(d.length).toBeGreaterThanOrEqual(140);
      expect(d.length).toBeLessThanOrEqual(155);
    }
  });
  it('never uses voseo in the Spanish copy', () => {
    const text = JSON.stringify(es);
    expect(text).not.toMatch(/\b(vos|tenés|podés|querés|pulsá|arrastrá|hacé|mirá|elegí)\b/i);
  });
  it('translates every launcher-demo label in Spanish', () => {
    const keys = ['result', 'calculator', 'answer', 'commands', 'results', 'useWith', 'searchWeb', 'askAi', 'kindCommand', 'kindFallback', 'timeIn'] as const;
    for (const k of keys) {
      expect(typeof en.demo[k], k).toBe('string');
      expect(es.demo[k], k).not.toBe(en.demo[k]);
    }
    expect(es.demo.cmds.map((c) => c[0])).not.toEqual(en.demo.cmds.map((c) => c[0]));
    expect(en.demo.cmds).toHaveLength(9);
  });
});

describe('home Command Stage copy', () => {
  it('has three stage preview states with four rows each in both languages', () => {
    for (const t of [en, es]) {
      const states = (t.hero as any).states as any[];
      expect(states).toHaveLength(3);
      for (const s of states) {
        expect(typeof s.label).toBe('string');
        expect(s.label.length).toBeGreaterThan(0);
        expect(typeof s.query).toBe('string');
        expect(s.query.length).toBeGreaterThan(0);
        expect(s.rows).toHaveLength(4);
        for (const row of s.rows) expect(row).toHaveLength(4);
      }
    }
    const labels = (t: typeof en) => ((t.hero as any).states as any[]).map((s) => s.label);
    expect(labels(es)).not.toEqual(labels(en));
  });

  it('has three tour chapters with local links and mock data', () => {
    for (const t of [en, es]) {
      const tour = t.tour as any;
      for (const id of ['search', 'convert', 'ai'] as const) {
        const ch = tour[id];
        expect(ch.num).toBeTruthy();
        expect(ch.title).toBeTruthy();
        expect(ch.tabDesc).toBeTruthy();
        expect(ch.body).toBeTruthy();
        expect(ch.linkLabel).toBeTruthy();
        expect(ch.linkHref.startsWith('/')).toBe(true);
      }
      expect(tour.search.rows).toHaveLength(4);
      expect(tour.convert.wheelRows).toHaveLength(3);
    }
    expect((es.tour as any).convert.title).not.toBe((en.tour as any).convert.title);
    expect((es.tour as any).ai.linkHref).toContain('/es/');
  });

  it('lists the secondary links, proof strip and install band in both languages', () => {
    for (const t of [en, es]) {
      const more = t.more as any;
      expect(more.title).toBeTruthy();
      expect(more.items).toHaveLength(6);
      for (const [label, href] of more.items as [string, string][]) {
        expect(label).toBeTruthy();
        expect(href.startsWith('/')).toBe(true);
      }
      const proof = t.proof as any;
      expect(proof.items).toHaveLength(5);
      for (const [num, text] of proof.items as [string, string][]) {
        expect(num).toBeTruthy();
        expect(text).toBeTruthy();
      }
      const install = t.install as any;
      expect(install.titlePre).toBeTruthy();
      expect(install.titleKey).toContain('⌥ Space');
      expect(install.brewCmd).toBe('brew upgrade ferrocast');
      expect(install.guide).toBeTruthy();
      const footer = t.footer as any;
      expect(footer.linksAria).toBeTruthy();
      expect(footer.copyright).toContain('MIT');
    }
    expect((es.more as any).title).not.toBe((en.more as any).title);
    expect((es.install as any).cta).not.toBe((en.install as any).cta);
  });
});
