use crate::*;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DomainEvent {
    pub command_index: usize,
    pub operation: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Transition {
    pub state: State,
    pub changed: bool,
    pub events: Vec<DomainEvent>,
}

pub fn apply(state: &State, commands: &[Command]) -> Result<Transition> {
    validate(state)?;
    if commands.len() > MAX_COMMANDS {
        return Err(ModelError::new(
            "command_limit",
            "transaction has too many commands",
        ));
    }
    let mut next = state.clone();
    let mut events = Vec::new();
    for (index, command) in commands.iter().enumerate() {
        let before = next.clone();
        mutate(&mut next, command)?;
        reconcile_views(&mut next)?;
        validate(&next)?;
        if before != next {
            let wire = serde_json::to_value(command)
                .map_err(|e| ModelError::new("encoding_error", e.to_string()))?;
            events.push(DomainEvent {
                command_index: index,
                operation: wire["op"].as_str().unwrap_or("unknown").into(),
            });
        }
    }
    let changed = next != *state;
    if changed {
        next.revision = state
            .revision
            .checked_add(1)
            .filter(|r| *r <= MAX_REVISION)
            .ok_or_else(|| ModelError::new("revision_limit", "revision exhausted"))?;
    } else {
        events.clear();
    }
    Ok(Transition {
        state: next,
        changed,
        events,
    })
}

fn vacant<T>(map: &BTreeMap<Id, T>, id: &str) -> Result<()> {
    validate_id(id)?;
    if map.contains_key(id) {
        return Err(ModelError::new(
            "already_exists",
            format!("ID {id} already exists"),
        ));
    }
    Ok(())
}

fn item_mut<'a, T>(map: &'a mut BTreeMap<Id, T>, id: &str) -> Result<&'a mut T> {
    map.get_mut(id)
        .ok_or_else(|| ModelError::new("not_found", format!("ID {id} does not exist")))
}

fn remove<T>(map: &mut BTreeMap<Id, T>, id: &str) -> Result<()> {
    map.remove(id)
        .map(|_| ())
        .ok_or_else(|| ModelError::new("not_found", format!("ID {id} does not exist")))
}

fn insert_member(group: &mut Group, member: Member, at: Option<usize>) -> Result<()> {
    if group.members.contains(&member) {
        return Err(ModelError::new(
            "duplicate_member",
            "group already contains that member",
        ));
    }
    let at = at.unwrap_or(group.members.len());
    if at > group.members.len() {
        return Err(ModelError::new(
            "invalid_position",
            "position exceeds group length",
        ));
    }
    group.members.insert(at, member);
    Ok(())
}

fn remove_member(group: &mut Group, member: &Member) -> Result<()> {
    let at = group
        .members
        .iter()
        .position(|m| m == member)
        .ok_or_else(|| ModelError::new("not_a_member", "group does not contain that member"))?;
    group.members.remove(at);
    Ok(())
}

