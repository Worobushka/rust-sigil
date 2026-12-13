use axiom_zero::{axiom_zero, total_clamp_f64, total_div_f64};
use sigil_ir::{
    ContainerForm, CrossProjectRef, Edge, EdgeKind, EndpointRole, GraphAnalysis, LeanProofRef,
    LibLevelSlot, LibObjectRef, LinkedProject, Mark, MarkCategory, Node, NodeKind, NodeMiniPolygon,
    Port, ProjectDepDir, SigilProject, TestAttachment, Tier0Report, analyze_project,
    build_node_mini_polygon, group_library_levels,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::PI;

#[derive(Debug, Clone)]
pub struct SigilNodePos {
    pub id: String,
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub level: usize,
    pub angle: f64,
    pub downstream_load: usize,
    /// Gravity / recursion depth weight for 3D-WELL (-z) and warped spacetime grid.
    pub depth_weight: f64,
    pub mini_polygon: Option<NodeMiniPolygon>,
}

#[derive(Debug, Clone)]
pub struct SigilLevelRing {
    pub level: usize,
    pub radius: f64,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct LibRingLevelSlot {
    pub level: usize,
    pub start_angle: f64,
    pub end_angle: f64,
    pub mid_angle: f64,
    pub entries: Vec<(String, sigil_ir::LibObject)>,
}

#[derive(Debug, Clone)]
pub struct OuterProjectVertex {
    pub index: usize,
    pub id: String,
    pub name: String,
    pub direction: ProjectDepDir,
    pub angle: f64,
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub exported_count: usize,
}

#[derive(Debug, Clone)]
pub struct SigilMacroLayout {
    pub analysis: GraphAnalysis,
    pub nodes: Vec<SigilNodePos>,
    pub level_rings: Vec<SigilLevelRing>,
    pub inner_rim_r: f64,
    pub lib_ring_inner_r: f64,
    pub lib_ring_outer_r: f64,
    pub lib_slots: Vec<LibRingLevelSlot>,
    pub outer_poly_r: f64,
    pub project_vertices: Vec<OuterProjectVertex>,
    pub bounds_r: f64,
}

#[axiom_zero(no_unsafe)]
pub fn outer_vertex_angle(index: usize, total: usize) -> f64 {
    let n = total.max(1) as f64;
    -PI * 0.5 + total_div_f64((2.0 * PI) * (index as f64), n, 0.0)
}

#[axiom_zero(no_unsafe)]
fn compute_node_depth_weight(node: &Node, load: usize, in_recurse_container: bool) -> f64 {
    let inner_bonus = match &node.kind {
        NodeKind::Composite { inner_nodes, .. } => 3.5 + (inner_nodes.len() as f64) * 1.4,
        NodeKind::TypeAdapter { .. } => 1.8,
        NodeKind::Atom { .. } => 2.2,
        NodeKind::Level0 { .. } => 1.2,
    };
    let rec_bonus = if in_recurse_container { 4.2 } else { 0.0 };
    let port_bonus = ((node.inputs.len().saturating_add(node.outputs.len())) as f64) * 0.55;
    let load_bonus = ((load as f64) + 1.0).log2() * 1.8;
    let xref_bonus = (node.cross_project_refs.len() as f64) * 0.9;
    inner_bonus + rec_bonus + port_bonus + load_bonus + xref_bonus
}

#[axiom_zero(no_unsafe)]
pub fn build_sigil_macro_layout(project: &SigilProject) -> SigilMacroLayout {
    let analysis = analyze_project(project);

    let mut by_level: BTreeMap<usize, Vec<&Node>> = BTreeMap::new();
    for n in &project.nodes {
        let lvl = *analysis.levels.get(&n.id).unwrap_or(&0);
        by_level.entry(lvl).or_default().push(n);
    }

    let mut nodes: Vec<SigilNodePos> = Vec::with_capacity(project.nodes.len());
    let mut level_rings: Vec<SigilLevelRing> = Vec::new();
    let mut cur_r = 0.0_f64;

    for (lvl, mut group) in by_level {
        group.sort_by(|a, b| a.id.cmp(&b.id));
        let count = group.len();
        let node_r = if lvl == 0 { 30.0_f64 } else { 34.0_f64 };
        let gap = 30.0_f64;

        let ring_r = if count == 1 && cur_r < 5.0 {
            0.0_f64
        } else {
            let min_circ = (count as f64) * (node_r * 2.0 + gap);
            let req = total_div_f64(min_circ, 2.0 * PI, 78.0);
            (cur_r + node_r + 38.0).max(req).max(76.0)
        };

        level_rings.push(SigilLevelRing {
            level: lvl,
            radius: if ring_r < 1.0 { node_r + 14.0 } else { ring_r },
            label: if lvl == 0 {
                "L00 AXIOM0".to_string()
            } else {
                format!("L{:02}", lvl)
            },
        });

        for (i, n) in group.iter().enumerate() {
            let ang = if ring_r < 1.0 {
                -PI * 0.5
            } else {
                -PI * 0.5 + total_div_f64((2.0 * PI) * (i as f64), count.max(1) as f64, 0.0)
            };
            let x = if ring_r < 1.0 { 0.0 } else { ang.cos() * ring_r };
            let y = if ring_r < 1.0 { 0.0 } else { ang.sin() * ring_r };
            let load = *analysis.downstream_load.get(&n.id).unwrap_or(&0);
            let in_rec = project.containers.iter().any(|c| {
                matches!(c.form, ContainerForm::BoundedRecurse | ContainerForm::FoldStream)
                    && c.members.iter().any(|m| m == &n.id)
            });
            let depth_weight = compute_node_depth_weight(n, load, in_rec);
            let mini_polygon = build_node_mini_polygon(&n.cross_project_refs, &project.linked_projects);

            let extra_r = if mini_polygon.is_some() { 4.0 } else { 0.0 };
            nodes.push(SigilNodePos {
                id: n.id.clone(),
                label: n.label.clone(),
                x,
                y,
                r: node_r + extra_r,
                level: lvl,
                angle: ang,
                downstream_load: load,
                depth_weight,
                mini_polygon,
            });
        }

        cur_r = if ring_r < 1.0 {
            node_r + 24.0
        } else {
            ring_r + node_r + 30.0
        };
    }

    let inner_rim_r = (cur_r + 28.0).max(170.0);

    // Enclosing library ring: levels 0 -> k clockwise from top (-PI/2)
    let raw_lib_slots: Vec<LibLevelSlot> = group_library_levels(&project.libraries);
    let lib_ring_inner_r = inner_rim_r + 22.0;
    let lib_ring_outer_r = if raw_lib_slots.is_empty() {
        inner_rim_r + 24.0
    } else {
        lib_ring_inner_r + 56.0
    };

    let mut lib_slots: Vec<LibRingLevelSlot> = Vec::with_capacity(raw_lib_slots.len());
    if !raw_lib_slots.is_empty() {
        let total_slots = raw_lib_slots.len();
        let step = total_div_f64(2.0 * PI, total_slots as f64, PI);
        let pad = total_clamp_f64(step * 0.05, 0.02, 0.09);
        for (i, slot) in raw_lib_slots.into_iter().enumerate() {
            let start_angle = -PI * 0.5 + (i as f64) * step + pad;
            let end_angle = -PI * 0.5 + ((i.saturating_add(1)) as f64) * step - pad;
            let mid_angle = 0.5 * (start_angle + end_angle);
            lib_slots.push(LibRingLevelSlot {
                level: slot.level,
                start_angle,
                end_angle,
                mid_angle,
                entries: slot.entries,
            });
        }
    }

    // Outer N-gon for linked external projects (N=0 clean circle, N=1 beacon, N=2 axis, N>=3 N-gon)
    let outer_poly_r = lib_ring_outer_r + 94.0;
    let n_proj = project.linked_projects.len();
    let mut project_vertices: Vec<OuterProjectVertex> = Vec::with_capacity(n_proj);
    for (i, lp) in project.linked_projects.iter().enumerate() {
        let ang = outer_vertex_angle(i, n_proj);
        let vr = total_clamp_f64(36.0 + (lp.exported_objects.len() as f64) * 3.0, 36.0, 56.0);
        project_vertices.push(OuterProjectVertex {
            index: i,
            id: lp.id.clone(),
            name: lp.name.clone(),
            direction: lp.direction,
            angle: ang,
            x: ang.cos() * outer_poly_r,
            y: ang.sin() * outer_poly_r,
            r: vr,
            exported_count: lp.exported_objects.len(),
        });
    }

    let bounds_r = if n_proj > 0 {
        outer_poly_r + 88.0
    } else {
        lib_ring_outer_r + 48.0
    };

    SigilMacroLayout {
        analysis,
        nodes,
        level_rings,
        inner_rim_r,
        lib_ring_inner_r,
        lib_ring_outer_r,
        lib_slots,
        outer_poly_r,
        project_vertices,
        bounds_r,
    }
}

#[axiom_zero(no_unsafe)]
pub fn find_linked_project<'a>(
    project: &'a SigilProject,
    id: &str,
) -> Option<&'a LinkedProject> {
    project.linked_projects.iter().find(|p| p.id == id)
}

