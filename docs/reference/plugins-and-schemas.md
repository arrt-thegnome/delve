# Plugins (`plugin.toml`) and Typed Schemas (`schema.toml`)

Delve supports an optional user-scoped plugin system and optional per-library declarative schemas. Both are strictly opt-in: libraries without `schema.toml` and users without plugins behave identically to core Delve.

## Plugins (`$XDG_CONFIG_HOME/delve/plugins/<id>/plugin.toml`)

Executable plugin manifests are loaded **only** from `$XDG_CONFIG_HOME/delve/plugins/` (or `~/.config/delve/plugins/`), never from inside a library repository. Each plugin lives in its own folder whose name matches `id` (`[a-z0-9_-]+`).

### Three-tier model

- **`builtin`** (`tier = "builtin"` or `builtin = true`): optional built-in integrations that users can enable or disable.
- **`community`** (`tier = "community"`, default): user-installed companion or personal plugins.
- **`pack`** (`tier = "pack"`): declarative studio packs (for example, bundled `schema.toml` packs).

Override any plugin's default `enabled` state in `~/.config/delve/config.toml`:

```toml
[plugins]
inventory = true
t3_sessions = false
```

### Manifest structure

```toml
id = "inventory"
name = "Inventory Bridge"
version = "0.2.0"
description = "Read-only catalog bridge"
tier = "community"
enabled = false
schema = "schema.toml" # optional relative path inside this plugin folder

[[actions]]
id = "open_po"
label = "Open PO"
scope = "kind:vendor"
url = "https://inventory.example.com/#orders&po/{po_id}"
requires_network = true

[[actions]]
id = "open_song"
label = "Open in companion"
command = ["companion", "open", "{song}"]

[[hooks]]
event = "page.focused"
type = "state_file"
path = "~/.local/state/delve/focused.json"

[[hooks]]
event = "label.confirmed"
type = "command"
argv = ["my-helper", "--on-confirm"]
timeout_ms = 5000
requires_network = false

[[adapters]]
id = "alerts"
label = "Nightly Alerts"
type = "json_file"
path = "~/inventory-alerts.json"

[[adapters]]
id = "live_counts"
label = "Live Counts"
type = "command"
argv = ["my-adapter", "--json"]
timeout_ms = 10000
requires_network = true

[[models]]
id = "ollama_local"
label = "Ollama Local"
kind = "ollama"
endpoint = "http://127.0.0.1:11434"
model = "llama3"
paid = false
requires_network = false
timeout_secs = 120

[[panes]]
id = "store_station"
title = "Store Station"
slot = "side"
adapter = "snags"
```

### Guardrails

- **No raw shell strings:** every `command` / `argv` field must be a TOML array of strings executed directly (never `sh -c`).
- **Safe-ID substitution:** every `{param}` substituted into a `url` or `command` action must match `[a-z0-9_-]+`. Outbound URL schemes are allowlisted to `http`, `https` and `delve`.
- **Bounded timeouts:** subprocess hooks, adapters, and command actions default to `10_000` ms (max `300_000` ms).
- **`DELVE_LOCAL`:** any hook, adapter, or action with `requires_network = true` is refused when `DELVE_LOCAL` is non-empty.
- **No auto-confirm:** hooks are observational, `state_file` writes are atomic temp-file + rename, and subprocesses inherit `DELVE_READ_ONLY=1` so no plugin can confirm agent labels or mutate pages behind your back.

## Typed Schemas (`<library>/schema.toml`)

A library may include a data-only `schema.toml` to declare custom page kinds, typed frontmatter fields, and custom link words validated by `delve scan` and `delve schema check`:

```toml
name = "Store / Buying"
version = "1"
packs = ["store_pack"] # optional: merges schemas from enabled user plugins

[kinds.vendor]
takes_label = false
fields.vendor_id = { type = "text", required = true, safe_id = true }
fields.margin_target = { type = "number" }
fields.since = { type = "date" }
fields.tier = { type = "enum", values = ["primary", "secondary", "backup"] }
fields.active = { type = "bool" }
fields.website = { type = "url" }

[links.allied-with]
from_kinds = ["npc", "group"]
to_kinds = ["npc", "group"]
require_source = true
allow_when = true
```

