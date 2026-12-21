use clap::{Args, Parser, Subcommand, ValueEnum};
use monolex_model_core as core;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "monolex-model",
    version,
    about = "Offline Monolex work model; no app, PTY or network connection",
    after_help = "Start: monolex-model --state ./model.json state init\nDiscover: monolex-model commands --json\nJSON: monolex-model --state ./model.json apply --file - --json\nAll workspace and native bindings are declarations only."
)]
pub struct Cli {
    #[arg(help = "Explicit isolated model file. No application/global default is used")]
    #[arg(long, global = true)]
    pub state: Option<PathBuf>,
    #[arg(help = "Emit one compact JSON result; help/version remain plain metadata")]
    #[arg(long, global = true)]
    pub json: bool,
    #[arg(help = "Compute a model mutation without publishing its state")]
    #[arg(long, global = true)]
    pub dry_run: bool,
    #[arg(help = "Refuse a stale model mutation before publishing")]
    #[arg(long, global = true)]
    pub expect_revision: Option<u64>,
    #[command(subcommand)]
    pub command: Option<Top>,
}

#[derive(Subcommand, Debug)]
pub enum Top {
    #[command(about = r#"Import one explicitly scoped Herdrv3 saved session into a NEW model. Native IDs remain unresolved declarations; no app/PTY is contacted"#)]
    ImportHerdr {
        #[arg(long)] file: PathBuf,
        #[arg(long)] machine: String,
        #[arg(long)] source: String,
        #[arg(long)] project: String,
    },
    #[command(about = r#"Create the isolated single-display sample at a NEW --state path"#)]
    Demo,
    #[command(about = r#"Project the one active View into cells and unique work placements"#)]
    Display {
        #[arg(long, default_value_t = 120)]
        cols: u16,
        #[arg(long, default_value_t = 40)]
        rows: u16,
        #[arg(long)]
        metrics: Option<PathBuf>,
    },
    Tag {
        #[command(subcommand)]
        command: TagAction,
    },
    #[command(about = r#"JSON Schemas for the typed core grammar (semantic invariants are checked by the core)"#)]
    Schema {
        #[arg(value_enum, default_value_t = SchemaKind::All)]
        kind: SchemaKind,
    },
    #[command(about = r#"Compute a candidate state/frame without writing the state file"#)]
    Preview {
        #[arg(long)]
        file: PathBuf,
        #[arg(long, default_value_t = 120)]
        cols: u16,
        #[arg(long, default_value_t = 40)]
        rows: u16,
        #[arg(long)]
        metrics: Option<PathBuf>,
    },
    #[command(about = r#"Current local View presentation state, separate from saved recipes"#)]
    Surface,
    #[command(about = r#"Generic organization reference operations"#)]
    Relation {
        #[command(subcommand)]
        command: RelationAction,
    },
    #[command(about = r#"Machine-readable CLI command and argument catalog"#)]
    Commands,
    #[command(about = r#"Run one typed core command. '-' reads JSON from stdin"#)]
    Apply {
        #[arg(long)]
        file: PathBuf,
    },
    #[command(about = r#"Run a JSON array of core commands atomically. '-' reads stdin"#)]
    Batch {
        #[arg(long)]
        file: PathBuf,
    },
    #[command(about = r#"Run one typed JSON query. '-' reads stdin"#)]
    Query {
        #[arg(long)]
        file: PathBuf,
    },
    State {
        #[command(subcommand)]
        command: StateAction,
    },
    Project {
        #[command(subcommand)]
        command: ProjectAction,
    },
    Workspace {
        #[command(subcommand)]
        command: WorkspaceAction,
    },
    Tab {
        #[command(subcommand)]
        command: TabAction,
    },
    Group {
        #[command(subcommand)]
        command: GroupAction,
    },
    View {
        #[command(subcommand)]
        command: ViewAction,
    },
    Layout {
        #[command(subcommand)]
        command: LayoutAction,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum SchemaKind {
    All,
    State,
    Command,
    Query,
}

#[derive(Subcommand, Debug)]
pub enum StateAction {
    #[command(about = r#"Create a new empty state file; never overwrite one"#)]
    Init,
    Show,
    Summary,
    Validate,
    #[command(about = r#"Export a validated snapshot to a new file (or '-' for the JSON result)"#)]
    Export {
        #[arg(long)]
        out: PathBuf,
    },
    #[command(about = r#"Import a validated snapshot into a NEW --state path"#)]
    Import {
        #[arg(long)]
        from: PathBuf,
    },
}

#[derive(Subcommand, Debug)]
pub enum ProjectAction {
    Create {
        id: String,
        #[arg(long)]
        name: Option<String>,
    },
    Rename {
        id: String,
        name: String,
    },
    List,
    Show {
        id: String,
    },
    Remove {
        id: String,
    },
    LinkWorkspace {
        project: String,
        workspace: String,
    },
    UnlinkWorkspace {
        project: String,
        workspace: String,
    },
    OrderWorkspaces {
        project: String,
        workspaces: Vec<String>,
    },
    LinkGroup {
        project: String,
        group: String,
    },
    UnlinkGroup {
        project: String,
        group: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum WorkspaceAction {
    #[command(about = r#"Declare a native source address. Does not contact that source"#)]
    Register {
        id: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        machine: String,
        #[arg(long)]
        owner: String,
        #[arg(long)]
        topology: String,
        #[arg(long)]
        native_id: String,
    },
    Add {
        workspace: String,
        #[command(flatten)]
        member: MemberArgs,
        #[arg(long)]
        at: Option<usize>,
    },
    RemoveMember {
        workspace: String,
        #[command(flatten)]
        member: MemberArgs,
    },
    MoveMember {
        from: String,
        to: String,
        #[command(flatten)]
        member: MemberArgs,
        #[arg(long)]
        at: Option<usize>,
    },
    Rename {
        id: String,
        name: String,
    },
    List,
    Show {
        id: String,
    },
    Remove {
        id: String,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum ParentType {
    Workspace,
    Group,
}
impl ParentType {
    fn parent(self, id: String) -> core::Container {
        match self {
            Self::Workspace => core::Container::Workspace { id },
            Self::Group => core::Container::Group { id },
        }
    }
}
#[derive(Subcommand, Debug)]
pub enum RelationAction {
    Link {
        #[arg(long, value_enum)]
        parent_kind: ParentType,
        #[arg(long)]
        parent: String,
        #[command(flatten)]
        member: MemberArgs,
        #[arg(long)]
        at: Option<usize>,
    },
    Unlink {
        #[arg(long, value_enum)]
        parent_kind: ParentType,
        #[arg(long)]
        parent: String,
        #[command(flatten)]
        member: MemberArgs,
    },
    Move {
        #[arg(long, value_enum)]
        from_kind: ParentType,
        #[arg(long)]
        from: String,
        #[arg(long, value_enum)]
        to_kind: ParentType,
        #[arg(long)]
        to: String,
        #[command(flatten)]
        member: MemberArgs,
        #[arg(long)]
        at: Option<usize>,
    },
}
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum BasisType {
    Organization,
    Origin,
    Group,
    Flat,
}
impl BasisType {
    fn basis(self, group: Option<String>) -> std::result::Result<core::Basis, String> {
        match (self, group) {
            (Self::Group, Some(id)) => Ok(core::Basis::Group { id }),
            (Self::Group, None) => Err("group basis needs --group".into()),
            (_, Some(_)) => Err("--group belongs only to group basis".into()),
            (Self::Organization, None) => Ok(core::Basis::Organization),
            (Self::Origin, None) => Ok(core::Basis::Origin),
            (Self::Flat, None) => Ok(core::Basis::Flat),
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum TabType {
    Terminal,
    Conversation,
    Document,
}
impl From<TabType> for core::TabKind {
    fn from(value: TabType) -> Self {
        match value {
            TabType::Terminal => Self::Terminal,
            TabType::Conversation => Self::Conversation,
            TabType::Document => Self::Document,
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum BindingType {
    Pty,
    Conversation,
    Document,
}
impl From<BindingType> for core::BindingKind {
    fn from(value: BindingType) -> Self {
        match value {
            BindingType::Pty => Self::Pty,
            BindingType::Conversation => Self::Conversation,
            BindingType::Document => Self::Document,
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum TabAction {
    Register {
        id: String,
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long, value_enum, default_value_t = TabType::Terminal)]
        kind: TabType,
    },
    Rename {
        id: String,
        title: String,
    },
    #[command(about = r#"Record a declared external identifier. Does not attach or observe a resource"#)]
    Bind {
        id: String,
        #[arg(long, value_enum)]
        kind: BindingType,
        #[arg(long)]
        system: String,
        #[arg(long)]
        native_id: String,
    },
    Unbind {
        id: String,
        #[arg(long, value_enum)]
        kind: BindingType,
    },
    List,
    Show {
        id: String,
    },
    #[command(about = r#"Unregister an unreferenced model tab; never stop its external resource"#)]
    Remove {
        id: String,
    },
}

#[derive(Args, Debug)]
#[group(id = "member", required = true, multiple = false)]
pub struct MemberArgs {
    #[arg(long)]
    pub tab: Option<String>,
    #[arg(long)]
    pub child_group: Option<String>,
}
impl MemberArgs {
    pub fn member(self) -> core::Member {
        match (self.tab, self.child_group) {
            (Some(id), _) => core::Member::Tab { id },
            (_, Some(id)) => core::Member::Group { id },
            _ => unreachable!("clap requires one member"),
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum GroupAction {
    Create {
        id: String,
        #[arg(long)]
        name: Option<String>,
    },
    Rename {
        id: String,
        name: String,
    },
    Purpose {
        id: String,
        text: String,
    },
    Add {
        group: String,
        #[command(flatten)]
        member: MemberArgs,
        #[arg(long)]
        at: Option<usize>,
    },
    RemoveMember {
        group: String,
        #[command(flatten)]
        member: MemberArgs,
    },
    MoveMember {
        from: String,
        to: String,
        #[command(flatten)]
        member: MemberArgs,
        #[arg(long)]
        at: Option<usize>,
    },
    List,
    Show {
        id: String,
    },
    Resolve {
        id: String,
    },
    Remove {
        id: String,
    },
}

#[derive(Args, Debug)]
#[group(id = "selection", required = true, multiple = false)]
pub struct SelectionArgs {
    #[arg(long, num_args = 1..)]
    pub tabs: Vec<String>,
    #[arg(long)]
    pub group: Option<String>,
    #[arg(long)]
    pub workspace: Option<String>,
    #[arg(long)]
    pub project: Option<String>,
    #[arg(long)]
    pub empty: bool,
}
impl SelectionArgs {
    pub fn selection(self) -> core::Selection {
        if let Some(id) = self.group {
            core::Selection::Group { id }
        } else if let Some(id) = self.workspace {
            core::Selection::Workspace { id }
        } else if let Some(id) = self.project {
            core::Selection::Project { id }
        } else {
            core::Selection::Tabs { ids: self.tabs }
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum ViewAction {
    Scope {
        view: String,
        #[command(flatten)]
        selection: SelectionArgs,
    },
    Basis {
        view: String,
        #[arg(value_enum)]
        basis: BasisType,
        #[arg(long)]
        group: Option<String>,
    },
    Tree {
        view: String,
    },
    FoldOccurrence {
        view: String,
        anchor: String,
        #[arg(long)]
        unfold: bool,
    },
    Zoom {
        view: String,
        tab: Option<String>,
    },
    Activate {
        id: String,
    },
    Deactivate,
    Structure {
        view: String,
    },
    #[command(about = r#"Replace scoped filters/grouping from {"filters":[],"grouping":[]}"#)]
    Rules {
        view: String,
        #[arg(long)]
        file: PathBuf,
    },
    Fold {
        view: String,
        #[command(flatten)]
        subject: SubjectArgs,
        #[arg(long)]
        unfold: bool,
    },
    Create {
        id: String,
        #[arg(long)]
        name: Option<String>,
        #[command(flatten)]
        selection: SelectionArgs,
    },
    Select {
        id: String,
        #[command(flatten)]
        selection: SelectionArgs,
    },
    Rename {
        id: String,
        name: String,
    },
    List,
    Show {
        id: String,
    },
    Remove {
        id: String,
    },
    Hide {
        view: String,
        tab: String,
    },
    ShowTab {
        view: String,
        tab: String,
    },
    Focus {
        view: String,
        tab: String,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum SubjectType {
    Project,
    Workspace,
    Tab,
    Group,
    View,
    Tag,
}
#[derive(Args, Debug)]
pub struct SubjectArgs {
    #[arg(long, value_enum)]
    pub kind: SubjectType,
    #[arg(long)]
    pub subject: String,
}
impl SubjectArgs {
    pub fn subject(self) -> core::Subject {
        let id = self.subject;
        match self.kind {
            SubjectType::Project => core::Subject::Project { id },
            SubjectType::Workspace => core::Subject::Workspace { id },
            SubjectType::Tab => core::Subject::Tab { id },
            SubjectType::Group => core::Subject::Group { id },
            SubjectType::View => core::Subject::View { id },
            SubjectType::Tag => core::Subject::Tag { id },
        }
    }
}
#[derive(Subcommand, Debug)]
pub enum TagAction {
    Create {
        id: String,
        #[arg(long)]
        name: Option<String>,
    },
    Rename {
        id: String,
        name: String,
    },
    Remove {
        id: String,
    },
    List,
    Attach {
        tag: String,
        #[command(flatten)]
        subject: SubjectArgs,
    },
    Detach {
        tag: String,
        #[command(flatten)]
        subject: SubjectArgs,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum SplitAxis {
    Horizontal,
    Vertical,
}
impl From<SplitAxis> for core::Axis {
    fn from(value: SplitAxis) -> Self {
        match value {
            SplitAxis::Horizontal => Self::Horizontal,
            SplitAxis::Vertical => Self::Vertical,
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum LayoutAction {
    MoveContext {
        view: String,
        anchor: String,
        #[arg(long)]
        beside: String,
        #[arg(long,value_enum,default_value_t=SplitAxis::Horizontal)]
        axis: SplitAxis,
        #[arg(long, default_value_t = 500)]
        ratio: u16,
        #[arg(long)]
        before: bool,
    },
    Transfer {
        from: String,
        to: String,
        tab: String,
        #[arg(long)]
        activate: bool,
    },
    Set {
        view: String,
        #[arg(long)]
        file: PathBuf,
    },
    #[command(about = r#"Place an EXISTING tab beside another. Horizontal=left/right; vertical=top/bottom"#)]
    #[command(alias = "move")]
    Split {
        view: String,
        tab: String,
        #[arg(long)]
        beside: String,
        #[arg(long, value_enum, default_value_t = SplitAxis::Horizontal)]
        axis: SplitAxis,
        #[arg(long, default_value_t = 500)]
        ratio: u16,
        #[arg(long)]
        before: bool,
    },
    Swap {
        view: String,
        first: String,
        second: String,
    },
    Stack {
        view: String,
        tabs: Vec<String>,
    },
    #[command(about = r#"Resize a split by node path: '/' root, '/0/1' nested children"#)]
    Resize {
        view: String,
        #[arg(long, default_value = "/")]
        path: String,
        #[arg(long)]
        ratio: u16,
    },
    #[command(about = r#"Move the placement into a new view, preserving the tab and external bindings"#)]
    Detach {
        view: String,
        tab: String,
        #[arg(long)]
        new_view: String,
        #[arg(long)]
        name: Option<String>,
    },
}

pub enum ModelAction {
    Read(core::Query),
    Write(core::Command),
}

pub fn model_action(command: Top) -> std::result::Result<ModelAction, String> {
    use core::{Command as C, Query as Q};
    use ModelAction::{Read, Write};
    Ok(match command {
        Top::ImportHerdr { .. } => return Err("saved Herdr imports are handled by the file adapter".into()),
        Top::Display {
            cols,
            rows,
            metrics: None,
        } => Read(Q::Display {
            cols,
            rows,
            metrics: None,
        }),
        Top::Display {
            metrics: Some(_), ..
        }
        | Top::Preview { .. } => {
            return Err("measurement/preview files are read by the file adapter".into())
        }
        Top::Surface => Read(Q::Surface),
        Top::Relation { command } => match command {
            RelationAction::Link {
                parent_kind,
                parent,
                member,
                at,
            } => Write(C::RelationLink {
                parent: parent_kind.parent(parent),
                member: member.member(),
                at,
            }),
            RelationAction::Unlink {
                parent_kind,
                parent,
                member,
            } => Write(C::RelationUnlink {
                parent: parent_kind.parent(parent),
                member: member.member(),
            }),
            RelationAction::Move {
                from_kind,
                from,
                to_kind,
                to,
                member,
                at,
            } => Write(C::RelationMove {
                from: from_kind.parent(from),
                to: to_kind.parent(to),
                member: member.member(),
                at,
            }),
        },
        Top::Tag { command } => match command {
            TagAction::Create { id, name } => Write(C::TagCreate {
                name: name.unwrap_or_else(|| id.clone()),
                id,
            }),
            TagAction::Rename { id, name } => Write(C::TagRename { id, name }),
            TagAction::Remove { id } => Write(C::TagRemove { id }),
            TagAction::List => Read(Q::Tags),
            TagAction::Attach { tag, subject } => Write(C::TagAttach {
                tag,
                subject: subject.subject(),
            }),
            TagAction::Detach { tag, subject } => Write(C::TagDetach {
                tag,
                subject: subject.subject(),
            }),
        },
        Top::Project { command } => match command {
            ProjectAction::Create { id, name } => Write(C::ProjectCreate {
                name: name.unwrap_or_else(|| id.clone()),
                id,
            }),
            ProjectAction::Rename { id, name } => Write(C::ProjectRename { id, name }),
            ProjectAction::Remove { id } => Write(C::ProjectRemove { id }),
            ProjectAction::List => Read(Q::Projects),
            ProjectAction::Show { id } => Read(Q::Project { id }),
            ProjectAction::LinkWorkspace { project, workspace } => {
                Write(C::ProjectLinkWorkspace { project, workspace })
            }
            ProjectAction::OrderWorkspaces {
                project,
                workspaces,
            } => Write(C::ProjectOrderWorkspaces {
                project,
                workspaces,
            }),
            ProjectAction::UnlinkWorkspace { project, workspace } => {
                Write(C::ProjectUnlinkWorkspace { project, workspace })
            }
            ProjectAction::LinkGroup { project, group } => {
                Write(C::ProjectLinkGroup { project, group })
            }
            ProjectAction::UnlinkGroup { project, group } => {
                Write(C::ProjectUnlinkGroup { project, group })
            }
        },
        Top::Workspace { command } => match command {
            WorkspaceAction::Register {
                id,
                name,
                machine,
                owner,
                topology,
                native_id,
            } => Write(C::WorkspaceRegister {
                name: name.unwrap_or_else(|| id.clone()),
                id,
                source: core::WorkspaceSource {
                    machine,
                    owner,
                    topology,
                    native_workspace: native_id,
                },
            }),
            WorkspaceAction::Add {
                workspace,
                member,
                at,
            } => Write(C::RelationLink {
                parent: core::Container::Workspace { id: workspace },
                member: member.member(),
                at,
            }),
            WorkspaceAction::RemoveMember { workspace, member } => Write(C::RelationUnlink {
                parent: core::Container::Workspace { id: workspace },
                member: member.member(),
            }),
            WorkspaceAction::MoveMember {
                from,
                to,
                member,
                at,
            } => Write(C::RelationMove {
                from: core::Container::Workspace { id: from },
                to: core::Container::Workspace { id: to },
                member: member.member(),
                at,
            }),
            WorkspaceAction::Rename { id, name } => Write(C::WorkspaceRename { id, name }),
            WorkspaceAction::Remove { id } => Write(C::WorkspaceRemove { id }),
            WorkspaceAction::List => Read(Q::Workspaces),
            WorkspaceAction::Show { id } => Read(Q::Workspace { id }),
        },
        Top::Tab { command } => match command {
            TabAction::Register {
                id,
                workspace,
                title,
                kind,
            } => Write(C::TabRegister {
                title: title.unwrap_or_else(|| id.clone()),
                id,
                workspace,
                kind: kind.into(),
            }),
            TabAction::Rename { id, title } => Write(C::TabRename { id, title }),
            TabAction::Bind {
                id,
                kind,
                system,
                native_id,
            } => Write(C::TabBind {
                id,
                binding: core::Binding {
                    kind: kind.into(),
                    system,
                    native_id,
                },
            }),
            TabAction::Unbind { id, kind } => Write(C::TabUnbind {
                id,
                kind: kind.into(),
            }),
            TabAction::Remove { id } => Write(C::TabRemove { id }),
            TabAction::List => Read(Q::Tabs),
            TabAction::Show { id } => Read(Q::Tab { id }),
        },
        Top::Group { command } => match command {
            GroupAction::Create { id, name } => Write(C::GroupCreate {
                name: name.unwrap_or_else(|| id.clone()),
                id,
            }),
            GroupAction::Rename { id, name } => Write(C::GroupRename { id, name }),
            GroupAction::Purpose { id, text } => Write(C::GroupPurpose { id, purpose: text }),
            GroupAction::Add { group, member, at } => Write(C::GroupAdd {
                group,
                member: member.member(),
                at,
            }),
            GroupAction::RemoveMember { group, member } => Write(C::GroupRemoveMember {
                group,
                member: member.member(),
            }),
            GroupAction::MoveMember {
                from,
                to,
                member,
                at,
            } => Write(C::GroupMoveMember {
                from,
                to,
                member: member.member(),
                at,
            }),
            GroupAction::Remove { id } => Write(C::GroupRemove { id }),
            GroupAction::List => Read(Q::Groups),
            GroupAction::Show { id } => Read(Q::Group { id }),
            GroupAction::Resolve { id } => Read(Q::ResolveGroup { id }),
        },
        Top::View { command } => match command {
            ViewAction::Scope { view, selection } => Write(C::ViewScope {
                view,
                scope: selection.selection(),
            }),
            ViewAction::Basis { view, basis, group } => Write(C::ViewBasis {
                view,
                basis: basis.basis(group)?,
            }),
            ViewAction::Tree { view } => Read(Q::Structure { view }),
            ViewAction::FoldOccurrence {
                view,
                anchor,
                unfold,
            } => Write(C::ViewFoldOccurrence {
                view,
                anchor,
                folded: !unfold,
            }),
            ViewAction::Zoom { view, tab } => Write(C::ViewZoom { view, tab }),
            ViewAction::Activate { id } => Write(C::ViewActivate { id: Some(id) }),
            ViewAction::Deactivate => Write(C::ViewActivate { id: None }),
            ViewAction::Structure { view } => Write(C::ViewStructure { view }),
            ViewAction::Fold {
                view,
                subject,
                unfold,
            } => Write(C::ViewFold {
                view,
                subject: subject.subject(),
                folded: !unfold,
            }),
            ViewAction::Rules { .. } => {
                return Err("view rules file is handled by the file adapter".into())
            }
            ViewAction::Create {
                id,
                name,
                selection,
            } => Write(C::ViewCreate {
                name: name.unwrap_or_else(|| id.clone()),
                id,
                selection: selection.selection(),
            }),
            ViewAction::Select { id, selection } => Write(C::ViewSelect {
                id,
                selection: selection.selection(),
            }),
            ViewAction::Rename { id, name } => Write(C::ViewRename { id, name }),
            ViewAction::Remove { id } => Write(C::ViewRemove { id }),
            ViewAction::Hide { view, tab } => Write(C::ViewHide { view, tab }),
            ViewAction::ShowTab { view, tab } => Write(C::ViewShow { view, tab }),
            ViewAction::Focus { view, tab } => Write(C::ViewFocus { view, tab }),
            ViewAction::List => Read(Q::Views),
            ViewAction::Show { id } => Read(Q::View { id }),
        },
        Top::Layout { command } => match command {
            LayoutAction::MoveContext {
                view,
                anchor,
                beside,
                axis,
                ratio,
                before,
            } => Write(C::LayoutMoveContext {
                view,
                anchor,
                beside,
                axis: axis.into(),
                ratio_millis: ratio,
                before,
            }),
            LayoutAction::Transfer {
                from,
                to,
                tab,
                activate,
            } => Write(C::LayoutTransfer {
                from,
                to,
                tab,
                activate,
            }),
            LayoutAction::Split {
                view,
                tab,
                beside,
                axis,
                ratio,
                before,
            } => Write(C::LayoutSplit {
                view,
                tab,
                beside,
                axis: axis.into(),
                ratio_millis: ratio,
                before,
            }),
            LayoutAction::Swap {
                view,
                first,
                second,
            } => Write(C::LayoutSwap {
                view,
                first,
                second,
            }),
            LayoutAction::Stack { view, tabs } => Write(C::LayoutStack { view, tabs }),
            LayoutAction::Resize { view, path, ratio } => Write(C::LayoutResize {
                view,
                path: parse_path(&path)?,
                ratio_millis: ratio,
            }),
            LayoutAction::Detach {
                view,
                tab,
                new_view,
                name,
            } => Write(C::LayoutDetach {
                name: name.unwrap_or_else(|| new_view.clone()),
                view,
                tab,
                new_view,
            }),
            LayoutAction::Set { .. } => {
                return Err("layout set input is handled by the file adapter".into())
            }
        },
        _ => return Err("not a model command".into()),
    })
}

fn parse_path(path: &str) -> std::result::Result<Vec<usize>, String> {
    if path == "/" || path.is_empty() {
        return Ok(Vec::new());
    }
    let body = path
        .strip_prefix('/')
        .ok_or("layout path must start with /")?;
    body.split('/')
        .map(|part| {
            part.parse()
                .map_err(|_| "layout path needs nonnegative child indices".into())
        })
        .collect()
}
