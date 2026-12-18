---
title: "Widgets del lanzador"
description: "Redimensiona tarjetas del lanzador, añade widgets de GitHub y crea o instala widgets compatibles con Raycast en Ferrocast."
sidebar:
  order: 17
---
Los widgets del lanzador son las tarjetas que aparecen bajo la barra de búsqueda con el modo compacto activado. Puedes elegir hasta cuatro tarjetas del catálogo integrado de Ferrocast o de extensiones de widgets compatibles con Raycast, redimensionar cada tarjeta y abrir su hoja de detalle al hacer clic en ella.

## Widgets del lanzador

Abre Ajustes → Widgets → **Widgets del lanzador** para añadir, quitar y reordenar tarjetas. La selección, el orden y los anchos se guardan con tus ajustes; [la sincronización con iCloud](/es/docs/launcher/sync/) los copia a tus otros Macs cuando está activada. Se pueden tener hasta cuatro widgets activos a la vez. Hay doce widgets integrados:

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
| Mercados | Tarjeta combinada de bolsa y cripto con vista previa de cotizaciones, variación diaria y minigráficas |
| GitHub Pull Requests | Pull requests abiertas creadas por ti, con revisión solicitada o asignadas a ti |
| GitHub Notifications | Notificaciones sin leer de GitHub |
| GitHub Repositories | Tus repositorios actualizados recientemente |

Cada widget tiene su propia pantalla de configuración en la ventana del lanzador; la configuración del tiempo y del calendario está ahí en lugar de en [Ajustes](/es/docs/launcher/settings/). Las consultas del tiempo y del calendario se ejecutan fuera del hilo de la interfaz, así que el lanzador no se bloquea mientras carga.

## Configurar widgets

Cada widget, integrado o de una extensión, abre su propia pantalla de configuración a tamaño completo dentro de la ventana del lanzador. Tiene un cuerpo desplazable y una flecha **Atrás** o <kbd>Esc</kbd> para volver a donde estabas. Ábrela desde el menú … de la tarjeta (**Ajustes del widget…** en los widgets integrados, **Configurar…** en los de extensiones), desde **Configurar…** en un widget seleccionado de Ajustes → Widgets (las filas sin seleccionar solo muestran **Añadir**; añade primero el widget para configurarlo allí) o desde el botón de ajustes de una hoja de detalle (**Ajustes del tiempo**, **Ajustes de mercados**, **Ajustes de GitHub** o **Ajustes del widget**). La cabecera muestra el icono, el título y la descripción del widget, el nombre de la extensión en los widgets de extensiones, el estado en el lanzador y el estado actual de los datos o de la conexión.

Todas las pantallas terminan con una sección **Tarjeta**: elige el ancho (**Predeterminado**, que sigue el número de tarjetas de la fila, o **3**, **4**, **6**, **8**, **9** o **12** unidades) y añade o quita la tarjeta del lanzador. Se pueden tener hasta cuatro widgets activos; cuando el lanzador está lleno, **Añadir** queda desactivado y la pantalla explica que primero hay que quitar uno. El ancho guardado se almacena por widget en tus ajustes (y se sincroniza cuando la sincronización con iCloud está activada); **Restablecer esta pestaña** en Ajustes → Widgets borra los anchos personalizados junto con el resto de ajustes de Widgets.

