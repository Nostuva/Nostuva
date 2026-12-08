<a href="https://www.youtube.com/watch?v=LAUNCH_VIDEO_ID"><img src="docs/readme/hero.webp" width="100%" alt="Nostuva. A countdown reaches zero in a painted room at dusk; someone comes home and the cat walks up to her. Opens the 1:35 film on YouTube."></a>

<p align="center">
  Notes, photos, PDFs, voice, saved pages and counters, in one library <b>on your device</b>.<br>
  No account, no ads, and no cloud your library depends on.
</p>

<p align="center">
  <a href="https://nostuva.com"><img src="docs/readme/download.png" height="54" alt="Free download from nostuva.com"></a>
  &nbsp;
  <a href="https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22com.nostuva.app%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2FNostuva%2FNostuva%22%2C%22author%22%3A%22Nostuva%22%2C%22name%22%3A%22Nostuva%22%7D"><img src="docs/readme/obtainium.png" height="54" alt="Get it on Obtainium"></a>
</p>

<p align="center"><sub>macOS (Apple silicon) · Windows · Linux · Android&nbsp;&nbsp;·&nbsp;&nbsp;iPhone: TestFlight beta soon</sub></p>

<br>

<h3 align="center">Write it the way it comes out.</h3>

<p align="center">Lists, to-dos, tables, photos and loud text. Make one line huge, put a veil over another, drag things around, cancel a plan and say why.</p>

<p align="center">
  <img src="docs/readme/editor/veil.webp" width="400" alt="A note called “marco's birthday!!”. The line under “the actual plan:” is hidden behind a moving veil; one click reveals it: “karaoke room for three hours and I'm opening with Total Eclipse of the Heart. the whole thing. key change and all”.">
  <img src="docs/readme/editor/tasks.webp" width="400" alt="A to-do list called “saturday (realistic version)”. “fix the bike tire” is ticked off. “7am run” is cancelled from its menu with the reason “it's raining. probably”, which stays under it.">
</p>
<p align="center"><sub>Veil a secret &nbsp;·&nbsp; Cancel a to-do and say why</sub></p>

<p align="center">
  <img src="docs/readme/editor/reorder.webp" width="400" alt="A numbered list called “sandwiches, ranked. final. no appeals”. “cold pizza folded in half” is dragged by its grip from fifth to first, then “mom's tuna one, too much mayo” is moved down with the bar's Move down button.">
  <img src="docs/readme/editor/scream.webp" width="400" alt="A note called “tuesday”. The line “I GOT THE JOB” is selected, its size scrubbed from 20 to 48 px, coloured orange in the custom colour picker, and “!!!” is typed after it.">
</p>
<p align="center"><sub>Drag it, or move it from the bar &nbsp;·&nbsp; Change size by dragging and use any colour you like</sub></p>

<p align="center">
  <img src="docs/readme/editor/table.webp" width="400" alt="A flat-hunting note with a table of flats too wide for the window. Its position bar is dragged and the table scrolls sideways while the “where” column stays in view; the bar’s second row adds a row, and Tab walks through its cells as “the one Sofía found”, “$6,900” and “she says it has character” are typed.">
  <img src="docs/readme/editor/photo.webp" width="400" alt="A note called “cat shelves” with two small photos. The photo of a cat sitting on a new wall shelf is pulled by its corner to the full width of the page.">
</p>
<p align="center"><sub>Wide tables scroll sideways (the first column can stay put) &nbsp;·&nbsp; Resize a photo from its corner</sub></p>

<p align="center">
  <img src="docs/readme/editor/spelling.webp" width="400" alt="A note called “3:12am”. “I definately locked the door. I heard it click” is typed; “definately” gets a red underline, a right-click opens the app's menu with five suggestions, and “definitely” replaces it.">
  <img src="docs/readme/editor/paging.webp" width="400" alt="A note is opened from the library, then the right arrow key slides through the next memories: a photo of morning glories, a one-line note about octopus hearts, a photo of two night lights, and a note about the downstairs neighbour.">
</p>
<p align="center"><sub>Spelling fixes in the app's own right-click menu (macOS, Linux) &nbsp;·&nbsp; Move between memories with the arrow keys or a swipe</sub></p>

