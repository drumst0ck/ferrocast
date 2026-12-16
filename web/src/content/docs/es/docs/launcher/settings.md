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
- Modo compacto (Ajustes → General): deja el lanzador en una barra de búsqueda con marca y tarjetas de widgets locales debajo mientras no escribas. En Ajustes → General → **Widgets del lanzador** puedes añadir, quitar y reordenar hasta cuatro tarjetas; la selección y el orden se guardan en este Mac. Consulta [Widgets del lanzador](#widgets-del-lanzador) más abajo.
- Abrir al iniciar sesión mediante un LaunchAgent; se aplica en el siguiente inicio de sesión.
- Las teclas de la rueda de arrastre y su activación en Ajustes → General (consulta [Rueda de arrastre](/es/docs/files/drag-wheel/)).
- Ajustes → General → **Reproductor del notch** activa la píldora junto al notch con lo que suena en cualquier app que informe a «Ahora suena» de macOS (desactivada por defecto; consulta [Reproductor en el notch](/es/docs/launcher/notch-player/)).
- Actualizaciones (Ajustes → General): comprobar automáticamente (cada hora y al abrir el launcher), preguntar antes (la barra de búsqueda muestra un logotipo de actualización para pulsar) o instalar automáticamente, y «Buscar ahora» (consulta [Instalar](/es/docs/getting-started/install/#actualizaciones)).
- Todas las opciones de traducción están en Ajustes → Translate: la tecla de traducción (Comando por defecto), los idiomas, qué pasa tras traducir y el proveedor y modelo que traducen (consulta [Traducir el texto seleccionado](/es/docs/launcher/translate/)).
- Ajustes → Capture tiene la carpeta de capturas (vacía usa `~/Pictures/Ferrocast Captures`), el formato (solo PNG), **After capture** (Show, Copy o Save), **Include cursor** la **Recording frame rate** (30 o 60 fps), la **Recording countdown** (Off, 3 s o 5 s) y una fila de atajo para Capture Area, Capture Window, Capture Screen, Capture Scrolling, Record Screen, Record Area y Record Window, todas vacías por defecto (consulta [Captura de pantalla](/es/docs/launcher/screen-capture/)).
- Ajustes → Notes tiene tres opciones para la ventana flotante de notas: un botón en la barra de menús que la muestra u oculta, si Esc quita el foco en lugar de cerrarla, y el zoom (consulta [Notas](/es/docs/launcher/notes/)).
- El proveedor de IA, el modelo y las claves (consulta [Ask AI](/es/docs/launcher/ask-ai/)).
- Copia de seguridad: exporta tus datos (no se incluyen el historial del portapapeles, las preferencias de extensiones ni el runtime descargado; se ejecuta en segundo plano) e importa snippets desde una exportación JSON de Raycast.

## Widgets del lanzador

El modo compacto muestra de una a tres tarjetas en una fila de igual ancho, o cuatro tarjetas en una cuadrícula de 2×2. La ventana crece con las filas y, al escribir en la barra de búsqueda, siguen apareciendo los resultados normales. Se pueden seleccionar **hasta cuatro widgets** a la vez; cuando ya hay cuatro activos, **Añadir** queda desactivado hasta que quites uno. Cada tarjeta tiene un menú para moverla, quitarla o gestionar los widgets, y al hacer clic en una tarjeta se abre un panel de detalle con **Atrás** y <kbd>Esc</kbd>.

| Widget | Qué muestra |
| --- | --- |
| Comando reciente | Tu último comando, que solo se ejecuta al hacer clic |
| Actividad | Días usados en los últimos 7 días, con el anillo de progreso |
| Reproduciendo ahora | La pista actual con controles de anterior, reproducir/pausa y siguiente, y el progreso |
| Notas | Notas fijadas y recientes ordenadas por la última edición |
| Convos recientes | Conversaciones recientes de Ask AI, que abren el chat existente |
| Tiempo | Temperatura actual, ciudad, estado y las próximas 24 horas |
| Mi agenda | Próximos eventos del calendario agrupados por día local |
| Próximo evento | Tu siguiente evento o el que está en curso, con hora local y acción de reunión |

### Configurar el tiempo y el calendario

Ajustes → General → **Ciudad del tiempo** y **Unidad de temperatura** configuran el widget del tiempo. Escribe una ciudad manual y pulsa **Guardar**: Ferrocast la resuelve con Open-Meteo y guarda la ubicación resuelta y la elección Celsius/Fahrenheit junto con tus ajustes. No pide la ubicación del dispositivo. Las consultas del tiempo y del calendario se ejecutan fuera del hilo de la interfaz, así que el lanzador no se bloquea mientras carga.

Los widgets de calendario usan un ayudante nativo de EventKit incluido en la app. Al abrir el lanzador se consulta el estado del permiso sin preguntar; el aviso de permiso de calendario de macOS solo aparece cuando eliges explícitamente **Conectar calendario** en una tarjeta Sin determinar. Los estados denegado, restringido, no disponible y error explican lo ocurrido y ofrecen reintentar o abrir Ajustes del Sistema cuando corresponde. Los botones de reunión solo abren enlaces `http` o `https` validados y se ocultan cuando el evento no tiene enlace.

Las notas se ordenan por estado de fijado y última edición; Ferrocast no guarda una fecha de apertura, así que el panel nunca las etiqueta como abiertas recientemente.

Raycast Focus, Flight Tracker y los créditos de AI Usage **no** forman parte de esta entrega.

:::caution[Límites]
Abrir al iniciar sesión se aplica en el siguiente inicio de sesión. Los guardados fallidos se notifican.
:::

## Relacionado

- [Notas](/es/docs/launcher/notes/)
- [Atajos de teclado](/es/docs/launcher/keyboard-shortcuts/)
- [Datos y privacidad](/es/docs/reference/data-and-privacy/)
