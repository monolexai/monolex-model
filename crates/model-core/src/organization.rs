use crate::*;
use std::collections::BTreeSet;

impl Member {
    pub fn subject(&self) -> Subject {
        match self {
            Self::Tab { id } => Subject::Tab { id: id.clone() },
            Self::Group { id } => Subject::Group { id: id.clone() },
        }
    }
}
impl Container {
    pub fn subject(&self) -> Subject {
        match self {
            Self::Workspace { id } => Subject::Workspace { id: id.clone() },
            Self::Group { id } => Subject::Group { id: id.clone() },
        }
    }
    pub fn members<'a>(&self, state: &'a State) -> Result<&'a Vec<Member>> {
        match self {
            Self::Workspace { id } => state.workspaces.get(id).map(|w| &w.members),
            Self::Group { id } => state.groups.get(id).map(|g| &g.members),
        }
        .ok_or_else(|| ModelError::new("not_found", "reference parent does not exist"))
    }
    fn replace(&self, state: &mut State, members: Vec<Member>) -> Result<()> {
        match self {
            Self::Workspace { id } => state.workspaces.get_mut(id).map(|w| &mut w.members),
            Self::Group { id } => state.groups.get_mut(id).map(|g| &mut g.members),
        }
        .ok_or_else(|| ModelError::new("not_found", "reference parent does not exist"))?
        .clone_from(&members);
        Ok(())
    }
}

pub fn resolve_member(state: &State, member: &Member) -> Result<Vec<Id>> {
    match member {
        Member::Tab { id } => Ok(state.tabs.contains_key(id).then(|| id.clone()).into_iter().collect()),
        Member::Group { id } => resolve_group(state, id),
    }
}

pub(crate) fn extend_unique(
    out: &mut Vec<Id>,
    seen: &mut BTreeSet<Id>,
    ids: impl IntoIterator<Item = Id>,
) {
    for id in ids {
        if seen.insert(id.clone()) {
            out.push(id);
        }
    }
}

pub fn organized_tabs(state: &State) -> Result<BTreeSet<Id>> {
    let mut out = BTreeSet::new();
    for workspace in state.workspaces.values() {
        for member in &workspace.members {
            out.extend(resolve_member(state, member)?);
        }
    }
    Ok(out)
}

pub fn workspace_tabs(state: &State, id: &str) -> Result<Vec<Id>> {
    let Some(workspace) = state.workspaces.get(id) else { return Ok(Vec::new()) };
    let organized = organized_tabs(state)?;
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for member in &workspace.members {
        extend_unique(&mut out, &mut seen, resolve_member(state, member)?);
    }
    extend_unique(
        &mut out,
        &mut seen,
        state
            .tabs
            .values()
            .filter(|t| t.workspace == id && !organized.contains(&t.id))
            .map(|t| t.id.clone()),
    );
    Ok(out)
}

pub fn original_resource_key(
    state: &State,
    tab: &str,
    kind: BindingKind,
) -> Result<Option<ResourceKey>> {
    let work = state
        .tabs
        .get(tab)
        .ok_or_else(|| ModelError::new("not_found", "work does not exist"))?;
    let source = state
        .workspaces
        .get(&work.workspace)
        .ok_or_else(|| ModelError::new("not_found", "original source workspace does not exist"))?;
    Ok(work
        .bindings
        .iter()
        .find(|b| b.kind == kind)
        .map(|b| ResourceKey {
            source: source.source.clone(),
            kind,
            system: b.system.clone(),
            native_id: b.native_id.clone(),
        }))
}

fn insert_at(members: &mut Vec<Member>, member: Member, at: Option<usize>) -> Result<()> {
    let position = at.unwrap_or(members.len());
    if position > members.len() {
        return Err(ModelError::new(
            "invalid_position",
            "position exceeds the destination length after removal",
        ));
    }
    members.insert(position, member);
    Ok(())
}

pub(crate) fn link_reference(
    state: &mut State,
    parent: &Container,
    member: &Member,
    at: Option<usize>,
) -> Result<()> {
    resolve_member(state, member)?;
    let mut members = parent.members(state)?.clone();
    if let Some(index) = members.iter().position(|m| m == member) {
        if at.is_none() {
            return Ok(());
        }
        members.remove(index);
    }
    insert_at(&mut members, member.clone(), at)?;
    parent.replace(state, members)
}

pub(crate) fn unlink_reference(
    state: &mut State,
    parent: &Container,
    member: &Member,
) -> Result<()> {
    let mut members = parent.members(state)?.clone();
    let index = members.iter().position(|m| m == member).ok_or_else(|| {
        ModelError::new(
            "not_a_member",
            "select an existing source reference, or explicitly link the member",
        )
    })?;
    members.remove(index);
    parent.replace(state, members)
}

