import type { WidgetEntry } from '../lib/seo/widgets';

/** Spanish titles for every widget in the repository. */
export const widgetTitlesEs: Record<string, string> = {
  'hacker-news': 'Hacker News',
  'crypto-charts': 'Gráficos de criptomonedas',
  'focus-timer': 'Temporizador de concentración',
};

/** Spanish lines for /es/widgets/<slug>/. Each one translates the English catalog description. */
export const widgetDescriptionsEs: Record<string, string> = {
  'hacker-news':
    'Las mejores historias de Hacker News en tu escritorio, con puntos y comentarios, y acciones de una tecla para abrir o copiar cualquier enlace.',
  'crypto-charts':
    'Un gráfico compacto del precio de Bitcoin en 24 horas con la variación en color, el precio actual y una línea de referencia, actualizado cada 15 minutos.',
  'focus-timer':
    'Un temporizador Pomodoro de 25 minutos que conserva su estado al reiniciar, con acciones de Iniciar y Restablecer y un estado vacío claro antes de empezar.',
};

export const widgetCategoriesEs: Record<string, string> = {
  News: 'Noticias',
  Finance: 'Finanzas',
  Productivity: 'Productividad',
};

export const widgetsEsCopy = {
  h1: 'Widgets para tu Mac',
  lead: (count: number) =>
    `${count} widgets que se ejecutan en Ferrocast y siguen la API de widgets de Raycast. Cada paquete incluye su código fuente y se instala con un solo enlace.`,
  installNote:
    'Los widgets se instalan desde Ferrocast: abre Settings → Widgets o pulsa «Instalar en Ferrocast» en la ficha de un widget. El botón abre el enlace ferrocast://widgets/install?url= con el zip HTTPS del paquete; Ferrocast comprueba el manifiesto, lo extrae en su carpeta de widgets y lo añade a la fila del lanzador.',
  docsLink: 'Documentación para crear widgets',
  docsHref: '/es/docs/launcher/widgets/',
  jsonLink: 'Catálogo de widgets en JSON',
  templates: 'Plantillas',
  category: 'Categoría',
  author: 'Autor',
  version: 'Versión',
  refresh: 'Actualización',
  refreshInterval: (interval: string) => `Cada ${interval} en segundo plano`,
  refreshOnDemand: 'Solo al mostrarlo',
  network: 'Acceso a la red',
  networkNote: 'Solo hace peticiones HTTPS salientes a estos dominios; no envía nada a Ferrocast.',
  noNetwork: 'Sin conexiones de red; funciona en local.',
  preferences: 'Preferencias',
  noPreferences: 'Ninguna; funciona sin configuración.',
  required: 'obligatoria',
  optional: 'opcional',
  install: 'Instalar en Ferrocast',
  download: 'Descargar .zip',
  source: 'Código fuente en GitHub',
  buildOwn: 'Crea tu propio widget',
  installFallback:
    'Si el botón no abre Ferrocast, copia la URL de descarga y ábrela desde Settings → Widgets.',
  backToCatalog: 'Todos los widgets',
  sourceLabel: (slug: string) => `widgets/${slug} en GitHub`,
} as const;

export function widgetsEsMeta(count: number): { title: string; description: string } {
  const title = 'Repositorio de widgets para Mac · Ferrocast';
  const description = `Descarga e instala ${count} widgets de código abierto para Ferrocast: Hacker News, gráficos de Bitcoin y un temporizador Pomodoro. Sin cuenta.`;
  if (title.length > 60 || description.length < 120 || description.length > 155) {
    throw new Error(`widgets es meta out of range: ${title.length}/${description.length}`);
  }
  return { title, description };
}

export function widgetEsMeta(widget: WidgetEntry): { title: string; description: string } {
  const title = `${widgetTitlesEs[widget.slug] ?? widget.title} para Ferrocast`;
  const description = widgetDescriptionsEs[widget.slug];
  if (!description) throw new Error(`no Spanish description for widget ${widget.slug}`);
  if (title.length > 60 || description.length < 120 || description.length > 155) {
    throw new Error(`widget es meta out of range for ${widget.slug}: ${title.length}/${description.length}`);
  }
  return { title, description };
}
