---
title: "Ejecutar extensiones de Raycast"
description: "Ejecuta extensiones de Raycast, incluidos widgets, en Ferrocast. Desactivado por defecto; pide Node.js 22 o superior. Qué funciona, qué no y los riesgos."
sidebar:
  order: 16
---
Ferrocast ejecuta extensiones de Raycast: las que ya instalaste con Raycast aparecen en el lanzador junto a los comandos propios de Ferrocast, y las extensiones que declaran widgets también pueden añadir tarjetas al lanzador. Las lee de `~/.config/raycast/extensions` y de su propia carpeta de widgets, `<carpeta de datos>/widgets`, y ejecuta su código con una implementación propia de la API de extensiones de Raycast. No contacta con la Store de Raycast; los paquetes de widgets se pueden instalar desde el [repositorio de widgets](/es/docs/launcher/widgets/) o añadir a mano.

Raycast es una marca de su propietario. Ferrocast no está afiliado, respaldado ni patrocinado por Raycast.

## Actívalo

Está **desactivado por defecto**. Mientras no lo actives, Ferrocast no lee la carpeta de extensiones ni inicia código de ninguna extensión.

1. Abre Ajustes → Integrations y busca el grupo **Raycast extensions**.
2. Activa **Run Raycast extensions**.
3. Mira la fila **Node.js 22 or newer**. Si dice **Ready**, ya está.
4. Cada extensión encontrada en las carpetas aparece con su propio interruptor. Una extensión desactivada no tiene comandos ni widgets en el lanzador y no se puede iniciar.

Los comandos aparecen en el lanzador con su propio nombre y el de la extensión como subtítulo. Si aún no hay extensiones en la carpeta, la lista lo indica; instala algunas con Raycast primero.

Estos interruptores no se sincronizan: Node.js, las extensiones instaladas y el código de sus widgets existen en cada Mac, así que [la sincronización con iCloud](/es/docs/launcher/sync/) no los incluye. La selección, el orden y los anchos de los widgets siguen la sincronización normal de ajustes.

## Node.js

Las extensiones son JavaScript, así que Ferrocast necesita Node.js 22 o superior. Primero busca uno en tu Mac (por ejemplo el de Homebrew). Si no encuentra ninguno, **Download Node.js (about 26 MB)** descarga la versión oficial de nodejs.org. Solo ocurre cuando pulsas el botón. Ferrocast comprueba el archivo con una suma SHA-256 incluida en la app, rechaza lo que no coincida y conserva solo el programa `node` en su propia carpeta de datos, en `~/Library/Application Support/Ferrocast/runtime`. No se instala nada en el sistema. La app no incluye Node.js.

## Preferencias

Muchas extensiones tienen preferencias (una clave de API, una carpeta por defecto). Pulsa **Preferences…** en la fila de la extensión para editarlas en un formulario. Se admiten campos de texto, contraseñas, casillas y desplegables; las preferencias de archivo, carpeta y app se escriben como una ruta o un nombre. Las contraseñas se ocultan al escribir y nunca se escriben en el registro de Ferrocast.

Los valores se guardan en `extensions/<nombre>/preferences.json`, dentro de la carpeta de datos de Ferrocast, como texto plano en ese archivo (no en el Llavero). Si inicias un comando que necesita una preferencia obligatoria sin rellenar, Ferrocast abre este formulario en lugar de ejecutarlo. Las preferencias de extensión y de comandos siguen en Ajustes → Integraciones: **Preferencias…** las edita en el formulario de la extensión, con los campos de extensión primero y conservando el campo de extensión cuando un nombre se repite. Las preferencias de cada widget se editan en la pantalla de configuración propia de ese widget de extensión, que se abre con **Configurar…** desde el menú … del widget o, cuando el widget está seleccionado en el lanzador, desde su fila en Ajustes → Widgets (las filas sin seleccionar solo muestran **Añadir**), en un formulario con campos tipados para las preferencias del widget (incluidos los campos de extensión que usa). Si el mismo nombre de preferencia existe en el nivel de extensión/comando y en el del widget, ambos formularios escriben la misma clave guardada en el mapa plano de preferencias por extensión. **Guardar** combina los valores editados en el mismo archivo de preferencias, conserva las demás claves de extensión, comandos, otros widgets y desconocidas, y recarga el widget.