| Widget | Pantalla de configuración |
| --- | --- |
| Comando reciente | Resumen de solo lectura de tu último comando y de cómo lo ejecuta la tarjeta, además de las opciones de Tarjeta |
| Actividad | Resumen de solo lectura de los días usados en los últimos 7 días, además de las opciones de Tarjeta |
| Reproduciendo ahora | Interruptor **Reproduciendo ahora en el notch** (el mismo ajuste que antes estaba en Ajustes → General; controla a la vez el reproductor del notch y esta tarjeta), explicación del ayudante y estado actual de reproducción, además de las opciones de Tarjeta |
| Notas | Resumen de solo lectura de las notas fijadas y recientes, además de las opciones de Tarjeta |
| Convos recientes | Resumen de solo lectura de las conversaciones recientes con Ask AI, además de las opciones de Tarjeta |
| Tiempo | Lista buscable de ciudades principales (ciudad, país y nombres localizados), campo **Ciudad personalizada**, control de unidad **Celsius**/**Fahrenheit**, estado de resolución/guardado/error y **Reintentar**, además de las opciones de Tarjeta |
| Mi agenda | Estado del permiso y de la conexión del calendario con **Conectar calendario**, **Reintentar**, **Actualizar** cuando hay permiso y **Abrir Ajustes del Sistema**, resumen de próximos eventos, además de las opciones de Tarjeta |
| Próximo evento | Mismas acciones de permiso y conexión del calendario, resumen del próximo evento, además de las opciones de Tarjeta |
| Mercados | Segmentos **Acciones**/**Cripto** con listas buscables (símbolo o nombre), haz clic en las filas para añadir o quitar símbolos seleccionados, máximo 6 por categoría y al menos 1 símbolo en total, campo **Símbolo personalizado**, **Guardar** / **Restablecer valores predeterminados** y avisos de validación, además de las opciones de Tarjeta |
| GitHub Pull Requests | Panel de cuenta de GitHub (token del Llavero, CLI de GitHub o ninguna), campo de token enmascarado con **Guardar token**/**Borrar token**, aviso de permisos, resumen de pull requests y **Actualizar**/**Reintentar**, además de las opciones de Tarjeta |
| GitHub Notifications | Mismo panel de cuenta y token de GitHub, resumen de notificaciones sin leer y **Actualizar**/**Reintentar**, además de las opciones de Tarjeta |
| GitHub Repositories | Mismo panel de cuenta y token de GitHub, resumen de repositorios actualizados recientemente y **Actualizar**/**Reintentar**, además de las opciones de Tarjeta |

**Los widgets de extensiones** muestran la identidad de su manifiesto (título, descripción y nombre de la extensión), el estado activo, en caché, error, no disponible o con configuración pendiente, con **Reintentar** o **Configurar preferencias** cuando corresponde, y un formulario de preferencias tipadas para los ajustes `WidgetSpec` del widget: campos de texto, contraseña, casilla y desplegable, con pistas de ruta para archivos, carpetas y selectores de apps, marcas de obligatorio y contraseñas ocultas. **Guardar** valida los campos obligatorios, combina solo las preferencias editadas del widget en `extensions/<extensión>/preferences.json` sin borrar claves ajenas de extensión, comandos, otros widgets o desconocidas, reinicia el widget y muestra una confirmación de guardado. Las preferencias de extensión y de comandos siguen en Ajustes → Integraciones.

## Redimensionar y ordenar tarjetas

Pasa el puntero por el borde exterior izquierdo o derecho de una tarjeta. El cursor cambia a una flecha horizontal de redimensionar y, al arrastrar, cambia el ancho de esa tarjeta en directo. Los anchos se ajustan a los tamaños de 12 unidades de Raycast: **3, 4, 6, 8, 9 o 12** unidades. Las tarjetas se colocan en filas que suman hasta 12 unidades y se recolocan en nuevas filas mientras arrastras; todas conservan una altura de **160 px**. Al arrastrar el borde izquierdo la tarjeta crece hacia la izquierda y con el derecho hacia la derecha. El ancho elegido se guarda para ese widget al soltar el puntero, y <kbd>Esc</kbd> cancela el arrastre sin guardar.

Hasta que redimensionas una tarjeta, el ancho sigue los valores predeterminados del diseño original: 12 unidades para una tarjeta, 6 para dos, 4 para tres y 6 para cuatro (una cuadrícula de 2×2). El redimensionado convive con el resto de controles de la tarjeta: el reordenado en modo edición, el menú de puntos …, los clics en la tarjeta y las acciones de elementos siguen funcionando, y el botón de puntos gana si ambos se solapan. **Restablecer esta pestaña** en Ajustes → Widgets borra los anchos personalizados junto con el resto de ajustes de Widgets.

