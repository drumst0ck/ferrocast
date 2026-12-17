---
title: "Settings and backup"
description: "Ferrocast Settings has eleven tabs, from General to Advanced. Pick the language, set hotkeys and launch at login, and back up your data."
sidebar:
  order: 12
---
Settings is a sidebar with eleven tabs: General, Widgets, Clipboard, Snippets, AI, Translate, Capture, Notes, Scripts, Integrations and Advanced. <kbd>⌘</kbd> <kbd>1</kbd> to <kbd>⌘</kbd> <kbd>9</kbd> and <kbd>⌘</kbd> <kbd>0</kbd> jump to the first ten in that order; the last tab is a click or arrow away. Each setting is a row with a title, a plain-language description and its control (animated switches, segmented pickers, key caps).

Open it with <kbd>⌘</kbd> <kbd>,</kbd>. There is also a menu bar icon.

## Language

Ferrocast speaks English, Spanish, German, French, Brazilian Portuguese, Japanese and Simplified Chinese. By default it follows the language order of macOS (System Settings → General → Language & Region); European Portuguese uses the Brazilian text, and a language without a translation, such as Traditional Chinese, falls back to English.

To choose one yourself, open Settings → General → **Language** and pick System or one of the seven languages. It applies at once, with no restart, to the launcher, Settings, the tour, the menu bar menu and notifications; the Notes window changes after you restart Ferrocast. The choice is kept on this Mac only: it is not synced with iCloud. A text that is not translated yet shows in English. Names you type (snippets, quicklinks, notes, scripts) and the titles of Raycast extensions are never translated.

## Launcher text

In Settings → General, open **Launcher font** to search the fonts installed on your Mac. The list includes individual styles, such as Bold and Italic. Choose **System** for the default font. If a saved font is no longer installed or cannot be loaded, the picker marks it as unavailable and the launcher uses the system font until you choose another font or **System**.

**Launcher text size** scales the search field and result text from 80% to 150%. The default is 100%. The search bar and result rows expand for taller text.

## What you can set