- **Field types:** `text`, `number`, `date` (Delve `dates::parse` forms or ISO `YYYY-MM-DD`), `enum` (with non-empty `values`), `bool` (`true`/`false`), and `url` (`http://` or `https://`), plus optional `required = true` and `safe_id = true`.
- **Core truth rules stay intact:** `schema.toml` cannot redefine built-in kinds (`claim`, `question`, `hunch`, `position`, `work`, `group`, `person`, `thing`, `none`) or core link words (`for`, `against`, `influence`, `funds`, `steers`, `own-words`, `exposure`, `inference`, `pushed`, `pulled`, `via`, `when`, `documented`, `disputed`, `false`, `agent`).
- **Headless `PageView`:** pages using custom kinds or extra frontmatter fields expose `custom_kind` and `fields` on `PageView` (omitted when absent/empty on standard pages).

## Model Backends (`[models.<id>]` in `config.toml` and `[[models]]` in `plugin.toml`)

Alongside the four built-in CLIs (`claude`, `codex`, `gemini`, `grok`), you can define custom **Chat-only** model backends in `$XDG_CONFIG_HOME/delve/config.toml` under `[models.<id>]` or in any enabled plugin's `[[models]]`. When both define the same ID, `config.toml` wins; disabled plugins are excluded, and built-in IDs (`claude`, `codex`, `gemini`, `grok`) cannot be shadowed.

### Examples (`~/.config/delve/config.toml`)

```toml
# Local Ollama (loopback defaults to requires_network = false, paid = false)
[models.ollama]
kind = "ollama"
label = "Local Ollama"
endpoint = "http://127.0.0.1:11434"
model = "qwen2.5"

# OpenAI-compatible remote endpoint (remote defaults to requires_network = true, paid = true)
[models.openrouter]
kind = "openai"
label = "OpenRouter"
endpoint = "https://openrouter.ai/api/v1"
model = "meta-llama/llama-3.3-70b"
api_key_env = "OPENROUTER_API_KEY"
timeout_secs = 120

# Generic argv-only CLI adapter (never sh -c; pipes prompt on stdin; sets DELVE_READ_ONLY=1)
[models.mycli]
kind = "cli"
label = "My Local LLM CLI"
argv = ["my-llm", "--model", "{model}"]
model = "default"
timeout_secs = 90
```

### Fields & Guardrails

- **Kinds:** `openai` (OpenAI-compatible `/v1/chat/completions` SSE or JSON), `ollama` (defaults to `http://127.0.0.1:11434`), and `cli` (explicit `argv` array; optional `{model}` placeholder).
- **Secret guard (`api_key_env` only):** raw `api_key` keys in `config.toml` or `plugin.toml` are strictly rejected. Set `api_key_env = "ENV_VAR_NAME"` (`[A-Za-z_][A-Za-z0-9_]*`). Delve never prints secret values in stdout, stderr, `--dry-run`, HTTP responses, or error messages, and never passes them on process `argv` (`https://` requests invoke system `curl` with a `0600` RAII-deleted `--config` header file).
- **Chat-only mode lock:** custom backends run `Mode::Chat` (`delve chat`, `POST /api/v1/chat`, and the window's Navigator) and are refused for `expand`, `ask`, and `garden` because they have no research tool-lock.
- **In the window:** the Navigator's model picker (the chat's model chip and `Ctrl+M`) lists each custom backend after the built-ins, in ID order, by its `label` and default model, tagged PAID or FREE from `paid`. A row is greyed with why when `DELVE_LOCAL` is set and the backend needs the network, when its `api_key_env` variable is unset (the name only is shown), or when an `openai`/`ollama` backend has no default `model` (a `cli` one runs as `<id>/default`). The LOCAL switch greys nothing: a paid backend's message is refused with LOCAL's words, a free one sends. The Expand, Ask and gardener pickers never list custom backends. The window reads the registry and `DELVE_LOCAL` once when it opens (restart after a config change); a call sends what `delve chat --model` sends, and an endpoint that isn't running shows as the call's error.
- **`DELVE_LOCAL` and `paid` defaults:** loopback endpoints (`127.0.0.1`, `localhost`, `[::1]`) and `cli` backends default to `requires_network = false` and `paid = false` (so loopback Ollama works even with `DELVE_LOCAL=1`). Non-loopback HTTP(S) endpoints default to `requires_network = true` (blocked when `DELVE_LOCAL` is set) and `paid = true` (overridable via `paid = false`).

