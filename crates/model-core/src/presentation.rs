use crate::*;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize)]
pub struct PresentationNotice {
    pub code: String,
    pub anchor: Option<Id>,
    pub subject: Option<Subject>,
}
pub struct EffectiveView {
    pub tree: StructureNode,
    pub layout: Option<Layout>,
    pub notices: Vec<PresentationNotice>,
}

pub(crate) fn remove_missing_scopes(state: &State, layout: Layout) -> Option<Layout> {
    match layout {
        Layout::Scope {
            subject,
            anchor,
            role,
            content,
        } => {
            let content = content
                .and_then(|c| remove_missing_scopes(state, *c))
                .map(Box::new);
            if subject.title(state).is_err() {
                content.map(|c| *c)
            } else {
                Some(Layout::Scope {
                    subject,
                    anchor,
                    role,
                    content,
                })
            }
        }
        Layout::Split {
            axis,
            ratio_millis,
            first,
            second,
        } => combine_split(
            axis,
            ratio_millis,
            remove_missing_scopes(state, *first),
            remove_missing_scopes(state, *second),
        ),
        Layout::Stack { children, active } => combine_stack(
            children
                .into_iter()
                .map(|c| remove_missing_scopes(state, c))
                .collect(),
            active,
        ),
        leaf => Some(leaf),
    }
}
pub(crate) fn remove_tab(layout: Layout, id: &str) -> Option<Layout> {
    match layout {
        Layout::Tab { tab } if tab == id => None,
        Layout::Scope {
            subject: Subject::Tab { id: scope },
            content,
            ..
        } if scope == id => content.and_then(|c| remove_tab(*c, id)),
        Layout::Scope {
            subject,
            anchor,
            role,
            content,
        } => Some(Layout::Scope {
            subject,
            anchor,
            role,
            content: content.and_then(|c| remove_tab(*c, id)).map(Box::new),
        }),
        Layout::Split {
            axis,
            ratio_millis,
            first,
            second,
        } => combine_split(axis, ratio_millis, remove_tab(*first, id), remove_tab(*second, id)),
        Layout::Stack { children, active } => combine_stack(
            children.into_iter().map(|c| remove_tab(c, id)).collect(),
            active,
        ),
        leaf => Some(leaf),
    }
}
fn combine_split(
    axis: Axis,
    ratio_millis: u16,
    a: Option<Layout>,
    b: Option<Layout>,
) -> Option<Layout> {
    match (a, b) {
        (Some(a), Some(b)) => Some(Layout::Split {
            axis,
            ratio_millis,
            first: Box::new(a),
            second: Box::new(b),
        }),
        (a, b) => a.or(b),
    }
}
fn combine_stack(children: Vec<Option<Layout>>, active: usize) -> Option<Layout> {
    let mut out = Vec::new();
    let mut picked = None;
    for (i, c) in children.into_iter().enumerate() {
        if let Some(c) = c {
            if i == active {
                picked = Some(out.len());
            }
            out.push(c);
        }
    }
    match out.len() {
        0 => None,
        1 => out.pop(),
        n => Some(Layout::Stack {
            children: out,
            active: picked.unwrap_or(active.min(n - 1)),
        }),
    }
}

pub(crate) fn prune_empty(layout: Layout, root: bool) -> Option<Layout> {
    match layout {
        Layout::Scope {
            subject,
            anchor,
            role,
            content,
        } => {
            let content = content.and_then(|c| prune_empty(*c, false)).map(Box::new);
            if content.is_none() && !root {
                None
            } else {
                Some(Layout::Scope {
                    subject,
                    anchor,
                    role,
                    content,
                })
            }
        }
        Layout::Split {
            axis,
            ratio_millis,
            first,
            second,
        } => combine_split(
            axis,
            ratio_millis,
            prune_empty(*first, false),
            prune_empty(*second, false),
        ),
        Layout::Stack { children, active } => combine_stack(
            children
                .into_iter()
                .map(|c| prune_empty(c, false))
                .collect(),
            active,
        ),
        leaf => Some(leaf),
    }
}

