# Product

## Platform

web

## Users

A single user. Private context: mornings, late nights, quiet moments between tasks. The job on any screen is either capturing something (a thought, a photo, a voice note, a date to count) or revisiting something (browsing, searching, watching time pass on a counter). Not managing a workflow; tending a personal archive.

There are no accounts, teams or sharing.

## Product Purpose

Nostuva is a local-first personal memory and archive system, not a note-taking app. Everything is a Memory: notes (including to-do lists), images, video, PDFs and other files, links, voice recordings and counters. One database, one user, no cloud dependency. Search is the primary navigation. Success is the user feeling this is the most personal digital object they own: not a productivity tool, not a second brain, but a worthy vessel for what matters.

## Positioning

- **Local by default, including the intelligence.** Image tagging, text reading (OCR) and meaning-based search run on the device. Network features include optional link fetching and capture, sync between the user's own devices, model downloads, the desktop updater, opt-in crash reports and opt-in Cloud AI analysis with the user's own OpenRouter key.
- **Save first, organize never.** Imported memories get a date. Searchable text and automatic tags depend on the memory type and available analysis. There are no folders.
- **Search is navigation.** One query language of blocks (`#tag`, `@date`, `type:`, `has:`, quoted phrases, negation); plain words rank by meaning as well as by text.
- **Time is the emotional subject.** Counters are the signature: a countdown or a days-since page is a living painted scene, not a number in a list.
- **A private room inside the library.** A Space can be sealed with its own password and appears nowhere until the password is typed into search.

A server-first product could not truthfully copy these without abandoning its model.

## Operating Context