pub(crate) fn move_reference(
    state: &mut State,
    from: &Container,
    to: &Container,
    member: &Member,
    at: Option<usize>,
) -> Result<()> {
    let mut source = from.members(state)?.clone();
    let source_index = source.iter().position(|m| m == member).ok_or_else(|| {
        ModelError::new(
            "not_a_member",
            "the source reference is absent; choose a current reference or link explicitly",
        )
    })?;
    if from == to {
        if at.is_none() {
            return Ok(());
        }
        source.remove(source_index);
        insert_at(&mut source, member.clone(), at)?;
        return from.replace(state, source);
    }
    let before: Vec<_> = state
        .views
        .values()
        .filter_map(|v| structure(state, v).ok().map(|tree| (v.id.clone(), tree)))
        .collect();
    let mut destination = to.members(state)?.clone();
    let existing = destination.iter().position(|m| m == member);
    source.remove(source_index);
    match (existing, at) {
        (Some(_), None) => {}
        (Some(index), Some(position)) => {
            destination.remove(index);
            insert_at(&mut destination, member.clone(), Some(position))?;
        }
        (None, position) => insert_at(&mut destination, member.clone(), position)?,
    }
    from.replace(state, source)?;
    to.replace(state, destination)?;
    validate_groups(state)?;
    let subject = member.subject();
    for (view_id, old_tree) in before {
        let Some(view) = state.views.get(&view_id) else {
            continue;
        };
        let Ok(new_tree) = structure(state, view) else {
            continue;
        };
        let old = old_tree.references(from, &subject);
        let new = new_tree.references(to, &subject);
        let mappings: Vec<_> = old
            .iter()
            .filter_map(|old| {
                let parts: Vec<String> = serde_json::from_str(&old.anchor).ok()?;
                let nearest = new
                    .iter()
                    .enumerate()
                    .max_by_key(|(index, n)| {
                        let other: Vec<String> =
                            serde_json::from_str(&n.anchor).unwrap_or_default();
                        (
                            parts
                                .iter()
                                .zip(other.iter())
                                .take_while(|(a, b)| a == b)
                                .count(),
                            std::cmp::Reverse(*index),
                        )
                    })
                    .map(|(_, n)| *n)?;
                Some((old.anchor.clone(), nearest.anchor.clone()))
            })
            .collect();
        let surface = state.surface.views.entry(view_id.clone()).or_default();
        remap_overrides(surface, &mappings, existing.is_some());
        if state.surface.active_view.as_ref() == Some(&view_id) {
            if let Some(new) = new.first() {
                for (work, anchor) in new.work_occurrences() {
                    surface.preferred_occurrences.insert(work, anchor);
                }
            }
        }
    }
    Ok(())
}

fn remap_overrides(surface: &mut ViewSurface, mappings: &[(Id, Id)], destination_existed: bool) {
    let mapped = |anchor: &str| {
        mappings
            .iter()
            .find_map(|(a, b)| remap_anchor(anchor, a, b))
    };
    let folded: Vec<_> = surface
        .folded
        .iter()
        .filter_map(|a| mapped(a).map(|b| (a.clone(), b)))
        .collect();
    let expanded: Vec<_> = surface
        .expanded
        .iter()
        .filter_map(|a| mapped(a).map(|b| (a.clone(), b)))
        .collect();
    for (a, _) in &folded {
        surface.folded.remove(a);
    }
    for (a, _) in &expanded {
        surface.expanded.remove(a);
    }
    if !destination_existed {
        for (_, b) in folded {
            if !surface.expanded.contains(&b) {
                surface.folded.insert(b);
            }
        }
        for (_, b) in expanded {
            if !surface.folded.contains(&b) {
                surface.expanded.insert(b);
            }
        }
    }
    for anchor in surface.preferred_occurrences.values_mut() {
        if let Some(next) = mapped(anchor) {
            *anchor = next;
        }
    }
}

pub fn occurrence_root(view: &str, subject: &Subject) -> Id {
    serde_json::to_string(&vec![
        "occ3".to_string(),
        view.to_string(),
        subject.kind().to_string(),
        subject.id().to_string(),
    ])
    .expect("string tuple")
}
pub fn occurrence_child(parent: &str, kind: &str, id: &str) -> Id {
    let mut parts: Vec<String> =
        serde_json::from_str(parent).unwrap_or_else(|_| vec!["custom".into(), parent.into()]);
    parts.push(kind.into());
    parts.push(id.into());
    serde_json::to_string(&parts).expect("string tuple")
}
pub fn remap_anchor(anchor: &str, from: &str, to: &str) -> Option<Id> {
    let parts: Vec<String> = serde_json::from_str(anchor).ok()?;
    let from: Vec<String> = serde_json::from_str(from).ok()?;
    let mut to: Vec<String> = serde_json::from_str(to).ok()?;
    if !parts.starts_with(&from) {
        return None;
    }
    to.extend_from_slice(&parts[from.len()..]);
    Some(serde_json::to_string(&to).expect("string tuple"))
}
