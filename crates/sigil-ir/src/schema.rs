use crate::workspace::{CrossProjectRef, ExternalLib, LibObjectRef, LinkedProject};
use crate::workzone::WorkZone;
use axiom_zero::axiom_zero;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StrictnessMode {
    #[default]
    Draft,
    ContractLock,
}

#[axiom_zero(no_unsafe)]
impl StrictnessMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Draft => Self::ContractLock,
            Self::ContractLock => Self::Draft,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Draft => "DRAFT",
            Self::ContractLock => "CONTRACT LOCK",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MarkCategory {
    Domain,
    Purity,
    Role,
    Region,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub name: String,
    pub category: MarkCategory,
}

#[axiom_zero(no_unsafe)]
impl Mark {
    pub fn domain(name: &str) -> Self {
        Self { name: name.to_string(), category: MarkCategory::Domain }
    }
    pub fn purity(name: &str) -> Self {
        Self { name: name.to_string(), category: MarkCategory::Purity }
    }
    pub fn role(name: &str) -> Self {
        Self { name: name.to_string(), category: MarkCategory::Role }
    }
    pub fn region(name: &str) -> Self {
        Self { name: name.to_string(), category: MarkCategory::Region }
    }
    pub fn custom(name: &str) -> Self {
        Self { name: name.to_string(), category: MarkCategory::Custom }
    }
    pub fn tag(&self) -> String {
        format!("#{}", self.name)
    }
}

/// Public API / flow boundary role of a node on the project circle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EndpointRole {
    #[default]
    Internal,
    EntryPoint,
    PublicExport,
}

/// Semantic kind of a wire ("different blood in pipes").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EdgeKind {
    #[default]
    PureData,
    TypeConversion,
    BranchOrError,
    StatefulTick,
    UnsafeEffect,
}

fn default_true() -> bool {
    true
}

/// Link from a code node to a formal Lean 4 proof on the underlying Lean foundation circle.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeanProofRef {
    pub decl_name: String,
    /// Layer distance from Lean circle center (drives Koch triangle fractal depth 0/1/2).
    #[serde(default)]
    pub lean_layer: usize,
    #[serde(default = "default_true")]
    pub is_constructive: bool,
    #[serde(default)]
    pub has_sorry: bool,
    #[serde(default)]
    pub module_hint: String,
}

