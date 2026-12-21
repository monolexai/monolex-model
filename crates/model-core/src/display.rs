use crate::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub cols: u16,
    pub rows: u16,
}
impl Rect {
    fn workzone(self, requested: u16) -> (Self, Self, Option<Self>) {
        let height = requested.max(1).min(self.rows);
        let body = Self {
            rows: self.rows - height,
            ..self
        };
        let zone = Self {
            y: self.y + self.rows - height,
            rows: height,
            ..self
        };
        let identity = (self.cols > 0 && self.rows > 0).then(|| Self {
            y: self.y + self.rows - 1,
            rows: 1,
            ..self
        });
        (body, zone, identity)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct WorkMeasure {
    pub workzone_rows: u16,
    pub minimum_workzone_rows: u16,
    pub preferred_body_cols: u16,
    pub preferred_body_rows: u16,
}
impl Default for WorkMeasure {
    fn default() -> Self {
        Self {
            workzone_rows: 3,
            minimum_workzone_rows: 1,
            preferred_body_cols: 24,
            preferred_body_rows: 4,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct DisplayMetrics {
    pub default_work: WorkMeasure,
    pub scope_rows: u16,
    pub work: BTreeMap<Id, WorkMeasure>,
    pub contexts: BTreeMap<Id, u16>,
}
impl Default for DisplayMetrics {
    fn default() -> Self {
        Self {
            default_work: WorkMeasure::default(),
            scope_rows: 2,
            work: BTreeMap::new(),
            contexts: BTreeMap::new(),
        }
    }
}
impl DisplayMetrics {
    fn work(&self, id: &str) -> &WorkMeasure {
        self.work.get(id).unwrap_or(&self.default_work)
    }
    fn scope(&self, anchor: Option<&str>) -> u16 {
        anchor
            .and_then(|a| self.contexts.get(a))
            .copied()
            .unwrap_or(self.scope_rows)
    }
    pub fn validate(&self) -> Result<()> {
        if self.work.len() > MAX_ENTITIES || self.contexts.len() > MAX_ENTITIES {
            return Err(ModelError::new(
                "measurement_limit",
                "too many measurements",
            ));
        }
        if self.scope_rows == 0 || self.scope_rows > 300 {
            return Err(ModelError::new(
                "invalid_measurement",
                "a scope needs 1..300 Workzone rows",
            ));
        }
        for m in std::iter::once(&self.default_work).chain(self.work.values()) {
            if m.minimum_workzone_rows == 0
                || m.minimum_workzone_rows > m.workzone_rows
                || m.workzone_rows > 300
                || m.preferred_body_cols == 0
                || m.preferred_body_cols > 500
                || m.preferred_body_rows == 0
                || m.preferred_body_rows > 300
            {
                return Err(ModelError::new(
                    "invalid_measurement",
                    "invalid measured Workzone/body constraints",
                ));
            }
        }
        for (a, h) in &self.contexts {
            validate_anchor(a)?;
            if *h == 0 || *h > 300 {
                return Err(ModelError::new(
                    "invalid_measurement",
                    "invalid context height",
                ));
            }
        }
        for id in self.work.keys() {
            validate_id(id)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DisplayContext {
    pub id: Id,
    pub parent: Option<Id>,
    pub subject: Subject,
    pub anchor: Id,
    pub role: ScopeRole,
    pub name: String,
    pub area: Rect,
    pub body: Rect,
    pub workzone: Rect,
    pub identity: Option<Rect>,
    pub work: Option<Id>,
    pub compact: bool,
    pub folded: bool,
    pub identity_only: bool,
    pub path: Vec<usize>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Placement {
    pub context: Id,
    pub tab: Id,
    pub workspace: Id,
    pub source: WorkspaceSource,
    pub bindings: Vec<Binding>,
    pub body: Rect,
}
#[derive(Clone, Debug, Serialize)]
pub struct Divider {
    pub id: Id,
    pub parent: Id,
    pub path: Vec<usize>,
    pub axis: Axis,
    pub ratio_millis: u16,
    pub rect: Rect,
    pub area: Rect,
}
#[derive(Clone, Debug, Serialize)]
pub struct DisplayFrame {
    schema: &'static str,
    revision: u64,
    active_view: Option<Id>,
    canvas: Rect,
    root: Option<Id>,
    contexts: BTreeMap<Id, DisplayContext>,
    placements: BTreeMap<Id, Placement>,
    dividers: Vec<Divider>,
    input_target: Option<Id>,
    sidebar: Option<StructureNode>,
    selected_tabs: Vec<Id>,
    unshown_tabs: Vec<Id>,
    unfit_tabs: Vec<Id>,
    omitted_contexts: Vec<Id>,
    notices: Vec<PresentationNotice>,
    native_effects: bool,
    tree: String,
}
impl DisplayFrame {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn active_view(&self) -> Option<&str> {
        self.active_view.as_deref()
    }
    pub fn canvas(&self) -> Rect {
        self.canvas
    }
    pub fn root(&self) -> Option<&str> {
        self.root.as_deref()
    }
    pub fn sidebar(&self) -> Option<&StructureNode> {
        self.sidebar.as_ref()
    }
    pub fn dividers(&self) -> &[Divider] {
        &self.dividers
    }
    pub fn selected_tabs(&self) -> &[Id] {
        &self.selected_tabs
    }
    pub fn unshown_tabs(&self) -> &[Id] {
        &self.unshown_tabs
    }
    pub fn unfit_tabs(&self) -> &[Id] {
        &self.unfit_tabs
    }
    pub fn placements(&self) -> &BTreeMap<Id, Placement> {
        &self.placements
    }
    pub fn contexts(&self) -> &BTreeMap<Id, DisplayContext> {
        &self.contexts
    }
    pub fn input_target(&self) -> Option<&str> {
        self.input_target.as_deref()
    }
    pub fn notices(&self) -> &[PresentationNotice] {
        &self.notices
    }
    pub fn omitted_contexts(&self) -> &[Id] {
        &self.omitted_contexts
    }
}

fn minimum(node: &Layout, metrics: &DisplayMetrics) -> (u32, u32) {
    match node {
        Layout::Tab { tab } => {
            let m = metrics.work(tab);
            (
                u32::from(m.preferred_body_cols),
                u32::from(m.preferred_body_rows) + u32::from(m.workzone_rows),
            )
        }
        Layout::Scope {
            anchor, content, ..
        } => {
            let (w, h) = content
                .as_ref()
                .map(|c| minimum(c, metrics))
                .unwrap_or((1, 0));
            (w, h + u32::from(metrics.scope(anchor.as_deref())))
        }
        Layout::Stack { children, active } => minimum(&children[*active], metrics),
        Layout::Split {
            axis,
            first,
            second,
            ..
        } => {
            let (a, b) = minimum(first, metrics);
            let (c, d) = minimum(second, metrics);
            match axis {
                Axis::Horizontal => (a + c + 1, b.max(d)),
                Axis::Vertical => (a.max(c), b + d + 1),
            }
        }
    }
}
fn one_path(node: Layout, work: &str) -> Option<Layout> {
    if !node.tabs().iter().any(|id| id == work) {
        return None;
    }
    match node {
        Layout::Tab { .. } => Some(node),
        Layout::Scope {
            subject,
            anchor,
            role,
            content,
        } => Some(Layout::Scope {
            subject,
            anchor,
            role,
            content: content.and_then(|c| one_path(*c, work)).map(Box::new),
        }),
        Layout::Split { first, second, .. } => {
            one_path(*first, work).or_else(|| one_path(*second, work))
        }
        Layout::Stack { children, .. } => children.into_iter().find_map(|c| one_path(c, work)),
    }
}
fn is_folded(surface: &ViewSurface, subject: &Subject, anchor: Option<&str>) -> bool {
    if anchor.is_some_and(|a| surface.expanded.contains(a)) {
        return false;
    }
    anchor.is_some_and(|a| surface.folded.contains(a)) || surface.legacy_folded.contains(subject)
}
fn apply_folds(node: Layout, surface: &ViewSurface) -> Layout {
    match node {
        Layout::Scope {
            subject,
            anchor,
            role,
            content,
        } => {
            let mut content = content.map(|c| apply_folds(*c, surface));
            if is_folded(surface, &subject, anchor.as_deref()) {
                if let Some(c) = content.take() {
                    let ids = c.tabs();
                    let selected = surface
                        .focus
                        .as_ref()
                        .filter(|id| ids.contains(id))
                        .cloned()
                        .or_else(|| c.displayed_tabs().first().cloned())
                        .or_else(|| ids.first().cloned());
                    content = selected.and_then(|id| one_path(c, &id));
                }
            }
            Layout::Scope {
                subject,
                anchor,
                role,
                content: content.map(Box::new),
            }
        }
        Layout::Split {
            axis,
            ratio_millis,
            first,
            second,
        } => Layout::Split {
            axis,
            ratio_millis,
            first: Box::new(apply_folds(*first, surface)),
            second: Box::new(apply_folds(*second, surface)),
        },
        Layout::Stack { children, active } => Layout::Stack {
            children: children
                .into_iter()
                .map(|c| apply_folds(c, surface))
                .collect(),
            active,
        },
        leaf => leaf,
    }
}
fn frontier(
    layout: Layout,
    surface: &ViewSurface,
    cols: u16,
    rows: u16,
    metrics: &DisplayMetrics,
) -> (Layout, Vec<Id>, bool, Vec<Id>) {
    let mut layout = apply_folds(layout, surface);
    let ids = layout.tabs();
    let focused = surface
        .zoom
        .as_ref()
        .or(surface.focus.as_ref())
        .filter(|id| ids.contains(id))
        .cloned()
        .or_else(|| layout.displayed_tabs().first().cloned())
        .or_else(|| ids.first().cloned());
    let (mut compact, mut omitted, mut wanted) = (false, Vec::new(), Vec::new());
    if let Some(id) = focused {
        let (w, h) = minimum(&layout, metrics);
        if surface.zoom.is_some() || u32::from(cols) < w || u32::from(rows) < h {
            compact = true;
            if surface.zoom.is_none() {
                wanted = layout.displayed_tabs();
            }
            if let Some(one) = one_path(layout.clone(), &id) {
                layout = one;
            }
            loop {
                let trim = surface.zoom.is_some() || minimum(&layout, metrics).1 > u32::from(rows);
                if !trim {
                    break;
                }
                match layout {
                    Layout::Scope {
                        anchor,
                        content: Some(child),
                        ..
                    } => {
                        if let Some(a) = anchor {
                            omitted.push(a);
                        }
                        layout = *child;
                    }
                    other => {
                        layout = other;
                        break;
                    }
                }
            }
        }
    }
    (layout, omitted, compact, wanted)
}
fn context_id(anchor: &str) -> String {
    let mut id = String::from("scope:");
    for byte in anchor.bytes() {
        use std::fmt::Write;
        let _ = write!(&mut id, "{byte:02x}");
    }
    id
}

struct Painter<'a> {
    state: &'a State,
    surface: ViewSurface,
    metrics: &'a DisplayMetrics,
    compact: bool,
    frame: DisplayFrame,
}
impl Painter<'_> {
    fn context(
        &mut self,
        id: Id,
        parent: Option<Id>,
        subject: Subject,
        anchor: Id,
        role: ScopeRole,
        area: Rect,
        path: Vec<usize>,
        work: Option<Id>,
    ) -> Result<Rect> {
        if self.frame.contexts.len() >= MAX_ENTITIES {
            return Err(ModelError::new(
                "display_limit",
                "too many displayed contexts",
            ));
        }
        let mut identity_only = false;
        let requested = if let Some(id) = &work {
            let m = self.metrics.work(id);
            if area.cols == 0 || area.rows <= m.minimum_workzone_rows {
                identity_only = true;
                area.rows
            } else {
                m.workzone_rows
                    .min(area.rows - 1)
                    .max(m.minimum_workzone_rows)
            }
        } else {
            self.metrics.scope(Some(&anchor))
        };
        let (body, workzone, identity) = area.workzone(requested);
        let name = subject.title(self.state)?;
        let folded = is_folded(&self.surface, &subject, Some(&anchor));
        if self.frame.contexts.contains_key(&id) {
            return Err(ModelError::new(
                "display_identity",
                "context identity repeated",
            ));
        }
        if self.frame.root.is_none() {
            self.frame.root = Some(id.clone());
        }
        self.frame.contexts.insert(
            id.clone(),
            DisplayContext {
                id,
                parent,
                subject,
                anchor,
                role,
                name,
                area,
                body,
                workzone,
                identity,
                work,
                compact: self.compact,
                folded,
                identity_only,
                path,
            },
        );
        Ok(body)
    }
    fn paint(
        &mut self,
        node: &Layout,
        area: Rect,
        parent: Option<Id>,
        path: Vec<usize>,
    ) -> Result<()> {
        if path.len() > MAX_LAYOUT_DEPTH {
            return Err(ModelError::new(
                "layout_depth",
                "display path exceeds presentation depth",
            ));
        }
        match node {
            Layout::Tab { tab } => {
                let id = format!("work:{tab}");
                let anchor = occurrence_root(
                    self.frame.active_view.as_deref().unwrap_or(""),
                    &Subject::Tab { id: tab.clone() },
                );
                let body = self.context(
                    id.clone(),
                    parent,
                    Subject::Tab { id: tab.clone() },
                    anchor,
                    ScopeRole::Semantic,
                    area,
                    path,
                    Some(tab.clone()),
                )?;
                let work = self.state.tabs.get(tab).and_then(|t| {
                    self.state.workspaces.get(&t.workspace).map(|workspace| (t, workspace))
                });
                if let (true, Some((t, workspace))) = (body.cols > 0 && body.rows > 0, work) {
                    let p = Placement {
                        context: id,
                        tab: tab.clone(),
                        workspace: t.workspace.clone(),
                        source: workspace.source.clone(),
                        bindings: t.bindings.clone(),
                        body,
                    };
                    if self.frame.placements.insert(tab.clone(), p).is_some() {
                        return Err(ModelError::new(
                            "duplicate_placement",
                            "a Work cannot have two displayed bodies",
                        ));
                    }
                }
            }
            Layout::Scope {
                subject,
                anchor,
                role,
                content,
            } => {
                let Some(anchor) = anchor.clone() else {
                    if let Some(child) = content {
                        self.paint(child, area, parent, path)?;
                    }
                    return Ok(());
                };
                let id = context_id(&anchor);
                let body = self.context(
                    id.clone(),
                    parent,
                    subject.clone(),
                    anchor,
                    role.clone(),
                    area,
                    path.clone(),
                    None,
                )?;
                if let Some(child) = content {
                    if body.rows > 0 && body.cols > 0 {
                        let mut next = path;
                        next.push(0);
                        self.paint(child, body, Some(id), next)?;
                    }
                }
            }
            Layout::Stack { children, active } => {
                let mut next = path;
                next.push(*active);
                self.paint(&children[*active], area, parent, next)?;
            }
            Layout::Split {
                axis,
                ratio_millis,
                first,
                second,
            } => {
                let (w, h) = minimum(node, self.metrics);
                if u32::from(area.cols) < w || u32::from(area.rows) < h {
                    let focus = self.surface.focus.as_deref();
                    let (index, child) =
                        if focus.is_some_and(|id| second.tabs().iter().any(|x| x == id)) {
                            (1, second)
                        } else {
                            (0, first)
                        };
                    let mut next = path;
                    next.push(index);
                    self.paint(child, area, parent, next)?;
                    return Ok(());
                }
                let (a_min, b_min, length) = match axis {
                    Axis::Horizontal => (
                        minimum(first, self.metrics).0,
                        minimum(second, self.metrics).0,
                        area.cols,
                    ),
                    Axis::Vertical => (
                        minimum(first, self.metrics).1,
                        minimum(second, self.metrics).1,
                        area.rows,
                    ),
                };
                let available = u32::from(length) - 1;
                let n = (available * u32::from(*ratio_millis) / 1000)
                    .clamp(a_min, available - b_min) as u16;
                let (a, d, b) = match axis {
                    Axis::Horizontal => (
                        Rect { cols: n, ..area },
                        Rect {
                            x: area.x + n,
                            cols: 1,
                            ..area
                        },
                        Rect {
                            x: area.x + n + 1,
                            cols: length - n - 1,
                            ..area
                        },
                    ),
                    Axis::Vertical => (
                        Rect { rows: n, ..area },
                        Rect {
                            y: area.y + n,
                            rows: 1,
                            ..area
                        },
                        Rect {
                            y: area.y + n + 1,
                            rows: length - n - 1,
                            ..area
                        },
                    ),
                };
                let owner = parent.clone().ok_or_else(|| {
                    ModelError::new("display_parent", "split requires a visible context")
                })?;
                self.frame.dividers.push(Divider {
                    id: format!("split:{path:?}"),
                    parent: owner,
                    path: path.clone(),
                    axis: *axis,
                    ratio_millis: *ratio_millis,
                    rect: d,
                    area,
                });
                let mut pa = path.clone();
                pa.push(0);
                let mut pb = path;
                pb.push(1);
                self.paint(first, a, parent.clone(), pa)?;
                self.paint(second, b, parent, pb)?;
            }
        }
        Ok(())
    }
}

pub fn project_display(state: &State, cols: u16, rows: u16) -> Result<DisplayFrame> {
    project_display_measured(state, cols, rows, &DisplayMetrics::default())
}
pub fn project_display_measured(
    state: &State,
    cols: u16,
    rows: u16,
    metrics: &DisplayMetrics,
) -> Result<DisplayFrame> {
    validate(state)?;
    metrics.validate()?;
    if cols > 500 || rows > 300 {
        return Err(ModelError::new(
            "canvas_limit",
            "standalone demo canvas is bounded to 500 columns and 300 rows",
        ));
    }
    let canvas = Rect {
        x: 0,
        y: 0,
        cols,
        rows,
    };
    let mut frame = DisplayFrame {
        schema: "monolex-model.display.v2",
        revision: state.revision,
        active_view: state.surface.active_view.clone(),
        canvas,
        root: None,
        contexts: BTreeMap::new(),
        placements: BTreeMap::new(),
        dividers: vec![],
        input_target: None,
        sidebar: None,
        selected_tabs: vec![],
        unshown_tabs: vec![],
        unfit_tabs: vec![],
        omitted_contexts: vec![],
        notices: vec![],
        native_effects: false,
        tree: String::new(),
    };
    let Some((id, view)) = state
        .surface
        .active_view
        .as_ref()
        .and_then(|id| state.views.get(id).map(|view| (id, view)))
    else {
        return Ok(frame);
    };
    let surface = state.view_surface(id);
    let effective = match effective_view(state, view) {
        Ok(v) => v,
        Err(e) => {
            frame.notices.push(PresentationNotice {
                code: e.code,
                anchor: None,
                subject: Some(scope_subject(view)),
            });
            let mut painter = Painter {
                state,
                surface,
                metrics,
                compact: true,
                frame,
            };
            let subject = scope_subject(view);
            let anchor = occurrence_root(id, &subject);
            painter.context(
                context_id(&anchor),
                None,
                subject,
                anchor,
                ScopeRole::Semantic,
                canvas,
                vec![],
                None,
            )?;
            return Ok(painter.frame);
        }
    };
    frame.selected_tabs = effective.tree.tabs();
    frame.sidebar = Some(effective.tree);
    frame.notices = effective.notices;
    let mut layout = effective.layout;
    let mut compact = false;
    let mut wanted = Vec::new();
    if let Some(l) = layout.take() {
        let (l, omitted, small, shown) = frontier(l, &surface, cols, rows, metrics);
        layout = Some(l);
        frame.omitted_contexts = omitted;
        compact = small;
        wanted = shown;
    }
    let mut painter = Painter {
        state,
        surface: surface.clone(),
        metrics,
        compact,
        frame,
    };
    if let Some(l) = layout {
        painter.paint(&l, canvas, None, vec![])?;
    }
    let mut frame = painter.frame;
    frame.input_target = surface.focus.filter(|id| frame.placements.contains_key(id));
    frame.unshown_tabs = frame
        .selected_tabs
        .iter()
        .filter(|id| !frame.placements.contains_key(*id))
        .cloned()
        .collect();
    frame.unfit_tabs = wanted
        .into_iter()
        .filter(|id| frame.unshown_tabs.contains(id))
        .collect();
    fn walk(id: &str, depth: usize, frame: &DisplayFrame, out: &mut String) {
        let c = &frame.contexts[id];
        out.push_str(&format!(
            "{}{} {} body={}x{} at {},{}; own-name-row={}{}\n",
            "  ".repeat(depth),
            if c.work.is_some() { "work" } else { "scope" },
            c.name,
            c.body.cols,
            c.body.rows,
            c.body.x,
            c.body.y,
            c.identity
                .map(|r| r.y.to_string())
                .unwrap_or_else(|| "none".into()),
            if c.compact { " [compact]" } else { "" }
        ));
        let mut children: Vec<_> = frame
            .contexts
            .values()
            .filter(|n| n.parent.as_deref() == Some(id))
            .collect();
        children.sort_by(|a, b| a.path.cmp(&b.path));
        for child in children {
            walk(&child.id, depth + 1, frame, out);
        }
    }
    if let Some(root) = &frame.root {
        let mut tree = String::new();
        walk(root, 0, &frame, &mut tree);
        frame.tree = tree;
    }
    Ok(frame)
}

pub fn display_neighbor(
    state: &State,
    cols: u16,
    rows: u16,
    tab: &str,
    direction: Direction,
) -> Result<Option<Id>> {
    Ok(project_display(state, cols, rows)?.neighbor(tab, direction))
}

impl DisplayFrame {
    pub fn neighbor(&self, tab: &str, direction: Direction) -> Option<Id> {
        let frame = self;
        let Some(from) = frame.placements.get(tab) else {
            return None;
        };
        let a = from.body;
        let ax = 2 * i32::from(a.x) + i32::from(a.cols);
        let ay = 2 * i32::from(a.y) + i32::from(a.rows);
        let mut candidates = Vec::new();
        for (id, p) in &frame.placements {
            if id == tab {
                continue;
            }
            let b = p.body;
            let bx = 2 * i32::from(b.x) + i32::from(b.cols);
            let by = 2 * i32::from(b.y) + i32::from(b.rows);
            let (forward, cross, overlap) = match direction {
                Direction::Left => (
                    ax - bx,
                    (ay - by).abs(),
                    a.y < b.y + b.rows && b.y < a.y + a.rows,
                ),
                Direction::Right => (
                    bx - ax,
                    (ay - by).abs(),
                    a.y < b.y + b.rows && b.y < a.y + a.rows,
                ),
                Direction::Up => (
                    ay - by,
                    (ax - bx).abs(),
                    a.x < b.x + b.cols && b.x < a.x + a.cols,
                ),
                Direction::Down => (
                    by - ay,
                    (ax - bx).abs(),
                    a.x < b.x + b.cols && b.x < a.x + a.cols,
                ),
            };
            if forward > 0 {
                candidates.push((!overlap, forward, cross, id.clone()));
            }
        }
        candidates.sort();
        candidates.first().map(|x| x.3.clone())
    }
}
