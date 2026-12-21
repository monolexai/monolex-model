mod common;
use common::*;
use monolex_model_core::*;
use serde_json::json;

#[test]
fn k01_move_workspace_edge_preserves_original_resource_and_group_contents() {
    let mut s = fixture();
    let original = s.tabs.clone();
    let groups = s.groups.clone();
    let key = original_resource_key(&s, "a", BindingKind::Pty).unwrap();
    let old = anchor(&s, workspace("mac"), group("api"));
    run(
        &mut s,
        json!({"op":"view.fold_occurrence","view":"main","anchor":old,"folded":true}),
    );
    run(
        &mut s,
        json!({"op":"relation.move","from":{"kind":"workspace","id":"mac"},"to":{"kind":"workspace","id":"win"},"member":{"kind":"group","id":"api"}}),
    );
    assert!(workspace_tabs(&s, "mac").unwrap().is_empty());
    assert_eq!(workspace_tabs(&s, "win").unwrap(), ["c", "d", "a", "b"]);
    assert_eq!(s.tabs, original);
    assert_eq!(s.groups, groups);
    assert_eq!(
        original_resource_key(&s, "a", BindingKind::Pty).unwrap(),
        key
    );
    let new = anchor(&s, workspace("win"), group("api"));
    assert!(s.view_surface("main").folded.contains(&new));
    assert!(!s.view_surface("main").folded.contains(&old));
    let f = frame(&s, 240, 100);
    assert_eq!(f["placements"]["a"]["workspace"], "mac");
}

#[test]
fn k02_other_incoming_edges_survive_shared_group_move() {
    let mut s = fixture();
    run(
        &mut s,
        json!({"op":"relation.link","parent":{"kind":"group","id":"ui"},"member":{"kind":"group","id":"api"}}),
    );
    let others = s.groups.clone();
    let works = s.tabs.clone();
    run(
        &mut s,
        json!({"op":"relation.move","from":{"kind":"workspace","id":"mac"},"to":{"kind":"workspace","id":"win"},"member":{"kind":"group","id":"api"}}),
    );
    assert_eq!(s.groups, others);
    assert_eq!(s.tabs, works);
    let f = project_display(&s, 240, 100).unwrap();
    assert_eq!(f.placements().len(), 4);
    assert_eq!(
        f.contexts()
            .values()
            .filter(|c| c.work.as_deref() == Some("a"))
            .count(),
        1
    );
}

#[test]
fn k03_move_noop_reorder_existing_destination_and_atomic_refusal() {
    let mut s = fixture();
    let same = json!({"op":"relation.move","from":{"kind":"workspace","id":"mac"},"to":{"kind":"workspace","id":"mac"},"member":{"kind":"group","id":"api"},"at":0});
    let before = s.clone();
    run(&mut s, same);
    assert_eq!(s, before);
    run(
        &mut s,
        json!({"op":"relation.link","parent":{"kind":"workspace","id":"win"},"member":{"kind":"group","id":"api"}}),
    );
    run(
        &mut s,
        json!({"op":"relation.move","from":{"kind":"workspace","id":"mac"},"to":{"kind":"workspace","id":"win"},"member":{"kind":"group","id":"api"},"at":0}),
    );
    assert_eq!(
        s.workspaces["win"].members,
        vec![
            Member::Group { id: "api".into() },
            Member::Group { id: "ui".into() }
        ]
    );
    let before = s.clone();
    let bad = command(
        json!({"op":"relation.move","from":{"kind":"workspace","id":"win"},"to":{"kind":"workspace","id":"mac"},"member":{"kind":"group","id":"api"},"at":5}),
    );
    assert_eq!(
        apply(&s, &[bad]).unwrap_err().code,
        "invalid_position"
    );
    assert_eq!(s, before);
    let missing = command(
        json!({"op":"relation.move","from":{"kind":"workspace","id":"mac"},"to":{"kind":"workspace","id":"win"},"member":{"kind":"group","id":"api"}}),
    );
    assert_eq!(
        apply(&s, &[missing]).unwrap_err().code,
        "not_a_member"
    );
    assert_eq!(s, before);
}

#[test]
fn k04_leaving_scope_never_switches_scope_or_selects_another_input_target() {
    let mut s = fixture();
    run(
        &mut s,
        json!({"op":"view.scope","view":"main","scope":{"kind":"workspace","id":"mac"}}),
    );
    run(
        &mut s,
        json!({"op":"relation.move","from":{"kind":"workspace","id":"mac"},"to":{"kind":"workspace","id":"win"},"member":{"kind":"group","id":"api"}}),
    );
    assert_eq!(
        s.views["main"].scope,
        Selection::Workspace { id: "mac".into() }
    );
    assert!(s.view_surface("main").focus.is_none());
    assert!(project_display(&s, 100, 40)
        .unwrap()
        .placements()
        .is_empty());
    assert_eq!(workspace_tabs(&s, "win").unwrap(), ["c", "d", "a", "b"]);
}

#[test]
fn a_late_failure_and_reference_cycle_restore_the_whole_transaction() {
    let s = fixture();
    let before = serde_json::to_vec(&s).unwrap();
    let ops = [
        command(
            json!({"op":"relation.move","from":{"kind":"workspace","id":"mac"},"to":{"kind":"workspace","id":"win"},"member":{"kind":"group","id":"api"}}),
        ),
        command(
            json!({"op":"relation.link","parent":{"kind":"group","id":"api"},"member":{"kind":"group","id":"dev"}}),
        ),
    ];
    assert_eq!(apply(&s, &ops).unwrap_err().code, "group_cycle");
    assert_eq!(serde_json::to_vec(&s).unwrap(), before);
}

#[test]
fn authored_project_order_and_empty_workspace_survive_without_groups() {
    let mut s = fixture();
    run(
        &mut s,
        json!({"op":"project.order_workspaces","project":"p","workspaces":["win","mac"]}),
    );
    assert_eq!(
        selected_tabs(&s, &Selection::Project { id: "p".into() }).unwrap(),
        ["c", "d", "a", "b"]
    );
    run(
        &mut s,
        json!({"op":"relation.unlink","parent":{"kind":"workspace","id":"mac"},"member":{"kind":"group","id":"api"}}),
    );
    assert_eq!(
        workspace_tabs(&s, "mac").unwrap(),
        ["a", "b"],
        "unorganized Work falls back to its source"
    );
    assert_eq!(s.projects["p"].workspaces, ["win", "mac"]);
}
