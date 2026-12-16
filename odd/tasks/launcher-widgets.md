# Launcher widgets
Status: complete

## Specs
- S1 «raycast ha sacado la funcionalidad de añadir widgets en la barra de busqueda, quiero añadir lo mismo en nuestra app [Image #1] debe quedar como en la imagen, tambien ya de paso vamos a mejorar el diseño de la barra de busqueda para que quede mas estilizada con nuestro logo y esas cosas como hace raycast»
- S2 «Widgets locales personalizables (recomendado)» «Mismo diseño de la captura, con comando reciente, actividad de los últimos 7 días y música. Podrás añadir, quitar y reordenar tarjetas.»

## Tasks
- T1 S2 Persisted selection/order and local data — gentle-ai-worker, complete 3949343
- T2 S1-S2 Compact branded search and functional tiles — gentle-ai-worker, complete 7140d97
- T3 S2 Widget management UI, localization and docs — gentle-ai-worker, complete 59886f2

## Log
- L1 Original S1 verbatim: «raycast ha sacado la funcionalidad de añadir widgets en la barra de busqueda, quiero añadir lo mismo en nuestra app [Image #1] debe quedar como en la imagen, tambien ya de paso vamos a mejorar el diseño de la barra de busqueda para que quede mas estilizada con nuestro logo y esas cosas como hace raycast»
- L2 Decision S2 verbatim: «Widgets locales personalizables (recomendado)» «Mismo diseño de la captura, con comando reciente, actividad de los últimos 7 días y música. Podrás añadir, quitar y reordenar tarjetas.»
- L3 Reference visual evidence: 750-ish wide translucent dark rounded rectangle thin border, ~60 high header left logo and search, right Quick AI and keycap, three equal softly lighter ~65 high rounded cards, 8px gaps, two lines, vertical dots, progress ring in middle, media pause and cover right.
- L4 T1 evidence: 13 widget tests passed including serde; preserve differential identical; one ignored ranking timing probe; 731 lines boundary (core APIs and associated tests kept together).
- L5 T2 evidence: 17 focused UI tests passed; workspace check passed; light/dark screenshots inspected; 1308 changed lines boundary includes layout, actions and associated headless tests.
- L6 T3 evidence: 23 widget UI tests passed; 13 settings index passed; workspace check passed; i18n and settings regression checks passed; 27 rustfmt hunks fixed; fmt and diff checks now pass; 529-line slice including feature formatting.