## Widgets de GitHub

Los tres widgets integrados de GitHub consultan tu cuenta mediante la API REST de GitHub. Abre la pantalla de configuración de cualquier widget de GitHub (desde el menú … de la tarjeta **Ajustes del widget…**, desde **Configurar…** en un widget de GitHub seleccionado en Ajustes → Widgets o desde **Ajustes de GitHub** en una hoja de detalle) o Ajustes → Integraciones → **GitHub**, pega un token de acceso personal de GitHub y pulsa **Guardar token**. El token se guarda en el Llavero de macOS con el servicio `ferrocast-github`, nunca en `settings.json`, en los ajustes sincronizados ni en los registros. **Borrar token** lo elimina. Si no hay un token guardado, Ferrocast usa el token que imprime `gh auth token`, así que una sesión existente de la CLI de GitHub funciona sin guardar un token en Ferrocast. El panel de cuenta de GitHub indica si Ferrocast usa el token del Llavero, la CLI de GitHub o ninguna cuenta, y la pantalla del widget también muestra el resumen de datos guardados con **Actualizar** o **Reintentar**.

Permisos del token: usa un token con `repo` para repositorios privados y la búsqueda de pull requests, y `notifications` para las notificaciones sin leer. Si faltan permisos se muestra un mensaje de error con la acción necesaria.

- **GitHub Pull Requests** muestra las pull requests abiertas creadas por ti, con revisión solicitada o asignadas a ti.
- **GitHub Notifications** muestra los hilos de notificaciones sin leer.
- **GitHub Repositories** muestra los repositorios actualizados recientemente que son tuyos, en los que colaboras o a los que accedes mediante una organización.

Las tarjetas muestran estados de carga, vacío, sin sesión y error. Un token ausente o no válido muestra el estado sin sesión con una acción a los ajustes de GitHub; los límites de peticiones, los errores de red y los permisos insuficientes explican lo ocurrido y ofrecen **Reintentar**. Al hacer clic en una tarjeta se abre su hoja de detalle con hasta 20 elementos, **Abrir en GitHub**, **Copiar URL**, **Actualizar** (o **Reintentar** si hay error) y **Ajustes de GitHub** cuando hace falta configurar algo.

Las respuestas de GitHub se guardan en caché solo en memoria y se actualizan con el ciclo de fondo que ya usan los widgets: los datos recientes se reutilizan durante 5 minutos, una petición fallida reintenta a los 60 segundos, y guardar o borrar el token invalida la caché y las peticiones en curso.

## Añadir extensiones de widgets

Las extensiones compatibles con Raycast pueden aportar widgets mediante el array `widgets` estándar de `package.json`. Ferrocast las descubre en `~/.config/raycast/extensions` y en su propia carpeta de widgets, `<carpeta de datos>/widgets` (`~/Library/Application Support/Ferrocast/widgets`, salvo que `FERROCAST_DATA_DIR` cambie la carpeta de datos). Si las dos carpetas contienen una extensión con el mismo nombre, gana la copia de la carpeta de widgets de Ferrocast.

El descubrimiento solo ocurre cuando **Ejecutar extensiones de Raycast** está activado en Ajustes → Integraciones; está desactivado por defecto. Cada extensión listada allí tiene su propio interruptor y su botón **Preferencias…**, y la fila indica cuántos widgets aporta una extensión que solo tiene widgets.

