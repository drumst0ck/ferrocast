import { existsSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { en } from '../i18n/home.en';
import { es } from '../i18n/home.es';
import { widgetTitlesEs } from '../i18n/widgets-es';
import { repo } from '../data/install';
import { consentCopy } from './consent/copy';
import { buildSiteFooter, guideGroups, type FooterLink } from './site-footer';
import { familyHubs } from './seo/convert';
import { esPairs, hub as esHub } from './seo/convert-es';
import { guideBlocks } from './seo/guides';
import { allTools } from './seo/tools';
import { allWidgets } from './seo/widgets';

type Lang = 'en' | 'es';
const copy = { en: en.footer, es: es.footer };
const flat = (lang: Lang): (FooterLink & { column: string; group?: string })[] => {
  const out: (FooterLink & { column: string; group?: string })[] = [];
  for (const col of buildSiteFooter(lang, copy[lang])) {
    for (const group of col.groups) {
      for (const link of group.links) out.push({ ...link, column: col.id, group: group.title });
    }
  }
  return out;
};

const pageExists = (path: string) => {
  const rel = path.replace(/^\/|\/$/g, '');
  return existsSync(`src/pages/${rel}.astro`) || existsSync(`src/pages/${rel}/index.astro`);
};

const docsExists = (path: string) => {
  const dir = path === '/es/docs/' ? 'src/content/docs/es/docs' : 'src/content/docs/docs';
  return existsSync(`${dir}/index.mdx`) || existsSync(`${dir}/index.md`);
};

/** Dynamic routes are checked against their `getStaticPaths` source registry, never a guessed slug. */
function internalRouteExists(href: string): boolean {
  if (href === '/') return true;
  if (href === '/docs/' || href === '/es/docs/') return docsExists(href);
  if (/^\/tools\/[^/]+\/$/.test(href)) {
    const slug = href.slice('/tools/'.length, -1);
    return allTools().some((t) => t.slug === slug) && existsSync('src/pages/tools/[slug].astro');
  }
  if (/^\/widgets\/[^/]+\/$/.test(href)) {
    const slug = href.slice('/widgets/'.length, -1);
    return allWidgets().some((w) => w.slug === slug) && existsSync('src/pages/widgets/[slug].astro');
  }
  if (/^\/es\/widgets\/[^/]+\/$/.test(href)) {
    const slug = href.slice('/es/widgets/'.length, -1);
    return allWidgets().some((w) => w.slug === slug) && existsSync('src/pages/es/widgets/[slug].astro');
  }
  if (/^\/convert\/[^/]+\/$/.test(href)) {
    const id = href.slice('/convert/'.length, -1);
    return familyHubs().some((f) => f.id === id) && existsSync('src/pages/convert/[slug].astro');
  }
  if (/^\/es\/convertir\/[^/]+\/$/.test(href)) {
    const slug = href.slice('/es/convertir/'.length, -1);
    return esPairs.some((e) => e.slug === slug) && existsSync('src/pages/es/convertir/[slug].astro');
  }
  return pageExists(href);
}

describe('home footer registry', () => {
  it('renders six grouped columns in the same order for English and Spanish', () => {
    for (const lang of ['en', 'es'] as Lang[]) {
      const cols = buildSiteFooter(lang, copy[lang]);
      expect(cols.map((c) => c.id)).toEqual(['product', 'guides', 'tools', 'widgets', 'convert', 'resources']);
      for (const col of cols) {
        expect(col.title, col.id).toBeTruthy();
        expect(col.groups.length, col.id).toBeGreaterThan(0);
        for (const group of col.groups) expect(group.links.length, col.id).toBeGreaterThan(0);
      }
    }
  });

  it('includes every required static page, hub, guide, tool, widget and conversion route', () => {
    for (const lang of ['en', 'es'] as Lang[]) {
      const esl = lang === 'es';
      const links = flat(lang);
      const hrefs = new Set(links.map((l) => l.href));
      const requiredInternal = [
        esl ? '/es/' : '/',
        esl ? '/es/files/' : '/files/',
        esl ? '/es/tools/' : '/tools/',
        esl ? '/es/widgets/' : '/widgets/',
        esl ? '/es/docs/' : '/docs/',
        '/changelog/',
        esl ? '/es/facts/' : '/facts/',
        esl ? '/es/cookies/' : '/cookies/',
      ];
      for (const href of requiredInternal) expect(hrefs.has(href), `${lang} ${href}`).toBe(true);
      expect(hrefs.has(repo), `${lang} GitHub`).toBe(true);
      expect(hrefs.has(`${repo}/blob/master/LICENSE`), `${lang} License`).toBe(true);

      for (const block of guideBlocks(lang)) {
        for (const guide of block.guides) expect(hrefs.has(guide.path), `${lang} ${guide.path}`).toBe(true);
      }
      for (const tool of allTools()) expect(hrefs.has(`/tools/${tool.slug}/`), `${lang} ${tool.slug}`).toBe(true);
      for (const widget of allWidgets()) {
        const href = esl ? `/es/widgets/${widget.slug}/` : `/widgets/${widget.slug}/`;
        expect(hrefs.has(href), `${lang} ${href}`).toBe(true);
      }
      for (const family of familyHubs()) {
        expect(hrefs.has(`/convert/${family.id}/`), `${lang} ${family.id}`).toBe(true);
      }
      if (esl) {
        expect(hrefs.has(esHub.path), 'es conversion hub').toBe(true);
        for (const pair of esPairs) expect(hrefs.has(`/es/convertir/${pair.slug}/`), pair.slug).toBe(true);
        for (const link of links.filter((l) => l.href.startsWith('/tools/') && l.href !== '/tools/')) {
          expect(link.hreflang, `hreflang ${link.href}`).toBe('en');
        }
        for (const link of links.filter((l) => l.href.startsWith('/convert/'))) {
          expect(link.hreflang, `hreflang ${link.href}`).toBe('en');
        }
      }
    }
  });

  it('never emits duplicate hrefs or 404 internal links and excludes dynamic pair pages', () => {
    for (const lang of ['en', 'es'] as Lang[]) {
      const links = flat(lang);
      const hrefs = links.map((l) => l.href);
      expect(new Set(hrefs).size, `${lang} duplicates`).toBe(hrefs.length);
      for (const link of links) {
        if (link.external) {
          expect(link.href.startsWith('https://'), link.href).toBe(true);
          continue;
        }
        expect(link.href.startsWith('/'), link.href).toBe(true);
        expect(link.href.endsWith('/'), link.href).toBe(true);
        expect(internalRouteExists(link.href), `${lang} ${link.href}`).toBe(true);
      }
      expect(hrefs).not.toContain('/convert/');
      expect(hrefs).not.toContain('/es/changelog/');
      expect(hrefs.filter((h) => h.startsWith('/convert/'))).toHaveLength(familyHubs().length);
      if (lang === 'es') {
        expect(hrefs.filter((h) => h.startsWith('/es/tools/') && h !== '/es/tools/')).toEqual([]);
        expect(hrefs.filter((h) => h.startsWith('/es/convertir/'))).toHaveLength(esPairs.length + 1);
      }
    }
  });

  it('localizes column headings, labels and widget titles in Spanish', () => {
    const enCols = buildSiteFooter('en', en.footer);
    const esCols = buildSiteFooter('es', es.footer);
    for (const id of ['product', 'guides', 'tools', 'convert', 'resources']) {
      expect(esCols.find((c) => c.id === id)!.title).not.toBe(enCols.find((c) => c.id === id)!.title);
    }
    expect(copy.es.familyLabels).toMatchObject({
      images: 'Imágenes',
      video: 'Vídeo',
      documents: 'Documentos',
      slides: 'Presentaciones',
      spreadsheets: 'Hojas de cálculo',
      subtitles: 'Subtítulos',
    });
    const esWidgetLinks = flat('es').filter((l) => l.column === 'widgets');
    for (const widget of allWidgets()) {
      const link = esWidgetLinks.find((l) => l.href === `/es/widgets/${widget.slug}/`)!;
      expect(link.label).toBe(widgetTitlesEs[widget.slug]);
    }
    expect(esWidgetLinks.find((l) => l.href === '/es/widgets/crypto-charts/')!.label).not.toBe(
      flat('en').find((l) => l.href === '/widgets/crypto-charts/')!.label,
    );
    for (const lang of ['en', 'es'] as Lang[]) {
      const links = flat(lang);
      const cookie = links.find((l) => l.cookieSettings);
      expect(cookie, lang).toBeTruthy();
      expect(cookie!.href).toBe(consentCopy[lang].policyHref);
      expect(cookie!.label).toBe(consentCopy[lang].settings);
    }
  });

  it('shares the guide block grouping with GuidesNav without duplicates in the home footer', () => {
    for (const lang of ['en', 'es'] as Lang[]) {
      const groups = guideGroups(lang);
      expect(groups.map((g) => g.title)).toEqual(guideBlocks(lang).map((b) => b.title));
      expect(groups.flatMap((g) => g.links)).toHaveLength(guideBlocks(lang).flatMap((b) => b.guides).length);
      for (const group of groups) for (const link of group.links) expect(link.label, link.href).toBeTruthy();
    }
    const enGuideUrls = flat('en').filter((l) => l.column === 'guides').map((l) => l.href);
    expect(enGuideUrls).not.toContain('/files/');
    expect(enGuideUrls).not.toContain('/tools/organize-pdf/');
    const esGuideUrls = flat('es').filter((l) => l.column === 'guides').map((l) => l.href);
    expect(esGuideUrls).not.toContain('/es/files/');
    expect(esGuideUrls).not.toContain('/es/convertir/');
  });

  it('renders semantic grouped navigation with the cookie settings hook and no inline scripts', () => {
    const component = readFileSync('src/components/home/HomeFooter.astro', 'utf8');
    expect(component).toContain('buildSiteFooter');
    expect(component).toContain('aria-label={t.footer.linksAria}');
    expect(component).toContain('<ul');
    expect(component).toContain('<li>');
    expect(component).toContain('data-cookie-settings');
    expect(component).toContain('hreflang={link.hreflang}');
    expect(component).not.toContain('<script');
    const page = readFileSync('src/components/home/HomePage.astro', 'utf8');
    expect(page).toContain("import HomeFooter from './HomeFooter.astro'");
    expect(page).toContain('<HomeFooter t={t} lang={lang} />');
    expect(page).not.toContain('class="cs-foot-nav"');
    const siteFooter = readFileSync('src/components/SiteFooter.astro', 'utf8');
    expect(siteFooter).toContain("'/es/files/'");
  });
});
