use monolex_model_core::*;
use serde_json::json;
use std::collections::BTreeSet;

fn fixture() -> State {
    let ops: Vec<Command> =
        serde_json::from_str(include_str!("../../../examples/single-display.json")).unwrap();
    apply(&State::default(), &ops).unwrap().state
}
fn run(s: &mut State, c: Command) {
    *s = apply(s, &[c]).unwrap().state;
}
fn ids(frame: &DisplayFrame) -> BTreeSet<String> {
    frame.placements().keys().cloned().collect()
}
fn strings(xs: &[&str]) -> BTreeSet<String> {
    xs.iter().map(|s| s.to_string()).collect()
}
fn group(id: &str) -> Subject {
    Subject::Group { id: id.into() }
}
fn tab(id: &str) -> Subject {
    Subject::Tab { id: id.into() }
}
fn overlap(a: Rect, b: Rect) -> bool {
    a.x.max(b.x) < (a.x + a.cols).min(b.x + b.cols)
        && a.y.max(b.y) < (a.y + a.rows).min(b.y + b.rows)
}

#[test]
fn one_active_display_has_one_map_entry_and_one_body_per_work() {
    let mut s = fixture();
    let original = s.tabs.clone();
    let first = project_display(&s, 160, 60).unwrap();
    assert_eq!(ids(&first), strings(&["a", "b", "c", "d"]));
    run(
        &mut s,
        Command::ViewActivate {
            id: Some("project".into()),
        },
    );
    let next = project_display(&s, 160, 60).unwrap();
    assert_eq!(ids(&next), ids(&first));
    assert_eq!(s.tabs, original);
    let revision = s.revision;
    run(
        &mut s,
        Command::ViewActivate {
            id: Some("project".into()),
        },
    );
    assert_eq!(s.revision, revision);
    for id in next.placements().keys() {
        assert_eq!(
            next.contexts()
                .values()
                .filter(|c| c.work.as_ref() == Some(id))
                .count(),
            1
        );
    }
    run(&mut s, Command::ViewActivate { id: None });
    assert!(project_display(&s, 160, 60)
        .unwrap()
        .placements()
        .is_empty());
}

#[test]
fn repeated_source_references_and_tag_buckets_never_add_a_second_display() {
    let mut s = fixture();
    let tabs = s.tabs.clone();
    run(
        &mut s,
        Command::GroupAdd {
            group: "ui".into(),
            member: Member::Tab { id: "a".into() },
            at: None,
        },
    );
    run(
        &mut s,
        Command::TagAttach {
            tag: "review".into(),
            subject: tab("a"),
        },
    );
    run(
        &mut s,
        Command::ViewRules {
            view: "main".into(),
            filters: vec![],
            grouping: vec![GroupRule {
                id: String::new(),
                anchor: None,
                scope: group("api"),
                tags: strings(&["urgent", "review"]),
            }],
        },
    );
    let frame = project_display(&s, 240, 100).unwrap();
    assert_eq!(ids(&frame), strings(&["a", "b", "c", "d"]));
    assert_eq!(s.tabs, tabs);
    assert_eq!(
        frame
            .contexts()
            .values()
            .filter(|c| c.work.as_deref() == Some("a"))
            .count(),
        1
    );
    assert_eq!(
        effective_view(&s, &s.views["main"])
            .unwrap()
            .layout
            .unwrap()
            .tabs()
            .iter()
            .filter(|id| id.as_str() == "a")
            .count(),
        1
    );
}

#[test]
fn top_filter_keeps_paths_lower_grouping_stays_scoped_and_tags_do_not_inherit() {
    let mut s = fixture();
    let original = (s.tabs.clone(), s.groups.clone(), s.taggings.clone());
    run(
        &mut s,
        Command::ViewRules {
            view: "main".into(),
            filters: vec![FilterRule {
                anchor: None,
                scope: None,
                tags: strings(&["urgent"]),
                branch: false,
            }],
            grouping: vec![GroupRule {
                id: String::new(),
                anchor: None,
                scope: group("api"),
                tags: strings(&["urgent", "review"]),
            }],
        },
    );
    let f = project_display(&s, 160, 60).unwrap();
    assert_eq!(ids(&f), strings(&["a", "c"]));
    assert!(f.contexts().values().any(|c| c.subject == group("api")));
    assert!(f.contexts().values().any(|c| c.subject == group("ui")));
    assert_eq!(
        (s.tabs.clone(), s.groups.clone(), s.taggings.clone()),
        original
    );
    run(
        &mut s,
        Command::ViewRules {
            view: "main".into(),
            filters: vec![FilterRule {
                anchor: None,
                scope: Some(group("api")),
                tags: strings(&["urgent"]),
                branch: false,
            }],
            grouping: vec![],
        },
    );
    assert_eq!(
        ids(&project_display(&s, 160, 60).unwrap()),
        strings(&["a", "c", "d"])
    );
    run(
        &mut s,
        Command::ViewRules {
            view: "main".into(),
            filters: vec![FilterRule {
                anchor: None,
                scope: None,
                tags: strings(&["backend"]),
                branch: true,
            }],
            grouping: vec![],
        },
    );
    assert_eq!(
        ids(&project_display(&s, 160, 60).unwrap()),
        strings(&["a", "b"])
    );
    assert!(!s.taggings.contains(&Tagging {
        tag: "backend".into(),
        subject: tab("a")
    }));
}

