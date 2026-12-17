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
  it('has localized Obsidian glass launcher header and widget copy in both languages', () => {
    for (const t of [en, es]) {
      for (const k of ['usage', 'quickAi', 'searchPlaceholder'] as const) {
        expect(typeof t.mock[k], k).toBe('string');
        expect(t.mock[k].length, k).toBeGreaterThan(0);
      }
      const w = t.hero.widgets;
      expect(Object.keys(w).sort()).toEqual(['agenda', 'now', 'recent', 'weather']);
      for (const id of ['recent', 'now', 'weather', 'agenda'] as const) {
        expect(w[id].title.length, id).toBeGreaterThan(0);
      }
      expect(w.recent.name).toBeTruthy();
      expect(w.recent.lastRun).toBeTruthy();
      expect(w.recent.chip).toBeTruthy();
      expect(w.recent.repeat).toBeTruthy();
      expect(w.now.track).toBe('Midnight City');
      expect(w.now.artist).toContain('M83');
      expect(w.now.state).toBeTruthy();
      expect(w.now.progressAria).toBeTruthy();
      expect(w.now.progressValue).toBeTruthy();
      expect(w.now.elapsed).toBe('2:41');
      expect(w.now.duration).toBe('4:03');
      expect(w.weather.temp).toBe('18°');
      expect(w.weather.condition).toBeTruthy();
      expect(w.weather.high).toBeTruthy();
      expect(w.weather.low).toBeTruthy();
      expect(w.weather.graphAria).toBeTruthy();
      expect(w.weather.hours).toEqual(['12', '14', '16', '18', '20']);
      expect(w.agenda.event).toBeTruthy();
      expect(w.agenda.time).toBeTruthy();
      expect(w.agenda.today).toBeTruthy();
      expect(w.agenda.days).toHaveLength(5);
      for (const day of w.agenda.days) {
        expect(day).toHaveLength(2);
        expect(day[0].length).toBeGreaterThan(0);
        expect(day[1].length).toBeGreaterThan(0);
      }
      expect(w.agenda.timelineAria).toBeTruthy();
      expect(w.agenda.after).toBeTruthy();
    }
    expect(en.mock.usage).toBe('4 of 4');
    expect(es.mock.usage).toBe('4 de 4');
    expect(en.mock.quickAi).toBe('Quick AI');
    expect(es.mock.quickAi).toBe('IA rápida');
    expect(es.mock.searchPlaceholder).not.toBe(en.mock.searchPlaceholder);
    expect(en.hero.widgets.recent.title).toBe('Recent command');
    expect(es.hero.widgets.recent.title).toBe('Comando reciente');
    expect(en.hero.widgets.recent.name).toBe('Timers');
    expect(es.hero.widgets.recent.name).toBe('Temporizadores');
    expect(en.hero.widgets.recent.lastRun).toBe('Last run · 2 min ago');
    expect(es.hero.widgets.recent.lastRun).toBe('Última ejecución · hace 2 min');
    expect(en.hero.widgets.recent.chip).toBe('Command');
    expect(es.hero.widgets.recent.chip).toBe('Comando');
    expect(en.hero.widgets.recent.repeat).toBe('Repeat');
    expect(es.hero.widgets.recent.repeat).toBe('Repetir');
    expect(en.hero.widgets.now.title).toBe('Now playing');
    expect(es.hero.widgets.now.title).toBe('Reproduciendo ahora');
    expect(en.hero.widgets.now.state).toBe('Playing');
    expect(es.hero.widgets.now.state).toBe('En reproducción');
    expect(en.hero.widgets.weather.title).toBe('Weather · Madrid');
    expect(es.hero.widgets.weather.title).toBe('Tiempo · Madrid');
    expect(en.hero.widgets.weather.condition).toBe('Partly cloudy');
    expect(es.hero.widgets.weather.condition).toBe('Parcialmente nublado');
    expect(en.hero.widgets.weather.high).toBe('High 21°');
    expect(es.hero.widgets.weather.low).toBe('Mín 14°');
    expect(en.hero.widgets.agenda.title).toBe('My agenda');
    expect(es.hero.widgets.agenda.title).toBe('Mi agenda');
    expect(en.hero.widgets.agenda.event).toBe('Design review');
    expect(es.hero.widgets.agenda.today).toBe('Hoy');
    expect(en.hero.widgets.agenda.time).toContain('in 24 min');
    expect(es.hero.widgets.agenda.time).toContain('en 24 min');
    expect(es.hero.widgets.agenda.event).not.toBe(en.hero.widgets.agenda.event);
    for (const id of ['recent', 'now', 'weather', 'agenda'] as const) {
      expect(es.hero.widgets[id].title, id).not.toBe(en.hero.widgets[id].title);
    }
  });

  it('has three tour chapters with local links and photo.heic glass search results', () => {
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
      expect(tour.search.query).toBe('photo.heic');
      expect(tour.search.rows).toHaveLength(4);
      for (const row of tour.search.rows) {
        expect(row).toHaveLength(4);
        for (const cell of row) expect(cell.length).toBeGreaterThan(0);
      }
      expect(tour.convert.wheelRows).toHaveLength(3);
    }
    expect(en.tour.search.rows[0][1]).toBe('photo.heic → photo.jpg');
    expect(es.tour.search.rows[0][3]).toBe('Convertir');
    expect(es.tour.search.rows[2][1]).toBe('18% de 240 = 43,2');
    expect((es.tour as any).convert.title).not.toBe((en.tour as any).convert.title);
    expect((es.tour as any).ai.linkHref).toContain('/es/');
  });

  it('keeps the legacy shared demo and navigation keys intact', () => {
    expect(en.nav.main).toBe('Main');
    expect(es.nav.main).toBe('Principal');
    expect(en.mock.brand).toBe('Ferrocast');
    expect(es.mock.brand).toBe('Ferrocast');
    expect((en.hero as any).states).toBeUndefined();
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
