# Nostuva

Nostuva is a local-first personal memory and archive system, not another note-taking app. Notes and to-dos, photos, video, PDFs and other files, saved web pages, voice recordings and living painted counters all live in one SQLite library on your device. You find things by searching, by text and by meaning. Spaces can be sealed with their own password so they show nowhere until you unlock them. Your devices sync directly with each other over iroh. PDFs get an annotation layer that never touches the original file. There is no account, no ads and no cloud service that your library depends on. It is built with Tauri 2, SvelteKit and Rust.

Nostuva is **source-available** under the [Functional Source License, Version 1.1, ALv2 Future License](LICENSE) (`FSL-1.1-ALv2`). You may use, change and redistribute it for any purpose except a competing commercial product or service. Each release becomes available under the Apache License 2.0 two years after it is published. It is not open source as the OSI defines it. The Nostuva name, the lotus mark and the painted scenes are not covered by either licence; see [NOTICE](NOTICE).

- Website and downloads: <https://nostuva.com>
- Source: <https://github.com/Nostuva/Nostuva>
- Roadmap: <https://nostuva.com/roadmap> (also in [ROADMAP.md](ROADMAP.md))

## What it does

Everything below is in the first release unless it says otherwise. The [roadmap](https://nostuva.com/roadmap) lists what comes later.

### One library you own

- **Everything is a Memory.** Notes and to-do lists, photos, video, PDFs and other files, links, voice recordings and counters are stored in a single SQLite file. Attachments are content-addressed files next to it.
- **Every memory has the date it is about.** It comes from a photo's Exif data or a video's header, or you set it by hand. The library is ordered by that date.
- **No account, no ads, free.** Every network feature is optional: fetching link details, sync between your own devices, model downloads, the desktop updater, opt-in crash reports and opt-in Cloud AI.
- **Formats the system can't show are still readable.** HEIC, HEIF, AVIF and TIFF photos get a display copy at import; the original is kept as it was. On Linux this needs the system `libheif`.

### Notes and to-dos

- **A block editor** built on Tiptap 3. `/` inserts blocks (headings, lists, task lists, code, quotes, dividers, tables, images, files and up to ten columns), `#` adds a tag and `@` adds a date. Text can be hidden behind a spoiler veil. One adaptive toolbar follows what you are editing. Font, size and spacing can be set for each note or for all of them, and the page header can be hidden for distraction-free writing.
- **To-dos** are notes with task items. They can repeat on a schedule, be cancelled with a written reason and carry reminders. On Android a reminder arrives while the app is closed; desktop catches up at the next launch.

### PDFs

- **A viewer with its own annotation layer.** Add text, highlights, freehand drawing and shapes, with undo and redo. Annotations are saved in a separate layer, so the PDF you imported never changes. Switch between the Original and Annotated views.
- **Export either one.** Export the original byte for byte, or a separate annotated copy.

### Voice recordings

- Record from the microphone with a live waveform, pause and resume, and play recordings back in the app. Available on desktop and Android.

### Saving from the web

- **Every platform** saves the URL and fetches the page's public details (title, description, main image and readable text) so the page can still be read offline.
- **Direct file links.** A link that points straight at an image, PDF, audio or video file (up to 500 MiB) downloads that file into the library as a memory of that type and keeps the address it came from.
- **Screenshots on macOS and Linux.** These platforms also take a phone-sized and a desktop-sized screenshot of the page's first screen and read their text on the device. Windows and Android save page details only in the first release, and show screenshots that arrive from your other devices.

### Search and on-device AI

- **Search is how you get around.** One query language made of blocks: `#tag`, `@date`, `type:`, `has:`, quoted phrases and negation, with commas between blocks. `Cmd/Ctrl+K` opens search anywhere, and `>` runs commands. There are no folders; tags and Spaces organise memories.
- **By text and by meaning.** Plain words rank by text (SQLite FTS5) and by meaning (EmbeddingGemma 2, one 512-dimension space for text and images), so a search for "beach" finds the photo even if nothing in it says "beach".
- **Text in images.** PP-OCRv6 reads text in images on Android, Linux and Windows; Apple Vision does it on macOS and iOS. That text is searchable.
- **Automatic tags** for photos and saved pages, from a built-in vocabulary.
- **Models are downloaded only when you ask**, Wi-Fi only if you choose, and run on the device. Nothing in the library leaves the device for them. There is no local language model for chat or writing.

### Optional Cloud AI, with your own key

Off by default. If you add your own [OpenRouter](https://openrouter.ai) API key, Settings → Analysis → Cloud AI can describe and tag memories with any OpenRouter model you pick, free or paid:

- **One switch per kind:** Photos, Notes and links, PDFs, Voice, and Video (six still frames, never the video file or its sound). Each kind can use the main model or its own.
- **Each switch says exactly what is sent.** Only tags and a short description come back; no transcript is kept.
- **Providers that may keep your data are refused** (`provider.data_collection: "deny"`) unless you turn on "Allow providers that may keep data".
- **Your existing library:** once a kind is on, the app can offer to analyse memories saved before, with a cost estimate from the models' listed prices. You can stop it at any time.

### Spaces

- **Manual Spaces** collect the memories you choose, each with its own name, icon, cover and backdrop. A Space can keep its memories off the main dashboard.
- **Automatic Spaces.** Run any search and choose **Save as space**. New memories that match join automatically, and memories you add or remove by hand stay as you left them.
- **Sealed Spaces.** A Space can be sealed with its own password. Its name, tags, memories and files are encrypted (Argon2id and HKDF-SHA256 derive the key, AES-256-GCM seals the content) and removed from the plain library tables, so the Space appears nowhere in the app: not on the dashboard, not in search, not in tag lists. Type `**` followed by its password into search to open it. While it is open it exists only in memory, with its own private search, and it locks again when you leave the window. Sync carries it as opaque sealed objects.

### Living counters

Counting time is the signature of Nostuva. A counter's page is a living painted scene, not a number in a list.

- **Countdowns** play in *the room*: a rainy dusk seen from a tatami room, with a cat on the veranda. Someone arrives once when the count reaches zero, and an after-scene follows. A countdown can keep counting as days since its date.
- **Days-since counters** play in *the stone garden*: a carved stone by a pond. Marks accumulate and stay, pebbles mark the months, and ducks visit now and then.
- **Manual counters** (streaks) are tapped by hand. Each day can carry a note, a calendar shows the history, and a lotus pond grows with each day's taps.

### Sync between your own devices

- **Direct, device to device.** Devices find each other on the local network (mDNS) and sync directly with [iroh](https://iroh.computer). Sync starts only after a password-protected backup has been made and verified.
- **No silent overwrites.** Changes are ordered by version vectors, not clocks. When two devices change the same memory, you choose Keep mine, Keep theirs or Keep both.
- **A relay you host yourself** can reconnect devices that have already met across networks. Its container is in [`relay/`](relay/); the [relay guide](https://nostuva.com/relay) explains how to run it. First contact across networks and sharing between people are not built.

### Your data stays yours

- **Trash** keeps deleted memories for 30 days.
- **Whole-library export and restore.** When the library holds sealed Spaces, restoring asks for the password.
- **Photo location and metadata.** When an imported photo has a location, you choose to keep or remove it (or set a default). Details → Remove metadata strips a stored photo or video later.
- **Opt-in diagnostics.** Crash reports are sent only if you turn them on; Save diagnostics writes logs to a file you can review first.

### Platforms at the first release

| Platform | Package |
|---|---|
| macOS | Apple silicon, Developer ID signed and notarized |
| Linux | x86-64 AppImage and `.deb`, Ubuntu 24.04 / glibc 2.39 or newer |
| Windows | x64 installer, not code-signed, no self-update |
| Android | arm64 APK, signed, direct download |

An iPhone beta on TestFlight is the first thing planned after launch. iOS builds run in development today, but are not part of the first release.

## Where it's going

The first release is the base. Planned next, in no promised order and with no dates:

- **iPhone:** a TestFlight beta first, then iPhone capture entry points.
- **Web archiving you own:** an in-app browser for signing in and dismissing cookie banners, saving faithful interactive copies of pages as WACZ archives, reader copies and full-length screenshots, plus an optional browser extension.
- **Spaces as mind maps:** move, resize and connect memories on a canvas, with text nodes and labelled connections, on desktop and touch.
- **Voice and audio:** on-device transcription that feeds search, recording device audio, and screen-off recording on Android.
- **Local access for your own AI tools:** a permissioned local API / MCP server, scoped per Space, that never sees a locked Space.
- **A shared Rust core and native mobile capture:** an Android share target, Quick Settings tile and home-screen widgets.
- **Encrypted sharing:** send a memory or a whole Space as an end-to-end encrypted copy, protected by a passphrase you give the recipient. It is a snapshot: later edits are not sent, and an opened copy cannot be taken back.
- **Selective sync and optional hosted services:** per-device storage rules, and an optional end-to-end-encrypted hosted backup and relay. The local app stays free, with no ads.

See [ROADMAP.md](ROADMAP.md) or <https://nostuva.com/roadmap> for the full list, including longer-term explorations.

## Building from source

### Prerequisites

- [Bun](https://bun.sh) (the repo uses Bun only, not npm or pnpm)
- Rust stable through [rustup](https://rustup.rs)
- The [Tauri 2 system prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS: Xcode Command Line Tools on macOS; WebKitGTK 4.1 and its build packages on Linux; Microsoft C++ Build Tools and WebView2 on Windows
- Linux, optional: the system `libheif` to display HEIC and HEIF photos (loaded at run time)
- Android and iOS builds need the Android SDK and NDK, or Xcode, as the Tauri prerequisites describe; see [docs/agents/run-and-debug.md](docs/agents/run-and-debug.md)

### Run

```bash
bun install
bun tauri dev           # desktop app in development mode
```

The development app uses its own identifier (`com.nostuva.app.dev`), data directory and keychain service, and has the updater turned off, so it never touches a release library. Development builds skip background analysis; set `NOSTUVA_DEV_ANALYSIS=1` to turn it on.

`bun run dev` serves the frontend alone at `http://localhost:1420`. Without the Tauri runtime every database and command call fails, so it is useful for layout work only.

### Check and test

```bash
bun run check                  # svelte-check
bun run lint                   # Prettier and module path checks
(cd src-tauri && cargo test)   # Rust tests
```

A desktop release package is built with `bun run tauri build`. Official Linux packages go through `scripts/linux-build.sh`, which also builds the bundled FFmpeg and GStreamer components.

## How it is organised

- `src/`: the SvelteKit single-page frontend (Svelte 5 runes, Tailwind CSS 4, Tiptap 3)
- `src-tauri/`: the Rust backend, which owns the database, sync, vaults, media and models
- `src-tauri/migrations/001_schema.sql`: the database schema
- `relay/`: the container for a self-hosted sync relay
- `scripts/`: the lint, the Linux package build and a small CDP helper for driving the Android WebView
- `docs/agents/`: guides to the code, for people and coding agents
- `docs/plans/`: the sync schema and protocol, and plans

The frontend calls Rust through `invoke()` wrappers in `src/lib/commands/`; every command is registered in `src-tauri/src/lib.rs`.

Start with [docs/agents/architecture.md](docs/agents/architecture.md) for how the frontend, backend and database fit together, and [docs/agents/flows.md](docs/agents/flows.md) for end-to-end flows. [AGENTS.md](AGENTS.md) holds the rules the codebase follows and a map of the guides. [PRODUCT.md](PRODUCT.md) describes what the app is for and [DESIGN.md](DESIGN.md) how it looks and moves.

## Reporting bugs

- Anyone: email [contact@nostuva.com](mailto:contact@nostuva.com).
- Developers: open an issue on [GitHub](https://github.com/Nostuva/Nostuva/issues).

Settings → About → Save diagnostics writes a zip of recent logs that you can attach. Review it first: crash dumps can contain private data.

## Contributing

This repository is published as one snapshot per release. See [CONTRIBUTING.md](CONTRIBUTING.md) for how contributions are taken. Code contributions need a signed contributor licence agreement before they can be applied.