<br><br>

<h3 align="center">Annotate documents however you want.</h3>

<p align="center">Highlight a line, underline it, write in the margin, add shapes or arrows anywhere. The marks sit on their own layer and the document can be exported with or without them.</p>

<img src="docs/readme/read.webp" width="100%" alt="A page of Walden open in Nostuva. A sentence is highlighted in yellow, “Simplicity, simplicity, simplicity!” is underlined in pink, and “read this every January” is written beside a line. The eye button hides the marks to show the untouched original, then brings them back.">

<br><br>

<h3 align="center">Count what matters.</h3>

<p align="center">See your current streak, your best run and every day you kept it going. Every five taps open a lotus on the pond, and lotuses gather into bigger ones. Leave a note for the day and find older ones in the calendar.</p>

<img src="docs/readme/count.webp" width="100%" alt="A counter called “push-ups” in Nostuva: 315 times over eight weeks with some days skipped, 21 of them today, shown as four gold lotuses on the dark pond. Four taps make it 25 and the lotuses gather into one red-orange ember. “Add note” opens a field and “25 before breakfast. Arms are jelly” is saved under today. The calendar opens beside the page: 4 December shows 20 taps and the note “20 in a row without stopping!”, and 7 December shows 15 taps and “last ten on my knees, still counts”.">

<br><br>

<p align="center"><sub>You can also search the whole library by what you remember, including text in photos. And there are Spaces sealed with their own password, painted countdowns and days-since scenes, voice recordings, saved web pages and sync between your devices.</sub></p>

<details>
<summary><b>Everything in the first release</b></summary>
<br>

#### One library you own

- **Everything is a Memory.** Notes, to-do lists, photos, videos, PDFs and other files, links, voice recordings and counters all live in one SQLite file, with attachments stored beside it as content-addressed files.
- **Every memory carries the date it's about**, taken from a photo's Exif data or a video's header, or set by hand. The library is sorted by that date.
- **Free, with no account and no ads.** Every network feature is optional: link details, sync between your own devices, model downloads, the desktop updater, crash reports and Cloud AI. The last two stay off until you turn them on.
- **Photos open even when the system can't show their format.** HEIC, HEIF, AVIF and TIFF photos get a display copy at import, and the original stays untouched. On Linux, HEIC and HEIF need the system `libheif`.

#### Notes and to-dos

- **A block editor** built on Tiptap 3. Type `/` to insert a block (headings, lists, task lists, code, quotes, dividers, tables, images, files, or up to ten columns), `#` to add a tag and `@` to add a date. Hide text behind a veil until it's clicked. One toolbar adapts to whatever you're editing. Set the font, size and spacing for one note or for all of them, and hide the page header to write without distractions.
- **To-dos** are notes with task items. A task can repeat on a schedule, carry a reminder, or be cancelled with a note saying why. On Android, reminders arrive even when the app is closed; on desktop, reminders missed while the app was closed show at the next launch.

#### PDFs

- **Annotations on their own layer.** Add text, highlights, freehand drawing and shapes (squares, circles, arrows and lines), with undo and redo. The marks are saved separately, so the PDF you imported never changes, and you can switch between the Original and Annotated views.
- **Export either version:** the original, byte for byte, or an annotated copy.

#### Voice recordings

- Record from the microphone with a live waveform, pause and resume, and play recordings back in the app, on desktop and Android.

#### Saving from the web

- **On every platform**, a saved link keeps its address and fetches the page's public details (title, description, main image and readable text), so you can still read it offline.
- **Direct file links.** A link straight to an image, PDF, audio or video file (up to 500 MiB) downloads the file into the library as that kind of memory and remembers where it came from.
- **Screenshots on macOS and Linux.** These two also take a phone-sized and a desktop-sized screenshot of the top of the page and read the text in them on the device. In the first release, Windows and Android save page details only, but they show screenshots synced from your other devices.

#### Search and on-device AI

