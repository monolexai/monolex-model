use crate::{Id, Layout, ModelError, Result, MAX_LAYOUT_DEPTH};
use std::collections::BTreeSet;

impl Layout {
    pub fn tabs(&self) -> Vec<Id> {
        match self {
            Self::Scope { content, .. } => content.as_ref().map(|c| c.tabs()).unwrap_or_default(),
            Self::Tab { tab } => vec![tab.clone()],
            Self::Split { first, second, .. } => {
                let mut result = first.tabs();
                result.extend(second.tabs());
                result
            }
            Self::Stack { children, .. } => children.iter().flat_map(Self::tabs).collect(),
        }
    }

    pub fn displayed_tabs(&self) -> Vec<Id> {
        match self {
            Self::Scope { content, .. } => content
                .as_ref()
                .map(|c| c.displayed_tabs())
                .unwrap_or_default(),
            Self::Tab { tab } => vec![tab.clone()],
            Self::Split { first, second, .. } => {
                let mut result = first.displayed_tabs();
                result.extend(second.displayed_tabs());
                result
            }
            Self::Stack { children, active } => children
                .get(*active)
                .map(Self::displayed_tabs)
                .unwrap_or_default(),
        }
    }

    pub(crate) fn retain(self, keep: &BTreeSet<Id>) -> Option<Self> {
        match self {
            Self::Scope {
                subject,
                anchor,
                role,
                content,
            } => Some(Self::Scope {
                subject,
                anchor,
                role,
                content: content.and_then(|c| c.retain(keep)).map(Box::new),
            }),
            Self::Tab { ref tab } if !keep.contains(tab) => None,
            leaf @ Self::Tab { .. } => Some(leaf),
            Self::Split {
                axis,
                ratio_millis,
                first,
                second,
            } => match (first.retain(keep), second.retain(keep)) {
                (Some(a), Some(b)) => Some(Self::Split {
                    axis,
                    ratio_millis,
                    first: Box::new(a),
                    second: Box::new(b),
                }),
                (a, b) => a.or(b),
            },
            Self::Stack { children, active } => {
                let mut kept = Vec::new();
                let mut next_active = None;
                for (index, child) in children.into_iter().enumerate() {
                    if let Some(child) = child.retain(keep) {
                        if index == active {
                            next_active = Some(kept.len());
                        }
                        kept.push(child);
                    }
                }
                match kept.len() {
                    0 => None,
                    1 => kept.pop(),
                    n => Some(Self::Stack {
                        children: kept,
                        active: next_active.unwrap_or(active.min(n - 1)),
                    }),
                }
            }
        }
    }

    pub(crate) fn swap(&mut self, a: &str, b: &str) {
        match self {
            Self::Scope { content, .. } => {
                if let Some(c) = content {
                    c.swap(a, b);
                }
            }
            Self::Tab { tab } => {
                if tab == a {
                    *tab = b.into();
                } else if tab == b {
                    *tab = a.into();
                }
            }
            Self::Split { first, second, .. } => {
                first.swap(a, b);
                second.swap(a, b);
            }
            Self::Stack { children, .. } => children.iter_mut().for_each(|c| c.swap(a, b)),
        }
    }

    pub(crate) fn activate(&mut self, wanted: &str) -> bool {
        match self {
            Self::Scope { content, .. } => content.as_mut().is_some_and(|c| c.activate(wanted)),
            Self::Tab { tab } => tab == wanted,
            Self::Split { first, second, .. } => first.activate(wanted) || second.activate(wanted),
            Self::Stack { children, active } => {
                for (index, child) in children.iter_mut().enumerate() {
                    if child.activate(wanted) {
                        *active = index;
                        return true;
                    }
                }
                false
            }
        }
    }

    pub(crate) fn resize(&mut self, path: &[usize], ratio: u16) -> Result<()> {
        if path.len() > MAX_LAYOUT_DEPTH {
            return Err(ModelError::new("layout_depth", "node path is too deep"));
        }
        if path.is_empty() {
            return match self {
                Self::Split { ratio_millis, .. } => {
                    *ratio_millis = ratio;
                    Ok(())
                }
                _ => Err(ModelError::new(
                    "not_a_split",
                    "the selected layout node is not a split",
                )),
            };
        }
        let child = match self {
            Self::Scope { content, .. } => {
                if path[0] == 0 {
                    content.as_mut().map(|c| c.as_mut())
                } else {
                    None
                }
            }
            Self::Split { first, second, .. } => match path[0] {
                0 => Some(first.as_mut()),
                1 => Some(second.as_mut()),
                _ => None,
            },
            Self::Stack { children, .. } => children.get_mut(path[0]),
            Self::Tab { .. } => None,
        }
        .ok_or_else(|| ModelError::new("invalid_layout_path", "the layout node does not exist"))?;
        child.resize(&path[1..], ratio)
    }
}

