use crate::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

impl Subject {
    pub fn id(&self) -> &str {
        match self {
            Self::Project { id }
            | Self::Workspace { id }
            | Self::Tab { id }
            | Self::Group { id }
            | Self::View { id }
            | Self::Tag { id } => id,
        }
    }
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Project { .. } => "project",
            Self::Workspace { .. } => "workspace",
            Self::Tab { .. } => "tab",
            Self::Group { .. } => "group",
            Self::View { .. } => "view",
            Self::Tag { .. } => "tag",
        }
    }
    pub fn title(&self, s: &State) -> Result<String> {
        let v = match self {
            Self::Project { id } => s.projects.get(id).map(|x| &x.name),
            Self::Workspace { id } => s.workspaces.get(id).map(|x| &x.name),
            Self::Tab { id } => s.tabs.get(id).map(|x| &x.title),
            Self::Group { id } => s.groups.get(id).map(|x| &x.name),
            Self::View { id } => s.views.get(id).map(|x| &x.name),
            Self::Tag { id } => s.tags.get(id).map(|x| &x.name),
        };
        v.cloned()
            .ok_or_else(|| ModelError::new("not_found", format!("subject {self:?} does not exist")))
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct StructureNode {
    pub subject: Subject,
    pub anchor: Id,
    pub edge_parent: Option<Container>,
    pub title: String,
    pub tags: BTreeSet<Id>,
    pub children: Vec<StructureNode>,
    pub role: ScopeRole,
    pub derived: bool,
}
impl StructureNode {
    pub fn tab(&self) -> Option<&str> {
        if let Subject::Tab { id } = &self.subject {
            Some(id)
        } else {
            None
        }
    }
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(Self::count).sum::<usize>()
    }
    fn collect(&self, seen: &mut BTreeSet<Id>, out: &mut Vec<Id>) {
        if let Some(id) = self.tab() {
            if seen.insert(id.into()) {
                out.push(id.into());
            }
        }
        for n in &self.children {
            n.collect(seen, out);
        }
    }
    pub fn tabs(&self) -> Vec<Id> {
        let mut out = Vec::new();
        self.collect(&mut BTreeSet::new(), &mut out);
        out
    }
    pub fn find(&self, anchor: &str) -> Option<&Self> {
        if self.anchor == anchor {
            return Some(self);
        }
        self.children.iter().find_map(|n| n.find(anchor))
    }
    pub fn references<'a>(&'a self, parent: &Container, subject: &Subject) -> Vec<&'a Self> {
        let mut out = Vec::new();
        if self.edge_parent.as_ref() == Some(parent) && &self.subject == subject {
            out.push(self);
        }
        for child in &self.children {
            out.extend(child.references(parent, subject));
        }
        out
    }
    pub fn reference(&self, parent: &Container, subject: &Subject) -> Option<&Self> {
        self.references(parent, subject).into_iter().next()
    }
    pub fn work_occurrences(&self) -> Vec<(Id, Id)> {
        let mut out = Vec::new();
        if let Some(id) = self.tab() {
            out.push((id.into(), self.anchor.clone()));
        }
        for n in &self.children {
            out.extend(n.work_occurrences());
        }
        out
    }
    pub fn scope_anchors(&self, subject: &Subject, out: &mut Vec<Id>) {
        if &self.subject == subject && self.tab().is_none() {
            out.push(self.anchor.clone());
        }
        for n in &self.children {
            n.scope_anchors(subject, out);
        }
    }
}