## Action Registry & Custom Keymap (`keymap.toml`)

Keyboard shortcuts and bottom/top bar keycaps are driven by one shared **Action Registry** covering built-in `core.*` actions, enabled `plugin.<plugin>.<action>` actions, and the reserved `workflow.<id>` namespace. Customize bindings and map key banks in `$XDG_CONFIG_HOME/delve/keymap.toml` (or `~/.config/delve/keymap.toml`). When `keymap.toml` is absent, Delve uses pure built-in defaults.

### Example (`~/.config/delve/keymap.toml`)

```toml
# Shorthand: routes each action to its native scope (core's default scope; plugin/workflow default to map)
[keys]
"core.toggle_timeline" = "F6"
"core.expand" = ""             # "" or "none" unbinds a rebindable action

# Explicit global-scope overrides
[keys.global]
"core.open_find" = "Ctrl+F"
"core.toggle_line" = "Ctrl+Alt+O"

# Explicit map-scope overrides
[keys.map]
"plugin.inventory.open_po" = "B"

# Map bottom-bar customization
[bar]
hidden = false                 # true hides all map key banks (F1 / Ctrl+, remain reachable)
hide = ["core.expand"]         # hides buttons from the map bar while keeping their hotkeys active

[bar.banks]
page = ["core.ask", "core.agent", "plugin.inventory.open_po", "core.add"]
view = ["core.toggle_timeline", "core.toggle_lineage"]
```

### Scopes, Action IDs, and Safety Rails

- **Two scopes:** `global` (`core.quit`, `core.cycle_style`, `core.toggle_line`, `core.toggle_page_window`, `core.toggle_palette`, `core.reading_size_up`, `core.reading_size_down`, `core.ui_size_up`, `core.ui_size_down`, `core.reset_sizes`, `core.toggle_chat`, `core.toggle_debrief`, `core.toggle_runs`, `core.toggle_settings`, `core.toggle_health`, `core.guide`, `core.guide_chapters`, `core.open_find`, `core.open_review`, `core.open_lens`, `core.command_palette`, and palette-only `core.launch_fresh`) and `map` (`core.ask`, `core.agent`, `core.delete`, `core.rename`, `core.accept`, `core.put_back`, `core.expand`, `core.label`, `core.write`, `core.stance`, `core.question`, `core.hold`, `core.drop_held`, `core.add`, `core.add_parent`, `core.add_child`, `core.add_jump`, `core.undo`, `core.notes`, `core.back`, `core.level_up`, `core.level_down`, `core.home`, `core.toggle_idle_pulse`, `core.toggle_agent_pages`, `core.toggle_lineage`, `core.toggle_timeline`, `core.open_link`, `core.open_link_browser`, `core.open_file`).
- **Fixed primitives stay fixed:** typing, arrow navigation (`↑`/`↓`/`←`/`→`), `Enter`, and `Esc` cannot be rebound globally (nor unmodified navigation primitives in `map` scope). Modal-internal keys (debrief `K`/`D`/`Q`/`R`/`C`, guide `W`/`[`/`]`, player controls) stay fixed.
- **Reachability rail:** `core.guide` (`F1`) and `core.toggle_settings` (`Ctrl+,`) cannot be unbound (`""`/`"none"` is refused) and stay reachable from the keyboard even when `[bar] hidden = true`.
- **Conflicts & warnings:** duplicate same-chord bindings in the same scope are recorded as conflicts without silently clobbering the first binding. Unknown or disabled `plugin.*` and `workflow.*` IDs produce non-fatal warnings rather than blocking startup.
- **Plugin action guardrails:** `plugin.<plugin>.<action>` actions can be bound in `[keys]` or placed on `[bar.banks]` (even without a hotkey). Execution enforces `scope = "kind:<k>"`, `LOCAL` / `DELVE_LOCAL` when `requires_network = true`, strict `[a-z0-9_-]+` template variables (`{id}`, `{page_id}`, `{selected}`, `{kind}`, and single-valued `extra_fields`), allowlisted URL schemes, and non-blocking background argv-only `command` execution with `DELVE_READ_ONLY=1` and bounded timeout. Triggering `workflow.<id>` reports cleanly on `Just changed` until the workflow engine is installed.

