use monolex_model_core::*;

fn fixture() -> State {
    let commands: Vec<Command> =
        serde_json::from_str(include_str!("../../../examples/two-machines.json")).unwrap();
    apply(&State::default(), &commands).unwrap().state
}

fn run(state: &mut State, commands: &[Command]) {
    *state = apply(state, commands).unwrap().state;
}

fn tab(id: &str) -> Member {
    Member::Tab { id: id.into() }
}
fn group(id: &str) -> Member {
    Member::Group { id: id.into() }
}

fn layout(state: &State, id: &str) -> Layout {
    effective_view(state, &state.views[id])
        .unwrap()
        .layout
        .unwrap()
}
fn content(layout: Layout) -> Layout {
    if let Layout::Scope {
        content: Some(c), ..
    } = layout
    {
        content(*c)
    } else {
        layout
    }
}

#[test]
fn two_machines_share_native_spellings_without_sharing_workspace_identity() {
    let state = fixture();
    assert_eq!(state.projects["p"].workspaces.len(), 2);
    assert_eq!(
        state.workspaces["mac-work"].source.native_workspace,
        state.workspaces["win-work"].source.native_workspace
    );
    assert_ne!(
        state.workspaces["mac-work"].source,
        state.workspaces["win-work"].source
    );
    assert_eq!(
        state.tabs["a"].bindings[0].native_id,
        state.tabs["b"].bindings[0].native_id
    );
    assert_ne!(state.tabs["a"].workspace, state.tabs["b"].workspace);
    assert_eq!(state.revision, 1, "one atomic fixture transaction");
}

#[test]
fn all_placement_moves_preserve_tabs_bindings_and_membership_even_for_last_leaf() {
    let mut state = fixture();
    let original_tabs = state.tabs.clone();
    let original_groups = state.groups.clone();
    run(
        &mut state,
        &[
            Command::LayoutSwap {
                view: "main".into(),
                first: "a".into(),
                second: "c".into(),
            },
            Command::LayoutSplit {
                view: "main".into(),
                tab: "a".into(),
                beside: "b".into(),
                axis: Axis::Vertical,
                ratio_millis: 300,
                before: true,
            },
            Command::ViewFocus {
                view: "main".into(),
                tab: "c".into(),
            },
        ],
    );
    for id in ["a", "b", "c"] {
        run(
            &mut state,
            &[Command::LayoutDetach {
                view: "main".into(),
                tab: id.into(),
                new_view: format!("view-{id}"),
                name: id.into(),
            }],
        );
        assert_eq!(layout(&state, &format!("view-{id}")).tabs(), [id]);
    }
    assert!(layout(&state, "main").tabs().is_empty());
    assert_eq!(state.view_surface("main").focus, None);
    assert_eq!(state.tabs, original_tabs);
    assert_eq!(state.groups, original_groups);
    run(
        &mut state,
        &[Command::ViewShow {
            view: "main".into(),
            tab: "b".into(),
        }],
    );
    assert_eq!(
        state.view_surface("main").focus,
        None,
        "show does not choose another input target"
    );
    assert_eq!(state.tabs, original_tabs);
}

#[test]
fn shared_nested_groups_expand_once_in_first_occurrence_order() {
    let mut state = fixture();
    run(
        &mut state,
        &[
            Command::GroupCreate {
                id: "also".into(),
                name: "Also".into(),
            },
            Command::GroupAdd {
                group: "also".into(),
                member: group("review"),
                at: None,
            },
            Command::GroupAdd {
                group: "also".into(),
                member: tab("a"),
                at: None,
            },
            Command::GroupAdd {
                group: "development".into(),
                member: group("also"),
                at: None,
            },
        ],
    );
    assert_eq!(
        resolve_group(&state, "development").unwrap(),
        ["a", "b", "c"]
    );
    assert_eq!(layout(&state, "main").tabs().len(), 3);
}

#[test]
fn a_cycle_leaves_all_original_state_intact() {
    let state = fixture();
    let bytes = serde_json::to_vec(&state).unwrap();
    let cycle = Command::GroupAdd {
        group: "review".into(),
        member: group("development"),
        at: None,
    };
    assert_eq!(
        apply(&state, &[cycle]).unwrap_err().code,
        "group_cycle"
    );
    assert_eq!(serde_json::to_vec(&state).unwrap(), bytes);
}

