use crate::graph::analyze_project;
use crate::schema::{Node, NodeKind, SigilProject};
use axiom_zero::axiom_zero;
use serde::{Deserialize, Serialize};

pub const SIGIL_IR_SCHEMA_VERSION: u32 = 1;
pub const LEAN_BRIDGE_PROTOCOL_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeanBridgeBinding {
    pub code_node_id: String,
    pub code_node_label: String,
    pub code_level: usize,
    pub lean_decl_name: String,
    pub lean_layer: usize,
    pub is_constructive: bool,
    pub has_sorry: bool,
}

/// Frozen interoperability contract between standalone `sigil-rust` and `sigil-lean`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeanBridgeManifest {
    pub protocol_version: String,
    pub ir_schema_version: u32,
    pub project_id: String,
    pub project_name: String,
    #[serde(default)]
    pub lean_source: Option<String>,
    #[serde(default)]
    pub lean_label: Option<String>,
    pub bindings: Vec<LeanBridgeBinding>,
    pub all_proved_without_sorry: bool,
}

#[axiom_zero(no_unsafe)]
fn collect_bindings_rec(
    nodes: &[Node],
    levels: &std::collections::BTreeMap<String, usize>,
    out: &mut Vec<LeanBridgeBinding>,
) {
    for n in nodes {
        let lvl = *levels.get(&n.id).unwrap_or(&0);
        for lr in &n.lean_refs {
            out.push(LeanBridgeBinding {
                code_node_id: n.id.clone(),
                code_node_label: n.label.clone(),
                code_level: lvl,
                lean_decl_name: lr.decl_name.clone(),
                lean_layer: lr.lean_layer,
                is_constructive: lr.is_constructive,
                has_sorry: lr.has_sorry,
            });
        }
        if let NodeKind::Composite { inner_nodes, .. } = &n.kind {
            collect_bindings_rec(inner_nodes, levels, out);
        }
    }
}

#[axiom_zero(no_unsafe)]
pub fn build_lean_bridge_manifest(project: &SigilProject) -> LeanBridgeManifest {
    let analysis = analyze_project(project);
    let mut bindings = Vec::new();
    collect_bindings_rec(&project.nodes, &analysis.levels, &mut bindings);
    bindings.sort_by(|a, b| {
        a.code_level
            .cmp(&b.code_level)
            .then_with(|| a.code_node_id.cmp(&b.code_node_id))
            .then_with(|| a.lean_decl_name.cmp(&b.lean_decl_name))
    });
    let all_proved = !bindings.is_empty() && bindings.iter().all(|b| !b.has_sorry);
    LeanBridgeManifest {
        protocol_version: LEAN_BRIDGE_PROTOCOL_VERSION.to_string(),
        ir_schema_version: SIGIL_IR_SCHEMA_VERSION,
        project_id: project.id.clone(),
        project_name: project.name.clone(),
        lean_source: project.lean_foundation.as_ref().map(|f| f.source.clone()),
        lean_label: project.lean_foundation.as_ref().map(|f| f.label.clone()),
        bindings,
        all_proved_without_sorry: all_proved,
    }
}
