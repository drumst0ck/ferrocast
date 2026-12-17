import widgetsData from '../../data/widgets.json';
import { SITE } from './jsonld';

export const WIDGET_TEMPLATES = ['List', 'Charts', 'Gauges', 'Media', 'Stats', 'Status', 'Timer'] as const;
export type WidgetTemplate = (typeof WIDGET_TEMPLATES)[number];

export const WIDGET_PREFERENCE_TYPES = [
  'textfield',
  'password',
  'checkbox',
  'dropdown',
  'appPicker',
  'file',
  'directory',
] as const;
export type WidgetPreferenceType = (typeof WIDGET_PREFERENCE_TYPES)[number];

export const WIDGET_THEMES = ['system', 'light', 'dark'] as const;
export type WidgetTheme = (typeof WIDGET_THEMES)[number];

export interface WidgetPreference {
  name: string;
  type: WidgetPreferenceType;
  title: string;
  description: string;
  required: boolean;
}

export interface WidgetEntry {
  slug: string;
  entry: string;
  title: string;
  description: string;
  category: string;
  templates: WidgetTemplate[];
  author: string;
  version: string;
  interval: string | null;
  network: string[];
  preferences: WidgetPreference[];
  sourcePath: string;
  icon: string;
  theme: WidgetTheme;
  accent: string;
}

const REPO = 'https://github.com/drumst0ck/ferrocast';
const SLUG_RE = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
const VERSION_RE = /^\d+\.\d+\.\d+$/;
const INTERVAL_RE = /^(\d+)(s|m|h|d)$/;
const DOMAIN_RE = /^(?=.{1,253}$)(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,}$/i;
const HEX_COLOR_RE = /^#[0-9a-f]{6}$/i;

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function fail(where: string, message: string): never {
  throw new Error(`widgets.json: ${where}: ${message}`);
}

function text(value: unknown, where: string): string {
  if (typeof value !== 'string' || value.length === 0 || value !== value.trim()) {
    fail(where, 'must be a non-empty string without surrounding whitespace');
  }
  return value;
}

function stringList(value: unknown, where: string): string[] {
  if (!Array.isArray(value)) fail(where, 'must be an array of strings');
  const out = value.map((item, i) => text(item, `${where}[${i}]`));
  if (new Set(out).size !== out.length) fail(where, 'contains duplicate entries');
  return out;
}

function validateInterval(value: unknown, where: string): string | null {
  if (value === null) return null;
  if (typeof value !== 'string') fail(where, 'must be null or a string like "15m"');
  const match = INTERVAL_RE.exec(value);
  if (!match) fail(where, 'must look like 10s, 5m, 1h or 1d');
  const amount = Number(match[1]);
  if (!Number.isInteger(amount) || amount <= 0) fail(where, 'must be a positive interval');
  if (match[2] === 's' && amount < 10) fail(where, 'the shortest interval is 10s');
  return value;
}

function validatePreferences(value: unknown, where: string): WidgetPreference[] {
  if (!Array.isArray(value)) fail(where, 'must be an array');
  const out = value.map((item, i) => {
    const at = `${where}[${i}]`;
    if (!isRecord(item)) fail(at, 'must be an object');
    const name = text(item.name, `${at}.name`);
    if (!SLUG_RE.test(name)) fail(`${at}.name`, 'must be a lowercase identifier');
    const type = text(item.type, `${at}.type`);
    if (!(WIDGET_PREFERENCE_TYPES as readonly string[]).includes(type)) {
      fail(`${at}.type`, `must be one of ${WIDGET_PREFERENCE_TYPES.join(', ')}`);
    }
    if (typeof item.required !== 'boolean') fail(`${at}.required`, 'must be a boolean');
    return {
      name,
      type: type as WidgetPreferenceType,
      title: text(item.title, `${at}.title`),
      description: text(item.description, `${at}.description`),
      required: item.required,
    };
  });
  if (new Set(out.map((p) => p.name)).size !== out.length) fail(where, 'contains duplicate preference names');
  return out;
}