pub(crate) fn append(layout: Option<Layout>, tab: Id) -> Layout {
    let leaf = Layout::Tab { tab: tab.clone() };
    match layout {
        Some(Layout::Scope {
            subject,
            anchor,
            role,
            content,
        }) => Layout::Scope {
            subject,
            anchor,
            role,
            content: Some(Box::new(append(content.map(|c| *c), tab))),
        },
        None => leaf,
        Some(Layout::Stack {
            mut children,
            active,
        }) => {
            children.push(leaf);
            Layout::Stack { children, active }
        }
        Some(prior) => Layout::Stack {
            children: vec![prior, leaf],
            active: 0,
        },
    }
}

pub(crate) fn stack(tabs: &[Id]) -> Option<Layout> {
    match tabs {
        [] => None,
        [tab] => Some(Layout::Tab { tab: tab.clone() }),
        _ => Some(Layout::Stack {
            children: tabs
                .iter()
                .map(|tab| Layout::Tab { tab: tab.clone() })
                .collect(),
            active: 0,
        }),
    }
}

pub fn validate_layout(layout: &Layout) -> Result<Vec<Id>> {
    fn walk(
        node: &Layout,
        depth: usize,
        seen: &mut BTreeSet<Id>,
        order: &mut Vec<Id>,
    ) -> Result<()> {
        if depth > MAX_LAYOUT_DEPTH {
            return Err(ModelError::new(
                "layout_depth",
                "layout exceeds maximum depth",
            ));
        }
        match node {
            Layout::Scope {
                subject,
                anchor,
                role,
                content,
            } => {
                crate::validate_id(subject.id())?;
                if let Some(a) = anchor {
                    crate::validate_anchor(a)?;
                }
                if let crate::ScopeRole::Derived { rule } = role {
                    crate::validate_id(rule)?;
                }
                if let Some(c) = content {
                    walk(c, depth + 1, seen, order)?;
                }
            }
            Layout::Tab { tab } => {
                crate::validate_id(tab)?;
                if !seen.insert(tab.clone()) {
                    return Err(ModelError::new(
                        "duplicate_placement",
                        format!("tab {tab} is placed twice"),
                    ));
                }
                order.push(tab.clone());
            }
            Layout::Split {
                ratio_millis,
                first,
                second,
                ..
            } => {
                validate_ratio(*ratio_millis)?;
                walk(first, depth + 1, seen, order)?;
                walk(second, depth + 1, seen, order)?;
            }
            Layout::Stack { children, active } => {
                if children.len() < 2 || *active >= children.len() {
                    return Err(ModelError::new(
                        "invalid_stack",
                        "a stack needs at least two children and a valid active index",
                    ));
                }
                if children.len() > crate::MAX_ENTITIES {
                    return Err(ModelError::new("layout_limit", "too many stack children"));
                }
                for child in children {
                    walk(child, depth + 2, seen, order)?;
                }
            }
        }
        if seen.len() > crate::MAX_ENTITIES {
            return Err(ModelError::new("layout_limit", "too many placements"));
        }
        Ok(())
    }
    fn anchors(node: &Layout, seen: &mut BTreeSet<Id>) -> Result<()> {
        match node {
            Layout::Scope {
                anchor, content, ..
            } => {
                if let Some(a) = anchor {
                    if !seen.insert(a.clone()) {
                        return Err(ModelError::new(
                            "duplicate_context",
                            "scope anchor is repeated",
                        ));
                    }
                }
                if let Some(c) = content {
                    anchors(c, seen)?;
                }
            }
            Layout::Split { first, second, .. } => {
                anchors(first, seen)?;
                anchors(second, seen)?;
            }
            Layout::Stack { children, .. } => {
                for c in children {
                    anchors(c, seen)?;
                }
            }
            Layout::Tab { .. } => {}
        }
        Ok(())
    }
    let mut order = Vec::new();
    walk(layout, 1, &mut BTreeSet::new(), &mut order)?;
    anchors(layout, &mut BTreeSet::new())?;
    Ok(order)
}

pub fn validate_ratio(ratio: u16) -> Result<()> {
    if !(1..=999).contains(&ratio) {
        return Err(ModelError::new(
            "invalid_ratio",
            "ratio_millis must be between 1 and 999",
        ));
    }
    Ok(())
}