#[derive(Debug, Clone)]
pub struct SigilMacroFolded {
    pub project: SigilProject,
    pub layout: SigilMacroLayout,
    pub tier0: Tier0Report,
    pub cluster_members: HashMap<String, Vec<String>>,
}

#[axiom_zero(no_unsafe)]
fn sanitize_cluster_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "core".to_string()
    } else {
        out
    }
}

#[axiom_zero(no_unsafe)]
fn compact_module_label(raw_path: &str) -> (String, String) {
    let norm = raw_path.replace('\\', "/");
    let no_ext = norm.strip_suffix(".rs").unwrap_or(&norm);
    let key = format!("file:{no_ext}");
    let mut lbl = no_ext.to_string();
    if let Some(rest) = lbl.strip_prefix("crates/") {
        lbl = rest.replace("/src/", "/");
    }
    if lbl.ends_with("/mod") && lbl.len() > 4 {
        lbl = lbl.trim_end_matches("/mod").to_string();
    }
    (key, lbl)
}

#[axiom_zero(no_unsafe)]
fn node_cluster_key(
    n: &Node,
    container_map: &HashMap<&str, (&str, &str)>,
) -> (String, String) {
    if let Some(&(cid, clbl)) = container_map.get(n.id.as_str()) {
        return (format!("container:{cid}"), clbl.to_string());
    }
    match &n.kind {
        NodeKind::Atom { atom_file, .. } | NodeKind::TypeAdapter { atom_file, .. } => {
            if !atom_file.trim().is_empty() {
                return compact_module_label(atom_file);
            }
        }
        NodeKind::Level0 { .. } => {
            if let Some(rs_pos) = n.doc.find(".rs:") {
                if let Some(file_part) = n.doc.get(..rs_pos.saturating_add(3)) {
                    if !file_part.contains(' ') {
                        return compact_module_label(file_part);
                    }
                }
            }
        }
        NodeKind::Composite { .. } => {}
    }
    if let Some(reg) = n.marks.iter().find(|m| m.category == MarkCategory::Region) {
        return (format!("region:{}", reg.name), reg.name.clone());
    }
    ("region:core".to_string(), "core".to_string())
}

