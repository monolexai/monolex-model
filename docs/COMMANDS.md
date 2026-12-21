# Command guide

Every state path is explicit. Use an independent experiment directory, not a
Monolex or provider database. A source address is declared metadata only.

| Family | Commands |
| --- | --- |
| Discovery | `--help`, `--version`, `commands`, `schema [all\|state\|command\|query]` |
| Demo | `demo` creates the sample at a new explicit `--state` path |
| Display | `display --cols 120 --rows 36 [--metrics FILE]` returns one active display and its work-to-body map |
| Tags | `tag create ID [--name NAME]`, `rename ID NAME`, `remove ID`, `list`, `attach TAG --kind KIND --subject ID`, `detach TAG ...` |
| State | `state init\|show\|summary\|validate`, `state export --out FILE`, `state import --from FILE` |
| Candidate | `preview --file FILE [--cols N --rows N] [--metrics FILE]`, `surface` |
| JSON | `apply --file FILE`, `batch --file FILE`, `query --file FILE` (`-` means stdin) |
| Project | `project create ID [--name NAME]`, `rename ID NAME`, `list`, `show ID`, `remove ID` |
| Project links | `project link-workspace P W`, `unlink-workspace P W`, `link-group P G`, `unlink-group P G` |
| Organization | `relation link/unlink --parent-kind workspace\|group --parent ID --tab T\|--child-group G`, `relation move --from-kind KIND --from ID --to-kind KIND --to ID ... [--at N]` |
| Workspace | `workspace register ID --machine M --owner O --topology T --native-id W [--name NAME]`, `rename ID NAME`, `list`, `show ID`, `remove ID` |
| Workspace members | `workspace add W --tab T\|--child-group G [--at N]`, `remove-member W ...`, `move-member FROM TO ... [--at N]` |
| Tab | `tab register ID --workspace W [--title TITLE] [--kind terminal\|conversation\|document]`, `rename ID TITLE`, `list`, `show ID`, `remove ID` |
| Tab bindings | `tab bind ID --kind pty\|conversation\|document --system SYSTEM --native-id ID`, `tab unbind ID --kind KIND` |
| Group | `group create ID [--name NAME]`, `rename ID NAME`, `purpose ID TEXT`, `list`, `show ID`, `resolve ID`, `remove ID` |
| Group members | `group add G --tab T\|--child-group G2 [--at N]`, `remove-member G ...`, `move-member FROM TO ... [--at N]` |
| View | `view create ID [--name NAME] SELECTION`, `select ID SELECTION`, `rename ID NAME`, `list`, `show ID`, `remove ID` |
| Scope and basis | `view scope VIEW SELECTION`, `view basis VIEW organization\|origin\|flat\|group [--group G]`, `view tree VIEW` |
| Surface | `view fold-occurrence VIEW ANCHOR [--unfold]`, `view zoom VIEW [TAB]` (no TAB restores normal projection) |
| Active View | `view activate ID`, `view deactivate`, `view structure VIEW`, `view rules VIEW --file FILE`, `view fold VIEW --kind KIND --subject ID [--unfold]` |
| View visibility | `view hide VIEW TAB`, `show-tab VIEW TAB`, `focus VIEW TAB` |
| Layout | `layout split VIEW TAB --beside TARGET [--axis horizontal\|vertical] [--ratio 500] [--before]`, alias `move` |
| Layout | `layout swap VIEW FIRST SECOND`, `stack VIEW TAB...`, `resize VIEW --path /0/1 --ratio 600` |
| Context/transfer | `layout move-context VIEW ANCHOR --beside TAB [--axis AXIS] [--ratio N] [--before]`, `layout transfer FROM TO TAB [--activate]` |
| Layout | `layout detach VIEW TAB --new-view NEW [--name NAME]`, `set VIEW --file FILE` |

SELECTION is exactly one of `--tabs A B`, `--group G`, `--workspace W`,
`--project P`, or `--empty`. The compatibility `view select` command resets organization basis and hidden intent; `view scope` changes scope only.

`--at N` is zero-based. A move's insertion position is measured after removal.
A ratio is the first child's share in thousandths, from 1 to 999. Horizontal
splits are left/right; vertical splits are top/bottom. Layout paths address
split children 0/1 or stack child indices; `/` addresses the root. A stale
interactive caller should supply `--expect-revision` when using a path.

Layout detach moves only the placement: it hides that tab in the original view
and creates a saved View of the same tab. Activate it to replace the current
display. It works for the final placement too.
Stack takes a nonempty unique subset of placed Works, preserving the others. Layout set takes a typed
layout tree (or `null` for an empty view) and must place exactly the nonhidden
selection. Surface focus activates the necessary derived stack path without rewriting the recipe.

Native bindings keep opaque identifiers and their original source spelling.
They have no connection, liveness, input or termination authority. Removing a
project link, group, view or model tab never contacts a native owner.

## JSON examples

```json
{"op":"group.add","group":"development","member":{"kind":"group","id":"review"}}
```

```json
{"op":"view.create","id":"comparison","name":"Comparison","selection":{"kind":"tabs","ids":["a","b"]}}
```

```json
{"op":"view.show","id":"comparison"}
```

Use the first two with `apply`, the last with `query`. `commands --json` gives
the full CLI tree plus the exact typed core command and query schemas. A command
name in the schema is the authoritative JSON spelling; CLI words use hyphens.

## v3 organization and candidate example

```json
{"op":"relation.move","from":{"kind":"workspace","id":"mac"},"to":{"kind":"workspace","id":"win"},"member":{"kind":"group","id":"api"}}
```

Save one command or an array in `move.json` and call `preview --file move.json
--cols 160 --rows 60`. The returned state/frame is unpublished; committing that
same command at the expected revision produces the same result. A source file
read or preview never contacts a native owner.

A v1/v2 model file is readable, but ordinary mutation refuses it. Use `--state
NEW.json state import --from ORIGINAL.json` and inspect the migration report.

Metrics JSON accepts `default_work`, per-Work `work`, `scope_rows` and per-anchor
`contexts`. Work measurements contain `workzone_rows`, `minimum_workzone_rows`,
`preferred_body_cols` and `preferred_body_rows`; omitted fields use the demo
defaults. Real renderer values must come from that renderer during adoption.

`display.neighbor` accepts the same optional measurement object as `display.show`.
Library renderers can call `DisplayFrame::neighbor` on the actual published frame;
this avoids recomputing navigation with different dimensions or defaults.
The `monolex-model` name denotes the work-structure model, not monoWorkspace's AI
model/harness selection commands.
