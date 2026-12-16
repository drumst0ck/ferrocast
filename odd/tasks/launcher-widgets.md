# Launcher widgets
Status: complete

## Specs
- S1 «raycast ha sacado la funcionalidad de añadir widgets en la barra de busqueda, quiero añadir lo mismo en nuestra app [Image #1] debe quedar como en la imagen, tambien ya de paso vamos a mejorar el diseño de la barra de busqueda para que quede mas estilizada con nuestro logo y esas cosas como hace raycast»
- S2 «Widgets locales personalizables (recomendado)» «Mismo diseño de la captura, con comando reciente, actividad de los últimos 7 días y música. Podrás añadir, quitar y reordenar tarjetas.»
- S3 «estos son los widgets disponibles que tiene raycast, deberiamos tener los mismos Widget	What It Shows	Platform
Weather	Current conditions and the hourly forecast for your location
My Schedule	Upcoming events from your calendars, grouped by day
Next Event	Your next event, with its time and meeting actions
Now Playing	What's playing in any app, with playback controls
Raycast Focus	Your current focus session, remaining time, and progress
Flight Tracker	A flight's status, gate information, and time remaining
AI Chat: Sessions	Working chats, recent conversations, and chats that need your attention
AI Usage	Your Raycast AI credits and the limits of your connected subscriptions
Raycast Notes	Your pinned and recently opened notes»
- S4 «Paridad útil primero (recomendado)» «Añadir Notas, chats recientes, controles de Now Playing, Tiempo y Calendario (My Schedule y Next Event). Dejar Focus, Flight y créditos de IA hasta definir su servicio.»

## Tasks
- T1 S2 Persisted selection/order and local data — gentle-ai-worker, complete 3949343
- T2 S1-S2 Compact branded search and functional tiles — gentle-ai-worker, complete 7140d97
- T3 S2 Widget management UI, localization and docs — gentle-ai-worker, complete 59886f2
- T4 Catalog, ordered selection, max four, migration, and configuration — gentle-ai-worker, complete d70524a
- T5 Local providers: notes, recent chats, and Now Playing controls — gentle-ai-worker, complete 95fe392
- T6 Weather: manual location and hourly data — gentle-ai-worker, complete ca10a6e
- T7 Native macOS calendar: My Schedule and Next Event — gentle-ai-worker, complete 5b8441a (blocker fix 17e0cf8)
- T8 Detail UI, settings, localization, docs, and integrated verification (owns integrated regression checks) — gentle-ai-worker, complete f8261c7 (includes weather timezone/stale fix a7f81ff and packaging advisory fix c05c062)

## Log
- L1 Original S1 verbatim: «raycast ha sacado la funcionalidad de añadir widgets en la barra de busqueda, quiero añadir lo mismo en nuestra app [Image #1] debe quedar como en la imagen, tambien ya de paso vamos a mejorar el diseño de la barra de busqueda para que quede mas estilizada con nuestro logo y esas cosas como hace raycast»
- L2 Decision S2 verbatim: «Widgets locales personalizables (recomendado)» «Mismo diseño de la captura, con comando reciente, actividad de los últimos 7 días y música. Podrás añadir, quitar y reordenar tarjetas.»
- L3 Reference visual evidence: 750-ish wide translucent dark rounded rectangle thin border, ~60 high header left logo and search, right Quick AI and keycap, three equal softly lighter ~65 high rounded cards, 8px gaps, two lines, vertical dots, progress ring in middle, media pause and cover right.
- L4 T1 evidence: 13 widget tests passed including serde; preserve differential identical; one ignored ranking timing probe; 731 lines boundary (core APIs and associated tests kept together).
- L5 T2 evidence: 17 focused UI tests passed; workspace check passed; light/dark screenshots inspected; 1308 changed lines boundary includes layout, actions and associated headless tests.
- L6 T3 evidence: 23 widget UI tests passed; 13 settings index passed; workspace check passed; i18n and settings regression checks passed; 27 rustfmt hunks fixed; fmt and diff checks now pass; 529-line slice including feature formatting.
- L7 Human list request (verbatim): «estos son los widgets disponibles que tiene raycast, deberiamos tener los mismos Widget	What It Shows	Platform
Weather	Current conditions and the hourly forecast for your location
My Schedule	Upcoming events from your calendars, grouped by day
Next Event	Your next event, with its time and meeting actions
Now Playing	What's playing in any app, with playback controls
Raycast Focus	Your current focus session, remaining time, and progress
Flight Tracker	A flight's status, gate information, and time remaining
AI Chat: Sessions	Working chats, recent conversations, and chats that need your attention
AI Usage	Your Raycast AI credits and the limits of your connected subscriptions
Raycast Notes	Your pinned and recently opened notes»
- L8 URL: «https://manual.raycast.com/widgets»
- L9 Selected S4 choice and description (verbatim): «Paridad útil primero (recomendado)» «Añadir Notas, chats recientes, controles de Now Playing, Tiempo y Calendario (My Schedule y Next Event). Dejar Focus, Flight y créditos de IA hasta definir su servicio.»
- L10 Technical implementation decisions: retain existing command/activity/music widgets; max four shown; manual city and temperature unit for weather using Open-Meteo, no device location permission; EventKit native calendar permission; detail panel with actions; keep prior themes and behavior.
- L11 T4 evidence: 19 widget core tests, 18 models tests, and 91 sync tests passed; fmt/check pass; 408-line core slice including feature tests; first two workers timed out but bounded takeover completed.
- L12 T5 evidence: 26 widget core tests passed, plus notes 9, chat 1, and now-playing 26 regression checks.
- L13 T6 evidence: 11 weather tests passed; currency 5 and update 12 regression checks preserved; curl live path untested (bounded https).
- L14 T7 evidence: core calendar 10 tests, macOS 3 tests, and bundle suite passed.
- L15 T8 evidence: 40 focused app tests passed; full app 1319 passed/36 ignored, core lib 1344 passed/6 ignored, macOS 346 passed/12 ignored; workspace --all-targets check and fmt passed; inspected screenshots of dark/light grid and weather/notes/schedule/now-playing detail; timezone and stale-request fixes had observed RED then GREEN; T8 new-case tests mostly added alongside implementation (not separate RED for every case). Residual manual checks: live Open-Meteo, real EventKit permission prompt and bundle helper not exercised; app not installed or pushed.
- L16 Verifier follow-up: T7 post-Connect events waited TTL; fixed in 17e0cf8 for app+regression tests (3 new observed RED then GREEN; 43 focused tests pass; Denied gate now Retry). Packaging advisory fixed in c05c062: calendar helper signed without app entitlements; CI/release run bundle_calendar+plist; CI checks bundled helper signature/status; bundle scripts pass. Residual manual checks: live Open-Meteo, real EventKit permission prompt/bundle full build not exercised; app not installed or pushed.
