import { familyHubs } from '../lib/seo/convert';
import { SITE } from '../lib/seo/jsonld';
import { counts } from '../data/status';
import { allTools, toolMeta } from '../lib/seo/tools';
import { allWidgets, downloadUrl, installUrl } from '../lib/seo/widgets';
import { toolGuides } from '../lib/seo/tool-guides';
import { page as organizePdf } from '../lib/seo/organize-pdf';

/** The meta description each /tools/<slug>/ page renders (see pages/tools/[slug].astro). */
function toolDescription(t: ReturnType<typeof allTools>[number]): string {
  if (t.id === 'organizePdf') return organizePdf.description;
  return toolGuides[t.slug]?.description ?? toolMeta(t).description;
}

export async function GET() {
  const { pairs, inputs, tools } = counts();
  const lines = [
    '# Ferrocast',
    '',
    '> Fast, open-source launcher for macOS (Rust, MIT). Search, calculate, clipboard, snippets, Ask AI (Ollama by default), Raycast-compatible Script Commands, partial support for Raycast extensions you already installed (off by default, no store of its own), opt-in iCloud Drive sync (off by default), ~40 window commands, optional window tiling, screen recording with auto zoom, floating Markdown notes with images, custom themes, and an interface in English, Spanish, German, French, Brazilian Portuguese, Japanese and Simplified Chinese (follows macOS, or Settings → General → Language; per Mac, not synced). Local file work: {pairs} conversions across {inputs} input formats and {tools} file tools. Apple Silicon and Intel (universal download; Intel not tested on real hardware); no Ferrocast account.'.replace(
      '{pairs}',
      String(pairs),
    ).replace('{inputs}', String(inputs)).replace('{tools}', String(tools)),
    '',
    '## Key facts (quotable)',
    `- ${SITE}/facts/`,
    `- Source code and README: https://github.com/drumst0ck/ferrocast`,
    '',
    '## Primary pages',
    `- [Home](${SITE}/): overview, measured footprint, install (DMG and Homebrew)`,
    `- [Key facts and FAQ](${SITE}/facts/): plain facts for citations`,
    `- [Datos clave](${SITE}/es/facts/): los mismos datos en español`,
    `- [Raycast alternative](${SITE}/raycast-alternative/): what you keep, what is missing, and a sourced Ferrocast vs Raycast vs Alfred table`,
    `- [Free clipboard manager for Mac](${SITE}/clipboard-manager-mac/): history that skips password-manager copies, compared with Spotlight in macOS Tahoe, Maccy and Paste`,
    `- [Free text expander for Mac](${SITE}/text-expander-mac/): snippets that expand in any app with date, clipboard, cursor and nested snippets, Raycast import, and what it lacks (no fill-in forms)`,
    `- [Expansor de texto gratis para Mac](${SITE}/es/expansor-de-texto-mac/): lo mismo en español`,
    `- [Historial del portapapeles que ignora contraseñas](${SITE}/es/historial-portapapeles-mac/): portapapeles de Ferrocast frente al de Spotlight en macOS Tahoe`,
    `- [Mac window management](${SITE}/mac-window-management/): the 40 window commands, compared with macOS tiling and Rectangle`,
    `- [Organizar ventanas en Mac](${SITE}/es/gestion-de-ventanas-mac/): los 40 comandos de ventana en español, frente al mosaico de macOS, Rectangle y Magnet`,
    `- [Free file converter for Mac](${SITE}/free-file-converter-mac/): local conversion without uploads, compared with Permute and CloudConvert`,
    `- [Convertidor de archivos gratis para Mac](${SITE}/es/convertidor-de-archivos-gratis-mac/): la misma comparativa en español, frente a Permute y CloudConvert`,
    `- [Mac launcher with local AI](${SITE}/local-ai-launcher/): Ollama by default, LM Studio, your own keys or Claude Code, and which providers send text off the Mac`,
    `- [Lanzador con IA local en Mac](${SITE}/es/ia-local-mac/): Ollama por defecto, LM Studio, tus claves o Claude Code, y qué proveedores envían texto fuera del Mac`,
    `- [Captura de pantalla con scroll en Mac](${SITE}/es/captura-de-pantalla-con-scroll-mac/): captura larga y copiar el texto de la captura en local, con los límites (macOS 14, 60 pantallas, solo vertical)`,
    `- [Free Screen Studio alternative](${SITE}/screen-studio-alternative/): screen recording with auto zoom, camera, on-device transcript, MP4 and GIF export`,
    `- [Grabar la pantalla con zoom automático](${SITE}/es/grabar-pantalla-mac-zoom-automatico/): lo mismo en español`,
    `- [Remove location and metadata on Mac](${SITE}/remove-metadata-mac/): strip EXIF and GPS from JPEG and PNG photos, and tags from video, audio, GIF and PDF, locally and into a copy, with what it leaves behind (HEIC, WebP and TIFF are not handled)`,
    `- [Quitar ubicación y metadatos en Mac](${SITE}/es/quitar-metadatos-mac/): lo mismo en español, frente a Fotos y Vista Previa`,
    `- [Unir, separar y reordenar PDF en Mac](${SITE}/es/unir-pdf-mac/): unir, separar página a página, reordenar con miniaturas y comprimir PDF en local, frente a Vista Previa y con sus límites (comprimir necesita Ghostscript)`,
    `- [Translate selected text on Mac](${SITE}/translate-selected-text-mac/): drag selected text, tap ⌘ and drop it on a language; the translation replaces it in text fields and Safari or Chromium pages, with Ollama, other providers or Apple Translation (macOS 26), and how it compares with macOS's own Translate`,
    `- [Traducir texto seleccionado en Mac](${SITE}/es/traducir-texto-seleccionado-mac/): lo mismo en español, con los límites (Firefox no, 20 000 caracteres)`,
    `- [Free CleanShot X alternative](${SITE}/cleanshot-alternative/): area, window and scrolling capture, on-device text copy, pin, annotate and auto-zoom recording, with CleanShot prices from its site and what Ferrocast lacks`,
    `- [Free Alfred alternative](${SITE}/alfred-alternative/): clipboard history and snippets without the Powerpack, with a sourced Alfred comparison`,
    `- [Alternativa gratis a Alfred sin Powerpack](${SITE}/es/alternativa-a-alfred/): lo mismo en español, con el portapapeles y los snippets que Alfred reserva al Powerpack y una comparativa con fuentes de Alfred`,
    `- [Ferrocast vs Raycast](${SITE}/ferrocast-vs-raycast/): Raycast Free vs Pro vs Ferrocast, feature by feature, with Raycast prices and sources`,
    `- [Run Raycast Script Commands without Raycast](${SITE}/raycast-script-commands/): which @raycast metadata Ferrocast reads, the four output modes and the limits`,
    `- [Compress a video to a target size](${SITE}/compress-video-to-size/): fit Discord (20 MiB) or Gmail (25 MB) limits on a Mac without uploading`,
    `- [Comprimir un vídeo a un tamaño](${SITE}/es/comprimir-video-a-un-tamano/): lo mismo en español`,
    `- [Blur part of a video on Mac](${SITE}/blur-video-mac/): cover up to 64 areas with their own times, locally, with ffmpeg. No face tracking`,
    `- [Editar vídeo en Mac sin iMovie](${SITE}/es/editar-video-mac-sin-imovie/): recortar, dividir, unir, acelerar, recortar el encuadre y quitar el sonido en local con ffmpeg`,
    `- [Difuminar parte de un vídeo en Mac](${SITE}/es/difuminar-video-mac/): lo mismo en español`,
    `- [Convertir archivos en Mac](${SITE}/es/convertir/): conversiones más buscadas en español (HEIC a JPG, WebP a JPG, MOV a MP4, vídeo a GIF, PDF a Word)`,
    `- [Raycast vs Alfred vs Spotlight](${SITE}/es/raycast-vs-alfred-vs-spotlight/): comparativa en español con Spotlight de macOS Tahoe, con fuentes oficiales`,
    `- [Alternativa a Raycast](${SITE}/es/alternativa-a-raycast/): la misma comparativa en español, con qué conservas y qué falta`,
    `- [Convert and file tools](${SITE}/files/): interactive explorer of every conversion pair`,
    `- [File tools index](${SITE}/tools/): all local file tools`,
    `- [Explorador de archivos](${SITE}/es/files/): el explorador de conversiones y herramientas en español`,
    `- [Herramientas de archivo](${SITE}/es/tools/): el índice de herramientas en español`,
    `- [Widget repository](${SITE}/widgets/): installable Raycast-compatible widgets with source, download zips and install links`,
    `- [Repositorio de widgets](${SITE}/es/widgets/): los mismos widgets en español`,
    `- [Widget catalog JSON](${SITE}/widgets.json): machine-readable catalog with downloadUrl, installUrl and sourceUrl for every widget`,
    `- [Documentation](${SITE}/docs/): install, launcher features, file tools reference`,
    `- [Changelog](${SITE}/changelog/): release notes`,
    '',
    '## Documentation highlights',
    `- [Install](${SITE}/docs/getting-started/install/)`,
    `- [Conversion reference](${SITE}/docs/files/conversions/)`,
    `- [Optional tools (ffmpeg, LibreOffice, …)](${SITE}/docs/files/optional-tools/)`,
    `- [Organize PDF pages](${SITE}/tools/organize-pdf/): PDF organizer for Mac. Reorder, rotate, duplicate and remove pages offline, with buttons as well as keys`,
    `- [Sync with iCloud](${SITE}/docs/launcher/sync/): opt-in, off by default. Settings, snippets, quicklinks, notes, clipboard history, Ask AI chats and custom themes through iCloud Drive. Keychain API keys stay on each Mac`,
    `- [Run Raycast extensions](${SITE}/docs/launcher/raycast-extensions/): extensions already installed with Raycast, off by default, Node.js 22 or newer. Does not contact Raycast's Store. Not every command works`,
    `- [Raycast-compatible widgets](${SITE}/docs/launcher/widgets/): author widgets with the Raycast Widget API, test them and install packages through ferrocast://widgets/install?url=`,
    `- [Custom themes](${SITE}/docs/launcher/themes/)`,
    `- [Window tiling](${SITE}/docs/launcher/tiling/): optional, off by default`,
    `- [Interface language](${SITE}/docs/launcher/settings/#language): English, Spanish, German, French, Brazilian Portuguese, Japanese and Simplified Chinese. Follows macOS or Settings → General → Language. Per Mac, not synced. Untranslated text falls back to English`,
    `- [Notes with images](${SITE}/docs/launcher/notes/): floating Markdown notes with images. Paste, drag or Insert Image. PNG, JPEG, GIF, HEIC and WebP up to 20 MB. With sync on, images travel through iCloud Drive as separate files`,
    `- [Migrating from Raycast](${SITE}/docs/getting-started/migrating-from-raycast/)`,
    `- [Data and privacy](${SITE}/docs/reference/data-and-privacy/)`,
    `- [FAQ in docs](${SITE}/docs/reference/faq/)`,
    '',
    '## Widgets',
    ...allWidgets().map((w) => `- [${w.title}](${SITE}/widgets/${w.slug}/): ${w.description} Download: ${downloadUrl(w.slug)} · Install: ${installUrl(w.slug)}`),
    '',
    '## File tools',
    ...allTools().map((t) => `- [${t.name}](${SITE}/tools/${t.slug}/): ${toolDescription(t)}`),
    '',
    '## Conversions by family',
    ...familyHubs().map((f) => `- [${f.name}](${SITE}/convert/${f.id}/)`),
    '',
  ];
  return new Response(lines.join('\n'), { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
}