- **Search is how you get around.** A query is a list of blocks separated by commas: `#tag`, `@date`, `type:`, `has:`, quoted phrases and negation. `Cmd/Ctrl+K` opens search from anywhere, and starting with `>` runs a command. There are no folders: tags and Spaces organise everything.
- **By words and by meaning.** Results are ranked by matching text (SQLite FTS5) and by meaning (EmbeddingGemma 2, which puts text and images in one 512-dimension space), so searching "beach" finds a beach photo even if nothing in it says "beach".
- **Text in images is searchable.** PP-OCRv6 reads it on Android, Linux and Windows, and Apple Vision on macOS and iOS.
- **Automatic tags** for photos and saved pages, chosen from a built-in vocabulary.
- **Models download only when you ask** (over Wi-Fi only, if you choose) and run on the device, so nothing in the library leaves it for them. There is no local language model for chat or writing.

#### Optional Cloud AI, with your own key

Off by default. Add your own [OpenRouter](https://openrouter.ai) API key, and Settings → Analysis → Cloud AI can describe and tag memories with any OpenRouter model you choose, free or paid:

- **One switch per kind:** Photos, Notes and links, PDFs, Voice, and Video (it sends six still frames, never the video file or its sound). Each kind can use the main model or one of its own.
- **Each switch says exactly what is sent.** Only tags and a short description come back; no transcript is kept.
- **Providers that may keep your data are refused** (`provider.data_collection: "deny"`) unless you turn on "Allow providers that may keep data".
- **Your existing library:** once a kind is on, the app can offer to analyse what you saved before, with a cost estimate from the models' listed prices. You can stop it at any time.

#### Spaces

- **Manual Spaces** collect the memories you choose, each with its own name, icon, cover and backdrop. A Space can also keep its memories off the main dashboard.
- **Automatic Spaces.** Run any search and choose **Save as space**. New memories that match join automatically, and memories you add or remove by hand stay as you left them.
- **Sealed Spaces.** A Space can be sealed with its own password. Its name, tags, memories and files are encrypted (Argon2id and HKDF-SHA256 derive the key, AES-256-GCM seals the content) and removed from the plain library tables, so the Space appears nowhere in the app: not on the dashboard, not in search, not in tag lists. To open it, type `**` and its password into search. While open, it exists only in memory and has its own private search, and it locks again when you leave it. Sync carries it only as sealed objects it can't read.

#### Living counters

Counting time is Nostuva's signature: a counter's page is a living painted scene, not a number in a list.

- **Countdowns** play in *the room*: a rainy dusk seen from a tatami room, with a cat on the veranda. When the count reaches zero, someone arrives and an after-scene follows. A countdown can then go on counting the days since.
- **Days-since counters** play in *the stone garden*: a carved stone by a pond. Marks build up on the stone and stay, pebbles count the months, and ducks visit now and then.
- **Manual counters** (streaks) go up each time you tap. Each day can carry a note, and a calendar shows the history. A lotus pond fills with the day's taps: every five open a lotus, 25 gather into an ember and 100 into one crimson lotus.

#### Sync between your own devices

- **Direct, device to device.** Devices find each other on the local network (mDNS) and sync directly over [iroh](https://iroh.computer). Add a device with a code from one you already use: scan it on a phone or paste it. Before the first sync with a new device, the app keeps a safety copy of your library for 30 days, and afterwards the new device offers to merge memories that arrived twice.
- **No silent overwrites.** Changes are ordered by version vectors, not clocks. When two devices change the same memory, you choose Keep mine, Keep theirs or Keep both.
- **A relay you host yourself** lets devices that have already met on a local network reach each other from different networks. Its container is in [`relay/`](relay/), and the [relay guide](https://nostuva.com/relay) explains how to run it. Meeting for the first time across networks, and sharing between people, aren't built yet.

#### Your data stays yours

- **Trash** keeps deleted memories for 30 days.
- **Export and restore the whole library.** If it holds sealed Spaces, restoring asks for their passwords.
- **Photo location and metadata.** When an imported photo has a location, you choose whether to keep it, or set a default. Later, Details → Remove metadata strips the metadata from a stored photo or video.
- **Opt-in diagnostics.** Crash reports are sent only if you turn them on, and Save diagnostics writes logs to a file you can review before sharing it.

#### Platforms at the first release

| Platform | Package |
|---|---|
| macOS | Apple silicon, Developer ID signed and notarized |
| Linux | x86-64 AppImage and `.deb`, Ubuntu 24.04 / glibc 2.39 or newer |
| Windows | x64 installer, not code-signed, no self-update |
| Android | arm64 APK, signed, direct download |

iOS builds run in development today but aren't part of the first release. An iPhone beta on TestFlight is the first thing planned after launch.

#### Where it's going

Planned after the first release, in no particular order and with no dates:

- **iPhone:** a TestFlight beta first, then iPhone capture entry points.
- **Web archiving you own:** an in-app browser where you can sign in and dismiss cookie banners before saving; faithful, interactive copies of pages as WACZ archives; reader copies and full-length screenshots; and an optional browser extension.
- **Spaces as mind maps:** move, resize and connect memories on a canvas, with text nodes and labelled connections, on desktop and touch.
- **Voice and audio:** on-device transcription you can search, recording the device's own audio, and recording with the screen off on Android.
- **Local access for your own AI tools:** a local API and MCP server with permissions per Space, which never sees a locked Space.
- **A shared Rust core and native capture on mobile:** sharing to Nostuva from other Android apps, a Quick Settings tile and home-screen widgets.
- **Encrypted sharing:** send a memory or a whole Space as an end-to-end encrypted copy, protected by a passphrase you give the recipient. It is a snapshot: later edits are not sent, and an opened copy cannot be taken back.
- **Selective sync and optional hosted services:** storage rules for each device, and an optional hosted backup and relay, encrypted end to end. The local app stays free, with no ads.

See [ROADMAP.md](ROADMAP.md) or <https://nostuva.com/roadmap> for the full list, including longer-term explorations.

</details>

## Open source

Nostuva is **open source** under the [Mozilla Public License 2.0](LICENSE) (`MPL-2.0`). You may use, change, share and sell it. If you distribute a changed version, the files of this project you changed stay under MPL-2.0 and their source must be available; your own new files can use any licence. The name, the lotus and the painted scenes are not covered; see [NOTICE](NOTICE).

## Build it

You need [Bun](https://bun.sh), Rust stable through [rustup](https://rustup.rs) and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

```bash
bun install
bun tauri dev        # the desktop app, with its own dev library
bun run tauri build  # a release package
```

<details>
<summary><b>More on building, checks and the code</b></summary>
<br>

- Linux, optional: the system `libheif` displays HEIC and HEIF photos (loaded at run time). Official Linux packages go through `scripts/linux-build.sh`, which also builds the bundled FFmpeg and GStreamer components.
- Android and iOS need the Android SDK and NDK, or Xcode; see [docs/agents/run-and-debug.md](docs/agents/run-and-debug.md).
- The development app uses its own identifier (`com.nostuva.app.dev`), data directory and keychain service, with the updater off, so it never touches a release library. Development builds skip background analysis; set `NOSTUVA_DEV_ANALYSIS=1` to turn it on.
- `bun run dev` serves the frontend alone at `http://localhost:1420`, for layout work only: without Tauri every database and command call fails.
- Checks: `bun run check` (svelte-check), `bun run lint` (Prettier and module path checks), `(cd src-tauri && cargo test)`.

`src/` is the SvelteKit frontend (Svelte 5, Tailwind CSS 4, Tiptap 3). `src-tauri/` is the Rust backend, which owns the database, sync, sealed Spaces, media and models; the frontend calls it through `invoke()` wrappers in `src/lib/commands/`. `relay/` holds a self-hosted sync relay. Start with [architecture](docs/agents/architecture.md) and [flows](docs/agents/flows.md); [AGENTS.md](AGENTS.md) maps the guides, [PRODUCT.md](PRODUCT.md) says what the app is for and [DESIGN.md](DESIGN.md) how it looks.

</details>

## Bugs and contributions

Email [contact@nostuva.com](mailto:contact@nostuva.com) or open an [issue](https://github.com/Nostuva/Nostuva/issues). Settings → About → Save diagnostics writes a zip of recent logs you can attach; review it first, crash dumps can contain private data.

Pull requests are welcome, with no agreement to sign. [CONTRIBUTING.md](CONTRIBUTING.md) explains how changes are reviewed and released.

<p align="center"><br><img src="icons/lotus.svg" width="28" alt=""><br><sub><a href="https://nostuva.com">nostuva.com</a></sub></p>