/// Optional Lean 4 foundation circle attached underneath the active project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeanFoundation {
    /// Relative path to a `.lean` file, folder of `.lean` files, or `.json` export.
    pub source: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TestKind {
    #[default]
    Unit,
    ShadowDiff,
    TotalFuzz,
    Deterministic,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TestStatus {
    #[default]
    Pass,
    Fail,
    Stale,
}

/// Test figure attached next to a code node (orthogonal to Lean proof triangles).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestAttachment {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: TestKind,
    #[serde(default)]
    pub status: TestStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructField {
    pub name: String,
    pub type_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnumVariant {
    pub name: String,
    #[serde(default)]
    pub payload_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TypeDefKind {
    Struct {
        #[serde(default)]
        fields: Vec<StructField>,
    },
    Enum {
        #[serde(default)]
        variants: Vec<EnumVariant>,
    },
    Alias {
        target: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeDef {
    pub name: String,
    pub kind: TypeDefKind,
    #[serde(default)]
    pub doc: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Port {
    pub id: String,
    pub name: String,
    pub type_name: String,
    #[serde(default)]
    pub marks: Vec<Mark>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum NodeKind {
    Level0 {
        const_expr: String,
        value_type: String,
    },
    Atom {
        atom_file: String,
        fn_name: String,
    },
    Composite {
        #[serde(default)]
        inner_nodes: Vec<Node>,
        #[serde(default)]
        inner_edges: Vec<Edge>,
        #[serde(default)]
        inner_containers: Vec<LinkContainer>,
    },
    TypeAdapter {
        #[serde(default)]
        from_marks: Vec<Mark>,
        #[serde(default)]
        to_marks: Vec<Mark>,
        atom_file: String,
        fn_name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    pub label: String,
    pub kind: NodeKind,
    #[serde(default)]
    pub marks: Vec<Mark>,
    #[serde(default)]
    pub endpoint_role: EndpointRole,
    #[serde(default)]
    pub inputs: Vec<Port>,
    #[serde(default)]
    pub outputs: Vec<Port>,
    #[serde(default)]
    pub doc: String,
    #[serde(default)]
    pub body_hash: String,
    #[serde(default)]
    pub locked_spec: bool,
    #[serde(default)]
    pub lib_refs: Vec<LibObjectRef>,
    #[serde(default)]
    pub cross_project_refs: Vec<CrossProjectRef>,
    #[serde(default)]
    pub lean_refs: Vec<LeanProofRef>,
    #[serde(default)]
    pub tests: Vec<TestAttachment>,
}

#[axiom_zero(no_unsafe)]
impl Node {
    pub fn has_mark_name(&self, name: &str) -> bool {
        self.marks.iter().any(|m| m.name == name)
    }
    pub fn is_level0(&self) -> bool {
        matches!(self.kind, NodeKind::Level0 { .. })
    }
    pub fn is_pure(&self) -> bool {
        self.has_mark_name("Pure")
    }
    pub fn is_unsafe(&self) -> bool {
        self.has_mark_name("Unsafe")
    }
    pub fn is_verifier(&self) -> bool {
        self.has_mark_name("Verifier")
    }
    pub fn region_name(&self) -> Option<&str> {
        self.marks
            .iter()
            .find(|m| m.category == MarkCategory::Region)
            .map(|m| m.name.as_str())
    }
    pub fn find_input(&self, port_id: &str) -> Option<&Port> {
        self.inputs.iter().find(|p| p.id == port_id)
    }
    pub fn find_output(&self, port_id: &str) -> Option<&Port> {
        self.outputs.iter().find(|p| p.id == port_id)
    }
    pub fn kind_tag(&self) -> &'static str {
        match self.kind {
            NodeKind::Level0 { .. } => "L0",
            NodeKind::Atom { .. } => "ATOM",
            NodeKind::Composite { .. } => "COMP",
            NodeKind::TypeAdapter { .. } => "ADPT",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub id: String,
    pub from_node: String,
    pub from_port: String,
    pub to_node: String,
    pub to_port: String,
    #[serde(default)]
    pub edge_kind: EdgeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContainerForm {
    Pipeline,
    Branch,
    FoldStream,
    BoundedRecurse,
    SharedIOLink,
    SymmetryContainer,
    ParityContainer,
    ShadowDiffContainer,
    Fallback,
}

#[axiom_zero(no_unsafe)]
impl ContainerForm {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pipeline => "PIPELINE",
            Self::Branch => "BRANCH",
            Self::FoldStream => "FOLD",
            Self::BoundedRecurse => "BOUNDED-REC",
            Self::SharedIOLink => "SHARED-IO",
            Self::SymmetryContainer => "SYMMETRY",
            Self::ParityContainer => "PARITY",
            Self::ShadowDiffContainer => "SHADOW-DIFF",
            Self::Fallback => "FALLBACK",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rule", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ContainerRule {
    AllHaveMark { mark: String },
    ForbidMark { mark: String },
    MirrorPorts,
    EqualPorts,
    EqualConst { const_name: String },
    Acyclic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkContainer {
    pub id: String,
    pub label: String,
    pub form: ContainerForm,
    #[serde(default)]
    pub members: Vec<String>,
    #[serde(default)]
    pub rules: Vec<ContainerRule>,
    #[serde(default)]
    pub params: BTreeMap<String, String>,
}

fn default_schema_version() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SigilProject {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub strictness: StrictnessMode,
    #[serde(default)]
    pub type_defs: Vec<TypeDef>,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub containers: Vec<LinkContainer>,
    #[serde(default)]
    pub libraries: Vec<ExternalLib>,
    #[serde(default)]
    pub linked_projects: Vec<LinkedProject>,
    #[serde(default)]
    pub lean_foundation: Option<LeanFoundation>,
    #[serde(default)]
    pub work_zone: WorkZone,
}

#[axiom_zero(no_unsafe)]
impl SigilProject {
    pub fn new(id: &str, name: &str) -> Self {
        Self {
            schema_version: 1,
            id: id.to_string(),
            name: name.to_string(),
            version: "0.1.0".to_string(),
            strictness: StrictnessMode::Draft,
            type_defs: Vec::new(),
            nodes: Vec::new(),
            edges: Vec::new(),
            containers: Vec::new(),
            libraries: Vec::new(),
            linked_projects: Vec::new(),
            lean_foundation: Option::default(),
            work_zone: WorkZone::default(),
        }
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn container(&self, id: &str) -> Option<&LinkContainer> {
        self.containers.iter().find(|c| c.id == id)
    }

    pub fn canonicalize(&mut self) {
        self.type_defs.sort_by(|a, b| a.name.cmp(&b.name));
        canonicalize_scope(&mut self.nodes, &mut self.edges, &mut self.containers);
        self.libraries.sort_by(|a, b| a.id.cmp(&b.id));
        for lib in &mut self.libraries {
            lib.objects
                .sort_by(|a, b| a.level.cmp(&b.level).then_with(|| a.name.cmp(&b.name)));
        }
        self.linked_projects.sort_by(|a, b| a.id.cmp(&b.id));
        for lp in &mut self.linked_projects {
            lp.exported_objects
                .sort_by(|a, b| a.level.cmp(&b.level).then_with(|| a.name.cmp(&b.name)));
        }
        self.work_zone.writable_nodes.sort();
        self.work_zone.writable_nodes.dedup();
        self.work_zone.locked_nodes.sort();
        self.work_zone.locked_nodes.dedup();
    }
}

#[axiom_zero(no_unsafe)]
fn canonicalize_scope(
    nodes: &mut [Node],
    edges: &mut [Edge],
    containers: &mut [LinkContainer],
) {
    nodes.sort_by(|a, b| a.id.cmp(&b.id));
    for n in nodes.iter_mut() {
        n.marks.sort();
        n.marks.dedup();
        n.lib_refs.sort();
        n.lib_refs.dedup();
        n.cross_project_refs.sort();
        n.cross_project_refs.dedup();
        n.lean_refs.sort();
        n.lean_refs.dedup();
        n.tests.sort();
        n.tests.dedup();
        if let NodeKind::Composite {
            inner_nodes,
            inner_edges,
            inner_containers,
        } = &mut n.kind
        {
            canonicalize_scope(inner_nodes, inner_edges, inner_containers);
        }
    }
    edges.sort_by(|a, b| a.id.cmp(&b.id));
    containers.sort_by(|a, b| a.id.cmp(&b.id));
}
