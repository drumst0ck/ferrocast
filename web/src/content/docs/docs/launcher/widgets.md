---
title: "Launcher widgets"
description: "Resize launcher cards, add GitHub pull request, notification and repository widgets, and build or install Raycast-compatible widgets."
sidebar:
  order: 17
---
Launcher widgets are the cards shown under the search bar while Compact mode is on. You can pick up to four cards from Ferrocast's built-in catalog or from Raycast-compatible widget extensions, resize each card, and open a detail sheet by clicking a card.

## Launcher widgets

Open Settings → Widgets → **Launcher widgets** to add, remove and reorder cards. The selection, order and widths are saved with your settings; [Sync with iCloud](/docs/launcher/sync/) copies them to your other Macs when it is on. Up to four widgets can be active at once. Twelve widgets are built in:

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
| Markets | Combined stocks and crypto card with quote previews, daily change and sparklines |
| GitHub Pull Requests | Open pull requests authored by you, review requested or assigned to you |
| GitHub Notifications | Unread GitHub notifications |
| GitHub Repositories | Your recently updated repositories |

Weather, calendar and Markets setup lives in [Settings](/docs/launcher/settings/). Weather and calendar requests run off the UI thread, so the launcher never blocks while loading.

## Resize and arrange cards

Hover the left or right outer edge of a card. The pointer changes to a horizontal resize cursor, and dragging changes that card's width live. Widths snap to the Raycast 12-unit sizes: **3, 4, 6, 8, 9 or 12** units. Cards pack into rows that add up to 12 units and reflow into new rows as you drag; every card keeps its **160 px** height. Left-edge drags grow to the left and right-edge drags grow to the right. The chosen width is saved for that widget when you release the pointer, and <kbd>Esc</kbd> cancels a drag without saving.

Until you resize a card, widths follow the original layout defaults: 12 units for one card, 6 for two, 4 for three and 6 for four (a 2×2 grid). Resizing coexists with the rest of the card controls: edit-mode reordering, the … dots menu, card clicks and item actions keep working, and the dots button wins if both overlap. **Reset this tab** in Settings → Widgets clears your width overrides together with the other Widgets settings.

## GitHub widgets

The three built-in GitHub widgets read your GitHub account over the GitHub REST API. Open Settings → Integrations → **GitHub** and paste a GitHub personal access token, then choose **Save token**. The token is stored in the macOS Keychain under the service `ferrocast-github`, never in `settings.json`, synced settings or logs. **Clear token** removes it. When no token is stored, Ferrocast falls back to the token printed by `gh auth token`, so an existing GitHub CLI sign-in works without saving a token in Ferrocast. The GitHub account row shows whether Ferrocast is using the Keychain token, GitHub CLI or no account.

Token scopes: use a token with `repo` for private repositories and pull request search, and `notifications` for unread notifications. Missing scopes produce an actionable error message.

- **GitHub Pull Requests** lists open pull requests authored by you, with review requested or assigned to you.
- **GitHub Notifications** lists unread notification threads.
- **GitHub Repositories** lists recently updated repositories you own, collaborate on or access through an organization.

Cards show loading, empty, signed-out and error states. A missing or invalid token opens the signed-out state with a GitHub settings action; rate limits, network errors and insufficient scopes explain what happened and offer Retry. Click a card to open its detail sheet with up to 20 items, **Open on GitHub**, **Copy URL**, **Refresh** (or **Retry** on an error) and **GitHub settings** when setup is needed.

GitHub responses are cached in memory only and refreshed by the existing background widget tick: fresh data is reused for 5 minutes, a failed request retries after 60 seconds, and saving or clearing the token invalidates the cache and in-flight requests.

## Add widget extensions

Raycast-compatible extensions can contribute widgets through the standard `widgets` array in `package.json`. Ferrocast discovers them in `~/.config/raycast/extensions` and in its own Ferrocast-owned widgets folder, `<data dir>/widgets` (`~/Library/Application Support/Ferrocast/widgets` unless `FERROCAST_DATA_DIR` changes the data folder). If both folders contain an extension with the same name, the copy in Ferrocast's widgets folder wins.

Discovery only happens when **Run Raycast extensions** is on in Settings → Integrations; it is off by default. Each extension listed there has its own toggle and **Preferences…** button, and the row shows how many widgets a widget-only extension provides.

When extensions are on, Settings → Widgets → **Launcher widgets** lists discovered extension widgets next to the built-in ones. Add, remove and reorder them like native cards; extension widgets share the same cap of four. An extension widget that has preferences shows **Configure…**, which opens the extension preferences form (the same form as **Preferences…** in Settings → Integrations). A selected extension widget whose extension is turned off, disabled or no longer installed stays in the list with a hint so you can remove it. Extension and widget names must be lowercase-safe ids: lowercase letters, digits, `-` or `_`. Names with uppercase letters or path characters cannot be selected.

