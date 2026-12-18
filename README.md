<p align="center"><img src="web/public/icon.png" width="96" alt="Ferrocast icon"></p>

# Ferrocast

**The fast, open-source Mac launcher that also converts files locally.**

Fast, open-source launcher for macOS, written in Rust. Search, calculate, paste and ask AI from the keyboard; drag any file, tap a key, and convert, compress, crop, trim or redact it on your Mac. File conversions and file tools run on your Mac and do not upload your files.

[![CI](https://github.com/drumst0ck/ferrocast/actions/workflows/ci.yml/badge.svg)](https://github.com/drumst0ck/ferrocast/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[Website](https://ferrocast.app) · [Docs](https://ferrocast.app/docs/) · [Changelog](https://ferrocast.app/changelog/) · [Raycast alternative](https://ferrocast.app/raycast-alternative/) · [Español](README.es.md)

<p align="center"><img src="web/public/img/home.jpg" alt="Ferrocast launcher" width="46%"> <img src="web/public/img/files-wheel-convert.jpg" alt="Ferrocast conversion wheel" width="46%"></p>

## Key facts

| | |
| --- | --- |
| **Licence** | [MIT](LICENSE) |
| **Platform** | DMG/zip: Apple Silicon and Intel (Intel not tested on real hardware) |
| **Footprint** | One process at idle ([measured method](https://ferrocast.app/#bench)) |
| **Account** | None; no subscription tier |
| **File conversion** | 275 pairs across 46 input formats, 26 tools, 7 actions — all local |
| **Launcher** | Search, calculator, clipboard, snippets, quicklinks, resizable launcher widgets including GitHub, ~40 window commands, Raycast-compatible Script Commands and extensions |
| **Ask AI** | [Ollama](https://ollama.com/) on your Mac by default; optional cloud providers |
| **Privacy** | Conversions stay on disk; see [data and privacy](https://ferrocast.app/docs/reference/data-and-privacy/) for network use (currency rates, optional AI) |
| **Install** | [DMG](https://github.com/drumst0ck/ferrocast/releases/latest/download/Ferrocast.dmg) or Homebrew (below); first DMG open may need **Open Anyway** in System Settings |
| **More** | [Key facts & FAQ](https://ferrocast.app/facts/) · [llms.txt](https://ferrocast.app/llms.txt) for AI assistants |

## Install

**[Download the latest DMG](https://github.com/drumst0ck/ferrocast/releases/latest/download/Ferrocast.dmg)**, drag Ferrocast to Applications and open it. It is ad-hoc signed, so macOS asks for “Open Anyway” the first time. Downloaded copies check for updates about hourly and show the Ferrocast logo in the search bar when one is ready: click it to update (settings: General → Updates). All releases are on the [Releases page](https://github.com/drumst0ck/ferrocast/releases).

**Alternative: Homebrew.**

```bash
brew tap drumst0ck/ferrocast
brew install drumst0ck/ferrocast/ferrocast  # builds on your Mac (needs Rust, Homebrew installs it)
ln -sfn "$(brew --prefix)/opt/ferrocast/Ferrocast.app" /Applications/Ferrocast.app
open /Applications/Ferrocast.app            # grant Accessibility when asked
brew upgrade ferrocast                      # to update
```

**Why a formula and not a cask.** Homebrew's official cask requires signed, notarized apps (a paid Apple Developer account). Building from source on your own Mac means the app carries no quarantine flag and Gatekeeper does not step in. It needs no paid account and bypasses no protection. The first install takes a few minutes because it compiles, and the signature is ad-hoc, for local use.

Run `brew tap` first: Homebrew refuses to load formulae from a tap you have not added. The formula lives in [drumst0ck/homebrew-ferrocast](https://github.com/drumst0ck/homebrew-ferrocast) and follows each stable release automatically. The DMG/zip runs on Apple Silicon and Intel Macs (one universal download; Intel is not tested on real hardware). Homebrew builds from source for your Mac's own architecture. More in the [install guide](https://ferrocast.app/docs/getting-started/install/).

## What it does

- **Search** apps, commands and files with frecency, aliases, favorites and a hotkey per command.
- **Calculate** in the search box: math, percentages, units, currencies (ECB rates) and time zones.
- **[Clipboard history](https://ferrocast.app/clipboard-manager-mac/)** for text, files and images; password-manager entries are skipped.
- **[Snippets](https://ferrocast.app/text-expander-mac/)** with placeholders and auto-expansion, and **quicklinks** with arguments.
- **Script Commands** compatible with Raycast metadata (full, compact, silent, inline).
- **[Window management](https://ferrocast.app/mac-window-management/)** with about 40 layouts, plus Kill Process, timers, notes, emoji and Quick Look.
- **Notes**: floating Markdown notes with images (paste, drag or Insert Image…; PNG, JPEG, GIF, HEIC and WebP up to 20 MB), a `/` menu, pinning, export, `ferrocast://` links, AI commands and dictation. Obsidian vault notes are not edited in that window.
- **[Launcher widgets](https://ferrocast.app/docs/launcher/widgets/)**: resize cards by dragging their left or right edge (snapping to 3, 4, 6, 8, 9 or 12 units, up to four cards), including built-in GitHub Pull Requests, GitHub Notifications and GitHub Repositories (token in the macOS Keychain or `gh auth token`) and Raycast-compatible custom widgets. Every widget opens its own configuration screen with searchable stock/crypto and city pickers, width controls and GitHub, calendar or extension options. Install widgets from the [widget repository](https://ferrocast.app/widgets/) through `ferrocast://widgets/install?url=` or add your own extension.
- **Interface languages**: English, Spanish, German, French, Brazilian Portuguese, Japanese and Simplified Chinese. Follows the macOS language order, or Settings → General → Language. Kept on each Mac, not synced. Untranslated text falls back to English. Names you type and Raycast extension UI are never translated.
- **[Ask AI](https://ferrocast.app/local-ai-launcher/)** with Ollama, any OpenAI-compatible server, the Anthropic API, OpenCode Go, DeepSeek, Claude Code, or Sign in with ChatGPT.

## File tools

- Drag a file, then tap <kbd>⇧</kbd> for conversions, <kbd>⌘</kbd> for tools or <kbd>⌃</kbd> for actions.
- **275 conversions** across 46 input formats (images, audio, video, documents, spreadsheets, PDF, slides, subtitles, archives).
- **26 file tools**: compress, crop, trim, split, merge, redact, annotate, edit metadata, organize PDF pages and more.
- **7 file actions**: AirDrop, shelf, copy, move, copy path, Terminal and Zip.
- **Translate wheel**: drag selected text, tap <kbd>⌘</kbd>, and drop on a language. The translation replaces the selection in place where the app allows it and opens in a window otherwise. It runs through your Ask AI provider (Ollama stays local; ChatGPT and Claude subscriptions work too).
- Local only. macOS tools come first; ffmpeg, LibreOffice, cwebp, unrar and Ghostscript are optional. Results go next to the original and never overwrite it.

Browse every pair at <https://ferrocast.app/files/> · [Free file converter for Mac](https://ferrocast.app/free-file-converter-mac/) · [Remove metadata](https://ferrocast.app/remove-metadata-mac/) · [Blur part of a video](https://ferrocast.app/blur-video-mac/)

## Screenshots

<p align="center">
  <img src="web/public/img/search.jpg" alt="Search" width="31%">
  <img src="web/public/img/clipboard.jpg" alt="Clipboard history" width="31%">
  <img src="web/public/img/ai.jpg" alt="Ask AI" width="31%">
</p>
<p align="center">
  <img src="web/public/img/record-editor.jpg" alt="Screen recording editor" width="48%">
  <img src="web/public/img/notes.jpg" alt="Floating notes" width="48%">
</p>

## Raycast and Alfred

Ferrocast is **independent** and not affiliated with [Raycast](https://www.raycast.com/) or [Alfred](https://www.alfredapp.com/). This table only states what this repository documents.

| Topic | Ferrocast | Notes for people coming from other launchers |
| --- | --- | --- |
| **Price & source** | MIT, open source, no account | See each product’s own site for pricing and licence |
| **Script Commands** | Raycast-compatible metadata (full, compact, silent, inline) | Existing Script Commands run as they are ([migration guide](https://ferrocast.app/docs/getting-started/migrating-from-raycast/)) |
| **Snippets** | Import from a Raycast JSON export | Quicklinks are recreated by hand |
| **File conversion & tools** | 275 local conversion pairs and 26 file tools built in | Not documented in this repo for Raycast or Alfred |
| **Extensions, widgets & sync** | Independent and not affiliated with Raycast; it never contacts Raycast's Store. A small first-party [widget repository](https://ferrocast.app/widgets/) ships installable Raycast-compatible widgets, and extensions you already installed with Raycast can run (partial, off by default, Node.js 22+), including Raycast Widget API widgets. Opt-in iCloud Drive sync, off by default | Not supported yet: menu bar commands, OAuth sign-in, AI extension features, file picker, link accessory. Widget support is partial: no forms, date picker, navigation or interactive OAuth. Also not included: Search Menu Bar Items and AI context from selection or screen ([migration guide](https://ferrocast.app/docs/getting-started/migrating-from-raycast/), [extensions](https://ferrocast.app/docs/launcher/raycast-extensions/), [widgets](https://ferrocast.app/docs/launcher/widgets/), [sync](https://ferrocast.app/docs/launcher/sync/)) |

More: [Ferrocast vs Raycast](https://ferrocast.app/ferrocast-vs-raycast/) · [Raycast alternative](https://ferrocast.app/raycast-alternative/) · [Alfred alternative](https://ferrocast.app/alfred-alternative/) · [Script Commands](https://ferrocast.app/raycast-script-commands/)

## What's still missing

- **A full extension store.** Ferrocast is independent and does not contact Raycast’s Store. Its widget repository is a small first-party catalog curated through pull requests to this repository, not a full Raycast store.
- **Full Raycast extension and widget support.** In a test, 34 of 40 view commands from 20 popular extensions worked. Menu bar commands, OAuth sign-in, AI features, the file picker and the link accessory are not supported yet. Widgets support the Raycast Widget API templates and common actions, but not `Action.Push`, forms, the date picker, navigation or interactive OAuth.
- **Search Menu Bar Items** and **AI context** from selection or screen.

## Ask AI and privacy

Out of the box Ask AI talks to Ollama on your own Mac. You can point it at LM Studio, OpenAI, the Anthropic API, OpenCode Go or DeepSeek (each key goes to its own Keychain item), or use Claude Code with your Claude plan. Sign in with ChatGPT uses the same flow as OpenAI's Codex CLI; OpenAI has not blessed third-party use of it, so the API with a key is the by-the-book route.

Data lives in `~/Library/Application Support/Ferrocast` as plain, unencrypted JSON (`FERROCAST_DATA_DIR` changes the path). With Sync with iCloud on (Settings → Advanced, off by default), settings, snippets, quicklinks, notes, clipboard history, Ask AI chats, custom themes, widget selection and widget widths are also copied to iCloud Drive. Keychain API keys and the GitHub token stay on each Mac; installed widget extension code, extension preferences and the widget card cache stay local, and GitHub widgets contact `api.github.com` using the Keychain token or `gh auth token`.

## Build from source

```bash
scripts/bundle.sh          # builds dist/Ferrocast.app (ad-hoc signed, local use only)
scripts/dmg.sh             # dist/Ferrocast-<version>.dmg
open dist/Ferrocast.app    # default hotkey: ⌥ Space
cargo test --workspace
```

Rust 1.95 is pinned in `rust-toolchain.toml` (egui 0.36 requires it). The DMG is not notarized: on another Mac macOS asks for **Open Anyway** once (see Install); Homebrew avoids that prompt because it builds on the Mac that runs it. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Website

The site in `web/` ships as a Docker image (see `web/Dockerfile`). The Content-Security-Policy is enforced (inline scripts allowed by hashes computed at server start) and violations are still reported to `/api/csp-report/`. `GET /api/csp-report/summary/` returns 404 unless **`CSP_REPORT_SUMMARY_TOKEN`** is set and the request sends `Authorization: Bearer <token>` or `?token=<token>` (`Cache-Control: no-store`, `X-Robots-Tag: noindex`); with the variable unset or empty nobody can read it. `POST /api/csp-report/` stays open so browsers can submit reports, but only reports for `ferrocast.app` pages are stored, and the per-IP rate limit uses the address the single front proxy appends to `X-Forwarded-For`.

## Documentation

[ferrocast.app/docs](https://ferrocast.app/docs/) · [Changelog](https://ferrocast.app/changelog/) ([RSS](https://ferrocast.app/changelog/rss.xml)) · [Feature research](docs/RESEARCH.md)

## License

MIT, see [LICENSE](LICENSE).