fn selected_view<'a>(state: &'a State, id: &str) -> Result<&'a View> {
    state
        .views
        .get(id)
        .ok_or_else(|| ModelError::new("not_found", "view does not exist"))
}
fn set_manual(state: &mut State, id: &str, layout: Layout) -> Result<()> {
    if effective_view(state, selected_view(state, id)?)?
        .layout
        .as_ref()
        == Some(&layout)
    {
        return Ok(());
    }
    let view = item_mut(&mut state.views, id)?;
    view.layout = Some(layout);
    view.policy.structural = false;
    Ok(())
}
fn initialize_view(state: &mut State, id: Id, name: String, selection: Selection) -> Result<()> {
    vacant(&state.views, &id)?;
    let first = selected_tabs(state, &selection)?.first().cloned();
    state.views.insert(
        id.clone(),
        View {
            id: id.clone(),
            name,
            scope: selection,
            basis: Basis::Organization,
            hidden: BTreeSet::new(),
            layout: None,
            policy: ViewPolicy {
                structural: true,
                ..Default::default()
            },
        },
    );
    state.surface.views.insert(
        id,
        ViewSurface {
            focus: first,
            ..Default::default()
        },
    );
    Ok(())
}
fn rule_ids(view: &mut View, rules: &mut [GroupRule]) -> Result<()> {
    let mut used: BTreeSet<Id> = rules
        .iter()
        .filter(|r| !r.id.is_empty())
        .map(|r| r.id.clone())
        .collect();
    for rule in rules {
        if !rule.id.is_empty() {
            continue;
        }
        if let Some(old) = view.policy.grouping.iter().find(|old| {
            !used.contains(&old.id)
                && old.scope == rule.scope
                && old.anchor == rule.anchor
                && old.tags == rule.tags
        }) {
            rule.id = old.id.clone();
            used.insert(rule.id.clone());
            continue;
        }
        loop {
            view.policy.rule_serial = view
                .policy
                .rule_serial
                .checked_add(1)
                .filter(|n| *n <= MAX_REVISION)
                .ok_or_else(|| ModelError::new("revision_limit", "view rule identity exhausted"))?;
            let id = format!("rule-{}", view.policy.rule_serial);
            if used.insert(id.clone()) {
                rule.id = id;
                break;
            }
        }
    }
    Ok(())
}
fn layout_scope_anchors(layout: &Layout, subject: &Subject, out: &mut Vec<Id>) {
    match layout {
        Layout::Scope {
            subject: s,
            anchor,
            content,
            ..
        } => {
            if s == subject {
                if let Some(a) = anchor {
                    out.push(a.clone());
                }
            }
            if let Some(c) = content {
                layout_scope_anchors(c, subject, out);
            }
        }
        Layout::Split { first, second, .. } => {
            layout_scope_anchors(first, subject, out);
            layout_scope_anchors(second, subject, out);
        }
        Layout::Stack { children, .. } => {
            for c in children {
                layout_scope_anchors(c, subject, out);
            }
        }
        Layout::Tab { .. } => {}
    }
}
fn fold_anchor(surface: &mut ViewSurface, anchor: Id, folded: bool) {
    if folded {
        surface.expanded.remove(&anchor);
        surface.folded.insert(anchor);
    } else {
        surface.folded.remove(&anchor);
        surface.expanded.insert(anchor);
    }
}

