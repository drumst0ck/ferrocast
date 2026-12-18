import type { HomeCopy } from '../i18n/home.en';
import { widgetTitlesEs } from '../i18n/widgets-es';
import { repo } from '../data/install';
import { consentCopy } from './consent/copy';
import { familyHubs } from './seo/convert';
import { esPairs } from './seo/convert-es';
import { guideBlocks, type GuideLang } from './seo/guides';
import { allTools } from './seo/tools';
import { allWidgets } from './seo/widgets';

export interface FooterLink {
  href: string;
  label: string;
  external?: boolean;
  cookieSettings?: boolean;
  hreflang?: GuideLang;
}

export interface FooterGroup {
  title?: string;
  links: FooterLink[];
}

export interface FooterColumn {
  id: string;
  title: string;
  groups: FooterGroup[];
}

/**
 * Guide blocks shared by the home footer and the non-home GuidesNav, in one language.
 * Excluded hrefs let the home footer keep each page in its primary column instead of repeating it.
 */
export function guideGroups(lang: GuideLang, base = '', exclude: ReadonlySet<string> = new Set()): FooterGroup[] {
  return guideBlocks(lang)
    .map((block) => ({
      title: block.title,
      links: block.guides
        .map((guide) => ({ href: `${base}${guide.path}`, label: guide.label }))
        .filter((link) => !exclude.has(link.href)),
    }))
    .filter((group) => group.links.length > 0);
}

const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** Complete grouped footer index for one language, built only from the site registries. */
export function buildSiteFooter(lang: GuideLang, footer: HomeCopy['footer'], base = ''): FooterColumn[] {
  const es = lang === 'es';
  const href = (path: string) => `${base}${path}`;
  const familyLabels = footer.familyLabels as Record<string, string>;
  const familyLabel = (id: string, fallback: string) => {
    const label = familyLabels[id];
    if (!label) throw new Error(`missing footer family label for "${id}"`);
    return label;
  };

  const productLinks: FooterLink[] = [
    { href: href(es ? '/es/' : '/'), label: footer.home },
    { href: href(es ? '/es/files/' : '/files/'), label: footer.files },
    { href: href(es ? '/es/tools/' : '/tools/'), label: footer.tools },
    { href: href(es ? '/es/widgets/' : '/widgets/'), label: footer.widgets },
  ];

  const toolLinks: FooterLink[] = allTools().map((tool) => ({
    href: href(`/tools/${tool.slug}/`),
    label: tool.name,
    ...(es ? { hreflang: 'en' as const } : {}),
  }));

  const widgetLinks: FooterLink[] = allWidgets().map((widget) => {
    if (!es) return { href: href(`/widgets/${widget.slug}/`), label: widget.title };
    const label = widgetTitlesEs[widget.slug];
    if (!label) throw new Error(`missing Spanish footer title for widget "${widget.slug}"`);
    return { href: href(`/es/widgets/${widget.slug}/`), label };
  });

  const families = familyHubs();
  const convertLinks: FooterLink[] = es
    ? [
        { href: href('/es/convertir/'), label: footer.convertHub },
        ...esPairs.map((pair) => ({
          href: href(`/es/convertir/${pair.slug}/`),
          label: `${cap(pair.inLabel)} a ${pair.outLabel}`,
        })),
        ...families.map((family) => ({
          href: href(`/convert/${family.id}/`),
          label: familyLabel(family.id, family.name),
          hreflang: 'en' as const,
        })),
      ]
    : families.map((family) => ({
        href: href(`/convert/${family.id}/`),
        label: familyLabel(family.id, family.name),
      }));

  const resourceLinks: FooterLink[] = [
    { href: href(es ? '/es/docs/' : '/docs/'), label: footer.docs },
    { href: href('/changelog/'), label: footer.changelog },
    { href: href(es ? '/es/facts/' : '/facts/'), label: footer.facts },
    { href: repo, label: footer.github, external: true },
    { href: `${repo}/blob/master/LICENSE`, label: footer.license, external: true },
    { href: href(consentCopy[lang].policyHref), label: consentCopy[lang].settings, cookieSettings: true },
  ];

  const reserved = new Set(
    [...productLinks, ...convertLinks, ...toolLinks, ...widgetLinks, ...resourceLinks].map((link) => link.href),
  );

  return [
    { id: 'product', title: footer.columns.product, groups: [{ links: productLinks }] },
    { id: 'guides', title: footer.columns.guides, groups: guideGroups(lang, base, reserved) },
    { id: 'tools', title: footer.columns.tools, groups: [{ links: toolLinks }] },
    { id: 'widgets', title: footer.columns.widgets, groups: [{ links: widgetLinks }] },
    { id: 'convert', title: footer.columns.convert, groups: [{ links: convertLinks }] },
    { id: 'resources', title: footer.columns.resources, groups: [{ links: resourceLinks }] },
  ];
}