## Declarative Layout (`layout.toml`), Theme `[layout]`, and Starter Station Packs

### Layout config (`$XDG_CONFIG_HOME/delve/layout.toml`)

Panel placement, chrome visibility, board display, card density, and bus fold threshold are configured declaratively in `$XDG_CONFIG_HOME/delve/layout.toml` (or `~/.config/delve/layout.toml`), and may also be bundled inside a theme file's optional `[layout]` table. When `layout.toml` is absent, Delve uses exact historical defaults:

```toml
side_placement = "right"    # "right" | "left" | "window" | "hidden"
side_pane_width = 400       # 360..=560 logical px
show_key_bar = true         # false hides the bottom machine panel (F1 / Ctrl+, stay reachable)
show_top_bar = true         # false hides the top bar
board_mode = "docked"       # "docked" | "folded" | "hidden"
card_density = "normal"     # "compact" (0.86x) | "normal" (1.0x) | "roomy" (1.14x)
bus_fold_threshold = 9      # 4..=100 (agent pages fold above this count)
# reduced_motion = false    # optional override; omit to follow desktop setting
```

Unknown keys, unknown enum values, or out-of-range numbers are rejected cleanly; missing files load defaults with zero visual change.

### Starter Station Packs (`tier = "pack"`)

Studio packs export strictly declarative bundles into a pack folder (`plugin.toml` + optional `theme.toml`, `layout.toml`, and `keymap.toml`):

- `plugin.toml` sets `schema_version = 1`, `tier = "pack"`, and zero executable `[[actions]]`, `[[hooks]]`, `[[adapters]]`, or `[[models]]`.
- Pack slugs are validated against `[a-z0-9_-]+` and may not collide with built-in theme names (`obsidian-dark`, `obsidian-light`, `silicon-rig-dark`, `silicon-rig-light`).
- Exported keymaps keep `core.guide` (`F1`), `core.toggle_settings` (`Ctrl+,`), fixed input primitives, `LOCAL`, and the human review queue (`Ctrl+R`) intact.

## Inbound Deep Links (`delve://` & `delve open`)

Companion apps (such as a songwriting tool, video directing tools, personal dashboards, or third-party scripts) can jump straight to a page or tee up a focused Review Queue via `delve://` URLs or `delve open`:

- `delve://page/<id>` — focus page `<id>` in the default library.
- `delve://page/<id>?library=<slug>` — resolve `<slug>` from `[libraries]` in `config.toml` and focus page `<id>`.
- `delve://review` — open the full library Review Queue.
- `delve://review?pages=<id1,id2,...>[&library=<slug>]` — open a **focused Review Queue** limited to unconfirmed labels, Keep pages, and merges involving those cited page IDs (deduplicated in order, max 256 IDs). When all requested pages are already reviewed, the queue reports `"All requested pages are reviewed."`. Pressing `Esc` or `Ctrl+R` clears the filter and returns to the full library queue; the top-bar `REVIEW N` badge always shows the full library count.

### CLI Forms