fn mutate(state: &mut State, command: &Command) -> Result<()> {
    use Command::*;
    match command {
        TagCreate { id, name } => {
            vacant(&state.tags, id)?;
            state.tags.insert(
                id.clone(),
                Tag {
                    id: id.clone(),
                    name: name.clone(),
                },
            );
        }
        TagRename { id, name } => item_mut(&mut state.tags, id)?.name.clone_from(name),
        TagRemove { id } => remove(&mut state.tags, id)?,
        TagAttach { tag, subject } | TagDetach { tag, subject } => {
            exists(&state.tags, tag, "tag")?;
            subject.title(state)?;
            let item = Tagging {
                subject: subject.clone(),
                tag: tag.clone(),
            };
            if matches!(command, TagAttach { .. }) {
                state.taggings.insert(item);
            } else {
                state.taggings.remove(&item);
            }
        }
        ViewActivate { id } => {
            if let Some(id) = id {
                exists(&state.views, id, "view")?;
            }
            state.surface.active_view = id.clone();
        }
        ViewRules {
            view,
            filters,
            grouping,
        } => {
            let mut grouping = grouping.clone();
            let v = item_mut(&mut state.views, view)?;
            rule_ids(v, &mut grouping)?;
            v.policy.filters = filters.clone();
            v.policy.grouping = grouping;
            v.policy.structural = true;
        }
        ViewStructure { view } => item_mut(&mut state.views, view)?.policy.structural = true,
        ViewScope { view, scope } => {
            selected_tabs(state, scope)?;
            item_mut(&mut state.views, view)?.scope = scope.clone();
        }
        ViewBasis { view, basis } => {
            if let Basis::Group { id } = basis {
                exists(&state.groups, id, "group")?;
            }
            let v = item_mut(&mut state.views, view)?;
            v.basis = basis.clone();
            v.policy.structural = true;
        }
        ViewFold {
            view,
            subject,
            folded,
        } => {
            if matches!(subject, Subject::Tab { .. }) {
                return Err(ModelError::new(
                    "invalid_scope",
                    "a work leaf has no child scope",
                ));
            }
            subject.title(state)?;
            let v = selected_view(state, view)?;
            let mut anchors = Vec::new();
            if let Ok(tree) = structure(state, v) {
                tree.scope_anchors(subject, &mut anchors);
            }
            if let Some(l) = &v.layout {
                layout_scope_anchors(l, subject, &mut anchors);
            }
            let surface = state.surface.views.entry(view.clone()).or_default();
            surface.legacy_folded.remove(subject);
            if anchors.is_empty() {
                if *folded {
                    surface.legacy_folded.insert(subject.clone());
                }
            } else {
                for anchor in anchors {
                    fold_anchor(surface, anchor, *folded);
                }
            }
        }
        ViewFoldOccurrence {
            view,
            anchor,
            folded,
        } => {
            validate_anchor(anchor)?;
            let v = selected_view(state, view)?;
            let effective = effective_view(state, v)?;
            let mut found = effective
                .tree
                .find(anchor)
                .is_some_and(|n| n.tab().is_none());
            fn contains(l: &Layout, a: &str) -> bool {
                match l {
                    Layout::Scope {
                        anchor, content, ..
                    } => {
                        anchor.as_deref() == Some(a)
                            || content.as_ref().is_some_and(|c| contains(c, a))
                    }
                    Layout::Split { first, second, .. } => {
                        contains(first, a) || contains(second, a)
                    }
                    Layout::Stack { children, .. } => children.iter().any(|c| contains(c, a)),
                    Layout::Tab { .. } => false,
                }
            }
            found |= effective
                .layout
                .as_ref()
                .is_some_and(|l| contains(l, anchor));
            if !found {
                return Err(ModelError::new(
                    "stale_anchor",
                    "choose a current scope occurrence",
                ));
            }
            fold_anchor(
                state.surface.views.entry(view.clone()).or_default(),
                anchor.clone(),
                *folded,
            );
        }
        ViewZoom { view, tab } => {
            let v = selected_view(state, view)?;
            if let Some(tab) = tab {
                if v.hidden.contains(tab) || !view_tabs(state, v)?.contains(tab) {
                    return Err(ModelError::new(
                        "not_selected",
                        "zoom target is outside this View",
                    ));
                }
            }
            let surface = state.surface.views.entry(view.clone()).or_default();
            surface.zoom = tab.clone();
            if tab.is_some() {
                surface.focus = tab.clone();
            }
        }
        RelationLink { parent, member, at } => link_reference(state, parent, member, *at)?,
        RelationUnlink { parent, member } => unlink_reference(state, parent, member)?,
        RelationMove {
            from,
            to,
            member,
            at,
        } => move_reference(state, from, to, member, *at)?,
        ProjectCreate { id, name } => {
            vacant(&state.projects, id)?;
            state.projects.insert(
                id.clone(),
                Project {
                    id: id.clone(),
                    name: name.clone(),
                    workspaces: vec![],
                    groups: BTreeSet::new(),
                },
            );
        }
        ProjectRename { id, name } => item_mut(&mut state.projects, id)?.name.clone_from(name),
        ProjectRemove { id } => remove(&mut state.projects, id)?,
        ProjectLinkWorkspace { project, workspace } => {
            exists(&state.workspaces, workspace, "workspace")?;
            let links = &mut item_mut(&mut state.projects, project)?.workspaces;
            if !links.contains(workspace) {
                links.push(workspace.clone());
            }
        }
        ProjectUnlinkWorkspace { project, workspace } => item_mut(&mut state.projects, project)?
            .workspaces
            .retain(|w| w != workspace),
        ProjectOrderWorkspaces {
            project,
            workspaces,
        } => {
            let current = &item_mut(&mut state.projects, project)?.workspaces;
            let set: BTreeSet<_> = workspaces.iter().collect();
            if set.len() != workspaces.len() || set != current.iter().collect() {
                return Err(ModelError::new(
                    "workspace_order",
                    "order must contain each existing Workspace once",
                ));
            }
            item_mut(&mut state.projects, project)?.workspaces = workspaces.clone();
        }
        ProjectLinkGroup { project, group } => {
            exists(&state.groups, group, "group")?;
            item_mut(&mut state.projects, project)?
                .groups
                .insert(group.clone());
        }
        ProjectUnlinkGroup { project, group } => {
            item_mut(&mut state.projects, project)?.groups.remove(group);
        }
        WorkspaceRegister { id, name, source } => {
            vacant(&state.workspaces, id)?;
            state.workspaces.insert(
                id.clone(),
                Workspace {
                    id: id.clone(),
                    name: name.clone(),
                    source: source.clone(),
                    members: vec![],
                },
            );
        }
        WorkspaceRename { id, name } => item_mut(&mut state.workspaces, id)?.name.clone_from(name),
        WorkspaceRemove { id } => remove(&mut state.workspaces, id)?,
        TabRegister {
            id,
            workspace,
            title,
            kind,
        } => {
            vacant(&state.tabs, id)?;
            exists(&state.workspaces, workspace, "workspace")?;
            state.tabs.insert(
                id.clone(),
                Tab {
                    id: id.clone(),
                    workspace: workspace.clone(),
                    title: title.clone(),
                    kind: *kind,
                    bindings: vec![],
                },
            );
        }
        TabRename { id, title } => item_mut(&mut state.tabs, id)?.title.clone_from(title),
        TabBind { id, binding } => {
            let tab = item_mut(&mut state.tabs, id)?;
            tab.bindings.retain(|b| b.kind != binding.kind);
            tab.bindings.push(binding.clone());
            tab.bindings.sort_by_key(|b| b.kind);
        }
        TabUnbind { id, kind } => item_mut(&mut state.tabs, id)?
            .bindings
            .retain(|b| b.kind != *kind),
        TabRemove { id } => {
            let member = Member::Tab { id: id.clone() };
            for group in state.groups.values_mut() {
                group.members.retain(|m| m != &member);
            }
            for workspace in state.workspaces.values_mut() {
                workspace.members.retain(|m| m != &member);
            }
            for view in state.views.values_mut() {
                if let Selection::Tabs { ids } = &mut view.scope {
                    ids.retain(|tab| tab != id);
                }
                view.hidden.remove(id);
                view.layout = view
                    .layout
                    .take()
                    .and_then(|layout| crate::presentation::remove_tab(layout, id));
            }
            for surface in state.surface.views.values_mut() {
                if surface.focus.as_ref() == Some(id) {
                    surface.focus = None;
                }
                if surface.zoom.as_ref() == Some(id) {
                    surface.zoom = None;
                }
                surface.preferred_occurrences.remove(id);
            }
            let subject = Subject::Tab { id: id.clone() };
            state.taggings.retain(|item| item.subject != subject);
            remove(&mut state.tabs, id)?;
        }
        GroupCreate { id, name } => {
            vacant(&state.groups, id)?;
            state.groups.insert(
                id.clone(),
                Group {
                    id: id.clone(),
                    name: name.clone(),
                    purpose: String::new(),
                    members: vec![],
                },
            );
        }
        GroupRename { id, name } => item_mut(&mut state.groups, id)?.name.clone_from(name),
        GroupPurpose { id, purpose } => {
            item_mut(&mut state.groups, id)?.purpose.clone_from(purpose)
        }
        GroupAdd { group, member, at } => {
            insert_member(item_mut(&mut state.groups, group)?, member.clone(), *at)?
        }
        GroupRemoveMember { group, member } => {
            remove_member(item_mut(&mut state.groups, group)?, member)?
        }
        GroupMoveMember {
            from,
            to,
            member,
            at,
        } => move_reference(
            state,
            &Container::Group { id: from.clone() },
            &Container::Group { id: to.clone() },
            member,
            *at,
        )?,
        GroupRemove { id } => remove(&mut state.groups, id)?,
        ViewCreate {
            id,
            name,
            selection,
        } => initialize_view(state, id.clone(), name.clone(), selection.clone())?,
        ViewSelect { id, selection } => {
            selected_tabs(state, selection)?;
            let v = item_mut(&mut state.views, id)?;
            v.scope = selection.clone();
            v.basis = Basis::Organization;
            v.hidden.clear();
            v.policy.structural = true;
        }
        ViewRename { id, name } => item_mut(&mut state.views, id)?.name.clone_from(name),
        ViewRemove { id } => {
            remove(&mut state.views, id)?;
            state.surface.views.remove(id);
            if state.surface.active_view.as_ref() == Some(id) {
                state.surface.active_view = None;
            }
        }
        ViewHide { view, tab } | ViewShow { view, tab } => {
            let v = selected_view(state, view)?;
            if !selected_tabs(state, &v.scope)?.contains(tab) {
                return Err(ModelError::new(
                    "not_selected",
                    "work is outside this View scope",
                ));
            }
            let v = item_mut(&mut state.views, view)?;
            if matches!(command, ViewHide { .. }) {
                v.hidden.insert(tab.clone());
            } else {
                v.hidden.remove(tab);
            }
        }
        ViewFocus { view, tab } => {
            let v = selected_view(state, view)?;
            if v.hidden.contains(tab) || !view_tabs(state, v)?.contains(tab) {
                return Err(ModelError::new(
                    "not_placed",
                    "choose an eligible, nonhidden work",
                ));
            }
            let surface = state.surface.views.entry(view.clone()).or_default();
            surface.focus = Some(tab.clone());
            if surface.zoom.is_some() {
                surface.zoom = Some(tab.clone());
            }
        }
        LayoutSet { view, layout } => {
            let mut layout = layout.clone();
            if let Some(l) = &mut layout {
                assign_layout_anchors(l, view, state.revision + 1);
            }
            let focus = layout
                .as_ref()
                .and_then(|l| l.displayed_tabs().first().cloned());
            let v = item_mut(&mut state.views, view)?;
            v.layout = layout;
            v.policy.structural = false;
            state.surface.views.entry(view.clone()).or_default().focus = focus;
        }
        LayoutSplit {
            view,
            tab,
            beside,
            axis,
            ratio_millis,
            before,
        } => {
            if tab == beside {
                return Ok(());
            }
            let layout = place_work(
                state,
                selected_view(state, view)?,
                tab,
                beside,
                *axis,
                *ratio_millis,
                *before,
            )?;
            set_manual(state, view, layout)?;
        }
        LayoutMoveContext {
            view,
            anchor,
            beside,
            axis,
            ratio_millis,
            before,
        } => {
            let layout = place_context(
                state,
                selected_view(state, view)?,
                anchor,
                beside,
                *axis,
                *ratio_millis,
                *before,
            )?;
            set_manual(state, view, layout)?;
        }
        LayoutSwap {
            view,
            first,
            second,
        } => {
            if first == second {
                return Ok(());
            }
            let l = swap_works(state, selected_view(state, view)?, first, second)?;
            set_manual(state, view, l)?;
        }
        LayoutStack { view, tabs } => {
            let l = stack_subset(state, selected_view(state, view)?, tabs)?;
            set_manual(state, view, l)?;
        }
        LayoutResize {
            view,
            path,
            ratio_millis,
        } => {
            let mut l = effective_view(state, selected_view(state, view)?)?
                .layout
                .ok_or_else(|| ModelError::new("empty_view", "no split"))?;
            l.resize(path, *ratio_millis)?;
            set_manual(state, view, l)?;
        }
        LayoutTransfer {
            from,
            to,
            tab,
            activate,
        } => {
            if from == to {
                return Ok(());
            }
            let src = selected_view(state, from)?;
            if src.hidden.contains(tab) || !view_tabs(state, src)?.contains(tab) {
                return Err(ModelError::new("not_placed", "source placement is absent"));
            }
            let dst = selected_view(state, to)?;
            if !view_tabs(state, dst)?.contains(tab) {
                return Err(ModelError::new(
                    "scope_transfer",
                    "destination scope/rules exclude this work; edit them explicitly first",
                ));
            }
            item_mut(&mut state.views, from)?.hidden.insert(tab.clone());
            item_mut(&mut state.views, to)?.hidden.remove(tab);
            state.surface.views.entry(to.clone()).or_default().focus = Some(tab.clone());
            if *activate {
                state.surface.active_view = Some(to.clone());
            }
        }
        LayoutDetach {
            view,
            tab,
            new_view,
            name,
        } => {
            let v = selected_view(state, view)?;
            if v.hidden.contains(tab) || !view_tabs(state, v)?.contains(tab) {
                return Err(ModelError::new("not_placed", "source placement is absent"));
            }
            initialize_view(
                state,
                new_view.clone(),
                name.clone(),
                Selection::Tabs {
                    ids: vec![tab.clone()],
                },
            )?;
            item_mut(&mut state.views, view)?.hidden.insert(tab.clone());
        }
    }
    Ok(())
}

