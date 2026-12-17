import { allWidgets, downloadUrl, installUrl, sourceUrl } from '../lib/seo/widgets';

export async function GET() {
  const widgets = allWidgets().map((w) => ({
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
    manifest: {
      name: w.slug,
      title: w.title,
      description: w.description,
      author: w.author,
      version: w.version,
      license: 'MIT',
      icon: 'icon.png',
      platforms: ['macOS'],
      categories: [w.category],
      templates: w.templates,
      interval: w.interval,
      network: w.network,
      preferences: w.preferences,
      sourcePath: w.sourcePath,
      theme: w.theme,
      accent: w.accent,
      widgets: [
        {
          name: w.entry,
          title: w.title,
          description: w.description,
          ...(w.interval ? { interval: w.interval } : {}),
        },
      ],
    },
  }));
  return new Response(JSON.stringify({ widgets }), {
    headers: { 'Content-Type': 'application/json' },
  });
}
