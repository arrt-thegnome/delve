# New kinds and link words without a Rust step: link-word settings and a Schema tab

Design note (the owner asked whether Delve could have an editor for adding new kinds of pages and links). Not a brief yet: nothing is built.

## What exists today

A library may hold a `schema.toml` (`src/schema.rs`, `docs/reference/plugins-and-schemas.md`):

- `[kinds.NAME]`: `takes_label`, typed `fields` (text, number, date, enum, bool, url; `required`, `safe_id`). A page with that kind loads as a plain page with `custom_kind` set (`read_page` in `src/graph/read_page.rs`).
- `[links.WORD]`: `from_kinds`, `to_kinds`, `require_source`, `allow_when`. The parser accepts the word on a link line (`src/graph/link_words.rs:214`); `delve scan` and `delve schema check` check it.
- Built-in kinds and words (`CORE_KINDS`, `CORE_LINK_WORDS`) can't be redefined.

The owner's library has no `schema.toml`. No screen edits one. The map shows almost nothing of a custom word or kind: custom words reach only `src/scene/bar.rs`; a custom kind gets no card word.

## What a built-in word needs that a schema word can't say

Inventory from 7.1b (`funds`, `steers`) and 7.5b (`served`, `authored`; `docs/archive/briefs/brief-people-2-served-authored.md`). Each row is a behaviour that today lives in Rust, and the setting that could carry it.

| Behaviour (where it lives now) | Schema today | Proposed setting |
|---|---|---|
| End kinds (`ties.rs` `check_tie_ends`) | `from_kinds`, `to_kinds` | keep |
| Needs a source (`tie_checks`) | `require_source` | keep |
| A span, checked readable | `allow_when` | keep |
| A role, `as ROLE` (`role-not-served`) | none | `takes_role = true` |
| Which end acts: "served this" vs "this served it" (`navigator.rs:375`, `scene/desk.rs:111`) | none | `acts = "parent" \| "child"` |
| Not evidence: no `for`, `against` or `influence` on the line | none | `evidence = false` |
| One tie word per line (`join_mixes`) | none | `alone = true` |
| No subjects pass down it | none (they pass) | `passes_subjects = false` |
| Which page `delve link` writes it on | n/a (no `--WORD` flag) | `written_on = "parent" \| "child"`, plus a generic `delve link A --word WORD B` |
| `delve page` lines (`served:`) | none | generic `WORD:` under a link line |
| Dates run forward (`authored-before-birth`) | none | `dates_forward = true` (warning) |
| The line in This link, `delve show`, the navigator, the review list | none | one wording function fed by the spec |
| One line in the agents' sheet (`src/agents/rules.rs`) | none | `rule = "..."` sentence |
| `authored-by-other` (the work's `by:` names the person) | none | stays in Rust: too specific |

A correction to the first answer: the map's layout doesn't treat `served` specially. "A person sits below the group" is end kinds plus direction, so it fits the table. 7.5b changed no map shot.

Kinds, from 7.5a (`person`): a card word and icon, a "no `when:`" warning, `aka:` names in Ctrl+K, a `kind:` filter, the agents' kinds list. Proposed: `card = "VENDOR"`, `warn_without = ["when"]`, a `names` field type that Ctrl+K searches, and the `kind:` filter and agents' list reading the schema. The icon stays a fixed set to pick from (a drawn icon is code).

## Where the line falls

A word or kind that a **view or check in code reads by name** stays built-in. One that's only **written, checked and shown** can be a schema entry.

- `crux` (7.6a) stays built-in: the Sides view (7.6b) reads it.
- The contact words (7.5e: `taught`, `worked with`, `related`) are the first real test. They're person to person, sourced, labelled, with a span, and no view reads them. With the settings above they'd be three `[links.*]` entries, no Rust step. Two things to settle first: `worked with` needs a hyphen (`worked-with`; words are a-z, 0-9, `_`, `-`), and whether a contact link is a parent/child link at all, or a sideways `jump-to` (ties are refused on jumps today).
- `served` and `authored` stay as they are. Moving built-ins onto the spec is a refactor with no new behaviour for the user; do it only if two paths start to drift.

## The editor: a Schema tab in Studio

Studio (Ctrl+Shift+D, `src/scene/studio/`) has Theme, Layout and Controls tabs, each a form beside a live TOML preview (the Command Studio Sheet, Alt+P). A fourth tab, **Schema**:

- Two lists, Kinds and Link words. Built-ins show greyed with "built in", so the whole vocabulary is in one place.
- A form per entry: the settings above, as toggles and pickers (end kinds pick from built-in plus custom kinds). Text boxes take IME commits.
- The live TOML preview, and `delve schema check`'s problems inline, plus a count of pages that would gain or lose a problem ("12 pages use `taught`; 3 have no source").
- Save writes `<library>/schema.toml`. The library's own git carries it, like a page.
- Guardrail: adding or changing a word is a saved-format change, and the owner approves those. The tab is the owner's. Agents can't write `schema.toml` (add it to the agents' refused paths, like long notes).

## Proposed order

1. **Link-word settings** (one build agent, about 7.1b's size, estimate): the new `[links.*]` keys, the generic wording for This link, `show`, the navigator and the review list, `delve link --word`, and `delve page`'s `WORD:` lines. Tests: one assertion per row of the table.
2. **7.5e as schema entries**: write the contact words into the library's `schema.toml` by hand. If they can't be said, the missing setting goes back into step 1.
3. **Schema tab** (one build agent, after a design the owner picks from).
4. **Kind settings** (card word, `warn_without`, `names`): smaller; could fold into 3.

Open for the owner: whether step 1 goes before 7.5e (it would replace 7.5e's Rust work), and whether contact links are parent/child or sideways.