#[test]
fn leaf_scoped_filter_can_remove_a_work_without_panicking_or_affecting_siblings() {
    let mut s = fixture();
    run(
        &mut s,
        Command::ViewRules {
            view: "main".into(),
            filters: vec![FilterRule {
                anchor: None,
                scope: Some(tab("b")),
                tags: strings(&["urgent"]),
                branch: false,
            }],
            grouping: vec![],
        },
    );
    assert_eq!(
        ids(&project_display(&s, 160, 60).unwrap()),
        strings(&["a", "c", "d"])
    );
}

#[test]
fn resize_and_compact_queries_do_not_mutate_layout_identity_or_domain() {
    let mut s = fixture();
    run(
        &mut s,
        Command::ViewFocus {
            view: "main".into(),
            tab: "b".into(),
        },
    );
    let before = s.clone();
    let large = project_display(&s, 160, 60).unwrap();
    let small = project_display(&s, 30, 18).unwrap();
    assert_eq!(small.input_target(), Some("b"));
    assert_eq!(small.placements().len(), 1);
    assert_ne!(large.placements()["b"].body, small.placements()["b"].body);
    assert_eq!(s, before);
    let restored = project_display(&s, 160, 60).unwrap();
    assert_eq!(
        serde_json::to_value(restored).unwrap(),
        serde_json::to_value(large).unwrap()
    );
}

#[test]
fn recursive_workzones_own_last_rows_and_bodies_are_disjoint_at_every_sample_size() {
    let s = fixture();
    for cols in [0, 1, 5, 12, 23, 40, 80, 121, 200] {
        for rows in [0, 1, 2, 3, 6, 12, 24, 41, 80] {
            let f = project_display(&s, cols, rows).unwrap();
            let placements: Vec<_> = f.placements().values().collect();
            for (i, p) in placements.iter().enumerate() {
                assert!(p.body.cols > 0 && p.body.rows > 0);
                let ctx = &f.contexts()[&p.context];
                assert_eq!(p.body, ctx.body);
                assert_eq!(p.tab, s.tabs[&p.tab].id);
                assert_eq!(p.bindings, s.tabs[&p.tab].bindings);
                for q in &placements[i + 1..] {
                    assert!(!overlap(p.body, q.body));
                }
            }
            for c in f.contexts().values() {
                assert_eq!(c.body.y + c.body.rows, c.workzone.y);
                assert_eq!(c.workzone.y + c.workzone.rows, c.area.y + c.area.rows);
                if let Some(id) = c.identity {
                    assert_eq!(id.y, c.area.y + c.area.rows - 1);
                    assert_eq!(id.rows, 1);
                    assert!(id.y >= c.workzone.y);
                }
                if let Some(parent) = &c.parent {
                    let p = &f.contexts()[parent];
                    assert!(c.area.x >= p.body.x && c.area.y >= p.body.y);
                    assert!(
                        c.area.x + c.area.cols <= p.body.x + p.body.cols
                            && c.area.y + c.area.rows <= p.body.y + p.body.rows
                    );
                }
            }
            if let Some(target) = f.input_target() {
                assert!(f.placements().contains_key(target));
            }
        }
    }
}

#[test]
fn hide_show_move_and_repeat_selection_keep_original_work_and_bindings() {
    let mut s = fixture();
    let original = (s.tabs.clone(), s.groups.clone());
    run(
        &mut s,
        Command::LayoutSplit {
            view: "main".into(),
            tab: "a".into(),
            beside: "c".into(),
            axis: Axis::Horizontal,
            ratio_millis: 500,
            before: false,
        },
    );
    run(
        &mut s,
        Command::ViewHide {
            view: "main".into(),
            tab: "a".into(),
        },
    );
    assert!(!project_display(&s, 200, 80)
        .unwrap()
        .placements()
        .contains_key("a"));
    run(
        &mut s,
        Command::ViewShow {
            view: "main".into(),
            tab: "a".into(),
        },
    );
    run(
        &mut s,
        Command::ViewFocus {
            view: "main".into(),
            tab: "a".into(),
        },
    );
    let before = s.clone();
    run(
        &mut s,
        Command::ViewFocus {
            view: "main".into(),
            tab: "a".into(),
        },
    );
    assert_eq!(s, before);
    assert_eq!((s.tabs.clone(), s.groups.clone()), original);
    assert_eq!(
        project_display(&s, 200, 80)
            .unwrap()
            .contexts()
            .values()
            .filter(|c| c.work.as_deref() == Some("a"))
            .count(),
        1
    );
}