Con las extensiones activadas, Ajustes → Widgets → **Widgets del lanzador** muestra los widgets de las extensiones descubiertas junto a los integrados. Añádelos, quítalos y reordénalos como las tarjetas nativas; los widgets de extensiones comparten el mismo límite de cuatro. Todos los widgets de extensiones muestran **Configurar…** en el menú de su tarjeta y, cuando están seleccionados en el lanzador, en su fila de Ajustes → Widgets (las filas sin seleccionar solo muestran **Añadir**; añádelo primero para configurarlo allí), que abre su pantalla de configuración dedicada con las preferencias tipadas del widget. Las preferencias de extensión y de comandos siguen en **Preferencias…** en Ajustes → Integraciones. Un widget de extensión seleccionado cuya extensión esté desactivada, apagada o ya no instalada permanece en la lista con un aviso para que puedas quitarlo. Los nombres de extensión y widget deben ser identificadores seguros en minúsculas: letras minúsculas, dígitos, `-` o `_`. Los nombres con mayúsculas o caracteres de ruta no se pueden seleccionar.

En la pantalla de un widget se listan las preferencias de nivel de extensión más las propias del widget, una vez cada una y con los campos de extensión primero; si un nombre se repite entre extensión y widget, se conserva la definición del campo de extensión. Ajustes → Integraciones → **Preferencias…** lista solo las preferencias de extensión y de comandos, también una vez cada una, y el campo de extensión gana si un nombre se repite. Si el mismo nombre de preferencia existe en el nivel de extensión/comando y en el del widget, ambos formularios escriben la misma clave guardada en el mapa plano de preferencias por extensión. Los valores guardados viven en `extensions/<extension>/preferences.json` en la carpeta de datos de este Mac, no en el Llavero. Los campos de contraseña se ocultan al escribir y sus valores nunca se escriben en el registro, y guardar la pantalla de un widget combina sus valores editados sin borrar otras claves.

## Instalar desde el repositorio de widgets