fn value<T: Serialize>(item: T) -> Result<Value> {
    serde_json::to_value(item).map_err(|e| ModelError::new("encoding_error", e.to_string()))
}

pub fn query(state: &State, query: &Query) -> Result<Value> {
    validate(state)?;
    let missing =
        |kind: &str, id: &str| ModelError::new("not_found", format!("{kind} {id} does not exist"));
    match query {
        Query::Display {
            cols,
            rows,
            metrics,
        } => value(project_display_measured(
            state,
            *cols,
            *rows,
            &metrics.clone().unwrap_or_default(),
        )?),
        Query::Preview {
            commands,
            cols,
            rows,
            metrics,
        } => {
            let next = apply(state, commands)?;
            let frame = project_display_measured(
                &next.state,
                *cols,
                *rows,
                &metrics.clone().unwrap_or_default(),
            )?;
            Ok(
                json!({"state":next.state,"changed":next.changed,"events":next.events,"frame":frame,"native_effects":false}),
            )
        }
        Query::Surface => value(&state.surface),
        Query::Structure { view } => value(structure(state, selected_view(state, view)?)?),
        Query::DisplayNeighbor {
            cols,
            rows,
            tab,
            direction,
            metrics,
        } => value(
            project_display_measured(state, *cols, *rows, &metrics.clone().unwrap_or_default())?
                .neighbor(tab, *direction),
        ),
        Query::Tags => Ok(json!({"tags":state.tags,"assignments":state.taggings})),
        Query::State => value(state),
        Query::Summary => Ok(json!({
            "schema_version": state.schema_version, "revision": state.revision,
            "projects": state.projects.len(), "workspaces": state.workspaces.len(), "tabs": state.tabs.len(),
            "groups": state.groups.len(), "views": state.views.len(), "tags":state.tags.len(), "active_view":state.surface.active_view,
            "runtime_connection": "none", "native_effects": false,
        })),
        Query::Projects => value(&state.projects),
        Query::Project { id } => value(
            state
                .projects
                .get(id)
                .ok_or_else(|| missing("project", id))?,
        ),
        Query::Workspaces => value(&state.workspaces),
        Query::Workspace { id } => value(
            state
                .workspaces
                .get(id)
                .ok_or_else(|| missing("workspace", id))?,
        ),
        Query::Tabs => value(&state.tabs),
        Query::Tab { id } => Ok(
            json!({"tab":state.tabs.get(id).ok_or_else(|| missing("tab", id))?,
            "binding_status":"declared_only", "runtime_connection":"none"}),
        ),
        Query::Groups => value(&state.groups),
        Query::Group { id } => Ok(
            json!({"group":state.groups.get(id).ok_or_else(|| missing("group", id))?,
            "resolved_tabs":resolve_group(state,id)?}),
        ),
        Query::ResolveGroup { id } => value(resolve_group(state, id)?),
        Query::Views => value(&state.views),
        Query::View { id } => {
            let view = state.views.get(id).ok_or_else(|| missing("view", id))?;
            Ok(
                json!({"view":view, "selected_tabs":view_tabs(state,view)?, "base_tabs":selected_tabs(state,&view.scope)?,
                "surface":state.view_surface(id), "effective_layout":effective_view(state,view)?.layout,
                "stack_selected_refs":effective_view(state,view)?.layout.as_ref().map(Layout::displayed_tabs).unwrap_or_default(),
                "is_active":state.surface.active_view.as_ref()==Some(id),
                "note":"Saved layout references are not displays; display.show returns the sole current display.",
                "tree":view_tree(state,id)?}),
            )
        }
    }
}

