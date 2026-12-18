---
title: "Ajustes y copia de seguridad"
description: "Ajustes de Ferrocast tiene once pestañas, de General a Avanzado. Elige el idioma, define atajos e inicio al abrir sesión y haz copias de seguridad."
sidebar:
  order: 12
---
Ajustes es una barra lateral con once pestañas: General, Widgets, Portapapeles, Fragmentos, IA, Traducir, Captura, Notas, Scripts, Integraciones y Avanzado (los nombres siguen el idioma de la interfaz). <kbd>⌘</kbd> <kbd>1</kbd> a <kbd>⌘</kbd> <kbd>9</kbd> y <kbd>⌘</kbd> <kbd>0</kbd> saltan a las diez primeras en ese orden; la última queda a un clic o a las flechas. Cada ajuste es una fila con un título, una descripción en lenguaje sencillo y su control (interruptores animados, selectores segmentados, teclas).

Ábrelos con <kbd>⌘</kbd> <kbd>,</kbd>. También hay un icono en la barra de menús.

## Idioma

Ferrocast habla inglés, español, alemán, francés, portugués de Brasil, japonés y chino simplificado. Por defecto sigue el orden de idiomas de macOS (Ajustes del Sistema → General → Idioma y región); el portugués de Portugal usa el texto brasileño y un idioma sin traducción, como el chino tradicional, vuelve al inglés.

Para elegirlo tú, abre Ajustes → General → **Idioma** y selecciona Sistema o uno de los siete idiomas. Se aplica al instante, sin reiniciar, al lanzador, los Ajustes, el tour, el menú de la barra de menús y las notificaciones; la ventana de Notas cambia al reiniciar Ferrocast. La elección se guarda solo en este Mac: no se sincroniza con iCloud. Un texto sin traducir aparece en inglés. Los nombres que escribes (fragmentos, enlaces rápidos, notas, scripts) y los títulos de las extensiones de Raycast nunca se traducen.

## Texto del lanzador

En Ajustes → General, abre **Tipo de letra del lanzador** para buscar las fuentes instaladas en tu Mac. La lista incluye estilos individuales, como Negrita y Cursiva. Elige **Sistema** para la fuente predeterminada. Si una fuente guardada ya no está instalada o no se puede cargar, el selector la marca como no disponible y el lanzador usa la fuente del sistema hasta que elijas otra fuente o **Sistema**.

**Tamaño del texto del lanzador** escala el texto del campo de búsqueda y de los resultados del 80 % al 150 %. El valor predeterminado es el 100 %. La barra de búsqueda y las filas de resultados se amplían para texto más alto.

## Qué puedes configurar

