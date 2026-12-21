use crate::Failure;
use monolex_model_core as core;
use serde::{de::{self, MapAccess, Visitor}, Deserialize, Deserializer, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fmt, marker::PhantomData};

const LIMIT: usize = 4 * 1024 * 1024;

fn unique<'de, D, T>(deserializer: D) -> Result<BTreeMap<String, T>, D::Error>
where D: Deserializer<'de>, T: Deserialize<'de> {
    struct Unique<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Unique<T> {
        type Value = BTreeMap<String, T>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("a map with unique keys") }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut result = BTreeMap::new();
            while let Some((key, value)) = map.next_entry::<String, T>()? {
                if result.insert(key, value).is_some() { return Err(de::Error::custom("duplicate saved map key")); }
            }
            Ok(result)
        }
    }
    deserializer.deserialize_map(Unique(PhantomData))
}

#[derive(Deserialize)]
struct Saved {
    version: u32,
    workspaces: Vec<Workspace>,
    active: usize,
    #[serde(default)] sidebar_width: Option<f64>,
    #[serde(default)] sidebar_section_split: Option<f64>,
    #[serde(default)] collapsed_space_keys: Vec<String>,
}
#[derive(Deserialize)]
struct Workspace {
    id: String,
    custom_name: Option<String>,
    identity_cwd: Option<String>,
    #[serde(deserialize_with = "unique")] public_pane_numbers: BTreeMap<String, u64>,
    next_public_pane_number: u64,
    public_tab_numbers: Vec<u64>,
    next_public_tab_number: u64,
    tabs: Vec<Tab>,
    active_tab: usize,
}
#[derive(Deserialize)]
struct Tab {
    custom_name: Option<String>,
    layout: Node,
    #[serde(deserialize_with = "unique")] panes: BTreeMap<String, Pane>,
    zoomed: bool,
    focused: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
struct Pane {
    cwd: Option<String>,
    #[serde(default)] agent_name: Option<String>,
    #[serde(default)] managed_agent_kind: Option<String>,
}
#[derive(Deserialize)]
enum Axis { Horizontal, Vertical }
#[derive(Deserialize)]
enum Node {
    Pane(u64),
    Split { direction: Axis, ratio: f64, first: Box<Node>, second: Box<Node> },
}

#[derive(Serialize)]
pub(crate) struct Report {
    schema: &'static str,
    source_version: u32,
    machine: String,
    source: String,
    pub workspaces: Vec<WorkspaceRef>,
    pub groups: Vec<GroupRef>,
    pub panes: Vec<PaneRef>,
    ratios: Vec<Ratio>,
    native_effects: bool,
    runtime_connection: &'static str,
    notes: Vec<String>,
}
#[derive(Serialize)]
pub(crate) struct WorkspaceRef {
    original_id: String, model_id: String, label_hint: Option<String>, cwd_hint: Option<String>,
    next_public_pane_number: u64, next_public_tab_number: u64,
}
#[derive(Serialize)]
pub(crate) struct GroupRef { workspace: String, public_tab_number: u64, model_id: String, view: String, label_hint: Option<String> }
#[derive(Serialize)]
pub(crate) struct PaneRef {
    workspace: String, original_id: u64, public_pane_number: u64, model_id: String,
    cwd_hint: Option<String>, availability: &'static str, reason: &'static str,
    agent_name_hint: Option<String>, managed_agent_kind_hint: Option<String>,
}
#[derive(Serialize)]
struct Ratio { group: String, path: String, original: f64, ratio_millis: u16 }

fn invalid(message: &str) -> Failure { Failure::refused("herdr_import_invalid", message) }
fn text(value: &str, limit: usize) -> Result<(), Failure> {
    if value.is_empty() || value.len() > limit || value.trim() != value || value.chars().any(char::is_control) {
        return Err(invalid("saved identity/context is empty, oversized or contains controls/edge whitespace"));
    }
    Ok(())
}
fn identifier(parts: &[&str]) -> Result<String, Failure> {
    let id = parts.iter().map(|part| format!("{}:{part}", part.len())).collect::<String>();
    core::validate_id(&id).map_err(Failure::model)?;
    Ok(id)
}
fn label(original: Option<&str>, fallback: String) -> String {
    let value = original.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&fallback);
    value.chars().filter(|c| !c.is_control()).take(120).collect()
}
fn layout(node: &Node, ids: &BTreeMap<u64, String>, seen: &mut BTreeSet<u64>,
    ratios: &mut Vec<Ratio>, group: &str, path: &str) -> Result<core::Layout, Failure> {
    match node {
        Node::Pane(native) => {
            if !seen.insert(*native) { return Err(invalid("the same saved Pane is placed twice in one native tab")); }
            let id = ids.get(native).ok_or_else(|| invalid("saved layout references a missing Pane"))?;
            Ok(core::Layout::Tab { tab: id.clone() })
        },
        Node::Split { direction, ratio, first, second } => {
            if !ratio.is_finite() || *ratio <= 0.0 || *ratio >= 1.0 { return Err(invalid("saved split ratio must be finite and strictly between zero and one")); }
            let millis = (*ratio * 1000.0).round();
            if !(1.0..=999.0).contains(&millis) { return Err(invalid("saved split ratio exceeds model precision; no silent clamping")); }
            let ratio_millis = millis as u16;
            ratios.push(Ratio { group: group.into(), path: path.into(), original: *ratio, ratio_millis });
            Ok(core::Layout::Split { axis: match direction { Axis::Horizontal => core::Axis::Horizontal, Axis::Vertical => core::Axis::Vertical }, ratio_millis,
                first: Box::new(layout(first, ids, seen, ratios, group, &format!("{path}/first"))?),
                second: Box::new(layout(second, ids, seen, ratios, group, &format!("{path}/second"))?) })
        },
    }
}