pub fn view_tree(state: &State, id: &str) -> Result<String> {
    validate(state)?;
    let view = state
        .views
        .get(id)
        .ok_or_else(|| ModelError::new("not_found", "view does not exist"))?;
    fn walk(node: &Layout, depth: usize, state: &State, focus: Option<&str>, out: &mut String) {
        out.push_str(&"  ".repeat(depth));
        match node {
            Layout::Scope {
                subject, content, ..
            } => {
                out.push_str(&format!(
                    "scope {}\n",
                    subject.title(state).unwrap_or_default()
                ));
                if let Some(c) = content {
                    walk(c, depth + 1, state, focus, out);
                }
            }
            Layout::Tab { tab } => {
                let title = state.tabs.get(tab).map(|t| t.title.as_str()).unwrap_or_default();
                out.push_str(&format!(
                    "{}tab {tab}: {title}\n",
                    if focus == Some(tab) { "* " } else { "  " }
                ));
            }
            Layout::Split {
                axis,
                ratio_millis,
                first,
                second,
            } => {
                out.push_str(&format!(
                    "split {axis:?} {ratio_millis}/{}\n",
                    1000 - ratio_millis
                ));
                walk(first, depth + 1, state, focus, out);
                walk(second, depth + 1, state, focus, out);
            }
            Layout::Stack { children, active } => {
                out.push_str(&format!("stack (active child {active})\n"));
                for child in children {
                    walk(child, depth + 1, state, focus, out);
                }
            }
        }
    }
    let mut out = format!(
        "view {}: {} [revision {}]\n",
        view.id, view.name, state.revision
    );
    let effective = effective_view(state, view)?;
    let surface = state.view_surface(id);
    match &effective.layout {
        Some(layout) => walk(layout, 1, state, surface.focus.as_deref(), &mut out),
        None => out.push_str("  (empty)\n"),
    }
    Ok(out)
}
