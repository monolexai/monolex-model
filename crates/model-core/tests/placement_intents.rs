mod common;
use common::*;
use monolex_model_core::*;
use serde_json::{json, Value};

#[test]
fn k09_preview_is_exact_commit_for_same_group_cross_group_and_context_moves() {
    let mut s = fixture();
    let a = anchor(&s, workspace("mac"), group("api"));
    for op in [
        json!({"op":"layout.split","view":"main","tab":"a","beside":"b","axis":"horizontal","ratio_millis":500}),
        json!({"op":"layout.split","view":"main","tab":"a","beside":"c","axis":"vertical","ratio_millis":500}),
        json!({"op":"layout.move_context","view":"main","anchor":a,"beside":"c","axis":"horizontal","ratio_millis":500}),
    ] {
        let s0 = fixture();
        let command = command(op);
        let preview = query(
            &s0,
            &Query::Preview {
                commands: vec![command.clone()],
                cols: 200,
                rows: 80,
                metrics: None,
            },
        )
        .unwrap();
        let applied = apply(&s0, &[command]).unwrap();
        assert_eq!(
            preview["state"],
            serde_json::to_value(&applied.state).unwrap()
        );
        assert_eq!(preview["frame"], frame(&applied.state, 200, 80));
        assert_eq!(applied.state.tabs, s0.tabs);
        assert_eq!(applied.state.groups, s0.groups);
        assert!(effective_view(&applied.state, &applied.state.views["main"])
            .unwrap()
            .notices
            .is_empty());
        assert_eq!(preview["frame"]["placements"].as_object().unwrap().len(), 4);
        s = applied.state;
    }
    validate(&s).unwrap();
}

#[test]
fn self_context_move_is_a_true_noop_and_subset_stack_preserves_other_work() {
    let mut s = fixture();
    let a = anchor(&s, workspace("mac"), group("api"));
    let before = s.clone();
    run(
        &mut s,
        json!({"op":"layout.move_context","view":"main","anchor":a,"beside":"a","axis":"horizontal","ratio_millis":500}),
    );
    assert_eq!(s, before);
    run(
        &mut s,
        json!({"op":"layout.stack","view":"main","tabs":["a","b"]}),
    );
    let f = frame(&s, 200, 80);
    assert_eq!(f["placements"].as_object().unwrap().len(), 3);
    assert!(f["placements"].get("c").is_some() && f["placements"].get("d").is_some());
    assert_eq!(s.tabs, before.tabs);
    assert_eq!(s.groups, before.groups);
}

fn nested() -> State {
    let mut s = fixture();
    for i in 0..6 {
        run(
            &mut s,
            json!({"op":"group.create","id":format!("n{i}"),"name":format!("단계{i}界")}),
        );
    }
    for i in 0..5 {
        run(
            &mut s,
            json!({"op":"relation.link","parent":{"kind":"group","id":format!("n{i}")},"member":{"kind":"group","id":format!("n{}",i+1)}}),
        );
    }
    run(
        &mut s,
        json!({"op":"relation.link","parent":{"kind":"group","id":"n5"},"member":{"kind":"tab","id":"a"}}),
    );
    run(
        &mut s,
        json!({"op":"view.scope","view":"main","scope":{"kind":"group","id":"n0"}}),
    );
    s
}

#[test]
fn k10_nested_frontier_preserves_work_body_at_sixteen_fifteen_and_eight_rows() {
    let s = nested();
    let before = s.clone();
    for rows in [16, 15, 8, 2] {
        let f = project_display(&s, 80, rows).unwrap();
        assert!(f.placements()["a"].body.rows > 0, "{rows}");
        assert_eq!(f.input_target(), Some("a"));
        assert!(!f.omitted_contexts().is_empty());
    }
    assert_eq!(s, before);
}

#[test]
fn k11_one_row_is_identity_only_zero_cells_have_no_input_or_body() {
    let s = nested();
    let f = project_display(&s, 10, 1).unwrap();
    assert!(f.placements().is_empty());
    assert!(f.input_target().is_none());
    let work = f
        .contexts()
        .values()
        .find(|c| c.work.as_deref() == Some("a"))
        .unwrap();
    assert!(work.identity_only);
    assert_eq!(work.identity.unwrap().y, 0);
    assert_eq!(work.name, s.tabs["a"].title);
    for (cols, rows) in [(0, 0), (80, 0), (0, 20)] {
        let f = project_display(&s, cols, rows).unwrap();
        assert!(f.placements().is_empty());
        assert!(f.input_target().is_none());
    }
}

