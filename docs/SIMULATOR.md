# Offline model simulator v0.3

The single HTML file embeds `model-web` Wasm built from the same Rust core as the
native CLI. It has no external assets, requests, app store or native connection.

The sidebar separates **scope** (eligible Works) from **basis** (organization,
original source, flat or Group relations). Workspaces remain visible in Project
organization. Authored references can move through the relationship editor or
sidebar drop. A nested Group dropped at a Workspace adds a root link while
preserving its existing nested reference. Source-follow rows link explicitly.

Canvas gestures change placement only. Drag a Work/context's bottom name to a
Work body edge; the ghost uses the core candidate. Keyboard layout mode keeps a
separate navigation target until explicit Enter selection. Move/resize preview
uses the same core command as release. Escape/Ctrl+C cancels the pending gesture.
The demo chord is explanatory; real OX must resolve its installed key bindings.

Additional controls expose subset stack, temporary zoom, eligible View transfer,
hide/show, tag editing, scoped filtering/grouping, occurrence fold, small canvas
heights, JSON commands and snapshot import/export. Derived bucket actions edit
the grouping rule. Sidebar folding does not alter the model or canvas.

A one-row canvas leaves the Work's own name. Zero rows have no positive body or
input target. Outer Scope contexts omitted for space remain in the sidebar.
This demonstrates geometry/interaction intent; actual OX cell/IME/draft behavior
requires separate native qualification.

## Build on an authorized host

```sh
cargo build -p monolex-model --release --locked
cargo build -p monolex-model-web --target wasm32-unknown-unknown --release --locked
python3 scripts/build_simulator.py --wasm /absolute/model.wasm \
  --output /absolute/monolex-model-simulator.html \
  --source-label exact-source-snapshot --source-revision actual-commit-or-digest
PLAYWRIGHT_MODULE=/absolute/playwright-core node scripts/test_simulator.cjs \
  /absolute/monolex-model-simulator.html /absolute/new-results /absolute/monolex-model
```

Run these only on the approved host with source/command/result retention.
The manifest records source file hashes, source label/revision, Wasm hash and HTML
hash. Browser checks drive actual Chrome drag/keys/controls and compare exported
state and frames with the matching native CLI. A screenshot alone is not proof.

Historical v0.1/v0.2 HTML and evidence remain retained at their original dates.
Current source, native results and browser results are recorded in the v3 evidence
cohort. No global installation, public release or native session adoption follows.