- El atajo del lanzador (por defecto <kbd>⌥</kbd> <kbd>Space</kbd>) y atajos por comando. Un atajo necesita <kbd>⌘</kbd>, <kbd>⌥</kbd> o <kbd>⌃</kbd> (<kbd>⇧</kbd> solo no basta, salvo en las teclas F), y se rechaza el que ya usa otro comando.
- Apariencia (Ajustes → General): System, Dark o Light, o tus propios colores con vista previa, avisos de contraste y exportación o importación como archivo (consulta [Temas personalizados](/es/docs/launcher/themes/)).
- Modo compacto y widgets del lanzador (Ajustes → Widgets): deja el lanzador dentro de un contenedor translúcido Obsidian Glass con una cabecera de una sola barra de búsqueda y tarjetas de widgets locales con datos reales debajo. Al escribir se mantiene la misma cabecera de una sola barra y las tarjetas se sustituyen por los resultados normales debajo. La barra de búsqueda reúne el logotipo de Ferrocast, el campo de búsqueda, una píldora de uso (cuántas tarjetas hay activas) e IA rápida. En Ajustes → Widgets → **Widgets del lanzador** puedes añadir, quitar y reordenar hasta cuatro tarjetas y cambiar su tamaño, y **Configurar…** en cada widget seleccionado abre su pantalla de configuración dedicada con sus opciones y los ajustes de tarjeta; la selección, el orden y los anchos se guardan con tus ajustes. Consulta [Widgets del lanzador](#widgets-del-lanzador) más abajo y [Widgets del lanzador](/es/docs/launcher/widgets/) para redimensionar, las pantallas de configuración, GitHub y widgets de extensiones.
- Ajustes → Integraciones → **GitHub** guarda un token de acceso personal de GitHub en el Llavero de macOS (servicio `ferrocast-github`) o usa `gh auth token` como alternativa; nunca entra en los ajustes ni en la sincronización. Los mismos controles de cuenta de GitHub están en la pantalla de configuración de cada widget de GitHub. Integraciones también guarda las preferencias de las extensiones de Raycast y de sus comandos; las preferencias propias de cada widget viven en su pantalla de configuración.
- Abrir al iniciar sesión mediante un LaunchAgent; se aplica en el siguiente inicio de sesión.
- Las teclas de la rueda de arrastre y su activación en Ajustes → General (consulta [Rueda de arrastre](/es/docs/files/drag-wheel/)).
- El interruptor **Reproduciendo ahora en el notch** de la pantalla de configuración del widget Reproduciendo ahora activa la píldora junto al notch con lo que suena en cualquier app que informe a «Ahora suena» de macOS (desactivada por defecto; consulta [Reproductor en el notch](/es/docs/launcher/notch-player/)).
- Actualizaciones (Ajustes → General): comprobar automáticamente (cada hora y al abrir el launcher), preguntar antes (la barra de búsqueda muestra un logotipo de actualización para pulsar) o instalar automáticamente, y «Buscar ahora» (consulta [Instalar](/es/docs/getting-started/install/#actualizaciones)).
- Todas las opciones de traducción están en Ajustes → Translate: la tecla de traducción (Comando por defecto), los idiomas, qué pasa tras traducir y el proveedor y modelo que traducen (consulta [Traducir el texto seleccionado](/es/docs/launcher/translate/)).
- Ajustes → Capture tiene la carpeta de capturas (vacía usa `~/Pictures/Ferrocast Captures`), el formato (solo PNG), **After capture** (Show, Copy o Save), **Include cursor** la **Recording frame rate** (30 o 60 fps), la **Recording countdown** (Off, 3 s o 5 s) y una fila de atajo para Capture Area, Capture Window, Capture Screen, Capture Scrolling, Record Screen, Record Area y Record Window, todas vacías por defecto (consulta [Captura de pantalla](/es/docs/launcher/screen-capture/)).
- Ajustes → Notes tiene tres opciones para la ventana flotante de notas: un botón en la barra de menús que la muestra u oculta, si Esc quita el foco en lugar de cerrarla, y el zoom (consulta [Notas](/es/docs/launcher/notes/)).
- El proveedor de IA (compatible con OpenAI, ChatGPT, Anthropic, Claude Code, OpenCode Go o DeepSeek), el modelo y las claves (consulta [Ask AI](/es/docs/launcher/ask-ai/)).
- Copia de seguridad: exporta tus datos (no se incluyen el historial del portapapeles, las preferencias de extensiones ni el runtime descargado; se ejecuta en segundo plano) e importa snippets desde una exportación JSON de Raycast.

## Widgets del lanzador

El modo compacto muestra de una a tres tarjetas en una fila, o cuatro tarjetas en dos filas, dentro de un contenedor translúcido y redondeado Obsidian Glass. Las tarjetas miden 160 px de alto y se colocan en filas de 12 unidades; por defecto de una a tres comparten fila por igual y cuatro forman una cuadrícula de 2×2, y cualquier tarjeta se puede redimensionar por separado. La ventana crece con las filas; al escribir, la misma cabecera de una sola fila se mantiene y las tarjetas dan paso a los resultados normales debajo. La cabecera de una sola fila es una barra de búsqueda con el logotipo de Ferrocast dentro a la izquierda, el campo de búsqueda e IA rápida, y una píldora de uso (por ejemplo, **2 de 4**); el nombre y el lápiz de la cabecera ya no están. La pantalla de inicio compacta normal no muestra texto de ayuda al pie; la ayuda de arrastrar, botones de mover y <kbd>Esc</kbd> aparece solo en el modo de edición.

Cada tarjeta es un panel translúcido con una vista previa de tus datos locales. Se pueden seleccionar **hasta cuatro widgets** a la vez; cuando ya hay cuatro activos, **Añadir** queda desactivado hasta que quites uno. Al hacer clic en una tarjeta se abre su hoja de detalle con **Atrás** y <kbd>Esc</kbd>.

**Redimensionar.** Pasa el puntero por el borde exterior izquierdo o derecho de una tarjeta; el cursor cambia a una flecha horizontal de redimensionar. Arrastra para hacer esa tarjeta más estrecha o más ancha. Los anchos se ajustan a los tamaños de 12 unidades de Raycast: **3, 4, 6, 8, 9 o 12** unidades, las tarjetas se recolocan en filas mientras arrastras y todas conservan 160 px de alto. El ancho se guarda por widget en tus ajustes (y se sincroniza cuando la sincronización con iCloud está activada); <kbd>Esc</kbd> cancela un arrastre sin guardar, y **Restablecer esta pestaña** restaura los anchos predeterminados junto con el resto de ajustes de Widgets. Los tiradores de redimensionado están en los bordes exteriores y conviven con el reordenado en modo edición, el menú … y los clics en la tarjeta.

**Edición y reordenación.** Entra en el modo de edición desde Ajustes → Widgets → **Widgets del lanzador** con el botón **Editar widgets** (icono de lápiz) de **Orden de widgets**; Ajustes se cierra y vuelve el lanzador compacto con los botones de mover visibles (activa el modo compacto si estaba desactivado). Mientras editas, la cabecera no muestra ningún botón Hecho. Arrastra una tarjeta sobre otra para reordenar las tarjetas o usa los botones de mover a la izquierda y a la derecha de cada tarjeta. Los botones son la alternativa accesible y de teclado al arrastre, y <kbd>Esc</kbd> sale del modo de edición o cancela un arrastre sin cambiar el orden. El orden se guarda con tus ajustes (y se sincroniza cuando la sincronización con iCloud está activada) y coincide con las filas de Ajustes → Widgets → **Widgets del lanzador**. Si ocultas el último widget, el modo de edición se cierra; cuando no hay tarjetas seleccionadas, Ajustes no ofrece ninguna acción de edición.

**Menú de puntos.** El botón … de cada tarjeta abre su menú con **Abrir**, **Mover a la izquierda**, **Mover a la derecha**, **Ajustes del widget…** en todos los widgets integrados (o **Configurar…** en los widgets de extensiones), **Ocultar widget** y **Gestionar widgets…**. **Gestionar widgets…** abre Ajustes → Widgets → Widgets del lanzador. Los menús se cierran con <kbd>Esc</kbd> o con un clic fuera y devuelven el foco al botón ….

Hay doce widgets integrados disponibles:

| Widget | Qué muestra |
| --- | --- |
| Comando reciente | Tu último comando y cuándo se ejecutó por última vez; solo se ejecuta al hacer clic |
| Actividad | Días usados en los últimos 7 días, con un anillo de progreso y puntos por día |
| Reproduciendo ahora | La pista actual con carátula, progreso, estado y controles de anterior, reproducir/pausa y siguiente |
| Notas | Notas fijadas y recientes ordenadas por la última edición, con sus títulos |
| Convos recientes | Conversaciones recientes de Ask AI con la hora relativa de la última respuesta, que abren el chat existente |
| Tiempo | Temperatura actual, ciudad, estado, máxima y mínima, una gráfica de líneas por horas y las próximas 24 horas |
| Mi agenda | Próximos eventos del calendario en una franja de 5 días y una línea temporal del día, con el evento siguiente |
| Próximo evento | Tu siguiente evento o el que está en curso, con hora local, ubicación, cuenta atrás y acción de reunión |
| Mercados | Tarjeta combinada de bolsa y cripto con vista previa de cotizaciones, variación diaria y minigráficas; la hoja de detalle separa las secciones **Acciones** y **Cripto** |
| GitHub Pull Requests | Pull requests abiertas creadas por ti, con revisión solicitada o asignadas a ti |
| GitHub Notifications | Notificaciones sin leer de GitHub |
| GitHub Repositories | Tus repositorios actualizados recientemente |

**Ajustes → Widgets.** La pestaña Widgets conserva **Modo compacto**, la lista ordenada **Widgets del lanzador** (añadir, quitar, mover y **Editar widgets**, además de **Configurar…** en las filas de widgets seleccionados; las filas sin seleccionar muestran **Añadir**), el catálogo de widgets de extensiones descubiertas y el enlace al repositorio de widgets. Los formularios integrados de Tiempo y Mercados ya no están; las opciones de cada widget viven en su propia pantalla de configuración. Añade primero un widget para configurarlo desde Ajustes, o abre su pantalla de configuración desde el menú de su tarjeta o su hoja de detalle. **Restablecer esta pestaña** restaura Modo compacto, los widgets seleccionados y ordenados, sus anchos personalizados, Tiempo y Mercados.

### Configurar un widget

Cada widget, integrado o de una extensión, abre su propia pantalla de configuración a tamaño completo dentro de la ventana del lanzador, con un cuerpo desplazable y una flecha **Atrás** o <kbd>Esc</kbd> para volver a donde estabas. Ábrela desde el menú … de la tarjeta (**Ajustes del widget…** en los widgets integrados, **Configurar…** en los de extensiones), desde **Configurar…** en un widget seleccionado de Ajustes → Widgets (las filas sin seleccionar solo muestran **Añadir**; añade primero el widget para configurarlo allí) o desde el botón de ajustes de una hoja de detalle (**Ajustes del tiempo**, **Ajustes de mercados**, **Ajustes de GitHub** o **Ajustes del widget**). La cabecera común muestra el icono, el título y la descripción del widget, el nombre de la extensión en los widgets de extensiones, el estado en el lanzador y el estado actual de los datos o de la conexión.

Todas las pantallas terminan con una sección **Tarjeta**: elige el ancho (**Predeterminado**, que sigue el número de tarjetas de la fila, o **3**, **4**, **6**, **8**, **9** o **12** unidades) y añade o quita la tarjeta del lanzador. Se pueden tener hasta cuatro widgets activos; cuando el lanzador está lleno, **Añadir** queda desactivado y la pantalla explica que primero hay que quitar uno.

Las secciones propias de cada pantalla son:

- **Comando reciente, Actividad, Notas, Convos recientes**: un resumen de solo lectura de lo que muestra la tarjeta y cómo funciona, además de las opciones de Tarjeta.
- **Reproduciendo ahora**: el interruptor **Reproduciendo ahora en el notch**, que controla a la vez el reproductor del notch y la tarjeta y sustituye a la antigua fila de Ajustes → General; también explica el ayudante y el estado actual de reproducción. Debajo aparecen las opciones de Tarjeta.
- **Tiempo**: una lista buscable de ciudades principales (la búsqueda encuentra ciudad, país y nombres localizados), un campo **Ciudad personalizada** para cualquier otro lugar y el control de unidad **Celsius**/**Fahrenheit**. Al elegir una ciudad se resuelve con Open-Meteo y se guarda la ubicación resuelta; la unidad se guarda al instante; los estados de resolución, guardado y error se muestran con **Reintentar** cuando hace falta.
- **Mi agenda y Próximo evento**: estado del permiso y de la conexión del calendario con **Conectar calendario**, **Reintentar**, **Actualizar** cuando hay permiso y **Abrir Ajustes del Sistema** cuando macOS necesita permiso, además de un resumen de los próximos eventos.
- **Mercados**: listas buscables de **Acciones** y **Cripto** (búsqueda por símbolo o nombre), filas que añaden o quitan símbolos seleccionados, un campo **Símbolo personalizado** para lo que no esté en la lista y **Guardar** / **Restablecer valores predeterminados**. Se admiten como máximo 6 símbolos por categoría y al menos uno en total; la pantalla muestra avisos claros sobre límites, duplicados y símbolos no válidos.
- **GitHub Pull Requests, GitHub Notifications y GitHub Repositories**: el estado de la cuenta de GitHub (token del Llavero de macOS, CLI de GitHub o ninguna cuenta), un campo de token enmascarado con **Guardar token** y **Borrar token**, el aviso de permisos, el resumen de datos guardados y **Actualizar** o **Reintentar**.
- **Widgets de extensiones**: la identidad de la extensión, el estado activo o en caché y las acciones **Reintentar** o **Configurar preferencias**, seguidas de los controles de preferencias del widget (campos de texto, contraseña, casilla y desplegable, contraseñas ocultas y marcas de obligatorio). **Guardar** combina las preferencias editadas del widget en el archivo de preferencias de la extensión sin borrar claves ajenas y reinicia el widget. Las preferencias de extensión y de comandos siguen en Ajustes → Integraciones.

### Widgets de GitHub

La pantalla de configuración de cada widget de GitHub (y Ajustes → Integraciones → **GitHub**) configura los tres widgets de GitHub. Pega un token de acceso personal de GitHub y pulsa **Guardar token**: el token se guarda en el Llavero de macOS con el servicio `ferrocast-github`, nunca en ajustes, sincronización ni registros. Si no hay token guardado, Ferrocast usa el token que imprime `gh auth token`. Usa un token con el permiso `repo` para repositorios privados y la búsqueda de pull requests y el permiso `notifications` para notificaciones sin leer; si faltan permisos se muestra un mensaje con la acción necesaria. El panel de cuenta de GitHub indica si se usa el token del Llavero, la CLI de GitHub o ninguna cuenta.

Las tarjetas tienen estados de carga, vacío, sin sesión y error. Haz clic en una tarjeta para abrir su hoja de detalle con hasta 20 elementos, **Abrir en GitHub**, **Copiar URL**, **Actualizar** o **Reintentar**, y **Ajustes de GitHub** cuando hace falta configurar algo. Los resultados se guardan en caché solo en memoria y se actualizan con el ciclo de fondo de los widgets (5 minutos para datos recientes, 60 segundos tras un error); guardar o borrar el token los actualiza. Consulta [Widgets del lanzador](/es/docs/launcher/widgets/) para los permisos y la privacidad.

### Extensiones de widgets compatibles con Raycast

Las extensiones de Raycast que declaran un array `widgets` aportan widgets al lanzador. Ferrocast las descubre en `~/.config/raycast/extensions` y en `<carpeta de datos>/widgets`; cuando los nombres coinciden gana la copia de la carpeta de widgets de Ferrocast. Activa **Ejecutar extensiones de Raycast** en Ajustes → Integraciones para descubrirlas y ver los widgets de extensiones en Ajustes → Widgets → **Widgets del lanzador**. Comparten el límite de cuatro tarjetas con los widgets integrados. Los widgets de extensiones muestran **Configurar…** en el menú de su tarjeta y, cuando están seleccionados, en su fila de Ajustes, que abre la pantalla propia del widget con sus preferencias tipadas; **Preferencias…** en Ajustes → Integraciones edita solo las preferencias de extensión y de comandos. Un widget de extensión seleccionado cuya extensión esté desactivada o falte permanece en la lista con un aviso para que puedas quitarlo. Los nombres de extensión y widget deben usar letras minúsculas, dígitos, `-` o `_`. La pestaña Widgets enlaza con el [repositorio de widgets](https://ferrocast.app/es/widgets/); consulta [Widgets del lanzador](/es/docs/launcher/widgets/) para crearlos e instalarlos.

La pantalla de un widget lista las preferencias de nivel de extensión más las propias del widget, una vez cada una y con los campos de extensión primero; si un nombre se repite, se conserva la definición del campo de extensión. Todos los valores se guardan en `extensions/<extensión>/preferences.json` en este Mac, y guardar la pantalla de un widget conserva las claves ajenas.

### Configurar el tiempo y el calendario

Abre la pantalla de configuración del widget Tiempo para buscar una ciudad o escribir una personalizada y elegir Celsius o Fahrenheit. Ferrocast resuelve la ciudad con Open-Meteo y guarda la ubicación resuelta y la unidad junto con tus ajustes. No pide la ubicación del dispositivo. Las consultas del tiempo y del calendario se ejecutan fuera del hilo de la interfaz, así que el lanzador no se bloquea mientras carga.

Los widgets de calendario usan un ayudante nativo de EventKit incluido en la app. Al abrir el lanzador se consulta el estado del permiso sin preguntar; el aviso de permiso de calendario de macOS solo aparece cuando eliges explícitamente **Conectar calendario** en una tarjeta Sin determinar o en la pantalla de configuración del widget de calendario. Los estados denegado, restringido, no disponible y error explican lo ocurrido y ofrecen reintentar, actualizar o abrir Ajustes del Sistema cuando corresponde. Los botones de reunión solo abren enlaces `http` o `https` validados y se ocultan cuando el evento no tiene enlace.

Las notas se ordenan por estado de fijado y última edición; Ferrocast no guarda una fecha de apertura, así que el panel nunca las etiqueta como abiertas recientemente.

### Configurar mercados

Abre la pantalla de configuración del widget Mercados para elegir acciones y ETF y criptoactivos en listas buscables en lugar de escribir símbolos separados por comas. Los valores predeterminados son `AAPL`, `MSFT` y `NVDA` para bolsa y `bitcoin`, `ethereum` y `solana` para cripto; deja una categoría vacía para mostrar solo la otra, siempre que quede al menos un símbolo en total. Cada categoría admite hasta 6 entradas y hay un campo **Símbolo personalizado** para símbolos que no estén en la lista. Los símbolos bursátiles se recortan, se pasan a mayúsculas y se deduplican. Las entradas de cripto aceptan ids de CoinGecko o tickers comunes como `btc`, `eth` y `sol`, se recortan, se pasan a minúsculas, se normalizan a su id y se deduplican; la pantalla muestra un mensaje de validación si hay selecciones no válidas o fuera de rango y no guarda datos inválidos. **Guardar** persiste la configuración normalizada `Settings.markets` y **Restablecer valores predeterminados** restaura la lista predeterminada; ambas acciones actualizan el widget al instante. La selección se guarda en este Mac junto con tus ajustes.

El widget usa fuentes de datos públicas sin cuenta ni clave de API: la bolsa procede del endpoint de gráficos de Yahoo Finance y la cripto del endpoint de mercados de CoinGecko, por lo que tus símbolos configurados se envían a esos servicios públicos. El widget necesita conexión de red. Guarda en caché las cotizaciones durante 5 minutos y reintenta una actualización fallida a los 60 segundos; la hoja de detalle ofrece **Actualizar** y **Reintentar**, y los estados de error, sin conexión y ocupado explican lo ocurrido y mantienen visibles las cotizaciones guardadas cuando existen. Abrir la hoja de detalle y guardar o restablecer los símbolos actualiza los datos.

Raycast Focus, Flight Tracker y los créditos de AI Usage **no** forman parte de esta entrega.

:::caution[Límites]
Abrir al iniciar sesión se aplica en el siguiente inicio de sesión. Los guardados fallidos se notifican.
:::

## Relacionado

- [Widgets del lanzador](/es/docs/launcher/widgets/)
- [Notas](/es/docs/launcher/notes/)
- [Atajos de teclado](/es/docs/launcher/keyboard-shortcuts/)
- [Datos y privacidad](/es/docs/reference/data-and-privacy/)
