# Nostuva roadmap

What Nostuva does in its first release, what is planned next and what is still only being explored. Nothing under "Planned next" or "Longer-term explorations" is in the app yet, and none of it has a date. Plans change; this file and <https://nostuva.com/roadmap> are updated when they do.

## Available today (first release)

A short summary; [README.md](README.md) describes each part.

- **One local library.** Notes and to-dos, photos, video, PDFs and other files, links, voice recordings and counters in one SQLite file on your device. Free, no account, no ads. Source-available under `FSL-1.1-ALv2`, not open source as the OSI defines it.
- **Block editor and to-dos** with `/` blocks, `#` tags, `@` dates, tables, columns, a spoiler veil, repeating to-dos and reminders.
- **PDF viewer with an annotation layer** that never changes the original file, and export of the original or an annotated copy.
- **Voice recordings** from the microphone on desktop and Android.
- **Saving from the web:** page details for offline reading everywhere, direct file links saved as real files, and page screenshots on macOS and Linux.
- **Search by text and by meaning**, with text read from images and automatic tags, all on the device. There is no local language model for chat or writing.
- **Optional Cloud AI** with your own OpenRouter key and model, one switch per kind of memory, off by default.
- **Spaces:** manual, automatic (a saved search) and sealed with their own password.
- **Living painted counters:** countdowns, days-since counters and streaks.
- **Direct sync between your own devices** over iroh, with explicit conflict choices and a relay you can host yourself.
- **Data safety:** 30-day Trash, whole-library export and restore, photo location and metadata controls.

Platforms: macOS (Apple silicon), Linux (x86-64), Windows (x64, installer not yet code-signed) and Android (arm64).

## Planned next

Planned, not yet built. Grouped by theme, not in release order.

### iPhone and native mobile capture

- **iPhone app:** a TestFlight beta is the first step after launch, followed by iPhone capture entry points.
- **A shared Rust core** (`nokozu-core`), extracted from the app's backend, to power native mobile integrations that run outside the app's window.
- **Android capture without opening the app:** share target, Quick Settings tile and home-screen widgets.

### Web archiving you own

- **An in-app browser for saving pages** (macOS, Linux, Android): dismiss cookie banners, sign in where you need to, then save a faithful, interactive copy of the page as a WACZ web archive, along with a reader copy and full-length screenshots. On desktop the browser engine is downloaded only when you first use it.
- **A browser extension** that saves into the same archive format.

### Spaces as mind maps

- **Switch a Space between its card view and a mind map.** Move, resize and connect memories on a canvas, add text nodes, and label the connections ("inspired by", "part of"). Works with a mouse and with touch.

### Voice and audio

- **On-device transcription** of voice recordings, feeding search, with translation and turning a transcript into to-dos to follow.
- **Recording device audio** on every platform, and recording with the screen off on Android.

### Local access for your own AI tools

- **A local API and MCP server** so AI tools and agents you run yourself can search, read or write chosen Spaces. Access is granted per Space, can be read-only, and never includes a locked Space.

### Deeper media, documents and tasks

- **PDFs:** search inside a PDF, and merge, split, reorder and compress.
- **To-dos:** one view of every open to-do across the library, and completion streaks.
- **Sealed veil:** encrypt a passage inside a note behind its own password.
- **Video:** a player of Nostuva's own with picture-in-picture, zoom and background playback.
- **More on-device analysis:** for videos, PDFs and notes, shown in their details; a model picker that checks your hardware; analysis that keeps running in the background.
- **Counter scenes** that follow the real time of day and the seasons.
- **Imports:** find duplicates, and optionally delete the source after a successful import.
- **Interface size:** one setting to scale the whole interface.
- **Export v2:** an export archive that keeps locked Spaces hidden, names included.
- **Spanish** for Mexico and Latin America.

### Sharing

- **Encrypted sharing:** send a memory or a whole Space to someone as an end-to-end encrypted copy, protected by a passphrase you give them. It is a snapshot: later edits are not sent, and a copy that has been opened cannot be taken back.

### Sync and optional hosted services

- **Selective sync:** per-device storage rules, so a phone can leave heavy media out and fetch it on demand.
- **Optional hosted services:** an end-to-end-encrypted hosted backup, a hosted relay for syncing across networks, and an optional managed AI service.
- **The local app stays free, with no ads.** Hosted services are optional additions; no price has been set.

## Longer-term explorations

Ideas being explored, not scheduled. Some may never ship.

- **Handwritten notes** on a large canvas, as a new kind of memory.
- **A voice agent** that acts on what you say while you record.
- **Android quick capture** from the power button or as the default assistant.
- **A local-first web version** of the app, running in the browser with WebAssembly.
- **Live scenes you make yourself**, and alternative looks for the app.
- **Fonts you install yourself**, possibly as a kind of memory.
- **Live private Spaces shared with other people:** first read-only, with a way to stop future updates, later editable together.