Preferences are merged from extension, command and widget declarations in that order; a repeated preference name keeps the first field. Saved values live in `extensions/<extension>/preferences.json` in the data folder on this Mac, not in the Keychain. Password fields are masked while you type and their values are never logged.

## Install from the widget repository

The [widget repository](https://ferrocast.app/widgets/) ([Spanish](https://ferrocast.app/es/widgets/)) lists Ferrocast's first-party, open-source widgets:

- [Hacker News](https://ferrocast.app/widgets/hacker-news/) (`hacker-news`)
- [Crypto Charts](https://ferrocast.app/widgets/crypto-charts/) (`crypto-charts`)
- [Focus Timer](https://ferrocast.app/widgets/focus-timer/) (`focus-timer`)

Each detail page shows templates, category, author, version, refresh interval, network hosts, preferences and source under `widgets/<slug>/`. The catalog is also available as JSON at <https://ferrocast.app/widgets.json>, and each package as a zip at `https://ferrocast.app/widgets/<slug>.zip`. The repository is curated through pull requests to this repository; it is a first-party catalog, not a full Raycast store.

Choose **Install in Ferrocast** on a widget page to open `ferrocast://widgets/install?url=<https zip URL>`. Ferrocast downloads only HTTPS URLs, validates the archive (rejecting zip-slip paths, symlinks and packages over the size or entry limits) and its manifest (at least one widget, with each widget entry resolving to `<widget-name>.js` or `dist/<widget-name>.js`), installs the extension into `<data dir>/widgets/<extension-name>`, rescans and shows a localized toast. A failed install leaves any existing installation untouched, and no JavaScript is executed during install. Settings → Widgets links to the repository.

You can also install manually: extract the package folder into `<data dir>/widgets/<extension-name>/` (or `~/.config/raycast/extensions/` if you manage it with Raycast), turn on **Run Raycast extensions**, and add the widget in Settings → Widgets.

## Author a Raycast-compatible widget

A widget extension uses the same manifest as a Raycast extension, with a `widgets` array. Each entry declares `name`, `title`, `description`, `icon`, optional `interval` and optional `preferences`:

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

Compile the widget like a Raycast extension so that `build-status` produces `<extension>/build-status.js` or `<extension>/dist/build-status.js`, the same layout Ferrocast uses for compiled Raycast commands. Ferrocast has no build toolchain of its own: build with Raycast tooling, or ship plain CommonJS JavaScript that requires `@raycast/api` and `react` and uses `React.createElement` without JSX. A minimal plain JavaScript widget:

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

The public API reference is the [Raycast Widget API](https://developers.raycast.com/api-reference/widget); lifecycle details are documented in [Widget lifecycle](https://developers.raycast.com/widgets/lifecycle). Widgets written for Raycast need no Ferrocast-specific code where they stay inside the supported subset.

## Supported API and lifecycle

Ferrocast implements the Raycast Widget API templates and shared props:

- **Templates**: `Widget.Charts`, `Widget.Gauges` (`Ring` and `Dial` variants), `Widget.List` (`Tiles` and `Rows` layouts), `Widget.Media`, `Widget.Stats`, `Widget.Status`, `Widget.Timer` and `Widget.EmptyState`. Template `isLoading` and `actions` props work, as do list item accessories (`text`, `icon`, `tooltip`) and `Widget.List.Item` `id` values.
- **Actions**: `Action` (`onAction`), `Action.OpenInBrowser`, `Action.CopyToClipboard`, `Action.Open`, `Action.Paste`, `Action.ShowInFinder`, `ActionPanel.Section` and `ActionPanel.Submenu`, `launchCommand`, and the `Widget.Media` playback callbacks `onTogglePlayback`, `onNext` and `onPrevious`.
- **Card and item shortcuts**: clicking a card or an item runs its primary action; <kbd>⌘</kbd> <kbd>1</kbd>–<kbd>⌘</kbd> <kbd>9</kbd> while the pointer is over a card runs the first action of the matching item. Each actionable item needs a unique string `id`. Card actions are also listed in the card's … menu.
- **Limits and clamping**: templates show at most 12 items (extra items are dropped with a warning); `fraction` values are clamped to 0–1; `NaN` and `Infinity` are omitted; chart `min`/`max` are used only when `min < max`, a `referenceLine` outside that range is dropped, plain and timed points cannot be mixed, and charts keep at most 120 points (timed points are thinned). Timer and Media values are validated before rendering.

Lifecycle:

- Each run starts a fresh Node.js process. `environment.launchType` is `Background` and `environment.commandName` is the widget name.
- The runtime emits a card only after the top-level template renders with `isLoading: false`. That first complete card is cached under `<data dir>/extensions/widget-cards/<extension>/<widget>.json`.
- A run that produces no card within 30 seconds shows a timed-out error card; actions also time out after 30 seconds.
- The cached card is shown until a newer card arrives and is labelled **Cached** (or **Updating…** while a refresh runs). Cached cards are display-only: their actions require a live widget run.
- Visible widgets keep a live process while the compact launcher home is visible, and are stopped when hidden. Hidden widgets with a manifest `interval` refresh in one-shot background runs on that interval; intervals accept `10s`, `5m`, `1h` or `2d` style values with a **10-second minimum**, and shorter or malformed values are ignored. A widget without an `interval` refreshes only when shown.
- Saving preferences restarts the widget with the new values; failed runs retry after a backoff.

## Limitations

Ferrocast is independent and does not provide full Raycast parity. Widget runs do not support navigation or forms: `Action.Push`, `Action.SubmitForm` and `Action.PickDate` are rejected, as are other action types outside the supported list. Interactive OAuth sign-in is not supported. Calling interactive feedback or setup APIs such as `showToast`, `showHUD`, `confirmAlert` or `launchCommand` with `LaunchType.UserInitiated` during an automatic widget run throws; invoke them from a widget action. `openExtensionPreferences`, `openCommandPreferences` and `updateCommandMetadata` are not available in widget runs.

There is no extension build toolchain in Ferrocast; ship a compiled CommonJS bundle or plain CommonJS JavaScript. Menu bar commands, the file picker, the link accessory and Raycast AI extension features remain unsupported. Widget packages installed from the repository are first-party examples, not the Raycast Store, and Ferrocast never contacts Raycast's Store.

## Privacy and storage

- **Selection, order and widths** are stored in `settings.json` with your settings and are synced when [Sync with iCloud](/docs/launcher/sync/) is on.
- **GitHub token**: stored in the macOS Keychain under `ferrocast-github`, or read from `gh auth token` when no stored token exists. It is never written to settings, sync items or logs. The GitHub widgets make HTTPS requests to `api.github.com`; responses stay in memory.
- **Installed widget extension code** lives in `<data dir>/widgets/` or `~/.config/raycast/extensions/` on this Mac and is not synced. Extension switches (`Run Raycast extensions` and the per-extension list) are local-only settings.
- **Extension preferences** live in `extensions/<extension>/preferences.json` as plain text on this Mac; password values are masked in the interface and never logged. They are excluded from backup exports.
- **Widget card cache** lives in `extensions/widget-cards/<extension>/<widget>.json` on this Mac and is not synced. Installed widget files and cached cards are ordinary data-folder files, so they are included in a full backup export unless you exclude them.
- Widget extension code runs in a Node.js process with your user permissions, like other Raycast extensions; see [Run Raycast extensions](/docs/launcher/raycast-extensions/#security-and-privacy). No JavaScript is executed during package installation.

## Troubleshooting

- **No extension widgets appear**: turn on **Run Raycast extensions** in Settings → Integrations, confirm **Node.js 22 or newer** says **Ready**, check the extension's own switch, and verify the folder is `~/.config/raycast/extensions/<extension>` or `<data dir>/widgets/<extension>` with a `package.json` that declares `widgets`.
- **A selected widget says Unavailable or Extension turned off**: the widget stays in Settings → Widgets so you can remove it. Re-enable the extension, reinstall the widget, or choose **Remove**.
- **Setup required**: the card shows **Configure…** when a required preference is missing. Fill it in under Settings → Widgets or Settings → Integrations → **Preferences…**.
- **Widget timed out or shows an error**: the first card has 30 seconds to render. Choose **Show error** for the message, **Retry**, or check the Ferrocast log. A background `interval` shorter than `10s` is ignored.
- **A card says Cached**: the last complete card is displayed until a live or background run finishes. Actions that need the extension process work again once the widget is live.
- **Uppercase names are missing**: extension and widget names must use lowercase letters, digits, `-` or `_` to be selectable. Rename the manifest entry and its `<widget-name>.js` file.
- **GitHub widgets are signed out or show missing permissions**: save a token in Settings → Integrations → GitHub or run `gh auth login`; check that the token has `repo` and `notifications` scopes, and wait if the rate limit message appears.
- **Install link does not open Ferrocast**: the install link uses `ferrocast://widgets/install?url=<https zip URL>`. Copy the zip URL from the widget page and install manually into `<data dir>/widgets/<extension-name>/`, or open a widget page again after granting the link permission.
