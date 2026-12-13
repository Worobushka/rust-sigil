use axiom_zero::axiom_zero;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// An object exposed by an external library at a specific architectural level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibObject {
    pub name: String,
    pub level: usize,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_true")]
    pub is_pure_safe: bool,
}

fn default_true() -> bool {
    true
}

/// An external library rendered on the enclosing library ring (clockwise 0 -> k).
/// At macro zoom only levels are displayed; zooming in expands all objects of a level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalLib {
    pub id: String,
    pub crate_name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub pure_allowed: bool,
    #[serde(default)]
    pub objects: Vec<LibObject>,
}

/// Reference from a project node to a specific object on the library ring.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibObjectRef {
    pub lib_id: String,
    pub object_name: String,
    pub level: usize,
}

/// Dependency direction between the active project and a linked external project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProjectDepDir {
    Outgoing,
    Incoming,
    Bidirectional,
}

/// Exported object inside a linked external project (rendered as a diamond inside mini-N-gon).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalProjectObject {
    pub name: String,
    pub level: usize,
    #[serde(default)]
    pub kind: String,
}

/// Linked external project occupying a vertex of the outer N-gon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedProject {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub path: String,
    pub direction: ProjectDepDir,
    #[serde(default)]
    pub exported_objects: Vec<ExternalProjectObject>,
}

/// Reference from a specific node inside the active project to an object in a linked project.
/// Drives the fractal mini-N-gon around the node.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrossProjectRef {
    pub project_id: String,
    pub object_name: String,
    pub object_level: usize,
}

/// Grouped objects per level on the enclosing library ring (clockwise 0 -> k).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibLevelSlot {
    pub level: usize,
    pub entries: Vec<(String, LibObject)>,
}

/// Summary for rendering the fractal mini-N-gon around a single node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeMiniPolygon {
    pub total_projects: usize,
    /// Indices of active vertices on the outer N-gon (matches macro angles).
    pub touched_project_indices: Vec<usize>,
    /// Number of blue concentric rings inside the mini-N-gon (= touched_project_indices.len()).
    pub ring_count: usize,
    /// External objects ordered clockwise from lower level to higher level.
    pub diamonds_ordered: Vec<CrossProjectRef>,
}

#[axiom_zero(no_unsafe)]
pub fn group_library_levels(libs: &[ExternalLib]) -> Vec<LibLevelSlot> {
    let mut by_level: BTreeMap<usize, Vec<(String, LibObject)>> = BTreeMap::new();
    for lib in libs {
        for obj in &lib.objects {
            by_level
                .entry(obj.level)
                .or_default()
                .push((lib.id.clone(), obj.clone()));
        }
    }
    let mut slots = Vec::with_capacity(by_level.len());
    for (level, mut entries) in by_level {
        entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
        slots.push(LibLevelSlot { level, entries });
    }
    slots
}

#[axiom_zero(no_unsafe)]
pub fn build_node_mini_polygon(
    refs: &[CrossProjectRef],
    linked_projects: &[LinkedProject],
) -> Option<NodeMiniPolygon> {
    if refs.is_empty() || linked_projects.is_empty() {
        return Option::default();
    }
    let mut touched: Vec<usize> = Vec::new();
    for r in refs {
        if let Some(idx) = linked_projects.iter().position(|p| p.id == r.project_id) {
            if !touched.contains(&idx) {
                touched.push(idx);
            }
        }
    }
    if touched.is_empty() {
        return Option::default();
    }
    touched.sort_unstable();
    let mut diamonds = refs.to_vec();
    diamonds.sort_by(|a, b| {
        a.object_level
            .cmp(&b.object_level)
            .then_with(|| a.project_id.cmp(&b.project_id))
            .then_with(|| a.object_name.cmp(&b.object_name))
    });
    let ring_count = touched.len();
    Some(NodeMiniPolygon {
        total_projects: linked_projects.len(),
        touched_project_indices: touched,
        ring_count,
        diamonds_ordered: diamonds,
    })
}