pub fn scope_eligible(
    state: &State,
    view: &View,
    tree: &StructureNode,
    subject: &Subject,
    role: &ScopeRole,
    anchor: Option<&str>,
) -> Result<BTreeSet<Id>> {
    if matches!(role, ScopeRole::Derived { .. }) {
        let n = anchor
            .and_then(|a| tree.find(a))
            .filter(|n| n.subject == *subject && n.role == *role)
            .ok_or_else(|| {
                ModelError::new(
                    "stale_derived_scope",
                    "the grouping occurrence no longer exists",
                )
            })?;
        return Ok(n.tabs().into_iter().collect());
    }
    let ids = match (role, subject) {
        (ScopeRole::Origin, Subject::Workspace { id }) => state
            .tabs
            .values()
            .filter(|t| &t.workspace == id)
            .map(|t| t.id.clone())
            .collect(),
        (ScopeRole::Origin, _) => {
            return Err(ModelError::new(
                "invalid_scope_role",
                "origin scopes require a Workspace",
            ))
        }
        (_, Subject::View { id }) if id == &view.id => selected_tabs(state, &view.scope)?,
        (_, Subject::View { .. }) => {
            return Err(ModelError::new(
                "foreign_view_scope",
                "a layout belongs to its own View",
            ))
        }
        (ScopeRole::Neutral, _) => {
            return Err(ModelError::new(
                "invalid_scope_role",
                "neutral context requires its View",
            ))
        }
        (_, Subject::Group { id }) => resolve_group(state, id)?,
        (_, Subject::Workspace { id }) => workspace_tabs(state, id)?,
        (_, Subject::Project { id }) => {
            selected_tabs(state, &Selection::Project { id: id.clone() })?
        }
        (_, Subject::Tag { id }) => state
            .taggings
            .iter()
            .filter_map(|t| {
                if &t.tag == id {
                    if let Subject::Tab { id } = &t.subject {
                        return Some(id.clone());
                    }
                }
                None
            })
            .collect(),
        (_, Subject::Tab { .. }) => return Err(ModelError::new("invalid_scope", "work is a leaf")),
    };
    Ok(ids.into_iter().collect())
}

pub(crate) fn normalize_layout(
    state: &State,
    view: &View,
    tree: &StructureNode,
    layout: Layout,
    notices: &mut Vec<PresentationNotice>,
) -> Option<Layout> {
    match layout {
        Layout::Scope {
            subject,
            anchor,
            role,
            content,
        } => {
            let content = content.and_then(|c| normalize_layout(state, view, tree, *c, notices));
            let works: BTreeSet<_> = content
                .as_ref()
                .map(Layout::tabs)
                .unwrap_or_default()
                .into_iter()
                .collect();
            let honest = subject.title(state).is_ok()
                && scope_eligible(state, view, tree, &subject, &role, anchor.as_deref())
                    .is_ok_and(|allowed| works.is_subset(&allowed));
            if !honest {
                notices.push(PresentationNotice {
                    code: "scope_normalized".into(),
                    anchor,
                    subject: Some(subject),
                });
                content
            } else {
                Some(Layout::Scope {
                    subject,
                    anchor,
                    role,
                    content: content.map(Box::new),
                })
            }
        }
        Layout::Split {
            axis,
            ratio_millis,
            first,
            second,
        } => combine_split(
            axis,
            ratio_millis,
            normalize_layout(state, view, tree, *first, notices),
            normalize_layout(state, view, tree, *second, notices),
        ),
        Layout::Stack { children, active } => combine_stack(
            children
                .into_iter()
                .map(|c| normalize_layout(state, view, tree, c, notices))
                .collect(),
            active,
        ),
        leaf => Some(leaf),
    }
}

pub(crate) fn root_scope(view: &View, content: Option<Layout>) -> Layout {
    let subject = Subject::View {
        id: view.id.clone(),
    };
    Layout::Scope {
        anchor: Some(occurrence_root(&view.id, &subject)),
        subject,
        role: ScopeRole::Neutral,
        content: content.map(Box::new),
    }
}