struct Builder<'a> {
    state: &'a State,
    eligible: BTreeSet<Id>,
    organized: BTreeSet<Id>,
    tags: BTreeMap<Subject, BTreeSet<Id>>,
    count: usize,
}
impl Builder<'_> {
    fn node(
        &mut self,
        subject: Subject,
        anchor: Id,
        edge_parent: Option<Container>,
        role: ScopeRole,
        children: Vec<StructureNode>,
    ) -> Result<StructureNode> {
        self.count += 1;
        if self.count > MAX_ENTITIES {
            return Err(ModelError::new(
                "structure_limit",
                "narrow the view scope: reference-node budget exceeded",
            ));
        }
        Ok(StructureNode {
            title: subject.title(self.state).unwrap_or_else(|_| subject.id().to_owned()),
            tags: self.tags.get(&subject).cloned().unwrap_or_default(),
            subject,
            anchor,
            edge_parent,
            derived: matches!(role, ScopeRole::Derived { .. }),
            role,
            children,
        })
    }
    fn member(
        &mut self,
        parent: &Container,
        anchor: &str,
        member: &Member,
        depth: usize,
    ) -> Result<Option<StructureNode>> {
        let subject = member.subject();
        let next = occurrence_child(anchor, subject.kind(), subject.id());
        match member {
            Member::Tab { id } if self.eligible.contains(id) => self
                .node(
                    subject,
                    next,
                    Some(parent.clone()),
                    ScopeRole::Semantic,
                    vec![],
                )
                .map(Some),
            Member::Tab { .. } => Ok(None),
            Member::Group { id } if self.state.groups.contains_key(id) => {
                self.group(id, next, Some(parent.clone()), depth).map(Some)
            }
            Member::Group { .. } => Ok(None),
        }
    }
    fn group(
        &mut self,
        id: &str,
        anchor: Id,
        edge_parent: Option<Container>,
        depth: usize,
    ) -> Result<StructureNode> {
        if depth >= MAX_DEPTH {
            return Err(ModelError::new(
                "group_depth",
                "group nesting exceeds maximum depth",
            ));
        }
        let members = self.state.groups.get(id).map(|g| g.members.clone()).unwrap_or_default();
        let parent = Container::Group { id: id.into() };
        let mut children = Vec::new();
        for m in members {
            if let Some(n) = self.member(&parent, &anchor, &m, depth + 1)? {
                children.push(n);
            }
        }
        self.node(
            Subject::Group { id: id.into() },
            anchor,
            edge_parent,
            ScopeRole::Semantic,
            children,
        )
    }
    fn workspace(&mut self, id: &str, anchor: Id, origin: bool) -> Result<StructureNode> {
        let members = self.state.workspaces.get(id).map(|w| w.members.clone()).unwrap_or_default();
        let parent = Container::Workspace { id: id.into() };
        let mut children = Vec::new();
        if !origin {
            for m in members {
                if let Some(n) = self.member(&parent, &anchor, &m, 0)? {
                    children.push(n);
                }
            }
        }
        let loose: Vec<_> = self
            .state
            .tabs
            .values()
            .filter(|t| {
                t.workspace == id
                    && self.eligible.contains(&t.id)
                    && (origin || !self.organized.contains(&t.id))
            })
            .map(|t| t.id.clone())
            .collect();
        for id in loose {
            children.push(self.node(
                Subject::Tab { id: id.clone() },
                occurrence_child(&anchor, "tab", &id),
                None,
                ScopeRole::Semantic,
                vec![],
            )?);
        }
        self.node(
            Subject::Workspace { id: id.into() },
            anchor,
            None,
            if origin {
                ScopeRole::Origin
            } else {
                ScopeRole::Semantic
            },
            children,
        )
    }
}

pub(crate) fn scope_subject(view: &View) -> Subject {
    match &view.scope {
        Selection::Project { id } => Subject::Project { id: id.clone() },
        Selection::Workspace { id } => Subject::Workspace { id: id.clone() },
        Selection::Group { id } => Subject::Group { id: id.clone() },
        Selection::Tabs { .. } => Subject::View {
            id: view.id.clone(),
        },
    }
}
fn filtered(
    mut node: StructureNode,
    rule: &FilterRule,
    inherited: bool,
    root: bool,
) -> Option<StructureNode> {
    let matched = rule.tags.iter().all(|id| node.tags.contains(id));
    let admitted = inherited || matched;
    if node.tab().is_some() {
        return admitted.then_some(node);
    }
    node.children = node
        .children
        .into_iter()
        .filter_map(|n| filtered(n, rule, inherited || (rule.branch && matched), false))
        .collect();
    (root || matched || !node.children.is_empty()).then_some(node)
}
fn scoped_filter(mut node: StructureNode, rule: &FilterRule) -> Option<StructureNode> {
    let applies = rule.anchor.as_ref().map_or_else(
        || rule.scope.as_ref().is_none_or(|s| s == &node.subject),
        |a| a == &node.anchor,
    );
    if applies {
        return filtered(node, rule, false, true);
    }
    node.children = node
        .children
        .into_iter()
        .filter_map(|n| scoped_filter(n, rule))
        .collect();
    Some(node)
}
pub fn grouping_rule_key(rule: &GroupRule) -> Id {
    rule.id.clone()
}
fn reanchor(node: &mut StructureNode, prefix: &str) {
    let prefix = match &node.role {
        ScopeRole::Derived { rule } => occurrence_child(prefix, "rule", rule),
        _ => prefix.into(),
    };
    node.anchor = occurrence_child(&prefix, node.subject.kind(), node.subject.id());
    for child in &mut node.children {
        reanchor(child, &node.anchor);
    }
}
fn scoped_group(mut node: StructureNode, rule: &GroupRule, s: &State) -> Result<StructureNode> {
    node.children = node
        .children
        .into_iter()
        .map(|n| scoped_group(n, rule, s))
        .collect::<Result<_>>()?;
    let applies = rule
        .anchor
        .as_ref()
        .map_or(node.subject == rule.scope, |a| a == &node.anchor);
    if !applies || node.children.is_empty() || node.derived {
        return Ok(node);
    }
    let mut buckets: BTreeMap<Id, Vec<StructureNode>> = BTreeMap::new();
    let mut other = Vec::new();
    let mut expanded = 0;
    for child in node.children {
        let keys: Vec<_> = rule.tags.intersection(&child.tags).cloned().collect();
        expanded += child.count() * keys.len().max(1);
        if expanded > MAX_ENTITIES {
            return Err(ModelError::new(
                "structure_limit",
                "grouping exceeds view reference budget",
            ));
        }
        if keys.is_empty() {
            other.push(child);
        } else {
            for key in keys {
                buckets.entry(key).or_default().push(child.clone());
            }
        }
    }
    node.children = Vec::new();
    let rule_key = grouping_rule_key(rule);
    for (id, mut children) in buckets {
        let subject = Subject::Tag { id: id.clone() };
        let anchor = occurrence_child(
            &occurrence_child(&node.anchor, "rule", &rule_key),
            "bucket",
            &id,
        );
        for child in &mut children {
            reanchor(child, &anchor);
        }
        node.children.push(StructureNode {
            title: format!("#{}", subject.title(s).unwrap_or_else(|_| id.clone())),
            subject,
            anchor,
            edge_parent: None,
            tags: BTreeSet::new(),
            children,
            role: ScopeRole::Derived {
                rule: rule_key.clone(),
            },
            derived: true,
        });
    }
    node.children.extend(other);
    Ok(node)
}