## Qué funciona

Las extensiones se dibujan con la interfaz propia de Ferrocast, no con una vista web. Funcionan estas partes de la API:

- **Listas** con secciones, subtítulos, accesorios, búsqueda (también mientras escribes), panel de detalle y filtros desplegables, que aparecen como opciones en el panel de acciones (⌘K).
- Pantallas de **detalle** con Markdown.
- **Formularios** con texto, contraseña, área de texto, casilla, desplegable, fecha (escrita como `AAAA-MM-DD`) y etiquetas. ⌘↵ envía.
- **Acciones** y sus atajos, apilar y volver entre pantallas, avisos, copiar y pegar, abrir URL y archivos, mostrar un archivo en Finder.
- **Almacenamiento y datos**: LocalStorage, Cache, las preferencias, la lista de tus apps, la app activa, el texto seleccionado y los diálogos de confirmación.
- **Lanzar otro comando** de la misma extensión con `launchCommand`: `type` (`LaunchType.UserInitiated` lo abre, `LaunchType.Background` lo ejecuta en un proceso aparte, sin mostrar el lanzador ni tocar la pantalla en la que estás; su HUD y sus avisos se muestran, sus errores se notifican, y se detiene al terminar o a los 60 s. Un comando en segundo plano solo puede lanzar otros comandos en segundo plano, nunca uno iniciado por el usuario. No puede mostrar vistas ni diálogos de confirmación (un comando con vista no se puede lanzar en segundo plano), su `Clipboard.paste` solo escribe en la app al frente mientras el lanzador está oculto (si no, solo copia) y comparte la `Cache` de la extensión con el comando que usas, así que gana la última escritura), `arguments`, `context` (se recibe como `props.launchContext`) y `fallbackText`. El comando lanzado ve su tipo en `environment.launchType` y `props.launchType`.
- Los **widgets**: el array `widgets` del manifiesto declara tarjetas del lanzador. Funcionan las plantillas de la API de widgets de Raycast (Charts, Gauges, List, Media, Stats, Status, Timer y EmptyState), las propiedades compartidas `isLoading`/actions, las acciones de elementos con ids estables, los atajos ⌘1–⌘9 de elementos con el puntero sobre una tarjeta, los callbacks de reproducción de Media y las preferencias de widgets. Los widgets visibles mantienen un proceso de Node activo; los ocultos se actualizan con ejecuciones en segundo plano según el `interval` del manifiesto (mínimo 10 s). Los detalles de creación, ciclo de vida e instalación están en [Widgets del lanzador](/es/docs/launcher/widgets/).
- Las **cuadrículas** se muestran como listas, con el contenido de la celda como icono.

Para medirlo, ejecutamos 20 extensiones populares del repositorio público de Raycast (github.com/raycast/extensions, licencia MIT) que no necesitan cuenta, clave de API ni IA. Tomamos las 20 con más instalaciones según sus páginas de la Store, de entre unas 60 candidatas que no necesitan cuenta, clave ni IA. No son toda la Store. Tienen 40 comandos que abren una vista y manejamos cada uno sin la interfaz: lanzarlo, buscar, abrir la primera acción, apilar una pantalla y volver, enviar un formulario con sus valores por defecto. 34 de los 40 funcionaron, 4 solo esperaron datos que no les dimos (por ejemplo un portapapeles vacío), 1 falló porque Homebrew rechazó cargar un cask de un tap no confiable y 1 mostró un historial vacío. La prueba no demuestra que todos los comandos de todas las extensiones funcionen y no usó la ventana de la app. Tus extensiones pueden comportarse distinto.