- The launcher hotkey (default <kbd>⌥</kbd> <kbd>Space</kbd>) and per-command hotkeys. A hotkey needs <kbd>⌘</kbd>, <kbd>⌥</kbd> or <kbd>⌃</kbd> (<kbd>⇧</kbd> alone is not enough, except on F keys), and one already used by another command is refused.
- Appearance (Settings → General): System, Dark or Light, or your own colours with a live preview, contrast warnings and export/import as a file (see [Custom themes](/docs/launcher/themes/)).
- Compact mode and the launcher widgets (Settings → Widgets): keeps the launcher inside a translucent Obsidian Glass shell with a single search bar header and rich local widget cards underneath. Typing keeps the same single-bar header and replaces the cards with normal search results below. The search bar holds the Ferrocast logo, the search field, a usage pill (how many cards are active) and Quick AI. In Settings → Widgets → **Launcher widgets** you can add, remove and reorder up to four cards; the selection and order are saved on this Mac. See [Launcher widgets](#launcher-widgets) below.
- Launch at login through a LaunchAgent; it applies at the next login.
- The drag-wheel keys and on/off in Settings → General (see [Drag wheel](/docs/files/drag-wheel/)).
- Settings → General → Notch player turns on the now-playing pill at the notch for any app that reports to macOS Now Playing (off by default; see [Notch player](/docs/launcher/notch-player/)).
- Updates (Settings → General): check automatically (hourly, and when you open the launcher), ask first (the search bar shows an update logo to click) or install automatically, and Check now (see [Install](/docs/getting-started/install/#updates)).
- Every translation option lives in Settings → Translate: the translate key (Command by default), the languages, what happens after translating, and the engine that translates: an AI provider and model, or Apple Translation, which works offline on macOS 26 (see [Translate selected text](/docs/launcher/translate/)).
- Settings → Capture has the screenshot folder (empty uses `~/Pictures/Ferrocast Captures`), the format (PNG only), **After capture** (Show, Copy or Save), **Include cursor**, the **Recording frame rate** (30 or 60 fps) and **Recording countdown** (Off, 3 s or 5 s), and one shortcut row each for Capture Area, Capture Window, Capture Screen, Capture Scrolling, Record Screen, Record Area and Record Window, all empty by default (see [Screen capture](/docs/launcher/screen-capture/)).
- Settings → Notes has three options for the floating Notes window: a menu bar button that shows or hides it, whether Esc moves focus away instead of closing it, and the zoom (see [Notes](/docs/launcher/notes/)).
- The AI provider (OpenAI-compatible, ChatGPT, Anthropic, Claude Code, OpenCode Go or DeepSeek), model and keys (see [Ask AI](/docs/launcher/ask-ai/)).
- Backup: export your data (clipboard history, extension preferences and the downloaded runtime are not included; it runs in the background) and import snippets from a Raycast JSON export.

## Launcher widgets

Compact mode shows one to three cards in a single equal-width row, or four cards in a 2×2 grid inside a translucent, rounded **Obsidian Glass** shell. The window grows with the rows; when you type, the same single-row header stays and the cards give way to normal search results below. The single-row header is one search bar with the Ferrocast logo inside on the left, the search field and Quick AI, and a usage pill (for example, **2 of 4**); the wordmark and the header pencil are gone. The normal compact home has no footer hint text; the drag, move-button and <kbd>Esc</kbd> hint appears only while edit mode is active.

Each card is a distinct translucent tile with a live preview of your local data. **Up to four widgets** can be selected at once; once four are active, **Add** is disabled until you remove one. Click a card to open its detail sheet with **Back** and <kbd>Esc</kbd>.

**Editing and reordering.** Enter edit mode from Settings → Widgets → **Launcher widgets** with the **Widget order** pencil **Edit widgets** button; Settings closes and the compact launcher returns with the move buttons visible (turning Compact mode on if it was off). While editing, the header shows no Done button. Drag a tile onto another to reorder the cards, or use the left and right move buttons on each tile. Move buttons are the keyboard and accessibility alternative to dragging, and <kbd>Esc</kbd> exits edit mode or cancels a drag without changing the order. The order is saved on this Mac and matches the rows in Settings → Widgets → **Launcher widgets**. If you hide the last widget, edit mode closes; when no cards are selected, Settings offers no edit action.

**Dots menu.** The … button on each tile opens its glass menu with **Open**, **Move left**, **Move right**, **Widget settings…** when that widget has settings (Weather, Now Playing, Markets, and calendar permissions for My Schedule or Next Event), **Hide widget**, and **Manage widgets…**. **Manage widgets…** opens Settings → Widgets → Launcher widgets. Menus close with <kbd>Esc</kbd> or a click outside, returning focus to the … button.

Nine widgets are available:

| Widget | What it shows |
| --- | --- |
| Recent command | Your last command and when it last ran, run only when you click it |
| Activity | Days used in the last 7 days, with a progress ring and day dots |
| Now Playing | Current track with artwork, progress, state, and previous, play/pause and next controls |
| Notes | Pinned and recent notes sorted by last edit time, with their titles |
| Recent chats | Recent Ask AI conversations with relative last-answer times, opening the existing chat |
| Weather | Current temperature, city, condition, high and low, an hourly sparkline and the next 24 hours |
| My Schedule | Upcoming calendar events on a 5-day strip and day timeline, with the following event |
| Next Event | Your next or ongoing event with local time, location, countdown and meeting action |
| Markets | Combined stocks and crypto card with quote previews, daily change and sparklines; the detail sheet splits the **Stocks** and **Crypto** sections |

### Weather and calendar setup

Settings → Widgets → **Weather city** and **Weather unit** configure the Weather widget. Enter a manual city and choose **Save**: Ferrocast resolves it with Open-Meteo and persists the resolved location and Celsius/Fahrenheit choice with your settings. It does not ask for your device location. Weather and calendar requests run off the UI thread, so the launcher never blocks while loading.

Calendar widgets use a bundled native EventKit helper. Opening the launcher checks permission status without prompting; the macOS calendar permission prompt only appears when you explicitly choose **Connect Calendar** on a Not Determined card. Denied, restricted, unavailable and error states explain what happened and offer a retry or System Settings action where applicable. Meeting buttons only open validated `http` or `https` links and are hidden when an event has no link.

Notes are ordered by pinned state and last edit time; Ferrocast does not store an “opened at” time, so the panel never labels them as recently opened.

### Markets setup

Settings → Widgets → **Markets** configures the Markets widget with the **Stock symbols** and **Crypto assets** text fields. The defaults are `AAPL`, `MSFT` and `NVDA` for stocks and `bitcoin`, `ethereum` and `solana` for crypto; leave a field empty to show only the other category. Each category accepts up to 6 comma- or space-separated entries and the two fields together need at least one symbol. Stock symbols are trimmed, uppercased and deduplicated. Crypto entries accept CoinGecko ids or common tickers such as `btc`, `eth` and `sol`, are trimmed, lowercased, canonicalized to their ids and deduplicated; the field shows a validation message for invalid or out-of-range entries and refuses to save them. **Save** persists the normalized `Settings.markets` configuration and **Reset defaults** restores the default list; both refresh the widget immediately. The selection is saved on this Mac with your settings.

The widget uses public data sources with no account or API key: stocks come from the Yahoo Finance chart endpoint and crypto from the CoinGecko markets endpoint, so your configured symbols are sent to those public services. The widget requires a network connection. It caches quotes for 5 minutes and retries a failed refresh after 60 seconds; the detail sheet has **Refresh** and **Retry** actions, and errors, offline and busy states explain what happened while keeping cached quotes visible when available. Opening the detail sheet and saving or resetting the symbols refreshes the data.

Raycast Focus, Flight Tracker and AI Usage credits are **not** part of this delivery.

:::caution[Limits]
Launch at login is applied at the next login. Failed saves are reported.
:::

## Related

- [Notes](/docs/launcher/notes/)
- [Keyboard shortcuts](/docs/launcher/keyboard-shortcuts/)
- [Data and privacy](/docs/reference/data-and-privacy/)