pub(crate) fn import(bytes: &[u8], machine: &str, source: &str, project: &str) -> Result<(core::State, Report), Failure> {
    if bytes.len() > LIMIT { return Err(invalid("saved input exceeds4MiB")); }
    text(machine, 64)?; text(source, 64)?; core::validate_id(project).map_err(Failure::model)?;
    let saved: Saved = serde_json::from_slice(bytes).map_err(Failure::json)?;
    let mut state = core::State::default();
    let mut report = Report { schema: "monolex-model.herdr-import.v1", source_version: saved.version, machine: machine.into(), source: source.into(),
        workspaces: vec![], groups: vec![], panes: vec![], ratios: vec![], native_effects: false, runtime_connection: "none",
        notes: vec!["Saved IDs are declarations only; no live execution was resolved or controlled.".into(),
            "Native tab groups and split recipes are preserved; labels/CWD never define identity.".into()] };
    let mut native_workspaces = BTreeSet::new(); let mut workspace_ids = vec![]; let mut edits = vec![];
    let mut surfaces = BTreeMap::new(); let mut active = None;
    for (workspace_index, workspace) in saved.workspaces.iter().enumerate() {
        let wid = match (|| -> Result<String, Failure> {
            text(&workspace.id, 96)?;
            if native_workspaces.contains(&workspace.id) { return Err(invalid("duplicate native Workspace ID")); }
            if workspace.tabs.len() != workspace.public_tab_numbers.len() { return Err(invalid("native tab identity mapping is missing; array position is not an identity")); }
            identifier(&["herdr", machine, source, "workspace", &workspace.id])
        })() {
            Ok(wid) => wid,
            Err(failure) => { report.notes.push(format!("Saved Workspace {} was left out: {}", workspace_index, failure.message)); continue; }
        };
        native_workspaces.insert(workspace.id.clone());
        workspace_ids.push(wid.clone());
        let mut members = vec![]; let mut public_tabs = BTreeSet::new(); let mut pane_hints = BTreeSet::new();
        for (tab_index, tab) in workspace.tabs.iter().enumerate() {
            let public_tab = workspace.public_tab_numbers[tab_index];
            let mut ratios = vec![];
            let built = (|| -> Result<_, Failure> {
                if public_tabs.contains(&public_tab) { return Err(invalid("duplicate public tab identity")); }
                let group = identifier(&["herdr", machine, source, "group", &workspace.id, &public_tab.to_string()])?;
                let view = identifier(&["herdr", machine, source, "view", &workspace.id, &public_tab.to_string()])?;
                let mut ids = BTreeMap::new();
                let mut fresh = vec![];
                for (key, pane) in &tab.panes {
                    let native = key.parse::<u64>().map_err(|_| invalid("native Pane key is not numeric"))?;
                    if native.to_string() != *key { return Err(invalid("native Pane ID is not canonical")); }
                    let public = workspace.public_pane_numbers.get(key).copied().unwrap_or(native);
                    let tid = identifier(&["herdr", machine, source, "pane", &workspace.id, key])?;
                    fresh.push((native, key, pane, public, tid.clone()));
                    ids.insert(native, tid);
                }
                if !ids.contains_key(&tab.focused) { return Err(invalid("saved root/focused Pane is missing")); }
                let mut seen = BTreeSet::new();
                let content = layout(&tab.layout, &ids, &mut seen, &mut ratios, &group, "root")?;
                Ok((group, view, ids, fresh, content))
            })();
            let (group, view, ids, fresh, content) = match built {
                Ok(built) => built,
                Err(failure) => {
                    report.notes.push(format!("Saved tab {public_tab} of Workspace {} was left out: {}", workspace.id, failure.message));
                    continue;
                }
            };
            public_tabs.insert(public_tab);
            report.ratios.append(&mut ratios);
            for (native, key, pane, public, tid) in fresh {
                if pane_hints.insert(native) {
                    state.tabs.insert(tid.clone(), core::Tab { id: tid.clone(), workspace: wid.clone(), title: label(pane.agent_name.as_deref(), format!("Pane {public}")), kind: core::TabKind::Terminal,
                        bindings: vec![core::Binding { kind: core::BindingKind::Pty, system: "herdr".into(), native_id: key.clone() }] });
                    report.panes.push(PaneRef { workspace: workspace.id.clone(), original_id: native, public_pane_number: public, model_id: tid.clone(), cwd_hint: pane.cwd.clone(),
                        availability: "unresolved", reason: "Saved Pane ID has no original PTY boot/generation or canonical Chat source proof.",
                        agent_name_hint: pane.agent_name.clone(), managed_agent_kind_hint: pane.managed_agent_kind.clone() });
                }
            }
            let title = label(tab.custom_name.as_deref(), format!("Tab {public_tab}"));
            state.groups.insert(group.clone(), core::Group { id: group.clone(), name: title.clone(), purpose: "Imported Herdr organization; native refs unresolved".into(),
                members: ids.values().cloned().map(|id| core::Member::Tab { id }).collect() });
            state.views.insert(view.clone(), core::View { id: view.clone(), name: title, scope: core::Selection::Group { id: group.clone() }, basis: core::Basis::Organization,
                hidden: BTreeSet::new(), layout: None, policy: core::ViewPolicy::default() });
            edits.push((view.clone(), core::Command::LayoutSet { view: view.clone(), layout: Some(core::Layout::Scope { subject: core::Subject::View { id: view.clone() }, anchor: None,
                role: core::ScopeRole::Neutral, content: Some(Box::new(content)) }) }));
            let focused = ids[&tab.focused].clone();
            surfaces.insert(view.clone(), core::ViewSurface { focus: Some(focused.clone()), zoom: tab.zoomed.then_some(focused), ..Default::default() });
            if workspace_index == saved.active && tab_index == workspace.active_tab { active = Some(view.clone()); }
            members.push(core::Member::Group { id: group.clone() });
            report.groups.push(GroupRef { workspace: workspace.id.clone(), public_tab_number: public_tab, model_id: group, view, label_hint: tab.custom_name.clone() });
        }
        state.workspaces.insert(wid.clone(), core::Workspace { id: wid.clone(), name: label(workspace.custom_name.as_deref(), workspace.id.clone()),
            source: core::WorkspaceSource { machine: machine.into(), owner: source.into(), topology: "herdr.saved.v3".into(), native_workspace: workspace.id.clone() }, members });
        report.workspaces.push(WorkspaceRef { original_id: workspace.id.clone(), model_id: wid, label_hint: workspace.custom_name.clone(), cwd_hint: workspace.identity_cwd.clone(),
            next_public_pane_number: workspace.next_public_pane_number, next_public_tab_number: workspace.next_public_tab_number });
    }
    state.projects.insert(project.into(), core::Project { id: project.into(), name: project.into(), workspaces: workspace_ids, groups: BTreeSet::new() });
    for (view, edit) in edits {
        match core::apply(&state, std::slice::from_ref(&edit)) {
            Ok(applied) => state = applied.state,
            Err(error) => report.notes.push(format!("Saved layout of view {view} was left out: {}", error.message)),
        }
    }
    state.surface.active_view = active; state.surface.views = surfaces;
    core::validate(&state).map_err(Failure::model)?;
    if saved.sidebar_width.is_some() || saved.sidebar_section_split.is_some() || !saved.collapsed_space_keys.is_empty() {
        report.notes.push("Herdr sidebar pixel/collapse preferences are not model data and remain in the original saved file.".into());
    }
    Ok((state, report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    fn fixture() -> Value { serde_json::from_str(include_str!("../tests/fixtures/herdr-v3.json")).unwrap() }
    fn accepted(value: &Value) -> (core::State, Report) {
        import(&serde_json::to_vec(value).unwrap(), "machine-a", "saved-profile", "my-project")
            .unwrap_or_else(|error| panic!("{}: {}", error.code, error.message))
    }

    #[test]
    fn native_workspaces_tabs_splits_focus_and_unresolved_ids_are_preserved() {
        let mut input = fixture();
        for tab in input["workspaces"][0]["tabs"].as_array_mut().unwrap() {
            tab["panes"]["31"]["agent_name"] = json!("Research");
            tab["panes"]["31"]["managed_agent_kind"] = json!("codex");
        }
        let (state, report) = accepted(&input);
        assert_eq!((state.workspaces.len(), state.groups.len(), state.views.len(), state.tabs.len()), (2, 3, 3, 3));
        assert_eq!(report.panes.len(), 3, "shared Pane31 is one work Tab with two group memberships");
        assert!(report.panes.iter().all(|pane| pane.availability == "unresolved"));
        assert!(!report.native_effects);
        let pane = report.panes.iter().find(|p| p.workspace == "workspace-a" && p.original_id == 31).unwrap();
        assert_eq!(pane.agent_name_hint.as_deref(), Some("Research"));
        assert_eq!(pane.managed_agent_kind_hint.as_deref(), Some("codex"));
        assert_eq!(state.tabs[&pane.model_id].title, "Research");
        assert_eq!(state.groups.values().filter(|g| g.members.contains(&core::Member::Tab { id: pane.model_id.clone() })).count(), 2);
        let active = report.groups.iter().find(|g| g.public_tab_number == 9).unwrap();
        assert_eq!(state.surface.active_view.as_deref(), Some(active.view.as_str()));
        let surface = state.view_surface(&active.view);
        assert_eq!(surface.focus.as_deref(), Some(pane.model_id.as_str()));
        assert_eq!(surface.zoom, surface.focus);
        assert_eq!(report.ratios[0].ratio_millis, 620);
        for view in state.views.values() { assert!(view.layout.is_some()); }
        core::project_display(&state, 120, 40).unwrap();
        core::project_display(&state, 10, 1).unwrap();
    }

    #[test]
    fn repeat_input_is_deterministic_and_other_machine_or_source_is_disjoint() {
        let bytes = serde_json::to_vec(&fixture()).unwrap();
        let (first, report) = accepted(&fixture()); let (again, other_report) = accepted(&fixture());
        assert_eq!(first, again);
        assert_eq!(serde_json::to_value(report).unwrap(), serde_json::to_value(other_report).unwrap());
        for (machine, source) in [("machine-b", "saved-profile"), ("machine-a", "another-profile")] {
            let (other, _) = import(&bytes, machine, source, "my-project").unwrap_or_else(|e| panic!("{}", e.message));
            assert!(first.tabs.keys().all(|id| !other.tabs.contains_key(id)));
        }
    }

    #[test]
    fn renames_cwd_and_native_tab_reordering_never_recreate_work_identity() {
        let original = fixture(); let (first, _) = accepted(&original); let mut changed = original;
        changed["workspaces"][0]["custom_name"] = json!("New label");
        changed["workspaces"][0]["tabs"][0]["custom_name"] = json!("Renamed group");
        for tab in changed["workspaces"][0]["tabs"].as_array_mut().unwrap() {
            for pane in tab["panes"].as_object_mut().unwrap().values_mut() { pane["cwd"] = json!("/another/hint"); }
        }
        changed["workspaces"][0]["tabs"].as_array_mut().unwrap().swap(0, 1);
        changed["workspaces"][0]["public_tab_numbers"].as_array_mut().unwrap().swap(0, 1);
        changed["workspaces"][0]["active_tab"] = json!(0);
        let (other, _) = accepted(&changed);
        assert_eq!(first.tabs.keys().collect::<Vec<_>>(), other.tabs.keys().collect::<Vec<_>>());
        assert_eq!(first.groups.keys().collect::<Vec<_>>(), other.groups.keys().collect::<Vec<_>>());
        assert_eq!(first.workspaces.keys().collect::<Vec<_>>(), other.workspaces.keys().collect::<Vec<_>>());
    }

    #[test]
    fn duplicate_fields_and_oversized_input_are_refused() {
        let duplicate = br#"{"version":3,"version":3,"workspaces":[],"active":0,"selected":0}"#;
        assert!(import(duplicate, "m", "s", "p").is_err());
        let duplicate_map = include_str!("../tests/fixtures/herdr-v3.json").replacen("\"31\": 1", "\"31\": 1, \"31\": 2", 1);
        assert!(import(duplicate_map.as_bytes(), "m", "s", "p").is_err());
        assert!(import(&vec![b' '; LIMIT + 1], "m", "s", "p").is_err());
    }

    #[test]
    fn explicit_context_is_required_and_empty_saved_state_is_valid() {
        let empty = br#"{"version":3,"workspaces":[],"active":0,"selected":0}"#;
        assert!(import(empty, "", "source", "p").is_err());
        assert!(import(empty, "machine", " source", "p").is_err());
        let (state, report) = import(empty, "machine", "source", "p").unwrap_or_else(|e| panic!("{}", e.message));
        assert!(state.tabs.is_empty() && state.surface.active_view.is_none());
        assert!(report.panes.is_empty());
    }
}