/** Validate and normalize the catalog. Throws on any malformed entry. */
export function validateWidgets(input: unknown): WidgetEntry[] {
  if (!isRecord(input) || !Array.isArray(input.widgets)) {
    throw new Error('widgets.json: expected an object with a "widgets" array');
  }
  const raw = input.widgets;
  if (raw.length === 0) fail('widgets', 'must not be empty');
  const out = raw.map((item, index) => {
    const at = `widgets[${index}]`;
    if (!isRecord(item)) fail(at, 'must be an object');
    const slug = text(item.slug, `${at}.slug`);
    if (!SLUG_RE.test(slug)) fail(`${at}.slug`, 'must be lowercase letters, digits and single hyphens');
    const entry = text(item.entry, `${at}.entry`);
    if (!SLUG_RE.test(entry)) fail(`${at}.entry`, 'must be lowercase letters, digits and single hyphens');
    const description = text(item.description, `${at}.description`);
    if (description.length < 120 || description.length > 155) {
      fail(`${at}.description`, `must be 120-155 characters (got ${description.length})`);
    }
    const templatesRaw = stringList(item.templates, `${at}.templates`);
    if (templatesRaw.length === 0) fail(`${at}.templates`, 'must list at least one template');
    for (const template of templatesRaw) {
      if (!(WIDGET_TEMPLATES as readonly string[]).includes(template)) {
        fail(`${at}.templates`, `unknown template "${template}"`);
      }
    }
    const author = text(item.author, `${at}.author`);
    const version = text(item.version, `${at}.version`);
    if (!VERSION_RE.test(version)) fail(`${at}.version`, 'must be MAJOR.MINOR.PATCH');
    const interval = validateInterval(item.interval, `${at}.interval`);
    const network = stringList(item.network, `${at}.network`);
    for (const host of network) {
      if (!DOMAIN_RE.test(host)) fail(`${at}.network`, `"${host}" is not a bare hostname`);
    }
    const sourcePath = text(item.sourcePath, `${at}.sourcePath`);
    if (sourcePath !== `widgets/${slug}`) fail(`${at}.sourcePath`, `must be widgets/${slug}`);
    const icon = text(item.icon, `${at}.icon`);
    if (icon !== `/widgets/${slug}.png`) fail(`${at}.icon`, `must be /widgets/${slug}.png`);
    const theme = text(item.theme, `${at}.theme`);
    if (!(WIDGET_THEMES as readonly string[]).includes(theme)) {
      fail(`${at}.theme`, `must be one of ${WIDGET_THEMES.join(', ')}`);
    }
    const accent = text(item.accent, `${at}.accent`);
    if (!HEX_COLOR_RE.test(accent)) fail(`${at}.accent`, 'must be a #rrggbb color');
    return {
      slug,
      entry,
      title: text(item.title, `${at}.title`),
      description,
      category: text(item.category, `${at}.category`),
      templates: templatesRaw as WidgetTemplate[],
      author,
      version,
      interval,
      network,
      preferences: validatePreferences(item.preferences, `${at}.preferences`),
      sourcePath,
      icon,
      theme: theme as WidgetTheme,
      accent,
    };
  });
  const unique = (values: string[], field: string) => {
    const seen = new Set<string>();
    for (const value of values) {
      if (seen.has(value)) fail('widgets', `duplicate ${field} "${value}"`);
      seen.add(value);
    }
  };
  unique(out.map((w) => w.slug), 'slug');
  unique(out.map((w) => w.entry), 'entry');
  unique(out.map((w) => w.title), 'title');
  unique(out.map((w) => w.sourcePath), 'sourcePath');
  return out;
}

export function allWidgets(): WidgetEntry[] {
  return validateWidgets(widgetsData);
}

export function widgetBySlug(slug: string): WidgetEntry {
  const widget = allWidgets().find((w) => w.slug === slug);
  if (!widget) throw new Error(`unknown widget "${slug}"`);
  return widget;
}

export function widgetMeta(widget: WidgetEntry): { title: string; description: string } {
  const title = `${widget.title} widget for Ferrocast`;
  if (title.length > 60) throw new Error(`widget meta title too long: ${title.length}`);
  if (widget.description.length < 120 || widget.description.length > 155) {
    throw new Error(`widget meta description out of range: ${widget.description.length}`);
  }
  return { title, description: widget.description };
}

export function widgetsHubMeta(count: number): { title: string; description: string } {
  const title = 'Widget repository for Mac · Ferrocast';
  const description = `Download and install ${count} open-source widgets for Ferrocast: Hacker News, Bitcoin price charts and a Pomodoro focus timer. No account needed.`;
  if (title.length > 60 || description.length < 120 || description.length > 155) {
    throw new Error(`widgets hub meta out of range: ${title.length}/${description.length}`);
  }
  return { title, description };
}

export function downloadUrl(slug: string): string {
  const widget = widgetBySlug(slug);
  return `${SITE}/widgets/${widget.slug}.zip`;
}

export function installUrl(slug: string): string {
  return `ferrocast://widgets/install?url=${encodeURIComponent(downloadUrl(slug))}`;
}

export function sourceUrl(slug: string): string {
  const widget = widgetBySlug(slug);
  return `${REPO}/tree/master/${widget.sourcePath}`;
}