#[test]
fn renderer_measurements_change_only_projection_and_keep_own_name_last() {
    let s = nested();
    let before = s.clone();
    let mut metrics = DisplayMetrics::default();
    metrics.default_work.workzone_rows = 6;
    metrics.default_work.minimum_workzone_rows = 1;
    metrics.default_work.preferred_body_rows = 2;
    let f = project_display_measured(&s, 80, 8, &metrics).unwrap();
    let c = f.contexts().values().find(|c| c.work.is_some()).unwrap();
    assert_eq!(c.identity.unwrap().y, c.area.y + c.area.rows - 1);
    assert!(c.body.rows > 0);
    assert_eq!(s, before);
}

#[test]
fn k12_stale_candidate_and_late_failure_do_not_produce_a_candidate_state() {
    let s = fixture();
    let before = s.clone();
    let ops = vec![
        command(json!({"op":"tab.rename","id":"a","title":"temporary"})),
        command(json!({"op":"view.focus","view":"main","tab":"missing"})),
    ];
    let q = Query::Preview {
        commands: ops.clone(),
        cols: 80,
        rows: 24,
        metrics: None,
    };
    assert_eq!(query(&s, &q).unwrap_err().code, "revision_conflict");
    assert!(query(
        &s,
        &Query::Preview {
            commands: ops,
            cols: 80,
            rows: 24,
            metrics: None
        }
    )
    .is_err());
    assert_eq!(s, before);
}

#[test]
fn destination_view_needs_an_explicit_scope_and_can_be_activated_atomically() {
    let mut s = fixture();
    run(
        &mut s,
        json!({"op":"view.create","id":"win-only","name":"Windows","selection":{"kind":"workspace","id":"win"}}),
    );
    let refused = command(
        json!({"op":"layout.transfer","from":"main","to":"win-only","tab":"a","activate":true}),
    );
    assert_eq!(
        apply(&s, &[refused]).unwrap_err().code,
        "scope_transfer"
    );
    run(
        &mut s,
        json!({"op":"layout.transfer","from":"main","to":"project","tab":"a","activate":true}),
    );
    assert_eq!(s.surface.active_view.as_deref(), Some("project"));
    assert!(s.views["main"].hidden.contains("a"));
    let f: Value = frame(&s, 200, 80);
    assert_eq!(f["input_target"], "a");
}

#[test]
fn accepted_deep_stack_recipe_roundtrips_within_the_json_decoder_budget() {
    let mut s = fixture();
    let mut ids = vec!["a".to_string()];
    let mut layout = Layout::Tab { tab: "a".into() };
    for i in 0..55 {
        let id = format!("deep{i}");
        run(
            &mut s,
            json!({"op":"tab.register","id":id,"workspace":"mac","title":id,"kind":"document"}),
        );
        ids.push(id.clone());
        layout = Layout::Stack {
            children: vec![layout, Layout::Tab { tab: id }],
            active: 0,
        };
    }
    run(
        &mut s,
        json!({"op":"view.scope","view":"main","scope":{"kind":"tabs","ids":ids}}),
    );
    s = apply(
        &s,
        &[Command::LayoutSet {
            view: "main".into(),
            layout: Some(layout.clone()),
        }],
    )
    .unwrap()
    .state;
    assert_eq!(
        decode_snapshot(&serde_json::to_vec(&s).unwrap()).unwrap(),
        s
    );
    for i in 0..2 {
        layout = Layout::Stack {
            children: vec![
                layout,
                Layout::Tab {
                    tab: format!("excess{i}"),
                },
            ],
            active: 0,
        };
    }
    assert_eq!(validate_layout(&layout).unwrap_err().code, "layout_depth");
}

#[test]
fn measured_neighbor_uses_the_actual_compact_frame_not_default_geometry() {
    let s = fixture();
    assert!(display_neighbor(&s, 160, 60, "a", Direction::Right)
        .unwrap()
        .is_some());
    let mut metrics = DisplayMetrics::default();
    metrics.default_work.preferred_body_cols = 150;
    let f = project_display_measured(&s, 160, 60, &metrics).unwrap();
    assert_eq!(f.placements().len(), 1);
    assert_eq!(f.neighbor("a", Direction::Right), None);
    let result = query(
        &s,
        &Query::DisplayNeighbor {
            cols: 160,
            rows: 60,
            tab: "a".into(),
            direction: Direction::Right,
            metrics: Some(metrics),
        },
    )
    .unwrap();
    assert_eq!(result, Value::Null);
}
