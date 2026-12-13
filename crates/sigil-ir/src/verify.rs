use crate::graph::{analyze_scope, compute_blast_radius};
use crate::schema::{
    ContainerForm, ContainerRule, Edge, LinkContainer, MarkCategory, Node, NodeKind, Port,
    SigilProject, StrictnessMode,
};
use crate::workspace::{ExternalLib, LinkedProject};
use crate::workzone::WorkZone;
use axiom_zero::axiom_zero;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LawCode {
    Law1TypeMismatch,
    Law1MarkMismatch,
    Law2ContainerRule,
    Law3VerifierProtection,
    Law4Level0Axiom,
    Law5PurityBoundary,
    Law6StratificationCycle,
    Law6ProjectCycle,
    MissingReference,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub code: LawCode,
    pub severity: Severity,
    #[serde(default)]
    pub node_id: Option<String>,
    #[serde(default)]
    pub container_id: Option<String>,
    #[serde(default)]
    pub edge_id: Option<String>,
    pub message: String,
    pub hint: String,
    pub error_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tier0Report {
    pub strictness: StrictnessMode,
    pub passed: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub diagnostics: Vec<Diagnostic>,
    pub checked_nodes: Vec<String>,
}

#[axiom_zero(no_unsafe)]
pub fn fnv1a_hex(s: &str) -> String {
    let mut h: u64 = 14695981039346656037;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    format!("{:016x}", h)
}

#[axiom_zero(no_unsafe)]
fn law_severity(mode: StrictnessMode) -> Severity {
    match mode {
        StrictnessMode::Draft => Severity::Warning,
        StrictnessMode::ContractLock => Severity::Error,
    }
}

#[axiom_zero(no_unsafe)]
fn push_diag(
    out: &mut Vec<Diagnostic>,
    code: LawCode,
    severity: Severity,
    node_id: Option<String>,
    container_id: Option<String>,
    edge_id: Option<String>,
    message: String,
    hint: String,
) {
    let hash_src = format!(
        "{:?}|{}|{}|{}|{}",
        code,
        node_id.as_deref().unwrap_or(""),
        container_id.as_deref().unwrap_or(""),
        edge_id.as_deref().unwrap_or(""),
        message
    );
    out.push(Diagnostic {
        code,
        severity,
        node_id,
        container_id,
        edge_id,
        message,
        hint,
        error_hash: fnv1a_hex(&hash_src),
    });
}

#[axiom_zero(no_unsafe)]
fn types_compatible(out_ty: &str, in_ty: &str) -> bool {
    let a = out_ty.trim();
    let b = in_ty.trim();
    if a == b {
        return true;
    }
    if a == "String" && b == "&str" {
        return true;
    }
    if let (Some(ia), Some(ib)) = (
        a.strip_prefix("Vec<").and_then(|s| s.strip_suffix('>')),
        b.strip_prefix("&[").and_then(|s| s.strip_suffix(']')),
    ) {
        return ia.trim() == ib.trim();
    }
    false
}

#[axiom_zero(no_unsafe)]
fn port_sigs(ports: &[Port]) -> Vec<(String, Vec<String>)> {
    ports
        .iter()
        .map(|p| {
            let mut ms: Vec<String> = p.marks.iter().map(|m| m.name.clone()).collect();
            ms.sort();
            (p.type_name.clone(), ms)
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
fn verify_scope(
    mode: StrictnessMode,
    nodes: &[Node],
    edges: &[Edge],
    containers: &[LinkContainer],
    libraries: &[ExternalLib],
    linked_projects: &[LinkedProject],
    work_zone: &WorkZone,
    node_filter: Option<&HashSet<String>>,
    container_filter: Option<&HashSet<String>>,
    out: &mut Vec<Diagnostic>,
) {
    let sev = law_severity(mode);
    let node_map: HashMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let lib_map: HashMap<&str, &ExternalLib> = libraries.iter().map(|l| (l.id.as_str(), l)).collect();
    let lp_set: HashSet<&str> = linked_projects.iter().map(|p| p.id.as_str()).collect();
    let analysis = analyze_scope(nodes, edges, linked_projects);

    let in_node_scope = |id: &str| -> bool {
        match node_filter {
            Some(f) => f.contains(id),
            _ => true,
        }
    };

    // Law 6: Internal stratification cycles
    for cid in &analysis.cycle_nodes {
        if in_node_scope(cid) {
            push_diag(
                out,
                LawCode::Law6StratificationCycle,
                sev,
                Some(cid.clone()),
                Option::default(),
                Option::default(),
                format!("Node `{cid}` participates in a cross-level dependency cycle (violates Law 6 DAG)."),
                "Break the cycle or wrap local iteration in a BoundedRecurse / FoldStream container.".to_string(),
            );
        }
    }

    // Law 6: Project cycles on the outer N-gon
    if node_filter.is_none() {
        for pc in &analysis.project_cycles {
            push_diag(
                out,
                LawCode::Law6ProjectCycle,
                sev,
                Option::default(),
                Option::default(),
                Option::default(),
                format!("PROJECT CYCLE detected with linked external project `{pc}` (bidirectional dependency)."),
                "Extract shared contracts into a lower-level project to restore acyclic project DAG.".to_string(),
            );
        }
    }

    // Node-level checks (Law 3, Law 4, Law 5, references, recursive Composites)
    for n in nodes {
        if !in_node_scope(&n.id) {
            continue;
        }

        // Law 4: #Level0 mark must match NodeKind::Level0
        if n.has_mark_name("Level0") && !n.is_level0() {
            push_diag(
                out,
                LawCode::Law4Level0Axiom,
                sev,
                Some(n.id.clone()),
                Option::default(),
                Option::default(),
                format!("Node `{}` is marked #Level0 but its kind is `{}`.", n.id, n.kind_tag()),
                "Only NodeKind::Level0 may carry #Level0 (uncaused constants/seeds/inputs).".to_string(),
            );
        }

        // Law 3: #Verifier isolation against WorkZone writable list
        if n.is_verifier()
            && !work_zone.allow_verifier_edit
            && work_zone.writable_nodes.iter().any(|w| w == &n.id)
        {
            push_diag(
                out,
                LawCode::Law3VerifierProtection,
                sev,
                Some(n.id.clone()),
                Option::default(),
                Option::default(),
                format!("Node `{}` is marked #Verifier but included in WorkZone writable_nodes.", n.id),
                "Remove #Verifier node from writable_nodes or grant an explicit [MODIFY_SPEC] pin.".to_string(),
            );
        }

        // Law 3: Locked spec hygiene in ContractLock
        if n.locked_spec && mode == StrictnessMode::ContractLock && n.doc.trim().is_empty() {
            push_diag(
                out,
                LawCode::Law3VerifierProtection,
                sev,
                Some(n.id.clone()),
                Option::default(),
                Option::default(),
                format!("Locked contract node `{}` has an empty specification doc.", n.id),
                "Add a concise contract description in the inspector before locking.".to_string(),
            );
        }

        // Law 5: Library purity boundaries & missing lib refs
        for lref in &n.lib_refs {
            if let Some(lib) = lib_map.get(lref.lib_id.as_str()) {
                let obj_opt = lib.objects.iter().find(|o| o.name == lref.object_name);
                if let Some(obj) = obj_opt {
                    if n.is_pure() && (!lib.pure_allowed || !obj.is_pure_safe) {
                        push_diag(
                            out,
                            LawCode::Law5PurityBoundary,
                            sev,
                            Some(n.id.clone()),
                            Option::default(),
                            Option::default(),
                            format!(
                                "Pure node `{}` references non-pure external library object `{}::{}`.",
                                n.id, lib.crate_name, obj.name
                            ),
                            "Remove #Pure mark or isolate external call behind an App/Adapter boundary.".to_string(),
                        );
                    }
                } else {
                    push_diag(
                        out,
                        LawCode::MissingReference,
                        Severity::Error,
                        Some(n.id.clone()),
                        Option::default(),
                        Option::default(),
                        format!(
                            "Node `{}` references missing object `{}` in library `{}`.",
                            n.id, lref.object_name, lref.lib_id
                        ),
                        "Declare the object in project.libraries or remove the stale reference.".to_string(),
                    );
                }
            } else {
                push_diag(
                    out,
                    LawCode::MissingReference,
                    Severity::Error,
                    Some(n.id.clone()),
                    Option::default(),
                    Option::default(),
                    format!("Node `{}` references unknown external library `{}`.", n.id, lref.lib_id),
                    "Add the library to project.libraries on the library ring.".to_string(),
                );
            }
        }

        // Law 3: Attached Lean 4 proof containing `sorry`
        for lref in &n.lean_refs {
            if lref.has_sorry {
                push_diag(
                    out,
                    LawCode::Law3VerifierProtection,
                    sev,
                    Some(n.id.clone()),
                    Option::default(),
                    Option::default(),
                    format!("Node `{}` relies on Lean 4 proof `{}` which contains `sorry`.", n.id, lref.decl_name),
                    "Close the sorry hole in the Lean 4 foundation before Contract Lock.".to_string(),
                );
            }
        }

        // Cross-project refs integrity
        for xref in &n.cross_project_refs {
            if !lp_set.contains(xref.project_id.as_str()) {
                push_diag(
                    out,
                    LawCode::MissingReference,
                    Severity::Error,
                    Some(n.id.clone()),
                    Option::default(),
                    Option::default(),
                    format!(
                        "Node `{}` references unknown linked project `{}`.",
                        n.id, xref.project_id
                    ),
                    "Register the linked project on the outer N-gon.".to_string(),
                );
            }
        }

        // Recurse into Composite internals
        if let NodeKind::Composite {
            inner_nodes,
            inner_edges,
            inner_containers,
        } = &n.kind
        {
            verify_scope(
                mode,
                inner_nodes,
                inner_edges,
                inner_containers,
                libraries,
                linked_projects,
                work_zone,
                Option::default(),
                Option::default(),
                out,
            );
        }
    }

    // Edge-level checks (Law 1, Law 4, Law 5, MissingReference)
    for e in edges {
        if !in_node_scope(&e.from_node) && !in_node_scope(&e.to_node) {
            continue;
        }
        let Some(&from_n) = node_map.get(e.from_node.as_str()) else {
            push_diag(
                out,
                LawCode::MissingReference,
                Severity::Error,
                Option::default(),
                Option::default(),
                Some(e.id.clone()),
                format!("Edge `{}` references missing source node `{}`.", e.id, e.from_node),
                "Delete the dangling edge or restore the source node.".to_string(),
            );
            continue;
        };
        let Some(&to_n) = node_map.get(e.to_node.as_str()) else {
            push_diag(
                out,
                LawCode::MissingReference,
                Severity::Error,
                Option::default(),
                Option::default(),
                Some(e.id.clone()),
                format!("Edge `{}` references missing target node `{}`.", e.id, e.to_node),
                "Delete the dangling edge or restore the target node.".to_string(),
            );
            continue;
        };

        // Law 4: Level0 nodes cannot have incoming edges
        if to_n.is_level0() {
            push_diag(
                out,
                LawCode::Law4Level0Axiom,
                sev,
                Some(to_n.id.clone()),
                Option::default(),
                Some(e.id.clone()),
                format!("Level0 node `{}` cannot have incoming edge `{}` from `{}`.", to_n.id, e.id, from_n.id),
                "Level 0 holds uncaused constants/inputs only. Convert target to Atom/Composite.".to_string(),
            );
        }

        // Law 5: #Pure cannot depend on #Unsafe
        if to_n.is_pure() && from_n.is_unsafe() {
            push_diag(
                out,
                LawCode::Law5PurityBoundary,
                sev,
                Some(to_n.id.clone()),
                Option::default(),
                Some(e.id.clone()),
                format!("Pure node `{}` cannot depend on Unsafe node `{}`.", to_n.id, from_n.id),
                "Remove #Pure on target or isolate unsafe dependency behind an Adapter.".to_string(),
            );
        }

        // Law 1: Port existence, type equality & domain mark compatibility
        let Some(out_p) = from_n.find_output(&e.from_port) else {
            push_diag(
                out,
                LawCode::MissingReference,
                Severity::Error,
                Some(from_n.id.clone()),
                Option::default(),
                Some(e.id.clone()),
                format!("Edge `{}` references missing output port `{}` on `{}`.", e.id, e.from_port, from_n.id),
                "Reconnect edge to a valid output port.".to_string(),
            );
            continue;
        };
        let Some(in_p) = to_n.find_input(&e.to_port) else {
            push_diag(
                out,
                LawCode::MissingReference,
                Severity::Error,
                Some(to_n.id.clone()),
                Option::default(),
                Some(e.id.clone()),
                format!("Edge `{}` references missing input port `{}` on `{}`.", e.id, e.to_port, to_n.id),
                "Reconnect edge to a valid input port.".to_string(),
            );
            continue;
        };

        if !types_compatible(&out_p.type_name, &in_p.type_name) {
            push_diag(
                out,
                LawCode::Law1TypeMismatch,
                sev,
                Some(to_n.id.clone()),
                Option::default(),
                Some(e.id.clone()),
                format!(
                    "Type mismatch on `{}`: `{}.{}` emits `{}` but `{}.{}` expects `{}`.",
                    e.id, from_n.id, out_p.name, out_p.type_name, to_n.id, in_p.name, in_p.type_name
                ),
                "Insert a TypeAdapter node to convert types explicitly.".to_string(),
            );
        }

        for req_mark in &in_p.marks {
            if req_mark.category == MarkCategory::Domain
                && !out_p.marks.iter().any(|m| m.name == req_mark.name)
            {
                push_diag(
                    out,
                    LawCode::Law1MarkMismatch,
                    sev,
                    Some(to_n.id.clone()),
                    Option::default(),
                    Some(e.id.clone()),
                    format!(
                        "Domain mark mismatch on `{}`: `{}.{}` requires `#{}` not guaranteed by `{}.{}`.",
                        e.id, to_n.id, in_p.name, req_mark.name, from_n.id, out_p.name
                    ),
                    format!("Insert an explicit TypeAdapter producing `#{}`.", req_mark.name),
                );
            }
        }
    }

    // Law 2: LinkContainer rules
    for c in containers {
        if let Some(cf) = container_filter {
            if !cf.contains(&c.id) {
                continue;
            }
        }
        let mut member_nodes: Vec<&Node> = Vec::with_capacity(c.members.len());
        for mid in &c.members {
            if let Some(&mn) = node_map.get(mid.as_str()) {
                member_nodes.push(mn);
            } else {
                push_diag(
                    out,
                    LawCode::MissingReference,
                    Severity::Error,
                    Option::default(),
                    Some(c.id.clone()),
                    Option::default(),
                    format!("LinkContainer `{}` references missing member node `{}`.", c.id, mid),
                    "Remove missing member from container.".to_string(),
                );
            }
        }

        // Form-specific invariants
        if c.form == ContainerForm::BoundedRecurse {
            let has_bound = c.params.contains_key("max_steps")
                || member_nodes.iter().any(|m| m.is_level0());
            if !has_bound {
                push_diag(
                    out,
                    LawCode::Law4Level0Axiom,
                    sev,
                    Option::default(),
                    Some(c.id.clone()),
                    Option::default(),
                    format!("BoundedRecurse container `{}` lacks explicit `max_steps` bound.", c.id),
                    "Set `max_steps` parameter or attach a Level0 bound constant.".to_string(),
                );
            }
        }

        if c.form == ContainerForm::Pipeline && member_nodes.len() >= 2 {
            for i in 0..member_nodes.len().saturating_sub(1) {
                if let (Some(a), Some(b)) = (member_nodes.get(i), member_nodes.get(i.saturating_add(1))) {
                    let connected = edges
                        .iter()
                        .any(|e| e.from_node == a.id && e.to_node == b.id);
                    if !connected {
                        push_diag(
                            out,
                            LawCode::Law2ContainerRule,
                            sev,
                            Some(b.id.clone()),
                            Some(c.id.clone()),
                            Option::default(),
                            format!(
                                "Pipeline `{}` has broken step: `{}` is not wired to `{}`.",
                                c.id, a.id, b.id
                            ),
                            "Connect an output port of the previous stage to the next stage.".to_string(),
                        );
                    }
                }
            }
        }

        for rule in &c.rules {
            match rule {
                ContainerRule::AllHaveMark { mark } => {
                    for mn in &member_nodes {
                        if !mn.has_mark_name(mark) {
                            push_diag(
                                out,
                                LawCode::Law2ContainerRule,
                                sev,
                                Some(mn.id.clone()),
                                Some(c.id.clone()),
                                Option::default(),
                                format!(
                                    "LinkContainer `{}` requires mark `#{}` on all members, missing on `{}`.",
                                    c.id, mark, mn.id
                                ),
                                format!("Add mark `#{}` to `{}` or remove it from container.", mark, mn.id),
                            );
                        }
                    }
                }
                ContainerRule::ForbidMark { mark } => {
                    for mn in &member_nodes {
                        if mn.has_mark_name(mark) {
                            push_diag(
                                out,
                                LawCode::Law2ContainerRule,
                                sev,
                                Some(mn.id.clone()),
                                Some(c.id.clone()),
                                Option::default(),
                                format!(
                                    "LinkContainer `{}` forbids mark `#{}` but member `{}` has it.",
                                    c.id, mark, mn.id
                                ),
                                format!("Remove `#{}` from `{}` or move it out of this container.", mark, mn.id),
                            );
                        }
                    }
                }
                ContainerRule::EqualPorts => {
                    if let Some(first) = member_nodes.first() {
                        let ref_in = port_sigs(&first.inputs);
                        let ref_out = port_sigs(&first.outputs);
                        for mn in member_nodes.iter().skip(1) {
                            if port_sigs(&mn.inputs) != ref_in || port_sigs(&mn.outputs) != ref_out {
                                push_diag(
                                    out,
                                    LawCode::Law2ContainerRule,
                                    sev,
                                    Some(mn.id.clone()),
                                    Some(c.id.clone()),
                                    Option::default(),
                                    format!(
                                        "LinkContainer `{}` requires EqualPorts: `{}` differs from `{}`.",
                                        c.id, mn.id, first.id
                                    ),
                                    "Align input/output port types and domain marks across all members.".to_string(),
                                );
                            }
                        }
                    }
                }
                ContainerRule::MirrorPorts => {
                    if let (Some(a), Some(b)) = (member_nodes.first(), member_nodes.get(1)) {
                        if port_sigs(&a.inputs) != port_sigs(&b.outputs)
                            || port_sigs(&a.outputs) != port_sigs(&b.inputs)
                        {
                            push_diag(
                                out,
                                LawCode::Law2ContainerRule,
                                sev,
                                Some(b.id.clone()),
                                Some(c.id.clone()),
                                Option::default(),
                                format!(
                                    "SymmetryContainer `{}` requires MirrorPorts between `{}` and `{}`.",
                                    c.id, a.id, b.id
                                ),
                                "Ensure inputs of A match outputs of B and outputs of A match inputs of B.".to_string(),
                            );
                        }
                    }
                }
                ContainerRule::EqualConst { const_name } => {
                    let mut seen_expr: Option<String> = Option::default();
                    for mn in &member_nodes {
                        for e in edges.iter().filter(|ed| ed.to_node == mn.id) {
                            if let Some(&src) = node_map.get(e.from_node.as_str()) {
                                if let NodeKind::Level0 { const_expr, .. } = &src.kind {
                                    if src.id == *const_name || src.label == *const_name {
                                        if let Some(prev) = &seen_expr {
                                            if prev != const_expr {
                                                push_diag(
                                                    out,
                                                    LawCode::Law2ContainerRule,
                                                    sev,
                                                    Some(mn.id.clone()),
                                                    Some(c.id.clone()),
                                                    Option::default(),
                                                    format!(
                                                        "ParityContainer `{}` detected mismatched `{}` value.",
                                                        c.id, const_name
                                                    ),
                                                    "Wire all parity members to the same Level0 constant.".to_string(),
                                                );
                                            }
                                        } else {
                                            seen_expr = Some(const_expr.clone());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                ContainerRule::Acyclic => {
                    for mid in &c.members {
                        if analysis.cycle_nodes.iter().any(|x| x == mid) {
                            push_diag(
                                out,
                                LawCode::Law2ContainerRule,
                                sev,
                                Some(mid.clone()),
                                Some(c.id.clone()),
                                Option::default(),
                                format!("LinkContainer `{}` requires Acyclic graph, cycle hits `{}`.", c.id, mid),
                                "Remove back-edge inside container.".to_string(),
                            );
                        }
                    }
                }
            }
        }
    }
}

#[axiom_zero(no_unsafe)]
pub fn verify_project_tier0(project: &SigilProject) -> Tier0Report {
    let mut diagnostics = Vec::new();
    verify_scope(
        project.strictness,
        &project.nodes,
        &project.edges,
        &project.containers,
        &project.libraries,
        &project.linked_projects,
        &project.work_zone,
        Option::default(),
        Option::default(),
        &mut diagnostics,
    );
    finalize_report(
        project.strictness,
        diagnostics,
        project.nodes.iter().map(|n| n.id.clone()).collect(),
    )
}

#[axiom_zero(no_unsafe)]
pub fn verify_blast_radius_tier0(project: &SigilProject, changed_nodes: &[String]) -> Tier0Report {
    let br = compute_blast_radius(
        &project.nodes,
        &project.edges,
        &project.containers,
        changed_nodes,
    );
    let node_set: HashSet<String> = br.affected_nodes.iter().cloned().collect();
    let cont_set: HashSet<String> = br.affected_containers.iter().cloned().collect();

    let mut diagnostics = Vec::new();
    verify_scope(
        project.strictness,
        &project.nodes,
        &project.edges,
        &project.containers,
        &project.libraries,
        &project.linked_projects,
        &project.work_zone,
        Some(&node_set),
        Some(&cont_set),
        &mut diagnostics,
    );
    finalize_report(project.strictness, diagnostics, br.affected_nodes)
}

#[axiom_zero(no_unsafe)]
fn finalize_report(
    strictness: StrictnessMode,
    diagnostics: Vec<Diagnostic>,
    checked_nodes: Vec<String>,
) -> Tier0Report {
    let error_count = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warning_count = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();
    Tier0Report {
        strictness,
        passed: error_count == 0,
        error_count,
        warning_count,
        diagnostics,
        checked_nodes,
    }
}


