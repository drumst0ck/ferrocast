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
- Compact mode and the launcher widgets (Settings → Widgets): keeps the launcher inside a translucent Obsidian Glass shell with a single search bar header and rich local widget cards underneath. Typing keeps the same single-bar header and replaces the cards with normal search results below. The search bar holds the Ferrocast logo, the search field, a usage pill (how many cards are active) and Quick AI. In Settings → Widgets → **Launcher widgets** you can add, remove and reorder up to four cards and resize them, and **Configure…** on each selected widget opens its dedicated configuration screen with its own options and Card settings; the selection, order and widths are saved with your settings. See [Launcher widgets](#launcher-widgets) below and [Launcher widgets](/docs/launcher/widgets/) for resizing, configuration screens, GitHub and extension widgets.
- Settings → Integrations → **GitHub** stores a GitHub personal access token in the macOS Keychain (service `ferrocast-github`) or falls back to `gh auth token`; it never enters settings or sync. The same GitHub account controls are on the configuration screen of each GitHub widget. Integrations also holds the preferences for Raycast extensions and their commands; widget-specific preferences live on each widget's configuration screen.
- Launch at login through a LaunchAgent; it applies at the next login.
- The drag-wheel keys and on/off in Settings → General (see [Drag wheel](/docs/files/drag-wheel/)).
- The **Now playing in the notch** switch on the Now Playing widget's configuration screen turns on the now-playing pill at the notch for any app that reports to macOS Now Playing (off by default; see [Notch player](/docs/launcher/notch-player/)).
- Updates (Settings → General): check automatically (hourly, and when you open the launcher), ask first (the search bar shows an update logo to click) or install automatically, and Check now (see [Install](/docs/getting-started/install/#updates)).
- Every translation option lives in Settings → Translate: the translate key (Command by default), the languages, what happens after translating, and the engine that translates: an AI provider and model, or Apple Translation, which works offline on macOS 26 (see [Translate selected text](/docs/launcher/translate/)).
- Settings → Capture has the screenshot folder (empty uses `~/Pictures/Ferrocast Captures`), the format (PNG only), **After capture** (Show, Copy or Save), **Include cursor**, the **Recording frame rate** (30 or 60 fps) and **Recording countdown** (Off, 3 s or 5 s), and one shortcut row each for Capture Area, Capture Window, Capture Screen, Capture Scrolling, Record Screen, Record Area and Record Window, all empty by default (see [Screen capture](/docs/launcher/screen-capture/)).
- Settings → Notes has three options for the floating Notes window: a menu bar button that shows or hides it, whether Esc moves focus away instead of closing it, and the zoom (see [Notes](/docs/launcher/notes/)).
- The AI provider (OpenAI-compatible, ChatGPT, Anthropic, Claude Code, OpenCode Go or DeepSeek), model and keys (see [Ask AI](/docs/launcher/ask-ai/)).
- Backup: export your data (clipboard history, extension preferences and the downloaded runtime are not included; it runs in the background) and import snippets from a Raycast JSON export.

## Launcher widgets

Compact mode shows one to three cards in a single row, or four cards in two rows, inside a translucent, rounded **Obsidian Glass** shell. Cards are 160 px tall and pack into rows of 12 units; by default one to three share a row equally and four form a 2×2 grid, and any card can be resized independently. The window grows with the rows; when you type, the same single-row header stays and the cards give way to normal search results below. The single-row header is one search bar with the Ferrocast logo inside on the left, the search field and Quick AI, and a usage pill (for example, **2 of 4**); the wordmark and the header pencil are gone. The normal compact home has no footer hint text; the drag, move-button and <kbd>Esc</kbd> hint appears only while edit mode is active.

Each card is a distinct translucent tile with a live preview of your local data. **Up to four widgets** can be selected at once; once four are active, **Add** is disabled until you remove one. Click a card to open its detail sheet with **Back** and <kbd>Esc</kbd>.

**Resizing.** Hover the left or right outer edge of a card; the pointer changes to a horizontal resize cursor. Drag to make that card narrower or wider. Widths snap to the Raycast 12-unit sizes **3, 4, 6, 8, 9 or 12** units, cards reflow into rows as you drag, and every card stays 160 px tall. The width is saved per widget in your settings (and synced when Sync with iCloud is on); <kbd>Esc</kbd> cancels a drag without saving, and **Reset this tab** restores the default widths together with the other Widgets settings. Resize handles sit on the outer edges and coexist with edit-mode reordering, the … menu and card clicks.

**Editing and reordering.** Enter edit mode from Settings → Widgets → **Launcher widgets** with the **Widget order** pencil **Edit widgets** button; Settings closes and the compact launcher returns with the move buttons visible (turning Compact mode on if it was off). While editing, the header shows no Done button. Drag a tile onto another to reorder the cards, or use the left and right move buttons on each tile. Move buttons are the keyboard and accessibility alternative to dragging, and <kbd>Esc</kbd> exits edit mode or cancels a drag without changing the order. The order is saved with your settings (and synced when Sync with iCloud is on) and matches the rows in Settings → Widgets → **Launcher widgets**. If you hide the last widget, edit mode closes; when no cards are selected, Settings offers no edit action.

**Dots menu.** The … button on each tile opens its glass menu with **Open**, **Move left**, **Move right**, **Widget settings…** on every built-in card (or **Configure…** on extension cards), **Hide widget**, and **Manage widgets…**. **Manage widgets…** opens Settings → Widgets → Launcher widgets. Menus close with <kbd>Esc</kbd> or a click outside, returning focus to the … button.

Twelve built-in widgets are available:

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
| GitHub Pull Requests | Open pull requests authored by you, review requested or assigned to you |
| GitHub Notifications | Unread GitHub notifications |
| GitHub Repositories | Your recently updated repositories |

**Settings → Widgets.** The Widgets tab keeps **Compact mode**, the ordered **Launcher widgets** list (add, remove, move and **Edit widgets**, plus **Configure…** on selected widget rows; unselected rows show **Add** instead), the catalog of discovered extension widgets and the widget repository link. The inline Weather and Markets forms are gone; each widget's options live on its own configuration screen. Add a widget first to configure it from Settings, or open its configuration screen from its card menu or detail sheet. **Reset this tab** restores Compact mode, the selected and ordered widgets, their width overrides, Weather and Markets.

### Configure a widget

Every widget, built in or from an extension, opens its own full-size configuration screen inside the launcher window with a scrollable body and a **Back** arrow or <kbd>Esc</kbd> that returns to where you came from. Open it from the card's … menu (**Widget settings…** for built-in cards, **Configure…** for extension cards), from **Configure…** on a selected widget in Settings → Widgets (unselected rows only show **Add**; add the widget first to configure it there), or from the settings button in a detail sheet (**Weather settings**, **Markets settings**, **GitHub settings** or **Widget settings**). The shared header shows the widget icon, title, description, extension name for extension widgets, launcher state and current data or connection status.

Every screen ends with a **Card** section: choose the width (**Default**, which follows the number of cards in the row, or **3**, **4**, **6**, **8**, **9** or **12** units) and add or remove the card from the launcher. Up to four widgets can be active; when the launcher is full, **Add** is disabled and the screen explains that one has to be removed first.

The widget-specific sections on each screen are:

- **Recent command, Activity, Notes, Recent chats**: a read-only overview of what the card shows and how it works, plus the Card options.
- **Now Playing**: the **Now playing in the notch** switch, which controls both the notch player and the card and replaces the old Settings → General row; it also explains the helper and current playback status. The Card options follow below.
- **Weather**: a searchable list of major cities (search matches city, country and localized names), a **Custom city** field for any other place, and the **Celsius**/**Fahrenheit** unit control. Choosing a city resolves it through Open-Meteo and saves the resolved location; the unit is saved at once; resolving, saved and error states are shown with **Retry** when needed.
- **My Schedule and Next Event**: calendar permission and connection status with **Connect Calendar**, **Retry**, **Refresh** when authorized and **Open System Settings** when macOS needs permission, plus a summary of upcoming events.
- **Markets**: searchable **Stocks** and **Crypto** lists (search by symbol or name), rows that add or remove selected symbols, a **Custom symbol** field for anything outside the list, and **Save** / **Reset defaults**. At most 6 symbols per category and at least one symbol in total are required; the screen shows clear feedback for limits, duplicates and invalid symbols.
- **GitHub Pull Requests, GitHub Notifications and GitHub Repositories**: the GitHub account status (macOS Keychain token, GitHub CLI or no account), a masked token field with **Save token** and **Clear token**, the scope hint, the cached data summary and **Refresh** or **Retry**.
- **Extension widgets**: the extension identity, live or cached state and any **Retry** or **Set up preferences** actions, followed by the widget's preference controls (text, password, checkbox and dropdown fields, masked passwords and required markers). **Save** merges the edited widget preferences into the extension preferences file without removing unrelated keys and restarts the widget. Extension and command preferences stay in Settings → Integrations.

### GitHub widgets

Each GitHub widget's configuration screen (and Settings → Integrations → **GitHub**) configures the three GitHub widgets. Paste a GitHub personal access token and choose **Save token**: the token is stored in the macOS Keychain under the service `ferrocast-github`, never in settings, sync or logs. Without a saved token Ferrocast uses the token printed by `gh auth token`. Use a token with the `repo` scope for private repositories and pull request search and the `notifications` scope for unread notifications; missing scopes show an actionable message. The GitHub account panel shows whether the Keychain token, GitHub CLI or no account is in use.

The cards have loading, empty, signed-out and error states. Click a card for its detail sheet with up to 20 items, **Open on GitHub**, **Copy URL**, **Refresh** or **Retry**, and **GitHub settings** when setup is needed. Results are cached in memory and refreshed by the background widget tick (5 minutes for fresh data, 60 seconds after an error); saving or clearing the token refreshes them. See [Launcher widgets](/docs/launcher/widgets/) for scopes and privacy details.

### Raycast-compatible widget extensions

Raycast extensions that declare a `widgets` array contribute launcher widgets. Ferrocast discovers them in `~/.config/raycast/extensions` and in `<data dir>/widgets`; a copy in Ferrocast's widgets folder wins when names collide. Turn on **Run Raycast extensions** in Settings → Integrations to discover them and to see extension widgets listed under Settings → Widgets → **Launcher widgets**. They share the cap of four cards with the built-in widgets. Extension widgets show **Configure…** in their card menu and, when selected, on their Settings row, which opens the widget's own configuration screen with its typed preferences; **Preferences…** in Settings → Integrations edits extension-level and command preferences only. A selected extension widget whose extension is turned off or missing stays listed with a hint so you can remove it. Extension and widget names must use lowercase letters, digits, `-` or `_`. The Widgets tab links to the [widget repository](https://ferrocast.app/widgets/); see [Launcher widgets](/docs/launcher/widgets/) for authoring and installation.

A widget screen lists the extension-level preferences plus that widget's own preferences, once each with extension-level fields first; a repeated name keeps the extension-level field definition. All values are saved in `extensions/<extension>/preferences.json` on this Mac, and saving a widget screen preserves unrelated keys.

### Weather and calendar setup

Open the Weather widget's configuration screen to search for a city or enter a custom one, and to choose Celsius or Fahrenheit. Ferrocast resolves the city with Open-Meteo and persists the resolved location and unit with your settings. It does not ask for your device location. Weather and calendar requests run off the UI thread, so the launcher never blocks while loading.

Calendar widgets use a bundled native EventKit helper. Opening the launcher checks permission status without prompting; the macOS calendar permission prompt only appears when you explicitly choose **Connect Calendar** on a Not Determined card or in the calendar widget configuration screen. Denied, restricted, unavailable and error states explain what happened and offer a retry, refresh or System Settings action where applicable. Meeting buttons only open validated `http` or `https` links and are hidden when an event has no link.

Notes are ordered by pinned state and last edit time; Ferrocast does not store an “opened at” time, so the panel never labels them as recently opened.

### Markets setup

Open the Markets widget's configuration screen to pick stocks and ETFs and crypto assets from searchable lists instead of typing comma-separated symbols. The defaults are `AAPL`, `MSFT` and `NVDA` for stocks and `bitcoin`, `ethereum` and `solana` for crypto; leave one category empty to show only the other, as long as at least one symbol remains in total. Each category accepts up to 6 entries and a **Custom symbol** field is available for symbols outside the list. Stock symbols are trimmed, uppercased and deduplicated. Crypto entries accept CoinGecko ids or common tickers such as `btc`, `eth` and `sol`, are trimmed, lowercased, canonicalized to their ids and deduplicated; the screen shows a validation message for invalid or out-of-range selections and refuses to save them. **Save** persists the normalized `Settings.markets` configuration and **Reset defaults** restores the default list; both refresh the widget immediately. The selection is saved on this Mac with your settings.

The widget uses public data sources with no account or API key: stocks come from the Yahoo Finance chart endpoint and crypto from the CoinGecko markets endpoint, so your configured symbols are sent to those public services. The widget requires a network connection. It caches quotes for 5 minutes and retries a failed refresh after 60 seconds; the detail sheet has **Refresh** and **Retry** actions, and errors, offline and busy states explain what happened while keeping cached quotes visible when available. Opening the detail sheet and saving or resetting the symbols refreshes the data.

Raycast Focus, Flight Tracker and AI Usage credits are **not** part of this delivery.

:::caution[Limits]
Launch at login is applied at the next login. Failed saves are reported.
:::

## Related

- [Launcher widgets](/docs/launcher/widgets/)
- [Notes](/docs/launcher/notes/)
- [Keyboard shortcuts](/docs/launcher/keyboard-shortcuts/)
- [Data and privacy](/docs/reference/data-and-privacy/)
