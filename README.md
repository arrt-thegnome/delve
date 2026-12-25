# Delve

Delve is a native Rust desktop app ([wgpu](https://wgpu.rs)) for walking a personal research library one thought at a time. Inspired by focal-node graph views (like TheBrain), the thought you're focused on sits in the centre—parents above, children below, jumps to the left, siblings to the right—with built-in Lineage and Timeline views, a Markdown note editor, AI research agents with a human review queue, Git sync, and an Explainer Studio.

Every page in a Delve library is a plain Markdown file with YAML frontmatter in `pages/`. You own your files; agents' work is always marked and waits for your review. Standard Markdown web links (`[label](http://...)` and `[label](https://...)`) render as clickable links in Reading, Debrief, and Navigator Chat alongside `[[Page]]` wiki links.

![The map: an open question in the centre, the claims for and against it below, its parent above, and the pages beside it on the right](docs/screenshots/map.png)

![A claim in the centre, with its text and numbered source in the reading pane on the right](docs/screenshots/reading.png)

![The timeline of the question: the claim for it above the line at 1981, the agent claim against it below at 2015, and a related essay in the Meanwhile strip below](docs/screenshots/timeline.png)

These are the included Digital Gardens sample library (`examples/sample-digital-gardens`) in the Default look.

## Quickstart

### Install

Download the archive for your system from the project's Releases page. Each has a `.sha256` file beside it to check the download with (`sha256sum -c` on Linux, `shasum -a 256 -c` on macOS).

**Linux** (x86_64, glibc 2.35 or newer, as on Ubuntu 22.04): unpack it and run its installer. It installs for you alone, so it needs no password: the program in `~/.local/bin`, the launcher entry in `~/.local/share/applications` and the icon in `~/.local/share/icons`. Run it again after a newer download.

```sh
tar -xzf delve-0.1.0-x86_64-linux.tar.gz
cd delve-0.1.0-x86_64-linux
./install.sh
```

**macOS** (Apple silicon or Intel, macOS 11 or newer): unzip it and drag `Delve.app` to Applications. The app isn't signed by Apple, so macOS asks before its first start. On macOS 14 or older: right-click it in Applications, choose Open, then Open again in the box that asks. On macOS 15 or newer: open it once (macOS refuses), then in System Settings > Privacy & Security choose Open Anyway beside Delve. After that it opens like any other app.

### Build from source

Requires Rust (stable). On Linux, install `pkg-config`, ALSA dev headers (`libasound2-dev`), and Wayland/X11 dev headers (`libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libxcursor-dev`, `libxi-dev`, `libxrandr-dev`). On Debian or Ubuntu:

```sh
sudo apt-get install pkg-config libasound2-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev
```

```sh
cargo build --release
```

PDFs (`delve pdf`) use PDFium, loaded at run time: `scripts/get-pdfium` fetches it once (about 4 MB, no sudo).

Running research agents and their tests requires GNU `timeout`. On macOS, run `brew install coreutils` and add `$(brew --prefix coreutils)/libexec/gnubin` to the PATH used to launch Delve.

### Try an included sample library

```sh
cargo run --release -- --dir examples/sample-digital-gardens
```

Or try the Cybernetics sample (`examples/sample-library`).

### First start: the welcome screen

Double-click Delve in your launcher, or run `delve` with no library set up. Where it finds no library, the window opens on a welcome screen instead of an error (the terminal still prints the old "no library found" message). It says where it looked and offers four choices, picked with the arrow keys or 1 to 4 and opened with Enter, or with a click:

1. **Create a new library**: type a folder (it starts at `~/.local/share/delve/library`) and press Enter. Delve writes the same starter files as `delve init`, with Git, and opens the library. A folder that already holds files is asked about first: Enter again makes the library inside it.
2. **Open a library**: type a folder (Tab completes folder names) or press Ctrl+O for your desktop's folder dialog. A folder needs `pages/` (or `thoughts/`); one that holds only Markdown notes is refused, with a count of its notes and Import (4) offered.
3. **Try a sample library**: pick between **Digital gardens** (default, copies to `~/.local/share/delve/sample-digital-gardens`) and **Cybernetics** (thirteen pages on cybernetics and early information theory, copies to `~/.local/share/delve/sample-library`), both carried inside Delve. Opening a fresh copy starts the guide (F1) at its first walk: Starting out's steps wait for you to do each one and move on by themselves. If a copy is already there, it opens that one as it is, with your changes, and no guide.
4. **Import a Markdown folder**: type or choose your notes folder (an Obsidian vault, a Logseq or plain notes folder); the new library goes beside it as `<folder>-delve` unless you type another. Enter moves to the second box, Enter there imports, as `delve import` does (below), and shows what it made and left out (a new library folder that already holds files is asked about first, as Create does); Enter again opens the new library. Your notes folder is never changed.

Delve remembers the library you create, open, try or import (in `~/.local/state/delve/library`), so the next plain `delve`, and every `delve` command, opens it. Delve never writes your `config.toml`.

### Start your own library

```sh
delve init ~/my-library
delve --dir ~/my-library
```

`delve init` creates `pages/` (with an editable Home page `pages/home.md`), a starter `README.md` (with customizable truth rules), `FORMAT.md`, a starter page, a `files/` folder for the library's PDFs and images (ignored by git, which syncs only the pages), and initializes a Git repository (pass `--no-git` to skip Git).

To make a library your default so plain `delve` opens it, create `~/.config/delve/config.toml`:

```toml
library_dir = "~/my-library"
```

Precedence for every setting is: CLI flag (`--dir`, etc.) → environment variable (`DELVE_DIR`, `DELVE_COST_LEDGER`) → `config.toml` → default. For the library the default is the current directory if it has `pages/`, then the library last picked on the welcome screen, then `$XDG_DATA_HOME/delve/library`.

### Coming from Obsidian or Markdown

In the window, the welcome screen's **Import a Markdown folder** (4) does this (above). On the command line:

```sh
delve import ~/my-vault --dry-run   # see what it would make
delve import ~/my-vault             # makes ~/my-vault-delve
delve --dir ~/my-vault-delve
```

`delve import SRC [DEST]` makes a new library from a folder of Markdown notes (an Obsidian vault, a Logseq or plain notes folder) and never changes the folder. Each note becomes a page, each folder a page above its notes, `[[links]]` become jumps and `tags:` (or Logseq's `tags::`) become subjects. Embeds stay as inline code; other files, hidden folders and other frontmatter are left out, and its report counts them. Details: [docs/reference/agents-and-cli.md](docs/reference/agents-and-cli.md#importing-markdown-notes-delve-import).

`delve ingest FILE.bib|FILE.ris|DOI|ISBN [--under ID] [--dry-run]` adds a work page (`kind: work`) to an existing library for each entry of a BibTeX or RIS export, or for one DOI or ISBN looked up online, copying any PDF an entry names into `files/` and skipping works already there. Details: [docs/reference/agents-and-cli.md](docs/reference/agents-and-cli.md#ingesting-citations-delve-ingest).

`delve web URL|PAGE [--json]` prints a web page's article as Markdown (a URL, or a work page's link), or one line when the site sent something else: a page built by scripts, a robot check, a missing page, a PDF. An archive.org item prints its full text when it has one. It sends the page's address to its site and keeps nothing; LOCAL refuses it. Details: [docs/reference/agents-and-cli.md](docs/reference/agents-and-cli.md#reading-a-web-page-delve-web).

## Platforms

- **Linux** (Wayland via `wl-copy`/`wl-paste` and X11 fallback via `xclip`/`xsel`; `xdg-open`; `notify-send`)
- **macOS** (`pbcopy`/`pbpaste`; `open`; `Cmd` or `Ctrl` for shortcuts)
- **Windows** is planned for a later release.

## Keybindings

Press **F1** inside Delve at any time for the built-in guide ([GUIDE.md](GUIDE.md)), or **Shift+F1** for the chapter list. On macOS, `Cmd` works wherever `Ctrl` is listed.

| Key | Action |
| --- | --- |
| Arrows | Move between the centre and surrounding cells |
| Enter, or click | Focus the selected thought (zoom in) |
| Backspace, Alt+Left, mouse back | Go back through history |
| Alt+Right, mouse forward | Go forward through history |
| `-` / `=` | Climb up a level toward Library / step back down |
| Ctrl+wheel over the die | Climb up / step down levels |
| Home | Return to your Home page (editable `pages/home.md`, or the root page) |
| Ctrl+K / Ctrl+O | Full-text & `sources:` search with filters (`kind:`, `label:`, `from:`, `weak:`, `sources:`), Pinned + Recent when empty, or `>` for Command Palette |
| Ctrl+D | Pin or unpin the focused page (listed under Pinned in empty Ctrl+K) |
| Ctrl+P | Open the Command Palette (fuzzy search every action & plugin command) |
| Ctrl+Shift+L | Filter by subject or author lens |
| Ctrl+N | Add a new thought linked to the centre |
| Ctrl+E | Edit the focused page's notes inline |
| Ctrl+I | Edit the focused page's properties (kind, when, where, subjects, stops) and add a source |
| Ctrl+C / Ctrl+V | Copy selected text in Reading, Debrief, Chat, or PDF; on the map, copies the selected page's title and holds it so `Ctrl+V` pastes it as a link on another page |
| Ctrl+Alt+O | Open the focused page's file in your default editor (also in the right-click menu) |
| Ctrl+Z | Undo the last library change |
| L | Toggle Lineage view (influence chains; also toggles lineage layer on Timeline) |
| T | Toggle Timeline view (with Meanwhile strip) |
| B | Toggle Sides view on a question (For, cruxes, Against) |
| V | Toggle PDF reading cover (`2` switches between 2-page spread and 1-page view) |
| N | LIKE THIS: the 10 pages closest in meaning, from the saved `delve index` (↑↓, Enter goes, Ctrl+N links) |
| Ctrl+Shift+P | Pop the reading/notes side panel into its own window |
| Ctrl+Shift+W | On a work, or a source outlined in the notes: read its web link in the side panel (again inside: open it in the browser; C inside keeps a copy in the library's files, and Enter then reads it; R inside reads it again) |
| `/` | Run a free-form AI research agent from the centre |
| Ctrl+Shift+E | Expand the centre (agent proposes 3–5 neighbouring pages) |
| `?` | Ask a question, answered as a question page with evidence under the centre |
| Ctrl+J | Toggle the Navigator chat (read-only guide to your library) |
| Ctrl+Y | In the chat: start the run card it shows (an Expand or an Ask it proposed) |
| Ctrl+M | In the chat, the Expand box or the `?` box: the next model that can be picked (a click on the model chip lists them; the chat's list includes backends from `[models.<id>]` and plugins) |
| Ctrl+Shift+A | Open the latest agent run's debrief, on its own screen |
| ← →, K, D, Q, R, C, ⇧K | In a debrief: previous and next stop (your progress after the last); keep, doubt, question, reply, dismiss the run from What's running once every stop is visited (closes the debrief), keep every Strong page |
| Tab, ⇧Tab, Enter | In a debrief: go round its buttons and links, and press the one with the ring |
| V, S, L, F1, Esc | In a debrief: V switches Map and Page, S goes to the summary, L goes to the list of stops, F1 the guide, Esc closes |
| Ctrl+H | Open the agent run log |
| Ctrl+R | Open the review list (confirm or reject agent labels and merges); ↑ ↓ move the map with the chosen row |
| G, Space, ⇧Enter, ⇧Delete | In the review list: group by run (G), open older runs (Space), keep or put back a run's whole set (⇧Enter, ⇧Delete) |
| Ctrl+G | Open library HEALTH (hot buses, duplicates, strays, orphans, hunches) |
| H, Space, Del, 1 2 3 | In HEALTH: H lists the hunches (hunch pages, then ideas runs refused for want of a source); ↑↓ moves the map to the chosen row's page, Space folds a section, Backspace goes back. On a refused idea H makes it a hunch page under its page, Del drops it, 1 2 3 sort it (could be true, no record found, ruled out); Del on a hunch page archives it (asks first); Ctrl+Z undoes each |
| Ctrl+Shift+F | Open the Files pane: the library's `files/` folder, unlinked files first |
| Tab, Enter, O | In the Files pane: ↑↓ moves the map to the chosen file's page, Tab to its next page; Enter opens the file, O the folder |
| A | In the Files pane: attach the chosen file. The box starts with the centre page; Enter writes `file:` on a work that has none, or `![[name]]` at the end of any other page |
| Space, Del, F2, Ctrl+N, Ctrl+Z | In the Files pane: Space marks a file; Del sends the marked (or chosen) unused files to the system trash, asking first; F2 renames a file and every line naming it; Ctrl+N adds files through the system's file dialog; Ctrl+Z undoes the last rename, the last attach, or brings the last trashed files back |
| `[` `]`, G, `-` `=` `+` `0`, H, E | In the PDF reader (a .pdf chip): previous and next page; G goes to a page (printed number first); zoom out, in, back to 100%; H keeps the selected words as a highlight in the library's `highlights/`; E extracts a draft claim from a selected highlight or jumps to its linked claim (Ctrl+Z takes each back) |
| Ctrl+Shift+O | Toggle LINE / LOCAL mode (LOCAL blocks all paid model calls) |
| Ctrl+Shift+S | Cycle the window's look (Default / Silicon rig / Living Garden) |
| Ctrl+Shift+T | Toggle the active theme's light/dark variant |
| Ctrl+, | Open settings |
| Ctrl+Shift+D | Open Visual Studio (Theme, Layout, Controls, Export Pack) |
| Ctrl+= / Ctrl+- / Ctrl+0 | Adjust reading text size / reset |
| Ctrl+Q | Quit |

## Looks & Themes

Delve opens in the **Default** look with the **Deep Obsidian** palette (`obsidian-dark` and `obsidian-light`), featuring Inter / Noto Sans typography (JetBrains Mono for keys, dates, and counts), universal port-badge icons (with a neutral cube/node glyph for `thing`), rounded cards that hide redundant `no label` text on non-claims (showing direct child counts where useful while keeping unlabelled `claim` cards flagged), a subtle, draggable scrollbar on overflowing notes, quiet button borders, soft drop shadows, a plain ground with no dot grid (a theme can turn it on), and curved connectors. **Silicon rig** (`silicon-rig-dark` and `silicon-rig-light`) remains built in as an optional look and theme with its IBM Plex fonts and chip-package icons—switch at any time with `Ctrl+Shift+S` or in Settings (`Ctrl+,`), and toggle dark/light pairs with `Ctrl+Shift+T`.

- **Animations (`Ctrl+,`):** Settings includes an **Animations** master switch plus category toggles (**Transitions**, **Selection & hover**, **Signals & traces**, **Rolling counters**, **Blinks & pulses**) alongside **Ripple style/strength** and **Idle pulse**, all persisted in `~/.local/state/delve/settings`.
- **Connectors (`Ctrl+,`):** The **Connectors** row in Settings lets you follow the active theme (`theme`) or force `curved` or `orthogonal` connectors in Default look, saved as `connectors:` in `~/.local/state/delve/settings`.
- **Custom themes:** Place `.toml` theme files in `~/.config/delve/themes/` (live-reloaded, checked with `delve theme check FILE`). Theme files support an optional `[shape]` table with `connectors` (`"curved"` or `"orthogonal"`), `connector_width`, `corner_radius`, and `dot_grid`.

## AI Research Agents & Review Queue

Delve can launch research agents (`/`, `Ctrl+Shift+E`, `?`, and `delve garden`) and the read-only Navigator chat (`Ctrl+J`) using installed CLI backends (Claude Code, Codex, Gemini, Grok).

- **Human-in-the-loop by design:** every page an agent creates is marked `from: agent`, and every label it sets is written `agent: LABEL` until you confirm it in the review list (`Ctrl+R`) or with `delve confirm`.
- **Long notes are protected:** pages marked `long: true` can be linked by agents but never edited by them.
- **LOCAL switch (`Ctrl+Shift+O`):** prevents any paid model call from starting in the window.
- **CLI verification:** run `delve scan` to check links, dates, influence rules, and weak reads across your library.
- **Search by meaning:** with a local Ollama, `delve index`, `delve near ID` and `delve dupes --meaning` find pages close in meaning that share no words, and `delve query "QUESTION"` answers from the closest pages with every cite checked and each claim set beside the note's own words; nothing leaves the machine ([details](docs/reference/agents-and-cli.md#for-agents-and-scripts)).
- **HTTP/SSE server:** run `delve serve --local` to expose the versioned `/api/v1/` HTTP+JSON API, live SSE `/api/v1/events`, and OpenAPI 3.1 schema (`/api/v1/openapi.json`) on loopback (plus paired phone access; see [docs/reference/explainers-and-phone.md](docs/reference/explainers-and-phone.md)).

## Explainer Studio

Delve includes an optional vertical (9:16) animated explainer player and MP4 exporter (`delve explainer`), enabled by default via the `explainer` Cargo feature (requires `ffmpeg` for video export). To build without explainer support:

```sh
cargo build --release --no-default-features --features gui
```

Configure optional explainer defaults in `~/.config/delve/config.toml`:

```toml
explainers_dir = "~/explainers"
explainer_author = "Your Name"
explainer_avatar = "~/.config/delve/avatar.png"
```

## Documentation

- [FORMAT.md](FORMAT.md) — page frontmatter, link grammar, influence & tie rules, and `delve scan` checks.
- [GUIDE.md](GUIDE.md) — full in-app guide (also shown with F1).
- [CONTRIBUTING.md](CONTRIBUTING.md) — building, testing, and contributing.
- Reference docs:
  - [docs/reference/ui-and-views.md](docs/reference/ui-and-views.md) — UI, map, Lineage, Timeline, page window, themes, and settings.
  - [docs/reference/agents-and-cli.md](docs/reference/agents-and-cli.md) — research agents, gardener, Navigator, Git sync, and full CLI reference.
  - [docs/reference/explainers-and-phone.md](docs/reference/explainers-and-phone.md) — explainer studio, player, library API, and phone app (`delve-web`).
  - [docs/reference/plugins-and-schemas.md](docs/reference/plugins-and-schemas.md) — user plugins (`plugin.toml`), safe-ID actions, hooks, JSON adapters, and typed `schema.toml`.
  - [docs/reference/how-its-built.md](docs/reference/how-its-built.md) — workspace architecture, file map, motion rules, and limits.

## License

Copyright (c) 2026 Arrt Ificer. Delve's desktop app, libraries and web server are free software under the [GNU Affero General Public License, version 3 only](LICENSE). Delve comes without warranty. Your notes remain yours.

Each [release](https://github.com/arrt-thegnome/delve/releases) includes source for that tag. If you host a modified version, prominently offer everyone who uses it over the network the corresponding source for your running version, free of charge. A link to the original release won't cover your changes.

See [third-party notices](THIRD-PARTY-NOTICES.md) for icons and fonts. Please label independent builds clearly so people can tell who maintains them.