pub fn effective_view(state: &State, view: &View) -> Result<EffectiveView> {
    let tree = structure(state, view)?;
    let mut notices = Vec::new();
    let surface = state.view_surface(&view.id);
    let wanted: BTreeSet<_> = tree
        .tabs()
        .into_iter()
        .filter(|id| !view.hidden.contains(id))
        .collect();
    let mut layout = if view.policy.structural || view.layout.is_none() {
        structural_layout(&tree, &view.hidden, &surface.preferred_occurrences)
    } else {
        view.layout
            .clone()
            .and_then(|l| l.retain(&wanted))
            .and_then(|l| normalize_layout(state, view, &tree, l, &mut notices))
    };
    let placed: BTreeSet<_> = layout
        .as_ref()
        .map(Layout::tabs)
        .unwrap_or_default()
        .into_iter()
        .collect();
    let missing: Vec<_> = tree
        .tabs()
        .into_iter()
        .filter(|id| wanted.contains(id) && !placed.contains(id))
        .collect();
    for tab in missing {
        let root_admits = match &layout {
            Some(Layout::Scope {
                subject,
                role,
                anchor,
                ..
            }) => scope_eligible(state, view, &tree, subject, role, anchor.as_deref())
                .is_ok_and(|set| set.contains(&tab)),
            _ => false,
        };
        if layout.is_some() && !root_admits {
            layout = Some(root_scope(view, layout));
        }
        layout = Some(crate::layout::append(layout, tab));
    }
    layout = layout.and_then(|l| prune_empty(l, true));
    if !matches!(&layout, Some(Layout::Scope { .. })) {
        layout = Some(root_scope(view, layout));
    }
    if let (Some(l), Some(focus)) = (&mut layout, &surface.focus) {
        l.activate(focus);
    }
    Ok(EffectiveView {
        tree,
        layout,
        notices,
    })
}

pub(crate) fn assign_layout_anchors(layout: &mut Layout, view: &str, nonce: u64) {
    fn walk(l: &mut Layout, root: &str, nonce: u64, serial: &mut usize) {
        match l {
            Layout::Scope {
                anchor, content, ..
            } => {
                if anchor.is_none() {
                    *serial += 1;
                    *anchor = Some(occurrence_child(
                        root,
                        "authored",
                        &format!("{nonce}:{}", *serial),
                    ));
                }
                if let Some(c) = content {
                    walk(c, root, nonce, serial);
                }
            }
            Layout::Split { first, second, .. } => {
                walk(first, root, nonce, serial);
                walk(second, root, nonce, serial);
            }
            Layout::Stack { children, .. } => {
                for c in children {
                    walk(c, root, nonce, serial);
                }
            }
            Layout::Tab { .. } => {}
        }
    }
    walk(
        layout,
        &occurrence_root(view, &Subject::View { id: view.into() }),
        nonce,
        &mut 0,
    );
}

#[derive(Clone)]
struct Target {
    work: Option<Id>,
    context: Option<Id>,
}
fn replace_target(
    l: &mut Layout,
    target: &Target,
    carried: &Layout,
    axis: Axis,
    ratio: u16,
    before: bool,
) -> bool {
    let matches = match l {
        Layout::Tab { tab } => target.work.as_ref() == Some(tab),
        Layout::Scope { anchor, .. } => target
            .context
            .as_ref()
            .is_some_and(|a| anchor.as_ref() == Some(a)),
        _ => false,
    };
    if matches {
        let prior = l.clone();
        let (a, b) = if before {
            (carried.clone(), prior)
        } else {
            (prior, carried.clone())
        };
        *l = Layout::Split {
            axis,
            ratio_millis: ratio,
            first: Box::new(a),
            second: Box::new(b),
        };
        return true;
    }
    match l {
        Layout::Scope { content, .. } => content
            .as_mut()
            .is_some_and(|c| replace_target(c, target, carried, axis, ratio, before)),
        Layout::Split { first, second, .. } => {
            replace_target(first, target, carried, axis, ratio, before)
                || replace_target(second, target, carried, axis, ratio, before)
        }
        Layout::Stack { children, .. } => children
            .iter_mut()
            .any(|c| replace_target(c, target, carried, axis, ratio, before)),
        Layout::Tab { .. } => false,
    }
}
fn find_scope<'a>(l: &'a Layout, anchor: &str) -> Option<&'a Layout> {
    if let Layout::Scope {
        anchor: Some(a), ..
    } = l
    {
        if a == anchor {
            return Some(l);
        }
    }
    match l {
        Layout::Scope { content, .. } => content.as_ref().and_then(|c| find_scope(c, anchor)),
        Layout::Split { first, second, .. } => {
            find_scope(first, anchor).or_else(|| find_scope(second, anchor))
        }
        Layout::Stack { children, .. } => children.iter().find_map(|c| find_scope(c, anchor)),
        Layout::Tab { .. } => None,
    }
}
fn scopes_to<'a>(l: &'a Layout, tab: &str, out: &mut Vec<&'a Layout>) -> bool {
    if !l.tabs().iter().any(|id| id == tab) {
        return false;
    }
    match l {
        Layout::Scope { content, .. } => {
            out.push(l);
            if let Some(c) = content {
                scopes_to(c, tab, out);
            }
            true
        }
        Layout::Split { first, second, .. } => {
            scopes_to(first, tab, out) || scopes_to(second, tab, out)
        }
        Layout::Stack { children, .. } => children.iter().any(|c| scopes_to(c, tab, out)),
        Layout::Tab { .. } => true,
    }
}

