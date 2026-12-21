use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize)]
pub struct MigrationReport {
    pub from_schema: u32,
    pub to_schema: u32,
    pub migrated: bool,
    pub normalized_scopes: Vec<PresentationNotice>,
    pub notes: Vec<String>,
    pub native_effects: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct Migration {
    pub state: State,
    pub report: MigrationReport,
}

#[derive(Deserialize)]
struct LegacyState {
    schema_version: u32,
    revision: u64,
    #[serde(deserialize_with = "crate::model::unique_map")]
    projects: BTreeMap<Id, LegacyProject>,
    #[serde(deserialize_with = "crate::model::unique_map")]
    workspaces: BTreeMap<Id, LegacyWorkspace>,
    #[serde(deserialize_with = "crate::model::unique_map")]
    tabs: BTreeMap<Id, Tab>,
    #[serde(deserialize_with = "crate::model::unique_map")]
    groups: BTreeMap<Id, Group>,
    #[serde(deserialize_with = "crate::model::unique_map")]
    views: BTreeMap<Id, LegacyView>,
    #[serde(default, deserialize_with = "crate::model::unique_map")]
    tags: BTreeMap<Id, Tag>,
    #[serde(default)]
    taggings: BTreeSet<Tagging>,
    #[serde(default)]
    active_view: Option<Id>,
}
#[derive(Deserialize)]
struct LegacyProject {
    id: Id,
    name: String,
    workspaces: BTreeSet<Id>,
    groups: BTreeSet<Id>,
}
#[derive(Deserialize)]
struct LegacyWorkspace {
    id: Id,
    name: String,
    source: WorkspaceSource,
}
#[derive(Deserialize)]
struct LegacyView {
    id: Id,
    name: String,
    selection: Selection,
    hidden: BTreeSet<Id>,
    layout: Option<LegacyLayout>,
    focus: Option<Id>,
    #[serde(default)]
    policy: LegacyPolicy,
}
#[derive(Default, Deserialize)]
struct LegacyPolicy {
    #[serde(default)]
    filters: Vec<LegacyFilter>,
    #[serde(default)]
    grouping: Vec<LegacyGrouping>,
    #[serde(default)]
    folded: BTreeSet<Subject>,
    #[serde(default)]
    structural: bool,
}
#[derive(Deserialize)]
struct LegacyFilter {
    scope: Option<Subject>,
    tags: BTreeSet<Id>,
    #[serde(default)]
    branch: bool,
}
#[derive(Deserialize)]
struct LegacyGrouping {
    scope: Subject,
    tags: BTreeSet<Id>,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum LegacyLayout {
    Scope {
        subject: Subject,
        content: Option<Box<LegacyLayout>>,
    },
    Tab {
        tab: Id,
    },
    Split {
        axis: Axis,
        ratio_millis: u16,
        first: Box<LegacyLayout>,
        second: Box<LegacyLayout>,
    },
    Stack {
        children: Vec<LegacyLayout>,
        active: usize,
    },
}
impl LegacyLayout {
    fn into_layout(self) -> Layout {
        match self {
            Self::Scope { subject, content } => {
                let role = if matches!(subject, Subject::Workspace { .. }) {
                    ScopeRole::Origin
                } else {
                    ScopeRole::Semantic
                };
                Layout::Scope {
                    subject,
                    anchor: None,
                    role,
                    content: content.map(|c| Box::new(c.into_layout())),
                }
            }
            Self::Tab { tab } => Layout::Tab { tab },
            Self::Split {
                axis,
                ratio_millis,
                first,
                second,
            } => Layout::Split {
                axis,
                ratio_millis,
                first: Box::new(first.into_layout()),
                second: Box::new(second.into_layout()),
            },
            Self::Stack { children, active } => Layout::Stack {
                children: children.into_iter().map(Self::into_layout).collect(),
                active,
            },
        }
    }
}

fn parse_error(e: serde_json::Error) -> ModelError {
    ModelError::new("invalid_snapshot_json", e.to_string())
}

pub fn decode_snapshot(bytes: &[u8]) -> Result<State> {
    Ok(migrate_snapshot(bytes)?.state)
}

pub fn migrate_snapshot(bytes: &[u8]) -> Result<Migration> {
    #[derive(Deserialize)]
    struct Version {
        schema_version: u32,
    }
    let version: Version = serde_json::from_slice(bytes).map_err(parse_error)?;
    if !matches!(version.schema_version, 1 | 2) {
        let state: State = serde_json::from_slice(bytes).map_err(parse_error)?;
        validate(&state)?;
        return Ok(Migration {
            state,
            report: MigrationReport {
                from_schema: SCHEMA_VERSION,
                to_schema: SCHEMA_VERSION,
                migrated: false,
                normalized_scopes: vec![],
                notes: vec![],
                native_effects: false,
            },
        });
    }
    let old: LegacyState = serde_json::from_slice(bytes).map_err(parse_error)?;
    let mut state = State {
        schema_version: SCHEMA_VERSION,
        revision: old.revision,
        projects: old
            .projects
            .into_iter()
            .map(|(k, p)| {
                (
                    k,
                    Project {
                        id: p.id,
                        name: p.name,
                        workspaces: p.workspaces.into_iter().collect(),
                        groups: p.groups,
                    },
                )
            })
            .collect(),
        workspaces: old
            .workspaces
            .into_iter()
            .map(|(k, w)| {
                (
                    k,
                    Workspace {
                        id: w.id,
                        name: w.name,
                        source: w.source,
                        members: vec![],
                    },
                )
            })
            .collect(),
        tabs: old.tabs,
        groups: old.groups,
        views: BTreeMap::new(),
        tags: old.tags,
        taggings: old.taggings,
        surface: SurfaceState {
            active_view: old.active_view,
            views: BTreeMap::new(),
        },
    };
    let mut report=MigrationReport{from_schema:old.schema_version,to_schema:SCHEMA_VERSION,migrated:true,normalized_scopes:vec![],
        notes:vec!["Original IDs, sources, bindings, group members and legacy Project group references are preserved.".into(),
            "No Workspace organization links were invented; existing Workspace set order becomes stable ID order.".into()],native_effects:false};
    for (key, v) in old.views {
        let mut layout = v.layout.map(LegacyLayout::into_layout);
        if let Some(l) = &mut layout {
            assign_layout_anchors(l, &v.id, old.revision);
        }
        let grouping: Vec<_> = v
            .policy
            .grouping
            .into_iter()
            .enumerate()
            .map(|(i, g)| GroupRule {
                id: format!("legacy-rule-{}", i + 1),
                anchor: None,
                scope: g.scope,
                tags: g.tags,
            })
            .collect();
        let basis = match &v.selection {
            Selection::Project { .. } | Selection::Workspace { .. } => Basis::Origin,
            Selection::Tabs { .. } => Basis::Flat,
            Selection::Group { .. } => Basis::Organization,
        };
        let policy = ViewPolicy {
            rule_serial: grouping.len() as u64,
            filters: v
                .policy
                .filters
                .into_iter()
                .map(|f| FilterRule {
                    anchor: None,
                    scope: f.scope,
                    tags: f.tags,
                    branch: f.branch,
                })
                .collect(),
            grouping,
            structural: v.policy.structural,
        };
        state.surface.views.insert(
            key.clone(),
            ViewSurface {
                focus: v.focus,
                legacy_folded: v.policy.folded,
                ..Default::default()
            },
        );
        state.views.insert(
            key,
            View {
                id: v.id,
                name: v.name,
                scope: v.selection,
                basis,
                hidden: v.hidden,
                layout: if policy.structural { None } else { layout },
                policy,
            },
        );
    }
    validate(&state)?;
    let ids: Vec<_> = state.views.keys().cloned().collect();
    for id in ids {
        let view = state.views[&id].clone();
        match structure(&state, &view) {
            Ok(tree) => {
                let mut normalized = Vec::new();
                let layout = view
                    .layout
                    .clone()
                    .and_then(|l| normalize_layout(&state, &view, &tree, l, &mut normalized));
                state.views.get_mut(&id).expect("existing").layout = layout;
                report.normalized_scopes.extend(normalized);
                let legacy = state.surface.views[&id].legacy_folded.clone();
                let mut anchors = Vec::new();
                for subject in &legacy {
                    tree.scope_anchors(subject, &mut anchors);
                }
                fn layout_folds(l: &Layout, subjects: &BTreeSet<Subject>, out: &mut Vec<Id>) {
                    match l {
                        Layout::Scope {
                            subject,
                            anchor,
                            content,
                            ..
                        } => {
                            if subjects.contains(subject) {
                                if let Some(a) = anchor {
                                    out.push(a.clone());
                                }
                            }
                            if let Some(c) = content {
                                layout_folds(c, subjects, out);
                            }
                        }
                        Layout::Split { first, second, .. } => {
                            layout_folds(first, subjects, out);
                            layout_folds(second, subjects, out);
                        }
                        Layout::Stack { children, .. } => {
                            for c in children {
                                layout_folds(c, subjects, out);
                            }
                        }
                        Layout::Tab { .. } => {}
                    }
                }
                if let Some(l) = &state.views[&id].layout {
                    layout_folds(l, &legacy, &mut anchors);
                }
                let surface = state.surface.views.get_mut(&id).expect("existing");
                if anchors.len() <= MAX_ENTITIES {
                    surface.folded.extend(anchors);
                    surface.legacy_folded.clear();
                } else {
                    report.notes.push(format!("View {id}: bounded legacy fold defaults retained until a narrower occurrence can be resolved."));
                }
            }
            Err(e) => report.notes.push(format!(
                "View {id}: presentation pending ({}) — data and legacy fold intent retained.",
                e.code
            )),
        }
    }
    reconcile_views(&mut state)?;
    validate(&state)?;
    report.notes.push("Subject-wide folds were mapped to existing occurrences; semantic-invalid layout wrappers were normalized without changing membership.".into());
    Ok(Migration { state, report })
}
