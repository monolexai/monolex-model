# Migration inputs

`v1.json` is an explicit v1-format fixture (source declarations, Group membership, manual layout and focus).
`v2-cross-scope.json` is the unchanged actual v0.2 CLI snapshot from design research `20261106/probe-2/ordinary.json`. It preserves the counterexample where placement moved a Work below a different semantic Group wrapper. Migration must report normalization without changing membership, IDs or source bindings.