## Qué no funciona todavía

- **Comandos de la barra de menús**: no aparecen en la lista.
- **Campos de selector de archivos** en formularios y el accesorio de enlace.
- **Inicio de sesión con OAuth** y las funciones de IA de Raycast.
- **Algunas acciones**: mover a la Papelera, abrir con, crear un snippet o un quicklink y elegir una fecha.
- **Lanzar un comando de otra extensión** (`launchCommand` lo rechaza), y todo lo que dependa de la cuenta, la sincronización o la Store de Raycast.
- El **Markdown del panel de detalle en listas** se muestra como texto plano.
- **Algunas APIs de widgets**: `Action.Push`, `Action.SubmitForm`, `Action.PickDate` y otras acciones fuera de la lista admitida para widgets se rechazan, igual que la navegación, el OAuth interactivo y las llamadas interactivas automáticas de avisos o configuración fuera de una acción del widget. Ferrocast no tiene cadena de compilación de extensiones; consulta [Widgets del lanzador](/es/docs/launcher/widgets/) para el subconjunto admitido.

Cuando una extensión usa algo que Ferrocast no puede dibujar, la pantalla dice "Not supported in Ferrocast yet: ", el nombre de la parte, la extensión y un enlace a esta página. El resto de la extensión sigue funcionando donde puede.

## Seguridad y privacidad

**Las extensiones son programas escritos por otras personas. Se ejecutan en tu Mac con tus permisos.** Una extensión puede leer tus archivos, usar la red, ver lo que copias, leer el texto que has seleccionado en otras apps y ver la lista de apps que usas. Actívalo solo para extensiones que instalaste y en las que confías.

Lo que hace Ferrocast para limitar el daño:

- Cada comando se ejecuta en su propio proceso de Node.js, que se detiene al salir del comando. Las llamadas por encima de 8 en curso y `launchCommand` por encima de 5 cada 10 segundos se rechazan con un error, y stderr se corta a las 500 líneas. Un comando se detiene si escribe una línea de stdout de más de 16 MB, si su cola de entrada se llena, si no dibuja nada en 30 segundos, si un comando sin pantalla tarda 60 segundos o si lleva 90 segundos oculto.
- El proceso no recibe tus variables de entorno, solo una lista corta que los programas necesitan para funcionar.
- Las llamadas propias de Ferrocast para abrir y para mostrar en Finder se comprueban. Una extensión sigue ejecutándose con todos tus permisos de usuario y puede hacer más por su cuenta.
- Un comando con pantalla solo recibe el texto seleccionado y los diálogos mientras esa pantalla está visible; un comando sin pantalla los conserva mientras está oculto.
- Lo que una extensión escribe en stderr puede aparecer en el registro de Ferrocast. Ferrocast registra los nombres de las preferencias guardadas, nunca sus valores.
- Un proceso que se desvincula por su cuenta (por ejemplo con `setsid`) puede sobrevivir a la detención.
- Cada ejecución de un widget es también un proceso de Node.js aparte con los mismos permisos y reglas de detención, con 30 segundos para producir su primera tarjeta y 30 segundos de tiempo límite para acciones. Los widgets ocultos se actualizan con ejecuciones en segundo plano de una sola vez según su `interval`, y la última tarjeta completa se guarda en caché en `<carpeta de datos>/extensions/widget-cards/<extensión>/<widget>.json` en este Mac. El código de widgets instalado, los interruptores de extensiones y esa caché no se sincronizan; la selección y los anchos de los widgets siguen la sincronización de ajustes de Ferrocast.

Nada de esto hace segura una extensión en la que no confías. Ferrocast no envía a ningún sitio tus extensiones, preferencias ni datos; lo que una extensión envíe por la red por su cuenta depende de su código.
