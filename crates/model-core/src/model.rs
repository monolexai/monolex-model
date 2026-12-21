use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const SCHEMA_VERSION: u32 = 3;
pub const MAX_ENTITIES: usize = 4096;
pub const MAX_DEPTH: usize = 32;
pub const MAX_LAYOUT_DEPTH: usize = 112;
pub const MAX_REVISION: u64 = 9_007_199_254_740_991;
pub const MAX_COMMANDS: usize = 1024;

pub type Id = String;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct State {
    pub schema_version: u32,
    pub revision: u64,
    #[serde(deserialize_with = "unique_map")]
    pub projects: BTreeMap<Id, Project>,
    #[serde(deserialize_with = "unique_map")]
    pub workspaces: BTreeMap<Id, Workspace>,
    #[serde(deserialize_with = "unique_map")]
    pub tabs: BTreeMap<Id, Tab>,
    #[serde(deserialize_with = "unique_map")]
    pub groups: BTreeMap<Id, Group>,
    #[serde(deserialize_with = "unique_map")]
    pub views: BTreeMap<Id, View>,
    #[serde(default, deserialize_with = "unique_map")]
    pub tags: BTreeMap<Id, Tag>,
    #[serde(default)]
    pub taggings: BTreeSet<Tagging>,
    #[serde(default)]
    #[schemars(description = "Current local presentation is separate from saved View recipes.")]
    pub surface: SurfaceState,
}

impl Default for State {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            revision: 0,
            projects: BTreeMap::new(),
            workspaces: BTreeMap::new(),
            tabs: BTreeMap::new(),
            groups: BTreeMap::new(),
            views: BTreeMap::new(),
            tags: BTreeMap::new(),
            taggings: BTreeSet::new(),
            surface: SurfaceState::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Project {
    pub id: Id,
    pub name: String,
    pub workspaces: Vec<Id>,
    pub groups: BTreeSet<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "A source address declaration. No connection, observation or authority is implied.")]
pub struct WorkspaceSource {
    pub machine: String,
    pub owner: String,
    pub topology: String,
    pub native_workspace: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Workspace {
    pub id: Id,
    pub name: String,
    pub source: WorkspaceSource,
    #[serde(default)]
    #[schemars(description = "User-authored organization; never rewrites the native source.")]
    pub members: Vec<Member>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TabKind {
    Terminal,
    Conversation,
    Document,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BindingKind {
    Pty,
    Conversation,
    Document,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Binding {
    pub kind: BindingKind,
    pub system: String,
    pub native_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Tab {
    pub id: Id,
    pub workspace: Id,
    pub title: String,
    pub kind: TabKind,
    pub bindings: Vec<Binding>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Member {
    Tab { id: Id },
    Group { id: Id },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Group {
    pub id: Id,
    pub name: String,
    pub purpose: String,
    pub members: Vec<Member>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Selection {
    Tabs { ids: Vec<Id> },
    Group { id: Id },
    Workspace { id: Id },
    Project { id: Id },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Layout {
    #[schemars(description = "A displayed scope owns its body and its own bottom Workzone.")]
    Scope {
        subject: Subject,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        anchor: Option<Id>,
        #[serde(default)]
        role: ScopeRole,
        content: Option<Box<Layout>>,
    },
    Tab {
        tab: Id,
    },
    Split {
        axis: Axis,
        ratio_millis: u16,
        first: Box<Layout>,
        second: Box<Layout>,
    },
    Stack {
        children: Vec<Layout>,
        active: usize,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScopeRole {
    #[default]
    Semantic,
    Origin,
    Derived {
        rule: Id,
    },
    Neutral,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct View {
    pub id: Id,
    pub name: String,
    pub scope: Selection,
    #[serde(default)]
    pub basis: Basis,
    pub hidden: BTreeSet<Id>,
    #[schemars(description = "An authored recipe, not the materialized current frame.")]
    pub layout: Option<Layout>,
    #[serde(default)]
    pub policy: ViewPolicy,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Subject {
    Project { id: Id },
    Workspace { id: Id },
    Tab { id: Id },
    Group { id: Id },
    View { id: Id },
    Tag { id: Id },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Tag {
    pub id: Id,
    pub name: String,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
pub struct Tagging {
    pub subject: Subject,
    pub tag: Id,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FilterRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Id>,
    #[schemars(description = "None applies to the selected root; a subject applies only below that scope.")]
    pub scope: Option<Subject>,
    pub tags: BTreeSet<Id>,
    #[serde(default)]
    pub branch: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GroupRule {
    #[serde(default)]
    pub id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Id>,
    pub scope: Subject,
    pub tags: BTreeSet<Id>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ViewPolicy {
    #[serde(default)]
    pub rule_serial: u64,
    #[serde(default)]
    pub filters: Vec<FilterRule>,
    #[serde(default)]
    pub grouping: Vec<GroupRule>,
    #[serde(default)]
    #[schemars(description = "Follow the source structure until a deliberate manual layout operation.")]
    pub structural: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "A structural basis never expands the selected scope.")]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Basis {
    #[default]
    Organization,
    Origin,
    Group {
        id: Id,
    },
    Flat,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Container {
    Workspace { id: Id },
    Group { id: Id },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SurfaceState {
    pub active_view: Option<Id>,
    #[serde(default, deserialize_with = "unique_map")]
    pub views: BTreeMap<Id, ViewSurface>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ViewSurface {
    pub focus: Option<Id>,
    #[serde(default)]
    pub folded: BTreeSet<Id>,
    #[serde(default)]
    pub expanded: BTreeSet<Id>,
    pub zoom: Option<Id>,
    #[serde(default, deserialize_with = "unique_map")]
    pub preferred_occurrences: BTreeMap<Id, Id>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    #[schemars(description = "Only retained if a legacy fold could not be materialized within its budget.")]
    pub legacy_folded: BTreeSet<Subject>,
}

impl State {
    pub fn view_surface(&self, id: &str) -> ViewSurface {
        self.surface.views.get(id).cloned().unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
pub struct ResourceKey {
    pub source: WorkspaceSource,
    pub kind: BindingKind,
    pub system: String,
    pub native_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ModelError {
    pub code: String,
    pub message: String,
}

impl ModelError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}
impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for ModelError {}
pub type Result<T> = std::result::Result<T, ModelError>;

pub(crate) fn unique_map<'de, D, T>(
    deserializer: D,
) -> std::result::Result<BTreeMap<Id, T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Visitor<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Visitor<T> {
        type Value = BTreeMap<Id, T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an entity map with unique keys")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> std::result::Result<Self::Value, M::Error> {
            let mut result = BTreeMap::new();
            while let Some((key, value)) = map.next_entry::<Id, T>()? {
                if result.insert(key.clone(), value).is_some() {
                    return Err(serde::de::Error::custom(format!(
                        "duplicate entity key: {key}"
                    )));
                }
                if result.len() > MAX_ENTITIES {
                    return Err(serde::de::Error::custom("entity limit exceeded"));
                }
            }
            Ok(result)
        }
    }
    deserializer.deserialize_map(Visitor(std::marker::PhantomData))
}