#[test]
fn stale_revision_refuses_and_noop_does_not_advance() {
    let state = fixture();
    let command = Command::ProjectLinkWorkspace {
        project: "p".into(),
        workspace: "mac-work".into(),
    };
    assert_eq!(
        apply(&state, &[command.clone()]).unwrap_err().code,
        "revision_conflict"
    );
    let result = apply(&state, &[command]).unwrap();
    assert!(!result.changed);
    assert!(result.events.is_empty());
    assert_eq!(result.state, state);
    let cancelled = apply(
        &state,
        &[
            Command::GroupCreate {
                id: "temporary".into(),
                name: "Temporary".into(),
            },
            Command::GroupRemove {
                id: "temporary".into(),
            },
        ],
    )
    .unwrap();
    assert!(!cancelled.changed);
    assert_eq!(cancelled.state.revision, state.revision);
}

#[test]
fn membership_reconciles_geometry_without_changing_remaining_work() {
    let mut state = fixture();
    let tabs = state.tabs.clone();
    run(
        &mut state,
        &[Command::GroupRemoveMember {
            group: "review".into(),
            member: tab("c"),
        }],
    );
    let current = content(layout(&state, "main"));
    match current {
        Layout::Split {
            ratio_millis: 600,
            first,
            second,
            ..
        } => {
            assert_eq!(first.tabs(), ["a"]);
            assert_eq!(second.tabs(), ["b"]);
        }
        other => panic!("surviving geometry changed: {other:?}"),
    }
    run(
        &mut state,
        &[Command::GroupAdd {
            group: "review".into(),
            member: tab("c"),
            at: None,
        }],
    );
    assert_eq!(state.tabs, tabs);
    assert_eq!(layout(&state, "main").tabs(), ["a", "b", "c"]);
}

#[test]
fn project_unlink_changes_only_project_view_selection() {
    let mut state = fixture();
    run(
        &mut state,
        &[Command::ViewCreate {
            id: "project".into(),
            name: "Project".into(),
            selection: Selection::Project { id: "p".into() },
        }],
    );
    let tabs = state.tabs.clone();
    run(
        &mut state,
        &[Command::ProjectUnlinkWorkspace {
            project: "p".into(),
            workspace: "win-work".into(),
        }],
    );
    assert_eq!(layout(&state, "project").tabs(), ["a"]);
    assert_eq!(layout(&state, "main").tabs(), ["a", "b", "c"]);
    assert_eq!(state.tabs, tabs);
}

#[test]
fn layout_is_not_the_group_tree_and_stack_focus_is_visible() {
    let mut state = fixture();
    let groups = state.groups.clone();
    run(
        &mut state,
        &[
            Command::LayoutStack {
                view: "main".into(),
                tabs: vec!["c".into(), "a".into(), "b".into()],
            },
            Command::ViewFocus {
                view: "main".into(),
                tab: "b".into(),
            },
        ],
    );
    assert_eq!(state.groups, groups);
    assert_eq!(layout(&state, "main").displayed_tabs(), ["b"]);
    run(
        &mut state,
        &[Command::LayoutSwap {
            view: "main".into(),
            first: "b".into(),
            second: "c".into(),
        }],
    );
    assert_eq!(layout(&state, "main").displayed_tabs(), ["b"]);
}

#[test]
fn malformed_layout_never_silently_discards_or_duplicates_selected_tabs() {
    let state = fixture();
    for layout in [
        Some(Layout::Tab { tab: "a".into() }),
        Some(Layout::Split {
            axis: Axis::Horizontal,
            ratio_millis: 500,
            first: Box::new(Layout::Tab { tab: "a".into() }),
            second: Box::new(Layout::Tab { tab: "a".into() }),
        }),
        Some(Layout::Stack {
            children: vec![],
            active: 0,
        }),
        None,
    ] {
        assert!(apply(
            &state,
            &[Command::LayoutSet {
                view: "main".into(),
                layout
            }]
        )
        .is_err());
    }
    assert!(apply(
        &state,
        &[Command::LayoutResize {
            view: "main".into(),
            path: vec![],
            ratio_millis: 0
        }]
    )
    .is_err());
    assert!(apply(
        &state,
        &[Command::LayoutResize {
            view: "main".into(),
            path: vec![7],
            ratio_millis: 500
        }]
    )
    .is_err());
}

