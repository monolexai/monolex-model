mod common;
use common::*;
use monolex_model_core::*;
use serde_json::{json, Value};

#[test]
fn k07_actual_v2_counterexample_normalizes_only_semantic_wrappers() {
    let raw = include_bytes!("fixtures/v2-cross-scope.json");
    let before: Value = serde_json::from_slice(raw).unwrap();
    let migrated = migrate_snapshot(raw).unwrap();
    let after = serde_json::to_value(&migrated.state).unwrap();
    assert!(!migrated.report.normalized_scopes.is_empty());
    for field in ["tabs", "groups", "tags", "taggings"] {
        assert_eq!(after[field], before[field], "{field}");
    }
    for (id, w) in before["workspaces"].as_object().unwrap() {
        assert_eq!(after["workspaces"][id]["source"], w["source"]);
        assert!(after["workspaces"][id]["members"]
            .as_array()
            .unwrap()
            .is_empty());
    }
    let effective = effective_view(&migrated.state, &migrated.state.views["main"]).unwrap();
    assert!(
        effective.notices.is_empty(),
        "normalization was explicit in migration"
    );
    assert_eq!(effective.layout.unwrap().tabs().len(), 4);
    let encoded = serde_json::to_vec(&migrated.state).unwrap();
    assert_eq!(decode_snapshot(&encoded).unwrap(), migrated.state);
}

#[test]
fn k08_legacy_group_workspace_assignment_is_never_invented() {
    let mut s = migrate_snapshot(include_bytes!("fixtures/v1.json"))
        .unwrap()
        .state;
    assert!(s.workspaces["source"].members.is_empty());
    assert_eq!(
        s.projects["p"].groups.iter().cloned().collect::<Vec<_>>(),
        ["g"]
    );
    run(
        &mut s,
        json!({"op":"relation.link","parent":{"kind":"workspace","id":"source"},"member":{"kind":"group","id":"g"}}),
    );
    assert_eq!(
        s.workspaces["source"].members,
        [Member::Group { id: "g".into() }]
    );
    assert_eq!(s.tabs["work"].workspace, "source");
}

#[test]
fn k13_stale_recipe_scope_is_normalized_without_writing_the_recipe() {
    let mut s = fixture();
    let recipe = effective_view(&s, &s.views["main"])
        .unwrap()
        .layout
        .unwrap();
    run(
        &mut s,
        json!({"op":"layout.set","view":"main","layout":recipe}),
    );
    run(
        &mut s,
        json!({"op":"relation.move","from":{"kind":"group","id":"api"},"to":{"kind":"group","id":"ui"},"member":{"kind":"tab","id":"a"}}),
    );
    let stored = s.clone();
    let effective = effective_view(&s, &s.views["main"]).unwrap();
    assert!(!effective.notices.is_empty());
    assert_eq!(project_display(&s, 240, 100).unwrap().placements().len(), 4);
    assert_eq!(s, stored);
    assert!(query(&s, &Query::Summary).is_ok());
}

#[test]
fn original_bytes_reject_duplicate_entities_and_duplicate_version() {
    for bytes in [br#"{"schema_version":3,"schema_version":3}"#.as_slice(),br#"{"schema_version":1,"revision":0,"projects":{"x":{"id":"x","name":"a","workspaces":[],"groups":[]},"x":{"id":"x","name":"b","workspaces":[],"groups":[]}},"workspaces":{},"tabs":{},"groups":{},"views":{}}"#.as_slice()]{assert!(decode_snapshot(bytes).is_err());}
}

#[test]
fn source_tuple_spelling_and_explicit_association_do_not_infer_aliases() {
    let mut s = fixture();
    run(
        &mut s,
        json!({"op":"workspace.register","id":"opaque","name":"Unicode","source":{"machine":"a:b","owner":"c/界","topology":"custom-v1","native_workspace":"w/α:β"}}),
    );
    run(
        &mut s,
        json!({"op":"tab.register","id":"pty","workspace":"opaque","title":"Same title","kind":"terminal"}),
    );
    run(
        &mut s,
        json!({"op":"tab.register","id":"chat","workspace":"opaque","title":"Same title","kind":"conversation"}),
    );
    run(
        &mut s,
        json!({"op":"tab.bind","id":"pty","binding":{"kind":"pty","system":"s:/界","native_id":"id:/α"}}),
    );
    run(
        &mut s,
        json!({"op":"tab.bind","id":"chat","binding":{"kind":"conversation","system":"s:/界","native_id":"id:/α"}}),
    );
    assert_ne!(
        original_resource_key(&s, "pty", BindingKind::Pty).unwrap(),
        original_resource_key(&s, "chat", BindingKind::Conversation).unwrap()
    );
    assert_eq!(
        decode_snapshot(&serde_json::to_vec(&s).unwrap()).unwrap(),
        s
    );
    let original = s.tabs.len();
    run(
        &mut s,
        json!({"op":"tab.bind","id":"pty","binding":{"kind":"conversation","system":"confirmed","native_id":"association"}}),
    );
    assert_eq!(s.tabs["pty"].bindings.len(), 2);
    assert_eq!(s.tabs.len(), original);
    assert!(serde_json::from_value::<Command>(json!({"op":"tab.bind","id":"pty","binding":{"kind":"unknown","system":"s","native_id":"id"}})).is_err());
}