El [repositorio de widgets](https://ferrocast.app/es/widgets/) ([inglés](https://ferrocast.app/widgets/)) lista los widgets de código abierto propios de Ferrocast:

- [Hacker News](https://ferrocast.app/es/widgets/hacker-news/) (`hacker-news`)
- [Gráficos de criptomonedas](https://ferrocast.app/es/widgets/crypto-charts/) (`crypto-charts`)
- [Temporizador de concentración](https://ferrocast.app/es/widgets/focus-timer/) (`focus-timer`)

Cada página de detalle muestra plantillas, categoría, autor, versión, intervalo de actualización, dominios de red, preferencias y código fuente en `widgets/<slug>/`. El catálogo también está disponible como JSON en <https://ferrocast.app/widgets.json>, y cada paquete como zip en `https://ferrocast.app/widgets/<slug>.zip`. El repositorio se mantiene mediante pull requests a este repositorio; es un catálogo propio, no una tienda completa de Raycast.

Pulsa **Instalar en Ferrocast** en la página de un widget para abrir `ferrocast://widgets/install?url=<URL HTTPS del zip>`. Ferrocast descarga solo URL HTTPS, valida el archivo (rechaza rutas de tipo zip-slip, enlaces simbólicos y paquetes que superen los límites de tamaño o de entradas) y su manifiesto (al menos un widget, con cada entrada de widget resuelta a `<nombre-del-widget>.js` o `dist/<nombre-del-widget>.js`), instala la extensión en `<carpeta de datos>/widgets/<nombre-de-la-extensión>`, vuelve a escanear y muestra un aviso localizado. Una instalación fallida deja intacta cualquier instalación existente y durante la instalación no se ejecuta JavaScript. Ajustes → Widgets enlaza con el repositorio.

También puedes instalar a mano: extrae la carpeta del paquete en `<carpeta de datos>/widgets/<nombre-de-la-extensión>/` (o `~/.config/raycast/extensions/` si lo gestionas con Raycast), activa **Ejecutar extensiones de Raycast** y añade el widget en Ajustes → Widgets.

## Crear un widget compatible con Raycast

Una extensión de widgets usa el mismo manifiesto que una extensión de Raycast, con un array `widgets`. Cada entrada declara `name`, `title`, `description`, `icon`, un `interval` opcional y `preferences` opcionales:

```json
{
  "name": "my-widgets",
  "title": "My Widgets",
  "description": "Custom launcher widgets for Ferrocast",
  "icon": "icon.png",
  "author": "you",
  "widgets": [
    {
      "name": "build-status",
      "title": "Build Status",
      "description": "Latest build results",
      "icon": "icon.png",
      "interval": "15m",
      "preferences": [
        {
          "name": "token",
          "type": "password",
          "title": "API token",
          "description": "Reads build results",
          "required": true
        }
      ]
    }
  ]
}
```

Compila el widget como una extensión de Raycast para que `build-status` genere `<extension>/build-status.js` o `<extension>/dist/build-status.js`, la misma estructura que Ferrocast usa para los comandos compilados de Raycast. Ferrocast no tiene su propia cadena de compilación: compila con las herramientas de Raycast o distribuye JavaScript CommonJS plano que use `require('@raycast/api')` y `require('react')` con `React.createElement` sin JSX. Un widget mínimo en JavaScript plano:

```js
'use strict';
const React = require('react');
const { Action, ActionPanel, Icon, Widget } = require('@raycast/api');

exports.default = function BuildStatus() {
  const [isLoading, setIsLoading] = React.useState(false);
  const url = 'https://example.com/builds/42';

  return React.createElement(
    Widget.List,
    {
      isLoading,
      layout: Widget.List.Layout.Rows,
      actions: React.createElement(
        ActionPanel,
        null,
        React.createElement(Action.OpenInBrowser, { title: 'Open builds', url: 'https://example.com/builds' }),
        React.createElement(Action, {
          title: 'Reload',
          icon: Icon.ArrowClockwise,
          onAction: () => setIsLoading(false),
        }),
      ),
    },
    React.createElement(Widget.List.Item, {
      id: 'build-42',
      title: 'Build #42',
      subtitle: 'passed',
      actions: React.createElement(
        ActionPanel,
        null,
        React.createElement(Action.OpenInBrowser, { title: 'Open build', url }),
        React.createElement(Action.CopyToClipboard, { title: 'Copy URL', content: url }),
      ),
    }),
  );
};
```

La referencia pública de la API es la [API de widgets de Raycast](https://developers.raycast.com/api-reference/widget); el ciclo de vida está documentado en [Ciclo de vida de los widgets](https://developers.raycast.com/widgets/lifecycle). Los widgets escritos para Raycast no necesitan código específico de Ferrocast mientras se mantengan dentro del subconjunto admitido.

## API y ciclo de vida admitidos

Ferrocast implementa las plantillas de la API de widgets de Raycast y sus propiedades compartidas:

- **Plantillas**: `Widget.Charts`, `Widget.Gauges` (variantes `Ring` y `Dial`), `Widget.List` (diseños `Tiles` y `Rows`), `Widget.Media`, `Widget.Stats`, `Widget.Status`, `Widget.Timer` y `Widget.EmptyState`. Funcionan las propiedades `isLoading` y `actions` de las plantillas, los accesorios de elementos de lista (`text`, `icon`, `tooltip`) y los valores `id` de `Widget.List.Item`.
- **Acciones**: `Action` (`onAction`), `Action.OpenInBrowser`, `Action.CopyToClipboard`, `Action.Open`, `Action.Paste`, `Action.ShowInFinder`, `ActionPanel.Section` y `ActionPanel.Submenu`, `launchCommand`, y los callbacks de reproducción de `Widget.Media` `onTogglePlayback`, `onNext` y `onPrevious`.
- **Atajos de tarjeta y elemento**: al hacer clic en una tarjeta o un elemento se ejecuta su acción principal; <kbd>⌘</kbd> <kbd>1</kbd>–<kbd>⌘</kbd> <kbd>9</kbd> con el puntero sobre una tarjeta ejecuta la primera acción del elemento correspondiente. Cada elemento con acciones necesita un `id` de texto único. Las acciones de tarjeta también aparecen en el menú … de la tarjeta.
- **Límites y ajustes**: las plantillas muestran como máximo 12 elementos (los sobrantes se descartan con un aviso); los valores `fraction` se ajustan a 0–1; `NaN` e `Infinity` se omiten; `min`/`max` de las gráficas solo se usan si `min < max`, una `referenceLine` fuera de ese rango se descarta, no se pueden mezclar puntos normales y temporales, y las gráficas conservan como máximo 120 puntos (los temporales se reducen). Los valores de Timer y Media se validan antes de dibujarse.

Ciclo de vida:

- Cada ejecución inicia un proceso de Node.js nuevo. `environment.launchType` es `Background` y `environment.commandName` es el nombre del widget.
- El runtime emite una tarjeta solo después de que la plantilla superior se dibuja con `isLoading: false`. Esa primera tarjeta completa se guarda en caché en `<carpeta de datos>/extensions/widget-cards/<extensión>/<widget>.json`.
- Una ejecución que no produce ninguna tarjeta en 30 segundos muestra una tarjeta de error por tiempo agotado; las acciones también agotan 30 segundos.
- La tarjeta en caché se muestra hasta que llega una tarjeta nueva y se etiqueta como **En caché** (o **Actualizando…** mientras hay una actualización en marcha). Las tarjetas en caché son solo de visualización: sus acciones necesitan una ejecución activa del widget.
- Los widgets visibles mantienen un proceso activo mientras la pantalla de inicio compacta del lanzador está visible y se detienen al ocultarse. Los widgets ocultos con un `interval` del manifiesto se actualizan con ejecuciones en segundo plano de una sola vez según ese intervalo; los intervalos aceptan valores como `10s`, `5m`, `1h` o `2d` con un **mínimo de 10 segundos**, y los valores más cortos o mal formados se ignoran. Un widget sin `interval` solo se actualiza cuando se muestra.
- Guardar las preferencias reinicia el widget con los valores nuevos; las ejecuciones fallidas reintentan tras un tiempo de espera.

## Limitaciones

Ferrocast es independiente y no ofrece compatibilidad completa con Raycast. Las ejecuciones de widgets no admiten navegación ni formularios: `Action.Push`, `Action.SubmitForm` y `Action.PickDate` se rechazan, igual que otros tipos de acción fuera de la lista admitida. No se admite el inicio de sesión interactivo con OAuth. Llamar a APIs interactivas de avisos o configuración como `showToast`, `showHUD`, `confirmAlert` o `launchCommand` con `LaunchType.UserInitiated` durante una ejecución automática del widget lanza un error; invócalas desde una acción del widget. `openExtensionPreferences`, `openCommandPreferences` y `updateCommandMetadata` no están disponibles en ejecuciones de widgets.

No hay una cadena de compilación de extensiones en Ferrocast; distribuye un paquete CommonJS compilado o JavaScript CommonJS plano. Los comandos de la barra de menús, el selector de archivos, el accesorio de enlace y las funciones de IA de Raycast siguen sin admitirse. Los paquetes de widgets instalados desde el repositorio son ejemplos propios, no la Store de Raycast, y Ferrocast nunca contacta con la Store de Raycast.

## Privacidad y almacenamiento

- **Selección, orden y anchos** se guardan en `settings.json` con tus ajustes y se sincronizan cuando [la sincronización con iCloud](/es/docs/launcher/sync/) está activada.
- **Token de GitHub**: se guarda en el Llavero de macOS con el servicio `ferrocast-github`, o se lee de `gh auth token` cuando no hay token guardado. Nunca se escribe en ajustes, elementos de sincronización ni registros. Los widgets de GitHub hacen peticiones HTTPS a `api.github.com`; las respuestas se quedan en memoria.
- **El código de las extensiones de widgets instaladas** vive en `<carpeta de datos>/widgets/` o `~/.config/raycast/extensions/` en este Mac y no se sincroniza. Los interruptores de extensiones (`Ejecutar extensiones de Raycast` y la lista de extensiones) son ajustes solo locales.
- **Las preferencias de extensiones** viven en `extensions/<extensión>/preferences.json` como texto plano en este Mac; las contraseñas se ocultan en la interfaz y nunca se escriben en el registro. Las preferencias de extensión y de comandos se editan en Ajustes → Integraciones, las de cada widget en su pantalla de configuración, y cada guardado combina sus claves sin borrar las demás. Quedan fuera de las copias de seguridad.
- **La caché de tarjetas de widgets** vive en `extensions/widget-cards/<extensión>/<widget>.json` en este Mac y no se sincroniza. Los archivos de widgets instalados y las tarjetas en caché son archivos normales de la carpeta de datos, así que se incluyen en una exportación de copia de seguridad completa salvo que los excluyas.
- El código de las extensiones de widgets se ejecuta en un proceso de Node.js con tus permisos de usuario, como el resto de extensiones de Raycast; consulta [Ejecutar extensiones de Raycast](/es/docs/launcher/raycast-extensions/#seguridad-y-privacidad). Durante la instalación de un paquete no se ejecuta JavaScript.

## Resolución de problemas

- **No aparecen widgets de extensiones**: activa **Ejecutar extensiones de Raycast** en Ajustes → Integraciones, confirma que **Node.js 22 or newer** dice **Ready**, comprueba el interruptor de la extensión y verifica que la carpeta sea `~/.config/raycast/extensions/<extensión>` o `<carpeta de datos>/widgets/<extensión>` con un `package.json` que declare `widgets`.
- **Un widget seleccionado dice No disponible o Extensión desactivada**: el widget permanece en Ajustes → Widgets para que puedas quitarlo. Vuelve a activar la extensión, reinstala el widget o pulsa **Quitar**.
- **Configuración necesaria**: la tarjeta muestra **Configurar…** cuando falta una preferencia obligatoria. Rellénala en la pantalla de configuración del widget (menú de la tarjeta, o añádelo y usa **Configurar…** en Ajustes → Widgets); las preferencias de extensión y de comandos viven en Ajustes → Integraciones → **Preferencias…**.
- **El widget agota el tiempo o muestra un error**: la primera tarjeta tiene 30 segundos para dibujarse. Pulsa **Mostrar error** para ver el mensaje, **Reintentar**, o revisa el registro de Ferrocast. Un `interval` en segundo plano menor de `10s` se ignora.
- **Una tarjeta dice En caché**: se muestra la última tarjeta completa hasta que termina una ejecución activa o en segundo plano. Las acciones que necesitan el proceso de la extensión vuelven a funcionar cuando el widget está activo.
- **Faltan nombres con mayúsculas**: los nombres de extensión y widget deben usar letras minúsculas, dígitos, `-` o `_` para poder seleccionarse. Cambia el nombre de la entrada del manifiesto y de su archivo `<nombre-del-widget>.js`.
- **Los widgets de GitHub aparecen sin sesión o con permisos insuficientes**: guarda un token en la pantalla de configuración de un widget de GitHub o en Ajustes → Integraciones → GitHub, o ejecuta `gh auth login`; comprueba que el token tenga los permisos `repo` y `notifications`, y espera si aparece el mensaje de límite de peticiones.
- **El enlace de instalación no abre Ferrocast**: el enlace de instalación usa `ferrocast://widgets/install?url=<URL HTTPS del zip>`. Copia la URL del zip desde la página del widget e instálalo a mano en `<carpeta de datos>/widgets/<nombre-de-la-extensión>/`, o vuelve a abrir la página del widget después de conceder el permiso de enlaces.
