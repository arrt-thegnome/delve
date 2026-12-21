# Contributing to Delve

Thanks for your interest in contributing to Delve.

By submitting code, you agree to license it under [AGPL-3.0-only](LICENSE). Only submit work you have permission to share on those terms. Identify third-party material and include its licence and attribution.

## Workspace Layout

Delve is a Cargo workspace:

- `src/` — the `delve` library (headless graph, frontmatter writer, agents, navigator, debrief, health, timeline, lineage) and the desktop binary (`app`, `cli`, `scene`, `shot`, `explainer`).
- `crates/delve-base` — tiny shared primitives (`Label`, `marks`, `state`) with no dependencies.
- `crates/delve-render` — the `wgpu` renderer, layout engine (`plex`), looks, themes, text, and inline editor.
- `crates/delve-explainer` — the 9:16 animated explainer kit and MP4 exporter.
- `crates/delve-web` — the mobile/web companion server.
- `crates/ns-audio` — audio playback and loudness utilities for explainers.

## Building & Testing

Run the full test suite and feature-matrix checks before opening a pull request:

```sh
cargo test --workspace
cargo check --no-default-features
cargo check --no-default-features --features gui
cargo run -- scan --dir examples/sample-library
```

`bin/test` runs more than CI does: the tests and `clippy -D warnings` for every feature combination and workspace crate.

### Test Conventions

- Large source modules keep their unit tests in a sibling `tests.rs` (e.g., `src/scene.rs` → `src/scene/tests.rs`, `src/app.rs` → `src/app/tests.rs`).
- Tests must create temporary directories via `delve::testdir::TestDir` so scratch files are cleaned up automatically on drop.
- Tests that draw must open the graphics card via `delve_render::shared_gpu::test_gpu`. A card that can't be opened fails them; on a machine without one, set `DELVE_TEST_NO_GPU=1` to let them pass without drawing.
- Keep tests isolated from the host user's `~/.config/delve/` and `~/.local/state/delve/`.
- A new view in the map's place is a new `Cover` variant (`src/scene/cover.rs`): the compiler and the two tests in that file (`every_spot_goes_through_the_cover`, `every_match_names_every_view`) list every spot that has to decide what the view does.

## Submitting Changes

- Keep commits focused and clear.
- If you change keybindings, labels, or user-facing workflows, update [GUIDE.md](GUIDE.md) and [FORMAT.md](FORMAT.md) in the same pull request.
- Verify that `delve scan --dir examples/sample-library` exits with 0 problems and 0 warnings.