pub fn structure(state: &State, view: &View) -> Result<StructureNode> {
    let eligible: BTreeSet<_> = selected_tabs(state, &view.scope)?.into_iter().collect();
    let mut tags: BTreeMap<Subject, BTreeSet<Id>> = BTreeMap::new();
    for t in &state.taggings {
        tags.entry(t.subject.clone())
            .or_default()
            .insert(t.tag.clone());
    }
    let mut b = Builder {
        state,
        eligible,
        organized: organized_tabs(state)?,
        tags,
        count: 0,
    };
    let root = scope_subject(view);
    let anchor = occurrence_root(&view.id, &root);
    let mut tree = match &view.basis {
        Basis::Group { id } => {
            if root == (Subject::Group { id: id.clone() }) {
                b.group(id, anchor, None, 0)?
            } else {
                let grouped = b.group(id, occurrence_child(&anchor, "basis-group", id), None, 0)?;
                let represented: BTreeSet<_> = grouped.tabs().into_iter().collect();
                let mut children = vec![grouped];
                for id in selected_tabs(state, &view.scope)? {
                    if !represented.contains(&id) {
                        children.push(b.node(
                            Subject::Tab { id: id.clone() },
                            occurrence_child(&anchor, "tab", &id),
                            None,
                            ScopeRole::Semantic,
                            vec![],
                        )?);
                    }
                }
                b.node(root, anchor, None, ScopeRole::Semantic, children)?
            }
        }
        Basis::Flat => {
            let mut children = Vec::new();
            for id in selected_tabs(state, &view.scope)? {
                children.push(b.node(
                    Subject::Tab { id: id.clone() },
                    occurrence_child(&anchor, "tab", &id),
                    None,
                    ScopeRole::Semantic,
                    vec![],
                )?);
            }
            b.node(root, anchor, None, ScopeRole::Semantic, children)?
        }
        Basis::Origin => {
            let ids: BTreeSet<_> = b
                .eligible
                .iter()
                .filter_map(|id| state.tabs.get(id).map(|tab| tab.workspace.clone()))
                .collect();
            let mut children = Vec::new();
            for id in ids {
                children.push(b.workspace(&id, occurrence_child(&anchor, "origin", &id), true)?);
            }
            b.node(root, anchor, None, ScopeRole::Semantic, children)?
        }
        Basis::Organization => match &view.scope {
            Selection::Group { id } => b.group(id, anchor, None, 0)?,
            Selection::Workspace { id } => b.workspace(id, anchor, false)?,
            Selection::Tabs { ids } => {
                let mut children = Vec::new();
                for id in ids.iter().filter(|id| state.tabs.contains_key(*id)) {
                    children.push(b.node(
                        Subject::Tab { id: id.clone() },
                        occurrence_child(&anchor, "tab", id),
                        None,
                        ScopeRole::Semantic,
                        vec![],
                    )?);
                }
                b.node(root, anchor, None, ScopeRole::Semantic, children)?
            }
            Selection::Project { id } => {
                let mut children = Vec::new();
                let links = state.projects.get(id).map(|project| project.workspaces.as_slice()).unwrap_or_default();
                for id in links.iter().filter(|id| state.workspaces.contains_key(*id)) {
                    children.push(b.workspace(
                        id,
                        occurrence_child(&anchor, "workspace", id),
                        false,
                    )?);
                }
                b.node(root, anchor, None, ScopeRole::Semantic, children)?
            }
        },
    };
    for rule in &view.policy.filters {
        tree = scoped_filter(tree, rule)
            .ok_or_else(|| ModelError::new("structure_scope", "a view needs its scope context"))?;
    }
    for rule in &view.policy.grouping {
        tree = scoped_group(tree, rule, state)?;
    }
    if tree.count() > MAX_ENTITIES {
        return Err(ModelError::new(
            "structure_limit",
            "view reference budget exceeded",
        ));
    }
    Ok(tree)
}
pub fn view_tabs(state: &State, view: &View) -> Result<Vec<Id>> {
    Ok(structure(state, view)?.tabs())
}

