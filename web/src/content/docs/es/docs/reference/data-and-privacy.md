---
title: "Datos y privacidad"
description: "Dónde guarda Ferrocast sus datos, qué se guarda sin cifrar, qué va al Llavero y qué sale de tu Mac: nada, salvo que actives la sincronización con iCloud."
sidebar:
  order: 1
---
Ferrocast guarda sus datos en archivos JSON en `~/Library/Application Support/Ferrocast`. Los archivos no están cifrados y se abren en cualquier editor. Define `FERROCAST_DATA_DIR` para usar otra carpeta (consulta [Variables de entorno](/es/docs/reference/environment-variables/)).

## Qué vive dónde

- **Archivos JSON** en la carpeta de datos: ajustes, historial del portapapeles, snippets, quicklinks, notas y la lista de File Shelf. Las notas están en `notes.json`; una nota eliminada permanece ahí 30 días (Recently Deleted) antes de borrarse definitivamente. `settings.json` también guarda la selección, el orden y los anchos por widget del lanzador.
- **Extensiones de widgets instaladas y cachés locales**: los paquetes de widgets instalados desde el [repositorio de widgets](/es/docs/launcher/widgets/) o añadidos a mano viven en `<carpeta de datos>/widgets/<extensión>` (las extensiones instaladas con Raycast viven en `~/.config/raycast/extensions`). Las preferencias de extensiones están en `extensions/<extensión>/preferences.json`; la última tarjeta completa de cada widget de extensión se guarda en caché en `extensions/widget-cards/<extensión>/<widget>.json`. Estos archivos son locales de cada Mac.
- **Keychain**: las claves de IA (una clave de Anthropic, la clave de un servidor compatible con OpenAI, una clave de OpenCode Go y una clave de DeepSeek, cada una en su propio elemento), el token de acceso personal de GitHub (servicio `ferrocast-github`) y la sesión de Sign in with ChatGPT, que se renueva automáticamente. Cuando no hay token de GitHub guardado, Ferrocast lee el token de `gh auth token` en el momento de la petición; el token nunca se escribe en ajustes, sincronización ni registros.
- **Log**: un registro de errores en la carpeta de datos; ábrelo con el comando **Reveal Log File**.
- **Copias de seguridad**: la exportación deja fuera el historial del portapapeles, las preferencias y el LocalStorage de las extensiones (pueden contener claves API y contraseñas), el runtime de Node descargado y las descargas de actualizaciones. Los archivos de widgets instalados y las tarjetas de widgets en caché son archivos normales de la carpeta de datos y no quedan fuera de una copia de seguridad completa.

## Qué sale de tu Mac

- Las conversiones y herramientas de archivo nunca suben nada; se ejecutan en local, primero con herramientas de macOS y, si están instalados, ffmpeg, LibreOffice, cwebp, Ghostscript y unrar.
- El historial del portapapeles se queda en tu Mac salvo que actives [Sincronizar con iCloud](/es/docs/launcher/sync/) (desactivado por defecto); entonces se copia a tu iCloud Drive para llegar a tus otros Macs. Lo copiado desde un gestor de contraseñas como 1Password nunca se guarda, así que tampoco se sincroniza.
- Las tasas de cambio vienen de frankfurter.dev (datos del BCE, en caché 12 horas).
- Ask AI habla por defecto con Ollama en tu propio Mac. Solo contacta con la nube si lo apuntas a LM Studio, OpenAI, la API de Anthropic, OpenCode Go, DeepSeek, Sign in with ChatGPT o Claude Code.
- Los comandos de IA de Notes (Fix Spelling and Grammar, Summarize y los demás) envían el texto seleccionado, o la nota entera, al proveedor configurado en Ajustes → AI. Con Ollama se queda en tu Mac.
- El dictado de Notes usa el micrófono solo mientras dictas. El audio va al reconocimiento de voz de Apple, que se ejecuta en tu Mac cuando el sistema lo admite, y solo mientras el dictado está activo.
- Las URL `ferrocast://notes/...` (por ejemplo `ferrocast://notes/new`) solo navegan: abren una nota, crean una o muestran u ocultan la ventana de notas. `ferrocast://widgets/install?url=<URL HTTPS del zip>` descarga un paquete de widget por HTTPS desde esa URL, valida el archivo y el manifiesto, lo extrae en `<carpeta de datos>/widgets/` y no ejecuta JavaScript durante la instalación; una instalación fallida deja intacta cualquier instalación existente. Consulta [Widgets del lanzador](/es/docs/launcher/widgets/).
- Los tres widgets nativos de GitHub contactan con `api.github.com` por HTTPS cuando están activos o abiertos en la hoja de detalle. El token del Llavero o de `gh auth token` solo se envía a ese dominio; los resultados se guardan en caché solo en memoria y no se escriben en disco.
- Las extensiones de widgets compatibles con Raycast ejecutan el código Node.js de su extensión en tu Mac con los mismos permisos y riesgos que el resto de extensiones (consulta [Ejecutar extensiones de Raycast](/es/docs/launcher/raycast-extensions/)); lo que la extensión envíe por la red depende de su código. La selección, el orden y los anchos de los widgets se sincronizan mediante los ajustes cuando la sincronización con iCloud está activada; los interruptores de extensiones, el código de widgets instalado, las preferencias de extensiones y la caché de tarjetas de widgets se quedan en cada Mac y no se sincronizan.
- Los argumentos de los Script Commands se pasan por la línea de comandos y se ven con `ps` mientras el script se ejecuta.

:::caution[Límites]
Los archivos JSON no están cifrados. Las imágenes eliminadas del portapapeles se borran del disco, y los guardados fallidos ahora se notifican.
:::

## Relacionado

- [Widgets del lanzador](/es/docs/launcher/widgets/)
- [Historial del portapapeles](/es/docs/launcher/clipboard/)
- [Ask AI](/es/docs/launcher/ask-ai/)
- [Notas](/es/docs/launcher/notes/)
- [Ajustes](/es/docs/launcher/settings/)
