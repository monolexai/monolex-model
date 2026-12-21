use crate::{
    Axis, Basis, Binding, BindingKind, Container, Direction, DisplayMetrics, FilterRule, GroupRule,
    Id, Layout, Member, Selection, Subject, TabKind, WorkspaceSource,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op")]
#[schemars(description = "One versioned public command grammar, used by both JSON and human CLI adapters.")]
pub enum Command {
    #[serde(rename = "tag.create")]
    TagCreate { id: Id, name: String },
    #[serde(rename = "tag.rename")]
    TagRename { id: Id, name: String },
    #[serde(rename = "tag.remove")]
    TagRemove { id: Id },
    #[serde(rename = "tag.attach")]
    TagAttach { tag: Id, subject: Subject },
    #[serde(rename = "tag.detach")]
    TagDetach { tag: Id, subject: Subject },
    #[serde(rename = "view.activate")]
    ViewActivate { id: Option<Id> },
    #[serde(rename = "view.rules")]
    ViewRules {
        view: Id,
        filters: Vec<FilterRule>,
        grouping: Vec<GroupRule>,
    },
    #[serde(rename = "view.structure")]
    ViewStructure { view: Id },
    #[serde(rename = "view.fold")]
    ViewFold {
        view: Id,
        subject: Subject,
        folded: bool,
    },
    #[serde(rename = "view.scope")]
    ViewScope { view: Id, scope: Selection },
    #[serde(rename = "view.basis")]
    ViewBasis { view: Id, basis: Basis },
    #[serde(rename = "view.fold_occurrence")]
    ViewFoldOccurrence { view: Id, anchor: Id, folded: bool },
    #[serde(rename = "view.zoom")]
    ViewZoom { view: Id, tab: Option<Id> },
    #[serde(rename = "relation.link")]
    RelationLink {
        parent: Container,
        member: Member,
        #[serde(default)]
        at: Option<usize>,
    },
    #[serde(rename = "relation.unlink")]
    RelationUnlink { parent: Container, member: Member },
    #[serde(rename = "relation.move")]
    RelationMove {
        from: Container,
        to: Container,
        member: Member,
        #[serde(default)]
        at: Option<usize>,
    },
    #[serde(rename = "project.order_workspaces")]
    ProjectOrderWorkspaces { project: Id, workspaces: Vec<Id> },
    #[serde(rename = "project.create")]
    ProjectCreate { id: Id, name: String },
    #[serde(rename = "project.rename")]
    ProjectRename { id: Id, name: String },
    #[serde(rename = "project.remove")]
    ProjectRemove { id: Id },
    #[serde(rename = "project.link_workspace")]
    ProjectLinkWorkspace { project: Id, workspace: Id },
    #[serde(rename = "project.unlink_workspace")]
    ProjectUnlinkWorkspace { project: Id, workspace: Id },
    #[serde(rename = "project.link_group")]
    ProjectLinkGroup { project: Id, group: Id },
    #[serde(rename = "project.unlink_group")]
    ProjectUnlinkGroup { project: Id, group: Id },
    #[serde(rename = "workspace.register")]
    WorkspaceRegister {
        id: Id,
        name: String,
        source: WorkspaceSource,
    },
    #[serde(rename = "workspace.rename")]
    WorkspaceRename { id: Id, name: String },
    #[serde(rename = "workspace.remove")]
    WorkspaceRemove { id: Id },
    #[serde(rename = "tab.register")]
    TabRegister {
        id: Id,
        workspace: Id,
        title: String,
        kind: TabKind,
    },
    #[serde(rename = "tab.rename")]
    TabRename { id: Id, title: String },
    #[serde(rename = "tab.bind")]
    TabBind { id: Id, binding: Binding },
    #[serde(rename = "tab.unbind")]
    TabUnbind { id: Id, kind: BindingKind },
    #[serde(rename = "tab.remove")]
    TabRemove { id: Id },
    #[serde(rename = "group.create")]
    GroupCreate { id: Id, name: String },
    #[serde(rename = "group.rename")]
    GroupRename { id: Id, name: String },
    #[serde(rename = "group.purpose")]
    GroupPurpose { id: Id, purpose: String },
    #[serde(rename = "group.add")]
    GroupAdd {
        group: Id,
        member: Member,
        #[serde(default)]
        at: Option<usize>,
    },
    #[serde(rename = "group.remove_member")]
    GroupRemoveMember { group: Id, member: Member },
    #[serde(rename = "group.move_member")]
    GroupMoveMember {
        from: Id,
        to: Id,
        member: Member,
        #[serde(default)]
        at: Option<usize>,
    },
    #[serde(rename = "group.remove")]
    GroupRemove { id: Id },
    #[serde(rename = "view.create")]
    ViewCreate {
        id: Id,
        name: String,
        selection: Selection,
    },
    #[serde(rename = "view.select")]
    ViewSelect { id: Id, selection: Selection },
    #[serde(rename = "view.rename")]
    ViewRename { id: Id, name: String },
    #[serde(rename = "view.remove")]
    ViewRemove { id: Id },
    #[serde(rename = "view.hide")]
    ViewHide { view: Id, tab: Id },
    #[serde(rename = "view.show")]
    ViewShow { view: Id, tab: Id },
    #[serde(rename = "view.focus")]
    ViewFocus { view: Id, tab: Id },
    #[serde(rename = "layout.set")]
    LayoutSet { view: Id, layout: Option<Layout> },
    #[schemars(description = "Reposition an existing visible tab beside another; never creates a tab or runtime.")]
    #[serde(rename = "layout.split")]
    LayoutSplit {
        view: Id,
        tab: Id,
        beside: Id,
        axis: Axis,
        ratio_millis: u16,
        #[serde(default)]
        before: bool,
    },
    #[serde(rename = "layout.swap")]
    LayoutSwap { view: Id, first: Id, second: Id },
    #[serde(rename = "layout.stack")]
    LayoutStack { view: Id, tabs: Vec<Id> },
    #[schemars(description = "Node path: an empty list is the root; split children are 0/1, stacks use indices.")]
    #[serde(rename = "layout.resize")]
    LayoutResize {
        view: Id,
        path: Vec<usize>,
        ratio_millis: u16,
    },
    #[serde(rename = "layout.move_context")]
    LayoutMoveContext {
        view: Id,
        anchor: Id,
        beside: Id,
        axis: Axis,
        ratio_millis: u16,
        #[serde(default)]
        before: bool,
    },
    #[serde(rename = "layout.transfer")]
    LayoutTransfer {
        from: Id,
        to: Id,
        tab: Id,
        #[serde(default)]
        activate: bool,
    },
    #[serde(rename = "layout.detach")]
    LayoutDetach {
        view: Id,
        tab: Id,
        new_view: Id,
        name: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op")]
pub enum Query {
    #[serde(rename = "display.show")]
    Display {
        cols: u16,
        rows: u16,
        #[serde(default)]
        metrics: Option<DisplayMetrics>,
    },
    #[serde(rename = "state.preview")]
    Preview {
        commands: Vec<Command>,
        cols: u16,
        rows: u16,
        #[serde(default)]
        metrics: Option<DisplayMetrics>,
    },
    #[serde(rename = "display.neighbor")]
    DisplayNeighbor {
        cols: u16,
        rows: u16,
        tab: Id,
        direction: Direction,
        #[serde(default)]
        metrics: Option<DisplayMetrics>,
    },
    #[serde(rename = "view.structure")]
    Structure { view: Id },
    #[serde(rename = "surface.show")]
    Surface,
    #[serde(rename = "tag.list")]
    Tags,
    #[serde(rename = "state.show")]
    State,
    #[serde(rename = "state.summary")]
    Summary,
    #[serde(rename = "project.list")]
    Projects,
    #[serde(rename = "project.show")]
    Project { id: Id },
    #[serde(rename = "workspace.list")]
    Workspaces,
    #[serde(rename = "workspace.show")]
    Workspace { id: Id },
    #[serde(rename = "tab.list")]
    Tabs,
    #[serde(rename = "tab.show")]
    Tab { id: Id },
    #[serde(rename = "group.list")]
    Groups,
    #[serde(rename = "group.show")]
    Group { id: Id },
    #[serde(rename = "group.resolve")]
    ResolveGroup { id: Id },
    #[serde(rename = "view.list")]
    Views,
    #[serde(rename = "view.show")]
    View { id: Id },
}