#[axiom_zero(no_unsafe)]
fn cluster_is_reachable(
    start: &str,
    target: &str,
    adj: &HashMap<String, HashSet<String>>,
) -> bool {
    let mut stack = vec![start.to_string()];
    let mut vis: HashSet<String> = HashSet::new();
    while let Some(cur) = stack.pop() {
        if cur == target {
            return true;
        }
        if vis.insert(cur.clone()) {
            if let Some(nbs) = adj.get(&cur) {
                for nb in nbs {
                    stack.push(nb.clone());
                }
            }
        }
    }
    false
}

#[axiom_zero(no_unsafe)]
pub fn build_folded_sigil_project(project: &SigilProject) -> SigilMacroFolded {
    let mut container_map: HashMap<&str, (&str, &str)> = HashMap::new();
    for c in &project.containers {
        for mid in &c.members {
            container_map
                .entry(mid.as_str())
                .or_insert((c.id.as_str(), c.label.as_str()));
        }
    }

    let mut groups: BTreeMap<String, (String, Vec<Node>)> = BTreeMap::new();
    for n in &project.nodes {
        let (key, lbl) = node_cluster_key(n, &container_map);
        groups
            .entry(key)
            .or_insert_with(|| (lbl, Vec::new()))
            .1
            .push(n.clone());
    }

    let mut folded_project = SigilProject::new(&project.id, &project.name);
    folded_project.version = project.version.clone();
    folded_project.strictness = project.strictness;
    folded_project.type_defs = project.type_defs.clone();
    folded_project.libraries = project.libraries.clone();
    folded_project.linked_projects = project.linked_projects.clone();
    folded_project.lean_foundation = project.lean_foundation.clone();

    let mut orig_to_cluster: HashMap<String, String> = HashMap::with_capacity(project.nodes.len());
    let mut cluster_members: HashMap<String, Vec<String>> = HashMap::with_capacity(groups.len());

    for (key, (lbl, members)) in groups {
        let cid = format!("__cluster__:{}", sanitize_cluster_id(&key));
        let mut member_ids: Vec<String> = Vec::with_capacity(members.len());
        let mut any_unsafe = false;
        let mut any_verifier = false;
        let mut pub_cnt = 0usize;
        let mut unsafe_cnt = 0usize;
        let mut proved_cnt = 0usize;
        let mut best_role = EndpointRole::Internal;
        let mut lean_refs: Vec<LeanProofRef> = Vec::new();
        let mut seen_lean: HashSet<String> = HashSet::new();
        let mut tests: Vec<TestAttachment> = Vec::new();
        let mut seen_tests: HashSet<String> = HashSet::new();
        let mut lib_refs: Vec<LibObjectRef> = Vec::new();
        let mut seen_libs: HashSet<(String, String)> = HashSet::new();
        let mut cross_refs: Vec<CrossProjectRef> = Vec::new();
        let mut seen_cross: HashSet<(String, String)> = HashSet::new();

        for m in &members {
            orig_to_cluster.insert(m.id.clone(), cid.clone());
            member_ids.push(m.id.clone());
            if m.is_unsafe() {
                any_unsafe = true;
                unsafe_cnt = unsafe_cnt.saturating_add(1);
            }
            if m.is_verifier() {
                any_verifier = true;
            }
            match m.endpoint_role {
                EndpointRole::EntryPoint => {
                    best_role = EndpointRole::EntryPoint;
                    pub_cnt = pub_cnt.saturating_add(1);
                }
                EndpointRole::PublicExport => {
                    if best_role != EndpointRole::EntryPoint {
                        best_role = EndpointRole::PublicExport;
                    }
                    pub_cnt = pub_cnt.saturating_add(1);
                }
                EndpointRole::Internal => {}
            }
            if !m.lean_refs.is_empty() && m.lean_refs.iter().all(|l| !l.has_sorry) {
                proved_cnt = proved_cnt.saturating_add(1);
            }
            for lr in &m.lean_refs {
                if lean_refs.len() < 12 && seen_lean.insert(lr.decl_name.clone()) {
                    lean_refs.push(lr.clone());
                }
            }
            for ts in &m.tests {
                if tests.len() < 6 && seen_tests.insert(ts.name.clone()) {
                    tests.push(ts.clone());
                }
            }
            for lb in &m.lib_refs {
                if lib_refs.len() < 8 && seen_libs.insert((lb.lib_id.clone(), lb.object_name.clone())) {
                    lib_refs.push(lb.clone());
                }
            }
            for xr in &m.cross_project_refs {
                if cross_refs.len() < 8 && seen_cross.insert((xr.project_id.clone(), xr.object_name.clone())) {
                    cross_refs.push(xr.clone());
                }
            }
        }
        let mut inner_edges: Vec<Edge> = Vec::new();
        if members.len() >= 2 {
            let mem_set: HashSet<&str> = member_ids.iter().map(|s| s.as_str()).collect();
            for e in &project.edges {
                if mem_set.contains(e.from_node.as_str()) && mem_set.contains(e.to_node.as_str()) {
                    inner_edges.push(e.clone());
                    if inner_edges.len() >= 64 {
                        break;
                    }
                }
            }
        }
        cluster_members.insert(cid.clone(), member_ids);

        let mut marks = vec![Mark::region(&lbl)];
        if any_unsafe {
            marks.push(Mark::purity("Unsafe"));
        } else {
            marks.push(Mark::purity("Pure"));
        }
        if any_verifier {
            marks.push(Mark::role("Verifier"));
        }

        let (node_lbl, node_kind, node_doc, node_hash, inputs, outputs) = if members.len() == 1 {
            if let Some(only) = members.into_iter().next() {
                (
                    only.label,
                    only.kind,
                    only.doc,
                    only.body_hash,
                    vec![Port {
                        id: "flow_in".into(),
                        name: "in".into(),
                        type_name: "Flow".into(),
                        marks: Vec::new(),
                    }],
                    vec![Port {
                        id: "flow_out".into(),
                        name: "out".into(),
                        type_name: "Flow".into(),
                        marks: Vec::new(),
                    }],
                )
            } else {
                continue;
            }
        } else {
            let cnt = members.len();
            let summary = format!(
                "CLUSTER {lbl}: {cnt} items ({pub_cnt} pub, {unsafe_cnt} unsafe, {proved_cnt} proved)"
            );
            (
                format!("{lbl} [{cnt}]"),
                NodeKind::Composite {
                    inner_nodes: members,
                    inner_edges,
                    inner_containers: Vec::new(),
                },
                summary,
                cid.clone(),
                vec![Port {
                    id: "flow_in".into(),
                    name: "in".into(),
                    type_name: "Flow".into(),
                    marks: Vec::new(),
                }],
                vec![Port {
                    id: "flow_out".into(),
                    name: "out".into(),
                    type_name: "Flow".into(),
                    marks: Vec::new(),
                }],
            )
        };

        folded_project.nodes.push(Node {
            id: cid,
            label: node_lbl,
            kind: node_kind,
            marks,
            endpoint_role: best_role,
            inputs,
            outputs,
            doc: node_doc,
            body_hash: node_hash,
            locked_spec: false,
            lib_refs,
            cross_project_refs: cross_refs,
            lean_refs,
            tests,
        });
    }

    let edge_prio = |k: EdgeKind| -> u8 {
        match k {
            EdgeKind::UnsafeEffect => 4,
            EdgeKind::StatefulTick => 3,
            EdgeKind::BranchOrError | EdgeKind::TypeConversion => 2,
            EdgeKind::PureData => 1,
        }
    };
    let mut edge_agg: BTreeMap<(String, String), EdgeKind> = BTreeMap::new();
    for e in &project.edges {
        let Some(fc) = orig_to_cluster.get(&e.from_node) else { continue };
        let Some(tc) = orig_to_cluster.get(&e.to_node) else { continue };
        if fc == tc {
            continue;
        }
        let pair = (fc.clone(), tc.clone());
        match edge_agg.get_mut(&pair) {
            Some(existing) => {
                if edge_prio(e.edge_kind) > edge_prio(*existing) {
                    *existing = e.edge_kind;
                }
            }
            _ => {
                edge_agg.insert(pair, e.edge_kind);
            }
        }
    }

    let mut adj: HashMap<String, HashSet<String>> = HashMap::new();
    let mut ce_idx = 0usize;
    for ((fc, tc), ek) in edge_agg {
        if cluster_is_reachable(&tc, &fc, &adj) {
            continue;
        }
        adj.entry(fc.clone()).or_default().insert(tc.clone());
        ce_idx = ce_idx.saturating_add(1);
        folded_project.edges.push(Edge {
            id: format!("ce_{ce_idx}"),
            from_node: fc,
            from_port: "flow_out".to_string(),
            to_node: tc,
            to_port: "flow_in".to_string(),
            edge_kind: ek,
        });
    }

    let layout = build_sigil_macro_layout(&folded_project);
    let tier0 = sigil_ir::verify_project_tier0(&folded_project);
    SigilMacroFolded {
        project: folded_project,
        layout,
        tier0,
        cluster_members,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folded_sigil_project_merges_modules_and_propagates_unsafe() {
        let mk = |id: &str, file: &str, is_u: bool| Node {
            id: id.to_string(),
            label: id.to_string(),
            kind: NodeKind::Atom {
                atom_file: file.to_string(),
                fn_name: id.to_string(),
            },
            marks: vec![
                Mark::region("mod"),
                Mark::purity(if is_u { "Unsafe" } else { "Pure" }),
            ],
            endpoint_role: EndpointRole::PublicExport,
            inputs: vec![Port {
                id: "in".into(),
                name: "in".into(),
                type_name: "Flow".into(),
                marks: Vec::new(),
            }],
            outputs: vec![Port {
                id: "out".into(),
                name: "out".into(),
                type_name: "Flow".into(),
                marks: Vec::new(),
            }],
            doc: format!("{file}:1"),
            body_hash: id.to_string(),
            locked_spec: false,
            lib_refs: Vec::new(),
            cross_project_refs: Vec::new(),
            lean_refs: Vec::new(),
            tests: Vec::new(),
        };
        let mut p = SigilProject::new("demo", "Demo");
        p.nodes.push(mk("f1", "src/math.rs", false));
        p.nodes.push(mk("f2", "src/math.rs", true));
        p.nodes.push(mk("f3", "src/lib.rs", false));
        p.edges.push(Edge {
            id: "e1".into(),
            from_node: "f1".into(),
            from_port: "out".into(),
            to_node: "f2".into(),
            to_port: "in".into(),
            edge_kind: EdgeKind::PureData,
        });
        p.edges.push(Edge {
            id: "e2".into(),
            from_node: "f2".into(),
            from_port: "out".into(),
            to_node: "f3".into(),
            to_port: "in".into(),
            edge_kind: EdgeKind::UnsafeEffect,
        });

        let folded = build_folded_sigil_project(&p);
        assert_eq!(folded.project.nodes.len(), 2);
        assert_eq!(folded.project.edges.len(), 1);
        assert!(folded.tier0.passed, "folded cluster DAG must pass Tier-0");
        let math_cluster = folded
            .project
            .nodes
            .iter()
            .find(|n| n.label.contains("src/math"))
            .expect("math cluster");
        assert!(math_cluster.is_unsafe(), "unsafe must propagate to module cluster");
        if let NodeKind::Composite { inner_edges, .. } = &math_cluster.kind {
            assert_eq!(inner_edges.len(), 1, "internal e1 edge must be kept inside math cluster");
        } else {
            panic!("expected Composite node for multi-fn module cluster");
        }
    }
}