- **Platform value is `web`.** One SvelteKit UI runs inside a Tauri 2 WebView on every OS and is meant to look and behave the same everywhere. It is not a native iOS or Android design language; Material and iOS guidelines do not apply to it. Phone and desktop differ by form factor only: a bottom dock under 640 px, a title-bar row above.
- **Release line:** releases are versioned by year and month (`2026.12.x`).
- **Target platforms:** Linux AppImage and .deb for Ubuntu 24.04 and newer (glibc 2.39, so not Ubuntu 22.04 or Debian 12), Apple Silicon Developer ID signed and notarized macOS, a Windows x64 installer (not code-signed, no self-update) and a signed arm64 Android APK for direct download. An iPhone beta on TestFlight comes later; iOS runs in development on the Simulator ([debug guide](docs/agents/run-and-debug.md#ios-simulator)).
- **Data:** a library uses the one consolidated schema. Restore requires the current schema version and migration checksum. See [Fresh-library recovery](docs/agents/run-and-debug.md#fresh-library-recovery) and [Export/import](docs/plans/export-import.md).
- **Website:** <https://nostuva.com>, with the downloads and the [roadmap](ROADMAP.md).

## Capabilities and Constraints

Capabilities below describe the current release.

**Capture and memory types**
- Built: notes, images, video, files, PDFs and other documents, links, voice recordings (microphone only, desktop and Android; not yet on iPhone), counters. A to-do list is a note with the `todo` tag and task items, not a separate type.
- Built: a memory has a date it is about (read from a photo's Exif or a video header, or set by hand); library order follows it.
- Built: ordinary links save the URL and can fetch page details for offline viewing. Linux and macOS can produce phone and desktop screenshots and analyze page text and captures on-device. Android and Windows produce details only and can display received capture pairs. See the [platform scope](docs/agents/links.md#platform-scope).
- Built: a link that serves an image, PDF, audio or video file (up to 500 MiB) is downloaded and becomes a memory of that type, keeping its source URL ([direct media links](docs/agents/links.md#direct-media-links)).
- Open: in-app browsing to sign in, prepare and capture a page is not released ([prepared browser contract](docs/plans/link-browser-contract.md)).
- Built: a PDF viewer with a separate editable annotation layer (Text, Pen, Highlight and Shapes: square, circle, arrow, line; each tool remembers its colour, thickness, opacity and fill across documents; a loupe follows the finger while drawing on touch), undo and redo, Original and Annotated views and export. Export preserves the original bytes and can produce a separate annotated copy. Page split, merge, compression and reordering are later work. Find in PDF is deferred.
- Built: images and PDFs zoom and pan. The import path makes display copies for image formats the platform WebView cannot decode directly (HEIC, HEIF, AVIF and TIFF; on Linux this needs the system `libheif`).

**Notes and to-dos**
- Built: Tiptap editor. `/` opens blocks (headings, lists, task list, code, quote, divider, table, image, file, columns), `#` opens tags, `@` opens dates (Today, Tomorrow, Yesterday, Date…). A Page and Note panel, per-note and global writing defaults, and the header Shown or Hidden by the writer's choice; Mod-ArrowUp hides header and bar together and brings them back.
- Built: text styles (bold, italic, underline, strike, inline code, superscript or subscript, alignment, highlight, clear formatting) and six bundled page fonts (Sans, Spectral, Mono, Fraunces, Bitter, Atkinson Hyperlegible). Text colour and highlight offer seven named presets and a custom picker (saturation square, hue bar, hex field) that warns when a colour is hard to read on the page.
- Built: one adaptive bar whose tools follow what is being edited (list, table, columns, image, code, link, selection). On a phone or a narrow window it has two rows and `^` opens the second; on desktop it is one scrollable row. Mod-Shift-T hides it. Its size control and the Page panel's size, line spacing, paragraph spacing and line width share one number field: type, use the arrow keys or drag sideways to scrub (distance above or below picks Sweep, Step or Fine; Shift ×10, Alt ÷10), with a live preview and Esc to restore.
- Built: blocks and list items move with the bar's Move up and Move down (one undo step each) or by dragging: a grip in the margin with a mouse, a grip on the caret's block on touch, and a 450 ms hold lifts an image or file. Blocks move into, out of and between columns; Esc cancels a drag.
- Built: wide tables scroll sideways inside the note instead of squeezing columns below 150 px, with faded edges and a position bar that can be dragged. Row and column grips insert and delete, set a header row and keep the first column in view; columns resize with the mouse or a touch grip. Columns: 2, 3 or 4 from `/`, up to ten, ratio presets or exact widths, Tab and Shift-Tab between them.
- Built: images and files sit in the note as blocks (from `/`, paste or drop): they resize from the corner, open in place to zoom and pan, and move into a column beside text; audio and video play in the note. Files dropped on an empty editor become separate memories instead.
- Built: code blocks with syntax highlighting and twelve languages. Pasting a URL over selected text makes a link. The count under the note cycles characters, words and hidden on a tap.
- Built: the spoiler "veil" (Mod-Shift-X) hides text behind moving decoy bars shaped like the words, bullets or cells beneath. Every veil closes again when the note opens; a click, tap or Enter reveals one for that visit only. Cards show veils closed, copying a veiled run gives "Hidden text", and veiled words stay searchable.
- Built: spell checking, switched in Settings → Writing → Spelling. Linux and macOS draw the app's own underlines and offer up to five suggestions, Add to dictionary and Ignore in the right-click menu (Add to dictionary is off inside protected Spaces; Linux also chooses the language). Windows, Android and iOS use the system checker.
- Built: an animated line drawing behind every note that keeps clear of the text; Settings → Display → Notes turns it off or sets its pace (Slow, Steady, Lively).
- Built: to-dos with reminders, recurring schedules (every N days, weeks, months or years, chosen weekdays, or a first-to-last weekday of the month) and cancellation with a comment. A task's box cycles open, done and cancelled; its ⋯ menu holds Repeat, Cancel with a reason, Select and Delete, and Select gives several tasks one schedule. A cancelled task keeps its reason beneath it, and a repeating task shows how often it was completed. On Android a reminder arrives while the app is closed; desktop shows missed reminders at the next launch.
- Later: a dashboard of every open to-do (`has:open-tasks` search exists today) and completion streaks for tasks.

**Counters**
- Built: three kinds. A **countdown** counts down to a date. A **days-since** counter counts up from a start day, either created that way or converted from a countdown. A **manual counter** (a streak) is tapped, keeps per-day notes and a calendar, and shows a lotus pond that grows with the day's taps. A manual counter never changes kind.
- Built: a countdown converts to days since once its date has passed (switch "At zero, keep counting", on by default), and shows "Counted down from … to …".
- Built: countdowns use the room and ordinary days-since counters use the stone garden. Scene on/off and motion settings apply; clock light and seasons remain later work.
- The scenes and their page:
  - **The room**: one scene for countdowns, a rainy dusk tatami room with a cat. It waits, a person arrives once at zero, then it rests; a black interlude follows the day after, then an "after" room with sparrows as shadows on paper screens.
  - **Counter page chrome**: one floating dock at the bottom of countdown and days-since pages (title, date line, Details, Pin, one optional note and the day line), with Back alone in the top bar.
  - **The stone garden**: ordinary days-since counters show a carved stone by a pond. Marks accumulate and stay, with pebbles for months and a stone for the first year. Ducks visit on scheduled stretches of days with short dims between changes. [Scene engine](docs/agents/scene.md#the-stone-garden-ordinary-days-since-counters).
  - **The day after a countdown reads 1**: a converted counter counts days after its date; ordinary days-since counters still count their start day as 1.

**Search and organization**
- Built: blocks as above, with words ranking by text and by meaning (EmbeddingGemma 2, 512-d); OCR text is searchable; Cmd or Ctrl K, `>` for commands. Tags are the user's or automatic; no folders.
- Built: inside a memory, Left and Right arrows (not while typing or in a slider) or a one-finger sideways swipe on touch move to the previous or next memory of the list it was opened from (library, search results or Space), with the next one sliding in as a live preview. Every memory type, protected Spaces included.
- Built: on desktop the app's own right-click menu replaces the WebView's (mouse only; also the Menu key or Shift+F10). Its items follow what is under the pointer: cut, copy and paste; spelling fixes; table rows and columns; images (copy, save as, replace, remove); links (open, copy address, edit, remove); files (open, show in folder, save a copy, remove); and Pin, Spaces, Info and Move to Trash on a memory page. Library cards have their own menu, which a 450 ms touch hold also opens.
- Built: the library is Compact, Normal or Wide per device: pinch on a phone, Ctrl or Cmd with + − 0 or the wheel on desktop, or Settings → Display. Ctrl or Cmd+A, Shift-click and Ctrl or Cmd-click select cards. Files dragged onto the desktop window are imported. Settings has Find a setting.
- Later: standalone saved searches beyond automatic Spaces, OR inside a block, and date ranges.
- Built: manual Spaces use the card field or a scene. The Space panel lets users edit the name, icon and cover and choose the backdrop. An ordinary Space can keep its memories off the dashboard. Pinning and bulk selection are available.
- Built: protected Spaces seal the Space profile, memories and files. `**password` in search opens the RAM-only session. The normal editor and **+** menu include counters. Private search supports text, phrases, negation, `#tag`, `@date`, `type:` and `has:` filters on the unlocked projection. Repeat and reminders are hidden, and private meaning search is later work. [Protected Space flows](docs/agents/flows.md#5-locked-spaces).
- Built: **Save as space** creates an automatic Space from search. Ordinary membership updates as matches change. A protected automatic Space collects matches when opened unlocked. Hand additions and removals override the query, and former protected matches stay until the user chooses.
- Later: Spaces as mind maps. The plan is in [ROADMAP.md](ROADMAP.md).

**Local AI and voice**
- Built: automatic image tags from a bundled vocabulary, OCR (PP-OCRv6 on Android, Linux and Windows; Apple Vision on macOS and iOS), meaning embeddings; models are downloaded on request, Wi-Fi only if the user asks. On the device, images, notes and links are analysed; PDFs, video and voice are not.
- Built, off by default: Cloud AI through OpenRouter with the user's own key and any model they pick, free or paid. One switch per kind (Photos, Notes and links, PDFs, Voice, and Video as six still frames), each with the main model or its own, and each saying exactly what is sent. It returns tags and a short description. Requests deny providers that may keep data unless "Allow providers that may keep data" is on. An offer analyses memories saved before a kind was switched on, with a cost estimate from listed prices. Settings → Analysis → Cloud AI.
- Later: device/system audio and combined recording, transcription, translation and turning a transcript into to-dos. The code has a transcription scaffold without a speech model.

**Sync, safety and privacy**
- Built: same-user sync with iroh, mDNS discovery on the local network and causal versions. A new device joins with a code (QR or pasted text); before the first sync with a device it has never merged with, the app takes a 30-day safety copy, and the joined device reviews duplicates after the first merge. Conflicts offer Keep mine, Keep theirs and Keep both. Protected Spaces travel as sealed objects. A custom relay can reconnect known peers. First contact across networks, a hosted service and cross-user sharing remain future work. See the [sync flow](docs/agents/flows.md#8-sync).
- Built: Trash with a 30-day purge, whole-library export and restore with a password required when the library has protected Spaces, photo-location and metadata options, opt-in crash reports, and Activity behind the lotus.
- No hosted backend, accounts or subscription exist in the app.

**Business model.** The local app is free. Paid support, hosted backup and other optional hosted services may come later.

**Deferred.** PDF search, a custom video player, interface scaling, source deletion and duplicate checking, and scene selection.

## Brand Commitments

- Name: **Nostuva**. The mark is the lotus; it is the app's pulse in the shell.
- Personality: poetic, minimal, eternal. Voice: quiet, unhurried, precise. Unhurried because what is captured here does not expire; precise because each memory deserves the right container.
- Emotional goal: what you have captured has weight, permanence and respect: not "organized", but kept.
- The website's tagline "The journal your life needs." and signature line "Everything local. Everything personal." belong to the site; the app has not adopted them.

## Anti-references

- **Notion / productivity SaaS**: template-driven, sterile grids, zero emotional temperature.
- **Apple Notes / Google Keep**: utilitarian, no visual character, forgettable.
- **Obsidian / Roam**: hacker-graph aesthetic, cold and analytical, structure over feeling.
- **Generic dark SaaS (2023–2024 AI aesthetic)**: purple-violet palette, glassy cards, gradient text, neon accents.

## Evidence on Hand

- A running dev app with a seeded library ([Dev plugin and build label](docs/agents/run-and-debug.md#dev-plugin-and-build-label)) and `/dev-counter-cards` for every counter card.
- The room and garden source art lives outside the repository.
- Absent, and not to be invented: testimonials, user counts, press, benchmarks, pricing, or a deployed relay.

## Product Principles

1. **Ownership first.** Every claim must survive "does this work with no cloud?" Anything that leaves the device is opt-in and named.
2. **Save first, find by search.** Capturing is frictionless; tags and search do the organizing.
3. **A memory is kept as what it is.** A countdown is felt, a note is written, an image is seen. Types are not skins of one card.
4. **Time is the subject.** Counters are living records of time passing, not trackers; what accumulates stays.
5. **Quiet.** The app speaks only when it needs the user, with one specific signal, never a banner.

## Accessibility & Inclusion

WCAG AA contrast minimum. Reduced motion via `@media (prefers-reduced-motion: reduce)` is in global CSS and applies to every new animation; living scenes show a still under reduced motion. Single-user personal app; no multi-user access considerations.
