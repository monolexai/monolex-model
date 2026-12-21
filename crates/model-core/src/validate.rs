use crate::*;
use std::collections::{BTreeMap, BTreeSet};

pub fn validate_id(id: &str) -> Result<()> {
    text(id, 256, false).map_err(|_| {
        ModelError::new(
            "invalid_id",
            "IDs must be nonempty, bounded and contain no control characters or edge whitespace",
        )
    })
}

pub(crate) fn text(value: &str, maximum: usize, empty: bool) -> Result<()> {
    if (!empty && value.is_empty())
        || value.len() > maximum
        || value.trim() != value
        || value.chars().any(char::is_control)
    {
        return Err(ModelError::new(
            "invalid_text",
            "text is empty, too long, or contains controls/edge whitespace",
        ));
    }
    Ok(())
}

pub(crate) fn exists<T>(map: &BTreeMap<Id, T>, id: &str, kind: &str) -> Result<()> {
    if !map.contains_key(id) {
        return Err(ModelError::new(
            "not_found",
            format!("{kind} {id} does not exist"),
        ));
    }
    Ok(())
}

pub fn resolve_group(state: &State, id: &str) -> Result<Vec<Id>> {
    fn walk(
        state: &State,
        id: &str,
        path: &mut BTreeSet<Id>,
        done: &mut BTreeSet<Id>,
        tabs: &mut BTreeSet<Id>,
        out: &mut Vec<Id>,
    ) -> Result<()> {
        if path.contains(id) {
            return Err(ModelError::new(
                "group_cycle",
                format!("group cycle reaches {id}"),
            ));
        }
        if path.len() >= MAX_DEPTH {
            return Err(ModelError::new(
                "group_depth",
                "group nesting exceeds maximum depth",
            ));
        }
        if done.contains(id) {
            return Ok(());
        }
        let Some(group) = state.groups.get(id) else { return Ok(()) };
        path.insert(id.into());
        for member in &group.members {
            match member {
                Member::Tab { id } => {
                    if state.tabs.contains_key(id) && tabs.insert(id.clone()) {
                        out.push(id.clone());
                    }
                }
                Member::Group { id } => walk(state, id, path, done, tabs, out)?,
            }
        }
        path.remove(id);
        done.insert(id.into());
        Ok(())
    }
    let mut out = Vec::new();
    walk(
        state,
        id,
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
        &mut out,
    )?;
    Ok(out)
}

pub fn selected_tabs(state: &State, selection: &Selection) -> Result<Vec<Id>> {
    match selection {
        Selection::Tabs { ids } => {
            let mut seen = BTreeSet::new();
            for id in ids {
                if !seen.insert(id) {
                    return Err(ModelError::new(
                        "duplicate_selection",
                        format!("tab {id} selected twice"),
                    ));
                }
            }
            Ok(ids.iter().filter(|id| state.tabs.contains_key(*id)).cloned().collect())
        }
        Selection::Group { id } => resolve_group(state, id),
        Selection::Workspace { id } => workspace_tabs(state, id),
        Selection::Project { id } => {
            let Some(project) = state.projects.get(id) else { return Ok(Vec::new()) };
            let mut out = Vec::new();
            let mut seen = BTreeSet::new();
            for id in &project.workspaces {
                extend_unique(&mut out, &mut seen, workspace_tabs(state, id)?);
            }
            Ok(out)
        }
    }
}