pub(crate) fn place_work(
    state: &State,
    view: &View,
    tab: &str,
    beside: &str,
    axis: Axis,
    ratio: u16,
    before: bool,
) -> Result<Layout> {
    place_unit(
        state,
        view,
        Layout::Tab { tab: tab.into() },
        beside,
        axis,
        ratio,
        before,
    )
}
pub(crate) fn place_context(
    state: &State,
    view: &View,
    anchor: &str,
    beside: &str,
    axis: Axis,
    ratio: u16,
    before: bool,
) -> Result<Layout> {
    let effective = effective_view(state, view)?;
    let carried = effective
        .layout
        .as_ref()
        .and_then(|l| find_scope(l, anchor))
        .cloned()
        .or_else(|| {
            effective.tree.find(anchor).and_then(|n| {
                structural_layout(
                    n,
                    &view.hidden,
                    &state.view_surface(&view.id).preferred_occurrences,
                )
            })
        })
        .ok_or_else(|| {
            ModelError::new("not_placed", "context anchor is not present in this View")
        })?;
    place_unit(state, view, carried, beside, axis, ratio, before)
}
fn place_unit(
    state: &State,
    view: &View,
    carried: Layout,
    beside: &str,
    axis: Axis,
    ratio: u16,
    before: bool,
) -> Result<Layout> {
    validate_ratio(ratio)?;
    let effective = effective_view(state, view)?;
    let mut old = effective
        .layout
        .ok_or_else(|| ModelError::new("empty_view", "no placement target"))?;
    let moved: BTreeSet<_> = carried.tabs().into_iter().collect();
    if moved.is_empty() {
        return Err(ModelError::new(
            "empty_context",
            "choose a context containing a work",
        ));
    }
    let current: BTreeSet<_> = old.tabs().into_iter().collect();
    if !moved.is_subset(&current) || !current.contains(beside) {
        return Err(ModelError::new(
            "not_placed",
            "source and target must belong to the current visible selection",
        ));
    }
    if moved.contains(beside) {
        return Ok(old);
    }
    let mut scopes = Vec::new();
    scopes_to(&old, beside, &mut scopes);
    let mut target = Target {
        work: Some(beside.into()),
        context: None,
    };
    for scope in scopes.into_iter().rev() {
        if let Layout::Scope {
            subject,
            role,
            anchor,
            ..
        } = scope
        {
            if scope_eligible(
                state,
                view,
                &effective.tree,
                subject,
                role,
                anchor.as_deref(),
            )
            .is_ok_and(|set| moved.is_subset(&set))
            {
                break;
            }
            target = Target {
                work: None,
                context: anchor.clone(),
            };
        }
    }
    let keep = current.difference(&moved).cloned().collect();
    old = old
        .retain(&keep)
        .and_then(|l| prune_empty(l, true))
        .ok_or_else(|| ModelError::new("not_placed", "target was removed"))?;
    if !replace_target(&mut old, &target, &carried, axis, ratio, before) {
        return Err(ModelError::new(
            "stale_anchor",
            "the semantic target changed; recompute the candidate",
        ));
    }
    Ok(old)
}