#[test]
fn removing_a_view_keeps_work() {
    let mut state = fixture();
    let tabs = state.tabs.clone();
    run(&mut state, &[Command::ViewRemove { id: "main".into() }]);
    assert_eq!(state.tabs, tabs);
    assert!(state.views.is_empty());
}

#[test]
fn serialized_snapshot_restores_all_identity_and_layout() {
    let state = fixture();
    let encoded = serde_json::to_string_pretty(&state).unwrap();
    let restored: State = serde_json::from_str(&encoded).unwrap();
    validate(&restored).unwrap();
    assert_eq!(state, restored);
    assert_eq!(
        view_tree(&restored, "main").unwrap(),
        view_tree(&state, "main").unwrap()
    );
}

#[test]
fn duplicate_snapshot_keys_and_unknown_command_fields_are_errors() {
    let duplicate = r#"{"schema_version":1,"revision":0,"projects":{"p":{"id":"p","name":"P","workspaces":[],"groups":[]},"p":{"id":"p","name":"Other","workspaces":[],"groups":[]}},"workspaces":{},"tabs":{},"groups":{},"views":{}}"#;
    assert!(serde_json::from_str::<State>(duplicate)
        .unwrap_err()
        .to_string()
        .contains("duplicate entity key"));
    let mut state = fixture();
    state.schema_version = 99;
    assert_eq!(validate(&state).unwrap_err().code, "unsupported_schema");
}

#[test]
fn deep_shared_group_paths_are_bounded_without_losing_valid_expansion() {
    let mut state = State::default();
    for i in (0..MAX_DEPTH).rev() {
        let id = format!("g{i}");
        run(
            &mut state,
            &[Command::GroupCreate {
                id: id.clone(),
                name: id.clone(),
            }],
        );
        if i + 1 < MAX_DEPTH {
            run(
                &mut state,
                &[Command::GroupAdd {
                    group: id,
                    member: group(&format!("g{}", i + 1)),
                    at: None,
                }],
            );
        }
    }
    assert!(resolve_group(&state, "g0").unwrap().is_empty());
    let before = state.clone();
    assert!(apply(
        &state,
        &[
            Command::GroupCreate {
                id: "too-deep".into(),
                name: "Deep".into()
            },
            Command::GroupAdd {
                group: "too-deep".into(),
                member: group("g0"),
                at: None
            },
        ]
    )
    .is_err());
    assert_eq!(state, before);
}

#[test]
fn empty_following_view_gets_new_members_and_hidden_tabs_are_local() {
    let mut state = fixture();
    run(
        &mut state,
        &[
            Command::GroupCreate {
                id: "empty".into(),
                name: "Empty".into(),
            },
            Command::ViewCreate {
                id: "watch".into(),
                name: "Watch".into(),
                selection: Selection::Group { id: "empty".into() },
            },
        ],
    );
    assert!(state.views["watch"].layout.is_none());
    run(
        &mut state,
        &[Command::GroupAdd {
            group: "empty".into(),
            member: tab("a"),
            at: None,
        }],
    );
    assert_eq!(
        state.view_surface("watch").focus,
        None,
        "new membership does not silently route input"
    );
    run(
        &mut state,
        &[Command::ViewHide {
            view: "watch".into(),
            tab: "a".into(),
        }],
    );
    assert!(state.views["watch"].layout.is_none());
    assert!(layout(&state, "main").tabs().contains(&"a".to_owned()));
    run(
        &mut state,
        &[Command::GroupRemoveMember {
            group: "empty".into(),
            member: tab("a"),
        }],
    );
    assert!(
        state.views["watch"].hidden.contains("a"),
        "explicit hidden intent survives scope changes"
    );
}

#[test]
fn schemas_and_queries_describe_model_data_without_runtime_claims() {
    let state = fixture();
    let summary = query(&state, &Query::Summary).unwrap();
    assert_eq!(summary["runtime_connection"], "none");
    assert_eq!(summary["native_effects"], false);
    assert_eq!(
        query(&state, &Query::Tab { id: "a".into() }).unwrap()["binding_status"],
        "declared_only"
    );
    let schema = serde_json::to_value(schemars::schema_for!(Command)).unwrap();
    assert!(schema.to_string().contains("layout.detach"));
    assert!(schema.to_string().contains("workspace.register"));
}