pub(crate) fn structural_layout(
    tree: &StructureNode,
    hidden: &BTreeSet<Id>,
    preferred: &BTreeMap<Id, Id>,
) -> Option<Layout> {
    let available: BTreeSet<_> = tree
        .work_occurrences()
        .into_iter()
        .map(|(_, a)| a)
        .collect();
    fn balanced(mut nodes: Vec<Layout>, depth: usize) -> Option<Layout> {
        if nodes.is_empty() {
            return None;
        }
        if nodes.len() == 1 {
            return nodes.pop();
        }
        let right = nodes.split_off(nodes.len() / 2);
        Some(Layout::Split {
            axis: if depth % 2 == 0 {
                Axis::Horizontal
            } else {
                Axis::Vertical
            },
            ratio_millis: 500,
            first: Box::new(balanced(nodes, depth).expect("nonempty")),
            second: Box::new(balanced(right, depth).expect("nonempty")),
        })
    }
    fn walk(
        n: &StructureNode,
        hidden: &BTreeSet<Id>,
        preferred: &BTreeMap<Id, Id>,
        available: &BTreeSet<Id>,
        placed: &mut BTreeSet<Id>,
        depth: usize,
        root: bool,
    ) -> Option<Layout> {
        if let Some(id) = n.tab() {
            if hidden.contains(id) {
                return None;
            }
            if preferred
                .get(id)
                .is_some_and(|a| available.contains(a) && a != &n.anchor)
            {
                return None;
            }
            return placed
                .insert(id.into())
                .then(|| Layout::Tab { tab: id.into() });
        }
        let next = depth + usize::from(n.children.len() > 1);
        let children = n
            .children
            .iter()
            .filter_map(|c| walk(c, hidden, preferred, available, placed, next, false))
            .collect();
        let content = balanced(children, depth).map(Box::new);
        if content.is_none() && !root {
            return None;
        }
        Some(Layout::Scope {
            subject: n.subject.clone(),
            anchor: Some(n.anchor.clone()),
            role: n.role.clone(),
            content,
        })
    }
    walk(
        tree,
        hidden,
        preferred,
        &available,
        &mut BTreeSet::new(),
        0,
        true,
    )
}

pub(crate) fn validate_policy(p: &ViewPolicy) -> Result<()> {
    if p.filters.len() > 16 || p.grouping.len() > 16 || p.rule_serial > MAX_REVISION {
        return Err(ModelError::new(
            "policy_limit",
            "too many view rules or exhausted rule serial",
        ));
    }
    let mut rules = BTreeSet::new();
    for f in &p.filters {
        if let Some(a) = &f.anchor {
            validate_anchor(a)?;
        }
        if f.tags.is_empty() || f.tags.len() > 16 {
            return Err(ModelError::new("filter_tags", "a filter needs 1..16 tags"));
        }
    }
    for g in &p.grouping {
        if let Some(a) = &g.anchor {
            validate_anchor(a)?;
        }
        validate_id(&g.id)?;
        if !rules.insert(&g.id) {
            return Err(ModelError::new(
                "duplicate_rule",
                "grouping rule identity repeats",
            ));
        }
        if g.tags.is_empty() || g.tags.len() > 16 {
            return Err(ModelError::new(
                "grouping_tags",
                "a grouping needs 1..16 tags",
            ));
        }
    }
    Ok(())
}
pub fn validate_anchor(anchor: &str) -> Result<()> {
    text(anchor, 65536, false).map_err(|_| {
        ModelError::new(
            "invalid_anchor",
            "occurrence anchor must be bounded and contain no controls",
        )
    })
}
