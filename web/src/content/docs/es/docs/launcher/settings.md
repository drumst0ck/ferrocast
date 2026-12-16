---
title: "Ajustes y copia de seguridad"
description: "Ajustes de Ferrocast tiene diez pestañas, de General a Avanzado. Elige el idioma, define atajos e inicio al abrir sesión y haz copias de seguridad."
sidebar:
  order: 12
---
Ajustes es una barra lateral con diez pestañas: General, Portapapeles, Fragmentos, IA, Traducir, Captura, Notas, Scripts, Integraciones y Avanzado (los nombres siguen el idioma de la interfaz). <kbd>⌘</kbd> <kbd>1</kbd> a <kbd>⌘</kbd> <kbd>9</kbd> y <kbd>⌘</kbd> <kbd>0</kbd> saltan a ellas en ese orden. Cada ajuste es una fila con un título, una descripción en lenguaje sencillo y su control (interruptores animados, selectores segmentados, teclas).

Ábrelos con <kbd>⌘</kbd> <kbd>,</kbd>. También hay un icono en la barra de menús.

## Idioma

Ferrocast habla inglés, español, alemán, francés, portugués de Brasil, japonés y chino simplificado. Por defecto sigue el orden de idiomas de macOS (Ajustes del Sistema → General → Idioma y región); el portugués de Portugal usa el texto brasileño y un idioma sin traducción, como el chino tradicional, vuelve al inglés.

Para elegirlo tú, abre Ajustes → General → **Idioma** y selecciona Sistema o uno de los siete idiomas. Se aplica al instante, sin reiniciar, al lanzador, los Ajustes, el tour, el menú de la barra de menús y las notificaciones; la ventana de Notas cambia al reiniciar Ferrocast. La elección se guarda solo en este Mac: no se sincroniza con iCloud. Un texto sin traducir aparece en inglés. Los nombres que escribes (fragmentos, enlaces rápidos, notas, scripts) y los títulos de las extensiones de Raycast nunca se traducen.

## Qué puedes configurar

- El atajo del lanzador (por defecto <kbd>⌥</kbd> <kbd>Space</kbd>) y atajos por comando. Un atajo necesita <kbd>⌘</kbd>, <kbd>⌥</kbd> o <kbd>⌃</kbd> (<kbd>⇧</kbd> solo no basta, salvo en las teclas F), y se rechaza el que ya usa otro comando.
- Apariencia (Ajustes → General): System, Dark o Light, o tus propios colores con vista previa, avisos de contraste y exportación o importación como archivo (consulta [Temas personalizados](/es/docs/launcher/themes/)).
- Modo compacto (Ajustes → General): deja el lanzador en una barra de búsqueda con marca y hasta tres tarjetas de widgets locales debajo mientras no escribas. En Ajustes → General → **Widgets del lanzador** puedes añadir, quitar y reordenar Comando reciente, Actividad y Música; la selección y el orden se guardan en este Mac. La tarjeta Música también necesita **Reproduciendo ahora en el notch**.
- Abrir al iniciar sesión mediante un LaunchAgent; se aplica en el siguiente inicio de sesión.
- Las teclas de la rueda de arrastre y su activación en Ajustes → General (consulta [Rueda de arrastre](/es/docs/files/drag-wheel/)).
- Ajustes → General → **Reproductor del notch** activa la píldora junto al notch con lo que suena en cualquier app que informe a «Ahora suena» de macOS (desactivada por defecto; consulta [Reproductor en el notch](/es/docs/launcher/notch-player/)).
- Actualizaciones (Ajustes → General): comprobar automáticamente (cada hora y al abrir el launcher), preguntar antes (la barra de búsqueda muestra un logotipo de actualización para pulsar) o instalar automáticamente, y «Buscar ahora» (consulta [Instalar](/es/docs/getting-started/install/#actualizaciones)).
- Todas las opciones de traducción están en Ajustes → Translate: la tecla de traducción (Comando por defecto), los idiomas, qué pasa tras traducir y el proveedor y modelo que traducen (consulta [Traducir el texto seleccionado](/es/docs/launcher/translate/)).
- Ajustes → Capture tiene la carpeta de capturas (vacía usa `~/Pictures/Ferrocast Captures`), el formato (solo PNG), **After capture** (Show, Copy o Save), **Include cursor** la **Recording frame rate** (30 o 60 fps), la **Recording countdown** (Off, 3 s o 5 s) y una fila de atajo para Capture Area, Capture Window, Capture Screen, Capture Scrolling, Record Screen, Record Area y Record Window, todas vacías por defecto (consulta [Captura de pantalla](/es/docs/launcher/screen-capture/)).
- Ajustes → Notes tiene tres opciones para la ventana flotante de notas: un botón en la barra de menús que la muestra u oculta, si Esc quita el foco en lugar de cerrarla, y el zoom (consulta [Notas](/es/docs/launcher/notes/)).
- El proveedor de IA, el modelo y las claves (consulta [Ask AI](/es/docs/launcher/ask-ai/)).
- Copia de seguridad: exporta tus datos (no se incluyen el historial del portapapeles, las preferencias de extensiones ni el runtime descargado; se ejecuta en segundo plano) e importa snippets desde una exportación JSON de Raycast.

:::caution[Límites]
Abrir al iniciar sesión se aplica en el siguiente inicio de sesión. Los guardados fallidos se notifican.
:::

## Relacionado

- [Notas](/es/docs/launcher/notes/)
- [Atajos de teclado](/es/docs/launcher/keyboard-shortcuts/)
- [Datos y privacidad](/es/docs/reference/data-and-privacy/)
