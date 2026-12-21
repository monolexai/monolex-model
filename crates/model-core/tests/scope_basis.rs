mod common;
use common::*;
use monolex_model_core::*;
use serde_json::json;
use std::collections::BTreeSet;

#[test]
fn k05_each_basis_preserves_scope_eligibility_without_foreign_work() {
    let mut s = fixture();
    run(
        &mut s,
        json!({"op":"view.scope","view":"main","scope":{"kind":"workspace","id":"mac"}}),
    );
    for basis in [
        json!({"kind":"flat"}),
        json!({"kind":"origin"}),
        json!({"kind":"group","id":"ui"}),
        json!({"kind":"organization"}),
    ] {
        run(
            &mut s,
            json!({"op":"view.basis","view":"main","basis":basis}),
        );
        assert_eq!(
            view_tabs(&s, &s.views["main"])
                .unwrap()
                .into_iter()
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(["a".to_string(), "b".to_string()])
        );
        let f = frame(&s, 200, 80);
        assert!(f["placements"].get("c").is_none());
    }
}

#[test]
fn k06_shared_occurrence_fold_is_local_and_stable_across_reorder() {
    let mut s = fixture();
    run(
        &mut s,
        json!({"op":"relation.link","parent":{"kind":"group","id":"ui"},"member":{"kind":"group","id":"api"}}),
    );
    let a = anchor(&s, workspace("mac"), group("api"));
    let b = anchor(&s, Container::Group { id: "ui".into() }, group("api"));
    assert_ne!(a, b);
    run(
        &mut s,
        json!({"op":"view.fold_occurrence","view":"main","anchor":a,"folded":true}),
    );
    run(
        &mut s,
        json!({"op":"project.order_workspaces","project":"p","workspaces":["win","mac"]}),
    );
    assert_eq!(anchor(&s, workspace("mac"), group("api")), a);
    assert_eq!(
        anchor(&s, Container::Group { id: "ui".into() }, group("api")),
        b
    );
    assert!(s.view_surface("main").folded.contains(&a));
    assert!(!s.view_surface("main").folded.contains(&b));
}

#[test]
fn surface_focus_fold_and_zoom_do_not_rewrite_saved_recipe() {
    let mut s = fixture();
    let recipe = s.views["main"].clone();
    let a = anchor(&s, workspace("mac"), group("api"));
    run(
        &mut s,
        json!({"op":"view.fold_occurrence","view":"main","anchor":a,"folded":true}),
    );
    run(&mut s, json!({"op":"view.focus","view":"main","tab":"b"}));
    run(&mut s, json!({"op":"view.zoom","view":"main","tab":"b"}));
    assert_eq!(s.views["main"], recipe);
    assert_eq!(
        project_display(&s, 200, 80)
            .unwrap()
            .placements()
            .keys()
            .cloned()
            .collect::<Vec<_>>(),
        ["b"]
    );
}

#[test]
fn derived_rules_have_distinct_stable_provenance_not_tag_mutation_authority() {
    let mut s = fixture();
    let rules = json!({"op":"view.rules","view":"main","filters":[],"grouping":[{"scope":{"kind":"group","id":"api"},"tags":["urgent","review"]}]});
    run(&mut s, rules.clone());
    let tree = structure(&s, &s.views["main"]).unwrap();
    let group = tree.reference(&workspace("mac"), &group("api")).unwrap();
    let bucket = &group.children[0];
    assert!(bucket.derived);
    assert!(bucket.edge_parent.is_none());
    assert!(
        matches!(&bucket.role,ScopeRole::Derived{rule} if rule==&s.views["main"].policy.grouping[0].id)
    );
    let before = s.clone();
    run(&mut s, rules);
    assert_eq!(s, before);
}

#[test]
fn moving_an_edge_of_a_shared_parent_remaps_every_removed_occurrence() {
    let mut s = fixture();
    run(
        &mut s,
        json!({"op":"relation.link","parent":{"kind":"workspace","id":"win"},"member":{"kind":"group","id":"api"}}),
    );
    run(
        &mut s,
        json!({"op":"group.create","id":"nested","name":"Nested"}),
    );
    run(
        &mut s,
        json!({"op":"relation.link","parent":{"kind":"group","id":"api"},"member":{"kind":"group","id":"nested"}}),
    );
    run(
        &mut s,
        json!({"op":"relation.link","parent":{"kind":"group","id":"nested"},"member":{"kind":"tab","id":"a"}}),
    );
    let tree = structure(&s, &s.views["main"]).unwrap();
    let parent = Container::Group { id: "api".into() };
    let old: Vec<_> = tree
        .references(&parent, &group("nested"))
        .iter()
        .map(|n| n.anchor.clone())
        .collect();
    assert_eq!(old.len(), 2);
    for a in &old {
        run(
            &mut s,
            json!({"op":"view.fold_occurrence","view":"main","anchor":a,"folded":true}),
        );
    }
    run(
        &mut s,
        json!({"op":"relation.move","from":{"kind":"group","id":"api"},"to":{"kind":"group","id":"ui"},"member":{"kind":"group","id":"nested"}}),
    );
    for a in old {
        assert!(!s.view_surface("main").folded.contains(&a));
    }
    let new = anchor(&s, Container::Group { id: "ui".into() }, group("nested"));
    assert!(s.view_surface("main").folded.contains(&new));
}