#[test]
fn duplicate_raw_layout_and_same_native_resource_are_refused_atomically() {
    let s = fixture();
    let before = s.clone();
    let duplicate = Layout::Split {
        axis: Axis::Horizontal,
        ratio_millis: 500,
        first: Box::new(Layout::Tab { tab: "a".into() }),
        second: Box::new(Layout::Tab { tab: "a".into() }),
    };
    assert_eq!(
        apply(
            &s,
            &[Command::LayoutSet {
                view: "main".into(),
                layout: Some(duplicate)
            }]
        )
        .unwrap_err()
        .code,
        "duplicate_placement"
    );
    let alias = vec![
        Command::TabRegister {
            id: "alias".into(),
            workspace: "mac".into(),
            title: "Alias".into(),
            kind: TabKind::Terminal,
        },
        Command::TabBind {
            id: "alias".into(),
            binding: s.tabs["a"].bindings[0].clone(),
        },
    ];
    assert_eq!(
        apply(&s, &alias).unwrap_err().code,
        "duplicate_native_binding"
    );
    assert_eq!(s, before);
}

#[test]
fn wrong_scope_bad_tags_and_stale_transactions_cannot_publish_partial_state() {
    let s = fixture();
    assert_eq!(
        apply(
            &s,
            &[Command::TagAttach {
                tag: "missing".into(),
                subject: tab("a")
            }]
        )
        .unwrap_err()
        .code,
        "not_found"
    );
    let ops = [
        Command::TagRename {
            id: "urgent".into(),
            name: "First".into(),
        },
        Command::ViewFold {
            view: "main".into(),
            subject: tab("a"),
            folded: true,
        },
    ];
    assert_eq!(apply(&s, &ops).unwrap_err().code, "invalid_scope");
    assert_eq!(s.tags["urgent"].name, "긴급");
    assert_eq!(
        apply(&s, &[]).unwrap_err().code,
        "revision_conflict"
    );
}

#[test]
fn schema_one_migration_preserves_ids_and_never_invents_an_active_display() {
    let raw = include_bytes!("fixtures/v1.json");
    let restored = decode_snapshot(raw).unwrap();
    assert_eq!(restored.schema_version, 3);
    assert_eq!(restored.tabs["work"].workspace, "source");
    assert!(restored.workspaces["source"].members.is_empty());
    assert!(project_display(&restored, 80, 24)
        .unwrap()
        .placements()
        .is_empty());
    let mut wire: serde_json::Value = serde_json::from_slice(raw).unwrap();
    wire["active_view"] = json!("v");
    assert_eq!(
        decode_snapshot(&serde_json::to_vec(&wire).unwrap())
            .unwrap_err()
            .code,
        "schema_mismatch"
    );
}

#[test]
fn directional_navigation_is_derived_from_the_same_visible_rectangles() {
    let s = fixture();
    let next = display_neighbor(&s, 160, 60, "a", Direction::Right)
        .unwrap()
        .unwrap();
    let f = project_display(&s, 160, 60).unwrap();
    assert!(f.placements()[&next].body.x > f.placements()["a"].body.x);
    assert_eq!(
        display_neighbor(&s, 30, 18, "a", Direction::Right).unwrap(),
        None
    );
}

#[test]
fn workspace_tags_remain_a_filterable_project_path() {
    let mut s = fixture();
    let originals = s.tabs.clone();
    run(
        &mut s,
        Command::TagAttach {
            tag: "urgent".into(),
            subject: Subject::Workspace { id: "mac".into() },
        },
    );
    run(
        &mut s,
        Command::ViewRules {
            view: "project".into(),
            filters: vec![FilterRule {
                anchor: None,
                scope: None,
                tags: strings(&["urgent"]),
                branch: true,
            }],
            grouping: vec![],
        },
    );
    run(
        &mut s,
        Command::ViewActivate {
            id: Some("project".into()),
        },
    );
    let f = project_display(&s, 160, 60).unwrap();
    assert_eq!(ids(&f), strings(&["a", "b", "c"]));
    assert!(f
        .contexts()
        .values()
        .any(|c| c.subject == Subject::Workspace { id: "mac".into() }));
    assert_eq!(s.tabs, originals);
}
