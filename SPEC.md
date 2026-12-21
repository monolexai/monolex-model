# Offline work model v3

## Domain and identity

`Project { id, name, workspaces: Vec<Id>, groups }` selects ordered Workspaces.
The legacy `groups` set remains metadata for lossless migration; it is not a
substitute for Workspace organization. Workspaces may be referenced by more than
one Project.

`Workspace { id, name, source, members: Vec<Member> }` contains an immutable source
declaration and an authored ordered organization. `Member` is `Tab { id }` or
`Group { id }`. `Group { id, name, purpose, members }` has ordered references,
including shared subgroups. Every direct member is unique; cycles are refused.
Group path depth is at most 32; entity, command and derived-node budgets are
explicit constants in `model.rs`. Names and positions never identify objects.

`Tab { id, workspace, title, kind, bindings }` is the Work. Its Workspace is its
original source, not its current organization. A native declaration is keyed by
full WorkspaceSource, binding kind, system and native ID. The same native ID in
different sources is valid; duplicate full declarations are refused.

Tags attach explicitly to any supported Subject: Project, Workspace, Group,
Tab, View or Tag. A branch filter does not copy or inherit tags.

## Eligibility

Let `R(member)` be ordered, deduplicated Work expansion. Let `O` be the union of
`R` over all authored Workspace members.

```text
loose(w)    = original-source Works of w whose IDs are not in O
eligible(w) = stable_unique(flat_map(R, w.members) ++ loose(w))
eligible(p) = stable_unique(flat_map(eligible, p.workspaces))
eligible(g) = ordered DFS expansion of Group g
eligible(explicit) = the given unique Work list
```

A Group moved from X to Y therefore selects its original-source-X Works in Y.
They do not reappear as loose Works in X unless no Workspace explicitly organizes
them. Other incoming references and Group contents remain intact.

A compound `relation.move` removes and inserts before one reconciliation. Same
parent with no position is a no-op. Positions refer to the list after removal.
Existing destinations are reused; only an explicit position reorders them. Any
missing source, out-of-range position, cycle or later batch failure is atomic.

## View and surface

`View { id, name, scope, basis, hidden, layout, policy }` is a recipe. Scope is
Project/Workspace/Group/explicit Tabs. Basis is organization/origin/Group/flat.
A Group basis wraps only its admitted Works under that Group; remaining eligible
Works stay under the View's scope. It cannot relabel them as Group members.
Filters and grouping operate after scope/basis. Grouping has stable rule IDs and
preserves a derived role through StructureNode, Layout and DisplayContext.

`State.surface { active_view, views }` holds per-View focus, occurrence fold and
expand overrides, zoom and preferred occurrences. Fold/zoom/focus do not rewrite
the saved recipe. Preview exists only as a returned candidate, never a saved
second state owner. Explicit hidden intent survives a temporary scope change.

Anchors are canonical typed path tuples rooted in View and scope identity, not
indices or labels. Reordering retains anchors. Semantic moves remap removed
paths; shared other paths stay untouched. An existing destination's override
wins. Derived buckets identify their rule; default bucket actions edit the rule.

## Placement and projection

Layout consists of Work leaves, Split, Stack and typed Scope wrappers. Split is
geometry, not a new domain Group. Stored Scope anchors are stable. A manual
recipe may contain dormant Work references outside the current eligible set;
projection prunes them without destroying the saved arrangement.

Semantic Scope contents must be a subset of that Scope's eligible Works.
Placement-only cross-Scope moves promote the target boundary until a valid
common context admits both. Invalid swaps refuse. Context moves retain anchors;
subset stacking affects only its explicit subset. Detach creates a saved View
and hides that Work in the source View. Transfer requires an already eligible
destination. Neither operation duplicates a current body or changes sources.

`effective_view` derives the current arrangement. Stale semantic wrappers are
removed with notices without rewriting authored membership or the stored recipe.
A projection budget failure is local to that View, not corruption of all model
data. `state.preview` uses the same transaction and projector as commit.

`DisplayFrame.placements` is a private, serialize-only partial function
`WorkId -> Placement`. Each positive body has one own Workzone and a name in its
last row. Renderer measurements are input; the default 24x4 preferred body is a
simulation value. When space is insufficient, projection selects one path and
omits outer ancestors to preserve a positive selected Work body if it fits.
One row is identity-only. Zero cells generate no positive body or input target.
Widening recomputes from the original recipe. No viewport operation writes state.

## Transaction, codec and adapter boundaries

`apply` validates the source, clones it, mutates/reconciles/validates every
command, then advances one revision if the final state differs. Revision is
bounded to the interoperable exact JSON integer range. No-op batches do not
advance. Expected revision is checked before any candidate command.

The raw-byte v1/v2/v3 decoder preserves duplicate-key rejection. Migration keeps
IDs, original sources/bindings, Group members, explicit tags and legacy Project
Group references. It invents no Workspace organization edges. Legacy Workspace
set order becomes deterministic ID order. Invalid manual semantic wrappers are
normalized with a report; structural layouts are recalculated. Legacy folds map
to known occurrences, with a bounded fallback for a projection budget failure.

CLI: one explicit file, 16 MiB bound, cooperative lock, atomic publication.
Legacy mutation requires a new-file import. Wasm: 4 MiB request/8 MiB response,
no external imports, refusal returns no replacement state. Browser inputs,
keyboard and drag construct the same typed core intents.

The core has no filesystem, process, network, clock or native I/O. Logical
focus is not native input admission. Availability, draft custody, PTY resize,
source owner resolution and real renderer cell/hit/input contracts belong to
later existing-owner adapters. This model does not run a Herdr parser or take
over native sessions.