- `delve delve://page/<id>[?library=<slug>]` (also invoked by the Linux `.desktop` handler via `Exec=delve %u`)
- `delve open delve://review?pages=id1,id2&library=<slug> [--dry-run [--json]]`
- `delve open <id> [--library <slug> | --dir FOLDER] [--dry-run [--json]]`
- `delve open --review [id1,id2,...] [--library <slug> | --dir FOLDER] [--dry-run [--json]]`

Passing `--dry-run` (with optional `--json`) validates the URL/IDs and target library folder and prints the resolved target without opening a window or touching sockets. Combining `--dir` with `?library=<slug>` or `--library <slug>` is refused; unknown slugs fail with a list of configured `[libraries]` keys.

### Single-Instance Handoff, Desktop Registration, and Guardrails

- **Local Unix socket IPC (zero network exposure):** each open window binds a per-library Unix domain socket in `$DELVE_IPC_DIR` (when absolute, e.g. in `delve --fresh` sandboxes) or `$XDG_RUNTIME_DIR/delve/` (fallback `$XDG_STATE_HOME/delve/ipc/`) with `0700` directory mode and `0600` socket permissions, keyed by a 64-bit FNV-1a hash of the canonical library path. Subsequent `delve open` / `delve delve://...` launches for the same library hand off the validated `DeepLink` payload over that socket (≤ 16 KiB JSON, 500 ms timeout), wake and focus the existing window via pure `winit` (`focus_window()` + `request_user_attention(Informational)` on Linux; `XDG_ACTIVATION_TOKEN` on new Wayland/X11 windows), and exit `0`. Socket files are removed on exit and stale sockets from dead listeners are replaced automatically.
- **Linux `.desktop` registration:** `share/delve.desktop` sets `Exec=delve %u`, `MimeType=x-scheme-handler/delve;`, and `[Desktop Action fresh]` (`Exec=delve --fresh`, "New-user test window"); user-local `bin/install`, and the release tarball's `install.sh`, rewrite both `Exec=` lines and register the scheme via `xdg-mime default delve.desktop x-scheme-handler/delve` (no `sudo`). On macOS, `Delve.app`'s `Info.plist` declares the `delve` scheme, but Delve doesn't yet read the link macOS hands an app (an Apple event, not an argument), so there a link only starts Delve.
- **Strict safe-ID & read-only guardrails:** every page ID and library slug must match `[a-z0-9_-]+` (≤ 200 chars); unknown schemes, routes, query keys, path traversal, control characters, and > 256 pages are rejected. Inbound deep links only open, focus, or tee up a review — they never confirm labels, write pages, spend credits, or start agent runs, and `delve open` stays blocked under `DELVE_AGENT` and `DELVE_READ_ONLY`.

## CLI & HTTP API

- `delve actions [list] [--json]` — inspect registered `core.*` and enabled `plugin.*` actions, active keybindings, `[bar]` overrides, warnings, and conflicts (read-only; allowed under `DELVE_READ_ONLY`, blocked under `DELVE_AGENT`).
- `delve layout [--json]` — print the effective `layout.toml` configuration and config path (read-only; allowed under `DELVE_READ_ONLY`, blocked under `DELVE_AGENT`).
- `delve plugins [list | check] [--json]` — list or validate user plugins (read-only metadata; blocked under `DELVE_AGENT` and `DELVE_READ_ONLY`).
- `delve models [list] [--json]` — list built-in and configured/plugin model backends, endpoints, modes, and `api_key_env`/`api_key_set` status without printing secret values (read-only; allowed under `DELVE_READ_ONLY`, blocked under `DELVE_AGENT`).
- `delve schema check [--dir FOLDER] [--json]` — validate `<library>/schema.toml` against the library (read-only; allowed under `DELVE_READ_ONLY` and on an agent's own folder without `--dir`).
- `GET /api/v1/plugins` — read-only discovery report for user plugins.
- `GET /api/v1/models` — read-only model backend registry report (built-ins + config/enabled plugins, never secret values).
- `GET /api/v1/schema` (supports `?library=<slug>`) — resolved schema and schema validation problems for the selected library.
