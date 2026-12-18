---
title: "Data and privacy"
description: "Where Ferrocast keeps its data, what is stored unencrypted, what lives in the Keychain, and what leaves your Mac: nothing unless you turn on iCloud sync."
sidebar:
  order: 1
---
Ferrocast keeps its data in JSON files in `~/Library/Application Support/Ferrocast`. The files are unencrypted and open in any editor. Set `FERROCAST_DATA_DIR` to use another folder (see [Environment variables](/docs/reference/environment-variables/)).

## What lives where

- **JSON files** in the data folder: settings, clipboard history, snippets, quicklinks, notes and the File Shelf list. Notes are in `notes.json`; a deleted note stays there for 30 days (Recently Deleted) before it is removed for good. `settings.json` also holds the launcher widget selection, order and per-widget widths.
- **Installed widget extensions and local caches**: widget packages installed from the [widget repository](/docs/launcher/widgets/) or added by hand live under `<data dir>/widgets/<extension>` (extensions installed with Raycast live in `~/.config/raycast/extensions`). Extension preferences are in `extensions/<extension>/preferences.json`; each extension widget's last complete card is cached in `extensions/widget-cards/<extension>/<widget>.json`. These files are local to each Mac.
- **Keychain**: AI keys (an Anthropic key, an OpenAI-compatible server key, an OpenCode Go key and a DeepSeek key, each in its own item), the GitHub personal access token (service `ferrocast-github`) and the ChatGPT sign-in session, which is refreshed automatically. When no GitHub token is stored, Ferrocast reads the token from `gh auth token` at request time; the token is never written to settings, sync or logs.
- **Log**: an error log in the data folder; open it with the **Reveal Log File** command.
- **Backups**: export leaves out the clipboard history, extension preferences and LocalStorage (they can hold API keys and passwords), the downloaded Node runtime and update downloads. Installed widget extension files and cached widget cards are ordinary data-folder files and are not excluded from a full backup.

## What leaves your Mac

- File conversions and file tools never upload anything; they run locally with macOS tools first and optional ffmpeg, LibreOffice, cwebp, Ghostscript and unrar when installed.
- The clipboard history stays on your Mac unless you turn on [Sync with iCloud](/docs/launcher/sync/) (off by default); then it is copied to your iCloud Drive to reach your other Macs. Entries copied from a password manager such as 1Password are never recorded, so they are never synced either.
- Currency rates come from frankfurter.dev (ECB data, cached 12 hours).
- Ask AI talks to Ollama on your own Mac by default. It only contacts the cloud if you point it at LM Studio, OpenAI, the Anthropic API, OpenCode Go, DeepSeek, Sign in with ChatGPT or Claude Code.
- Notes AI commands (Fix Spelling and Grammar, Summarize and the rest) send the selected text, or the whole note, to the provider set in Settings → AI. With Ollama it stays on your Mac.
- Notes dictation uses the microphone only while you are dictating. The audio goes to Apple's speech recognition, which runs on your Mac when the system supports it, and only while dictation is active.
- `ferrocast://notes/...` URLs (for example `ferrocast://notes/new`) only navigate: they open a note, create one or toggle the Notes window. `ferrocast://widgets/install?url=<https zip URL>` downloads a widget package over HTTPS from that URL, validates the archive and manifest, extracts it under `<data dir>/widgets/` and runs no JavaScript during install; a failed install leaves an existing installation untouched. See [Launcher widgets](/docs/launcher/widgets/).
- The three native GitHub widgets contact `api.github.com` over HTTPS when active or open in the detail sheet. The token from the Keychain or `gh auth token` is sent only to that host; results are cached in memory and are not written to disk.
- Raycast-compatible widget extensions run their extension's Node.js code on your Mac with the same permissions and risks as other extensions (see [Run Raycast extensions](/docs/launcher/raycast-extensions/)); what the extension sends over the network is up to its code. Widget selection, order and widths sync through settings when iCloud sync is on; extension switches, installed widget code, extension preferences and widget card caches stay local to each Mac and are not synced.
- Script Command arguments are passed on the command line and can be seen with `ps` while the script runs.

:::caution[Limits]
The JSON files are not encrypted. Deleted clipboard images are removed from disk, and failed saves are now reported.
:::

## Related

- [Launcher widgets](/docs/launcher/widgets/)
- [Clipboard history](/docs/launcher/clipboard/)
- [Ask AI](/docs/launcher/ask-ai/)
- [Notes](/docs/launcher/notes/)
- [Settings](/docs/launcher/settings/)