pub fn validate(state: &State) -> Result<()> {
    if state.revision > MAX_REVISION {
        return Err(ModelError::new(
            "revision_limit",
            "revision exceeds the exact JSON integer range",
        ));
    }
    for count in [
        state.projects.len(),
        state.workspaces.len(),
        state.tabs.len(),
        state.groups.len(),
        state.views.len(),
        state.tags.len(),
        state.taggings.len(),
    ] {
        if count > MAX_ENTITIES {
            return Err(ModelError::new("entity_limit", "too many model records"));
        }
    }
    for tag in state.tags.values() {
        text(&tag.name, 256, false)?;
    }
    for project in state.projects.values() {
        text(&project.name, 512, false)?;
    }
    let mut sources = BTreeSet::new();
    for workspace in state.workspaces.values() {
        text(&workspace.name, 512, false)?;
        for value in [
            &workspace.source.machine,
            &workspace.source.owner,
            &workspace.source.topology,
            &workspace.source.native_workspace,
        ] {
            text(value, 1024, false)?;
        }
        validate_members(&workspace.members)?;
        if !sources.insert(&workspace.source) {
            return Err(ModelError::new(
                "duplicate_workspace_source",
                "the same source is already registered",
            ));
        }
    }
    let mut bound_resources = BTreeSet::new();
    for tab in state.tabs.values() {
        text(&tab.title, 512, false)?;
        let mut kinds = BTreeSet::new();
        for binding in &tab.bindings {
            text(&binding.system, 256, false)?;
            if binding.native_id.is_empty() || binding.native_id.len() > 4096 {
                return Err(ModelError::new(
                    "invalid_text",
                    "text is empty, too long, or contains controls/edge whitespace",
                ));
            }
            if !bound_resources.insert((
                &tab.workspace,
                binding.kind,
                &binding.system,
                &binding.native_id,
            )) {
                return Err(ModelError::new(
                    "duplicate_native_binding",
                    "one exact declared native resource cannot be registered as two work Tabs",
                ));
            }
            if !kinds.insert(binding.kind) {
                return Err(ModelError::new(
                    "duplicate_binding",
                    "one binding per kind is allowed",
                ));
            }
        }
    }
    validate_groups(state)?;
    for view in state.views.values() {
        text(&view.name, 512, false)?;
        validate_policy(&view.policy)?;
        selected_tabs(state, &view.scope)?;
        if let Some(layout) = &view.layout {
            validate_layout(layout)?;
        }
    }
    if state.surface.views.len() > MAX_ENTITIES {
        return Err(ModelError::new(
            "surface_limit",
            "too many presentation states",
        ));
    }
    for surface in state.surface.views.values() {
        for count in [
            surface.folded.len(),
            surface.expanded.len(),
            surface.preferred_occurrences.len(),
            surface.legacy_folded.len(),
        ] {
            if count > MAX_ENTITIES {
                return Err(ModelError::new(
                    "surface_limit",
                    "too many surface overrides",
                ));
            }
        }
        for anchor in surface.folded.iter().chain(surface.expanded.iter()) {
            if anchor.is_empty() || anchor.len() > 65536 {
                return Err(ModelError::new(
                    "invalid_anchor",
                    "occurrence anchor must be bounded and contain no controls",
                ));
            }
        }
        for anchor in surface.preferred_occurrences.values() {
            if anchor.is_empty() || anchor.len() > 65536 {
                return Err(ModelError::new(
                    "invalid_anchor",
                    "occurrence anchor must be bounded and contain no controls",
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_members(members: &[Member]) -> Result<()> {
    if members.len() > MAX_ENTITIES {
        return Err(ModelError::new("member_limit", "too many members"));
    }
    let mut seen = BTreeSet::new();
    for member in members {
        if !seen.insert(member) {
            return Err(ModelError::new(
                "duplicate_member",
                "duplicate direct member",
            ));
        }
    }
    Ok(())
}

pub(crate) fn reconcile_views(state: &mut State) -> Result<()> {
    let known: BTreeSet<_> = state.tabs.keys().cloned().collect();
    for view in state.views.values_mut() {
        view.hidden.retain(|id| known.contains(id));
        view.layout = view.layout.take().and_then(|l| l.retain(&known));
    }
    let updates: Vec<_> = state
        .views
        .iter()
        .map(|(id, v)| {
            (
                id.clone(),
                v.layout
                    .clone()
                    .and_then(|l| crate::presentation::remove_missing_scopes(state, l)),
            )
        })
        .collect();
    for (id, layout) in updates {
        state.views.get_mut(&id).expect("existing view").layout = layout;
    }
    state
        .surface
        .views
        .retain(|id, _| state.views.contains_key(id));
    let selections: Vec<_> = state
        .views
        .values()
        .map(|v| {
            let eligible = selected_tabs(state, &v.scope).unwrap_or_default();
            let visible = view_tabs(state, v).unwrap_or_else(|_| eligible.clone());
            (
                v.id.clone(),
                visible
                    .into_iter()
                    .filter(|id| !v.hidden.contains(id))
                    .collect::<BTreeSet<_>>(),
            )
        })
        .collect();
    for (id, wanted) in selections {
        let surface = state.surface.views.entry(id).or_default();
        if surface
            .focus
            .as_ref()
            .is_some_and(|id| !wanted.contains(id))
        {
            surface.focus = None;
        }
        if surface.zoom.as_ref().is_some_and(|id| !wanted.contains(id)) {
            surface.zoom = None;
        }
        surface
            .preferred_occurrences
            .retain(|id, _| known.contains(id));
        surface.legacy_folded.retain(|subject| match subject {
            Subject::Tab { id } => known.contains(id),
            Subject::Group { id } => state.groups.contains_key(id),
            Subject::Workspace { id } => state.workspaces.contains_key(id),
            Subject::Project { id } => state.projects.contains_key(id),
            Subject::View { id } => state.views.contains_key(id),
            Subject::Tag { id } => state.tags.contains_key(id),
        });
    }
    Ok(())
}

pub(crate) fn validate_groups(state: &State) -> Result<()> {
    for group in state.groups.values() {
        text(&group.name, 512, false)?;
        if group.purpose.len() > 4096
            || group
                .purpose
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            return Err(ModelError::new(
                "invalid_purpose",
                "purpose is too long or contains control characters",
            ));
        }
        if group.members.len() > MAX_ENTITIES {
            return Err(ModelError::new("member_limit", "too many group members"));
        }
        let mut seen = BTreeSet::new();
        for member in &group.members {
            if !seen.insert(member) {
                return Err(ModelError::new(
                    "duplicate_member",
                    "duplicate direct group member",
                ));
            }
        }
    }
    fn group_height(
        state: &State,
        id: &str,
        path: &mut BTreeSet<Id>,
        memo: &mut BTreeMap<Id, usize>,
    ) -> Result<usize> {
        if path.contains(id) {
            return Err(ModelError::new(
                "group_cycle",
                format!("group cycle reaches {id}"),
            ));
        }
        if path.len() >= MAX_DEPTH {
            return Err(ModelError::new(
                "group_depth",
                "group nesting exceeds maximum depth",
            ));
        }
        if let Some(height) = memo.get(id) {
            if path.len() + height > MAX_DEPTH {
                return Err(ModelError::new(
                    "group_depth",
                    "group nesting exceeds maximum depth",
                ));
            }
            return Ok(*height);
        }
        path.insert(id.into());
        let mut height = 1;
        for member in state.groups.get(id).map(|group| group.members.as_slice()).unwrap_or_default() {
            if let Member::Group { id } = member {
                height = height.max(1 + group_height(state, id, path, memo)?);
            }
        }
        path.remove(id);
        memo.insert(id.into(), height);
        Ok(height)
    }
    let mut memo = BTreeMap::new();
    for id in state.groups.keys() {
        group_height(state, id, &mut BTreeSet::new(), &mut memo)?;
    }
    Ok(())
}