pub(crate) fn swap_works(state: &State, view: &View, first: &str, second: &str) -> Result<Layout> {
    let effective = effective_view(state, view)?;
    let mut layout = effective
        .layout
        .ok_or_else(|| ModelError::new("empty_view", "no placements"))?;
    let works = layout.tabs();
    if !works.iter().any(|x| x == first) || !works.iter().any(|x| x == second) {
        return Err(ModelError::new("not_placed", "swap work is absent"));
    }
    layout.swap(first, second);
    Ok(prune_empty(layout, true).expect("root scope retained"))
}

pub(crate) fn stack_subset(state: &State, view: &View, tabs: &[Id]) -> Result<Layout> {
    let effective = effective_view(state, view)?;
    let mut layout = effective
        .layout
        .ok_or_else(|| ModelError::new("empty_view", "no placements"))?;
    let selected: BTreeSet<_> = tabs.iter().cloned().collect();
    let current: BTreeSet<_> = layout.tabs().into_iter().collect();
    if tabs.is_empty() || selected.len() != tabs.len() || !selected.is_subset(&current) {
        return Err(ModelError::new(
            "layout_selection_mismatch",
            "stack needs a nonempty unique subset of current placements",
        ));
    }
    let mut scopes = Vec::new();
    scopes_to(&layout, &tabs[0], &mut scopes);
    let anchor = scopes
        .into_iter()
        .rev()
        .find_map(|l| {
            if let Layout::Scope {
                subject,
                role,
                anchor,
                ..
            } = l
            {
                if selected.is_subset(&l.tabs().into_iter().collect())
                    && scope_eligible(
                        state,
                        view,
                        &effective.tree,
                        subject,
                        role,
                        anchor.as_deref(),
                    )
                    .is_ok_and(|set| selected.is_subset(&set))
                {
                    return anchor.clone();
                }
            }
            None
        });
    let keep = current.difference(&selected).cloned().collect();
    layout = layout.retain(&keep).expect("root scope retained");
    let mut stack = crate::layout::stack(tabs).expect("nonempty");
    if let Some(focus) = state.view_surface(&view.id).focus {
        stack.activate(&focus);
    }
    fn append_scope(l: &mut Layout, anchor: &str, unit: &Layout) -> bool {
        match l {
            Layout::Scope {
                anchor: Some(a),
                content,
                ..
            } if a == anchor => {
                *content = Some(Box::new(match content.take() {
                    None => unit.clone(),
                    Some(prior) => Layout::Split {
                        axis: Axis::Horizontal,
                        ratio_millis: 500,
                        first: prior,
                        second: Box::new(unit.clone()),
                    },
                }));
                true
            }
            Layout::Scope { content, .. } => content
                .as_mut()
                .is_some_and(|c| append_scope(c, anchor, unit)),
            Layout::Split { first, second, .. } => {
                append_scope(first, anchor, unit) || append_scope(second, anchor, unit)
            }
            Layout::Stack { children, .. } => {
                children.iter_mut().any(|c| append_scope(c, anchor, unit))
            }
            _ => false,
        }
    }
    if !anchor.as_deref().is_some_and(|anchor| append_scope(&mut layout, anchor, &stack)) {
        layout = match layout {
            Layout::Scope {
                subject,
                anchor,
                role,
                content,
            } => Layout::Scope {
                subject,
                anchor,
                role,
                content: Some(Box::new(match content {
                    None => stack,
                    Some(prior) => Layout::Split {
                        axis: Axis::Horizontal,
                        ratio_millis: 500,
                        first: prior,
                        second: Box::new(stack),
                    },
                })),
            },
            other => Layout::Split {
                axis: Axis::Horizontal,
                ratio_millis: 500,
                first: Box::new(other),
                second: Box::new(stack),
            },
        };
    }
    Ok(prune_empty(layout, true).expect("root scope retained"))
}
