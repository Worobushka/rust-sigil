use axiom_zero::axiom_zero;
use sigil_ir::{
    ContainerForm, ContainerRule, Edge, LinkContainer, Mark, MarkCategory, Node, NodeKind, Port,
    SigilProject, StrictnessMode,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewNodeTemplate {
    Level0,
    Atom,
    TypeAdapter,
    Composite,
}

#[derive(Debug, Clone)]
pub struct EditorHistory {
    undo_stack: Vec<SigilProject>,
    redo_stack: Vec<SigilProject>,
    max_depth: usize,
}

#[axiom_zero(no_unsafe)]
impl Default for EditorHistory {
    fn default() -> Self {
        Self { undo_stack: Vec::new(), redo_stack: Vec::new(), max_depth: 64 }
    }
}

#[axiom_zero(no_unsafe)]
impl EditorHistory {
    pub fn push_snapshot(&mut self, prev: SigilProject) {
        if self.undo_stack.len() >= self.max_depth {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(prev);
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, current: &mut SigilProject) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            let saved = std::mem::replace(current, prev);
            self.redo_stack.push(saved);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self, current: &mut SigilProject) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            let saved = std::mem::replace(current, next);
            self.undo_stack.push(saved);
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }
}

#[axiom_zero(no_unsafe)]
pub fn active_scope_ref<'a>(
    project: &'a SigilProject,
    scope_path: &[String],
) -> (&'a [Node], &'a [Edge], &'a [LinkContainer]) {
    let mut nodes: &[Node] = &project.nodes;
    let mut edges: &[Edge] = &project.edges;
    let mut containers: &[LinkContainer] = &project.containers;
    for comp_id in scope_path {
        if let Some(n) = nodes.iter().find(|n| &n.id == comp_id) {
            if let NodeKind::Composite { inner_nodes, inner_edges, inner_containers } = &n.kind {
                nodes = inner_nodes;
                edges = inner_edges;
                containers = inner_containers;
                continue;
            }
        }
        break;
    }
    (nodes, edges, containers)
}

#[axiom_zero(no_unsafe)]
pub fn with_active_scope_mut<R, F>(project: &mut SigilProject, scope_path: &[String], f: F) -> R
where
    F: FnOnce(&mut Vec<Node>, &mut Vec<Edge>, &mut Vec<LinkContainer>) -> R,
{
    fn descend<R, F>(
        nodes: &mut Vec<Node>,
        edges: &mut Vec<Edge>,
        containers: &mut Vec<LinkContainer>,
        path: &[String],
        f: F,
    ) -> R
    where
        F: FnOnce(&mut Vec<Node>, &mut Vec<Edge>, &mut Vec<LinkContainer>) -> R,
    {
        if let Some((head, tail)) = path.split_first() {
            if let Some(idx) = nodes.iter().position(|n| &n.id == head) {
                if let Some(node) = nodes.get_mut(idx) {
                    if let NodeKind::Composite { inner_nodes, inner_edges, inner_containers } = &mut node.kind {
                        return descend(inner_nodes, inner_edges, inner_containers, tail, f);
                    }
                }
            }
        }
        f(nodes, edges, containers)
    }
    descend(&mut project.nodes, &mut project.edges, &mut project.containers, scope_path, f)
}

#[axiom_zero(no_unsafe)]
fn unique_id(existing: &[String], base: &str) -> String {
    if !existing.iter().any(|x| x == base) {
        return base.to_string();
    }
    for i in 1usize..999 {
        let cand = format!("{base}_{i}");
        if !existing.iter().any(|x| x == &cand) {
            return cand;
        }
    }
    format!("{base}_x")
}

#[axiom_zero(no_unsafe)]
pub fn add_node_in_scope(project: &mut SigilProject, scope_path: &[String], tmpl: NewNodeTemplate) -> String {
    with_active_scope_mut(project, scope_path, |nodes, _, _| {
        let ids: Vec<String> = nodes.iter().map(|n| n.id.clone()).collect();
        let node = match tmpl {
            NewNodeTemplate::Level0 => {
                let id = unique_id(&ids, "const_l0");
                Node {
                    id: id.clone(),
                    label: id.to_uppercase(),
                    kind: NodeKind::Level0 { const_expr: "1.0_f64".into(), value_type: "f64".into() },
                    marks: vec![Mark::role("Level0"), Mark::purity("Pure")],
                    inputs: vec![],
                    outputs: vec![Port { id: "out".into(), name: "val".into(), type_name: "f64".into(), marks: vec![Mark::domain("Raw")] }],
                    doc: "Level 0 constant".into(),
                    body_hash: "new".into(),
                    locked_spec: false,
                    lib_refs: vec![],
                    endpoint_role: sigil_ir::EndpointRole::Internal, cross_project_refs: vec![], lean_refs: vec![], tests: vec![],
                }
            }
            NewNodeTemplate::Atom => {
                let id = unique_id(&ids, "atom_fn");
                Node {
                    id: id.clone(),
                    label: format!("Atom_{}", ids.len().saturating_add(1)),
                    kind: NodeKind::Atom { atom_file: format!("atoms/{id}.rs"), fn_name: id.clone() },
                    marks: vec![Mark::purity("Pure"), Mark::role("Target")],
                    inputs: vec![Port { id: "in".into(), name: "x".into(), type_name: "f64".into(), marks: vec![Mark::domain("Normalized")] }],
                    outputs: vec![Port { id: "out".into(), name: "y".into(), type_name: "f64".into(), marks: vec![Mark::domain("Normalized")] }],
                    doc: "Pure leaf atom".into(),
                    body_hash: "new".into(),
                    locked_spec: false,
                    lib_refs: vec![],
                    endpoint_role: sigil_ir::EndpointRole::Internal, cross_project_refs: vec![], lean_refs: vec![], tests: vec![],
                }
            }
            NewNodeTemplate::TypeAdapter => {
                let id = unique_id(&ids, "adapter");
                Node {
                    id: id.clone(),
                    label: format!("Adapt_{}", ids.len().saturating_add(1)),
                    kind: NodeKind::TypeAdapter {
                        from_marks: vec![Mark::domain("Raw")],
                        to_marks: vec![Mark::domain("Normalized")],
                        atom_file: format!("atoms/{id}.rs"),
                        fn_name: id.clone(),
                    },
                    marks: vec![Mark::purity("Pure"), Mark::role("Target")],
                    inputs: vec![Port { id: "in".into(), name: "raw".into(), type_name: "f64".into(), marks: vec![Mark::domain("Raw")] }],
                    outputs: vec![Port { id: "out".into(), name: "norm".into(), type_name: "f64".into(), marks: vec![Mark::domain("Normalized")] }],
                    doc: "Law-1 adapter #Raw -> #Normalized".into(),
                    body_hash: "new".into(),
                    locked_spec: false,
                    lib_refs: vec![],
                    endpoint_role: sigil_ir::EndpointRole::Internal, cross_project_refs: vec![], lean_refs: vec![], tests: vec![],
                }
            }
            NewNodeTemplate::Composite => {
                let id = unique_id(&ids, "composite");
                Node {
                    id: id.clone(),
                    label: format!("Comp_{}", ids.len().saturating_add(1)),
                    kind: NodeKind::Composite { inner_nodes: vec![], inner_edges: vec![], inner_containers: vec![] },
                    marks: vec![Mark::purity("Pure"), Mark::role("Target")],
                    inputs: vec![Port { id: "in".into(), name: "x".into(), type_name: "f64".into(), marks: vec![Mark::domain("Normalized")] }],
                    outputs: vec![Port { id: "out".into(), name: "y".into(), type_name: "f64".into(), marks: vec![Mark::domain("Probability")] }],
                    doc: "Composite block (double-click to enter)".into(),
                    body_hash: "new".into(),
                    locked_spec: false,
                    lib_refs: vec![],
                    endpoint_role: sigil_ir::EndpointRole::Internal, cross_project_refs: vec![], lean_refs: vec![], tests: vec![],
                }
            }
        };
        let new_id = node.id.clone();
        nodes.push(node);
        new_id
    })
}

#[axiom_zero(no_unsafe)]
pub fn delete_node_in_scope(project: &mut SigilProject, scope_path: &[String], node_id: &str) -> Result<(), String> {
    let strict = project.strictness;
    with_active_scope_mut(project, scope_path, |nodes, edges, containers| {
        if let Some(n) = nodes.iter().find(|n| n.id == node_id) {
            if n.locked_spec && strict == StrictnessMode::ContractLock {
                return Err(format!("Node `{node_id}` is [LOCKED] in ContractLock."));
            }
        } else {
            return Err(format!("Node `{node_id}` not found."));
        }
        nodes.retain(|n| n.id != node_id);
        edges.retain(|e| e.from_node != node_id && e.to_node != node_id);
        for c in containers.iter_mut() {
            c.members.retain(|m| m != node_id);
        }
        containers.retain(|c| !c.members.is_empty());
        Ok(())
    })
}

#[axiom_zero(no_unsafe)]
pub fn preview_wire_compatibility(
    project: &SigilProject,
    scope_path: &[String],
    from_node: &str,
    from_port: &str,
    to_node: &str,
    to_port: &str,
) -> Result<String, String> {
    if from_node == to_node {
        return Err("SELF-CYCLE: use BoundedRecurse / FoldStream".into());
    }
    let (nodes, edges, _) = active_scope_ref(project, scope_path);
    let Some(src) = nodes.iter().find(|n| n.id == from_node) else { return Err("Missing source".into()); };
    let Some(dst) = nodes.iter().find(|n| n.id == to_node) else { return Err("Missing target".into()); };
    if dst.is_level0() {
        return Err("LAW 4: Level0 cannot have incoming wires".into());
    }
    if dst.is_pure() && src.is_unsafe() {
        return Err("LAW 5: #Pure cannot depend on #Unsafe".into());
    }
    let Some(op) = src.find_output(from_port) else { return Err("Missing OUT port".into()); };
    let Some(ip) = dst.find_input(to_port) else { return Err("Missing IN port".into()); };
    if op.type_name != ip.type_name {
        return Err(format!("LAW 1 TYPE: {} != {} -> insert TypeAdapter", op.type_name, ip.type_name));
    }
    for req in &ip.marks {
        if req.category == MarkCategory::Domain && !op.marks.iter().any(|m| m.name == req.name) {
            let fm = op.marks.iter().find(|m| m.category == MarkCategory::Domain).map(|m| m.tag()).unwrap_or_else(|| "Unmarked".into());
            return Err(format!("LAW 1 MARK: need TypeAdapter ({fm} -> #{})", req.name));
        }
    }
    let mut test_edges = edges.to_vec();
    test_edges.push(Edge {
        id: "__preview__".into(),
        from_node: from_node.into(),
        from_port: from_port.into(),
        to_node: to_node.into(),
        to_port: to_port.into(), edge_kind: sigil_ir::EdgeKind::PureData,
    });
    if !sigil_ir::analyze_scope(nodes, &test_edges, &[]).cycle_nodes.is_empty() {
        return Err("LAW 6 CYCLE: use BoundedRecurse / FoldStream".into());
    }
    Ok(format!("OK: {from_node}.{} -> {to_node}.{}", op.name, ip.name))
}

#[axiom_zero(no_unsafe)]
pub fn connect_ports_in_scope(
    project: &mut SigilProject,
    scope_path: &[String],
    from_node: &str,
    from_port: &str,
    to_node: &str,
    to_port: &str,
) -> Result<String, String> {
    let check = preview_wire_compatibility(project, scope_path, from_node, from_port, to_node, to_port);
    if let Err(reason) = &check {
        if project.strictness == StrictnessMode::ContractLock {
            return Err(format!("BLOCKED [LOCK]: {reason}"));
        }
    }
    with_active_scope_mut(project, scope_path, |_, edges, _| {
        edges.retain(|e| !(e.to_node == to_node && e.to_port == to_port));
        let eids: Vec<String> = edges.iter().map(|e| e.id.clone()).collect();
        let eid = unique_id(&eids, "edge");
        edges.push(Edge {
            id: eid,
            from_node: from_node.into(),
            from_port: from_port.into(),
            to_node: to_node.into(),
            to_port: to_port.into(), edge_kind: sigil_ir::EdgeKind::PureData,
        });
        match check {
            Ok(ok) => Ok(ok),
            Err(w) => Ok(format!("WIRED [DRAFT WARN]: {w}")),
        }
    })
}

#[axiom_zero(no_unsafe)]
pub fn disconnect_input_port(project: &mut SigilProject, scope_path: &[String], to_node: &str, to_port: &str) -> bool {
    with_active_scope_mut(project, scope_path, |_, edges, _| {
        let before = edges.len();
        edges.retain(|e| !(e.to_node == to_node && e.to_port == to_port));
        edges.len() < before
    })
}

#[axiom_zero(no_unsafe)]
pub fn toggle_node_mark(project: &mut SigilProject, scope_path: &[String], node_id: &str, mark: Mark) -> Option<bool> {
    with_active_scope_mut(project, scope_path, |nodes, _, _| {
        let node = nodes.iter_mut().find(|n| n.id == node_id)?;
        if let Some(pos) = node.marks.iter().position(|m| m.name == mark.name) {
            node.marks.remove(pos);
            Some(false)
        } else {
            node.marks.push(mark);
            Some(true)
        }
    })
}

#[axiom_zero(no_unsafe)]
pub fn toggle_node_lock_spec(project: &mut SigilProject, scope_path: &[String], node_id: &str) -> Option<bool> {
    with_active_scope_mut(project, scope_path, |nodes, _, _| {
        let node = nodes.iter_mut().find(|n| n.id == node_id)?;
        node.locked_spec = !node.locked_spec;
        Some(node.locked_spec)
    })
}

#[axiom_zero(no_unsafe)]
pub fn wrap_selected_in_container(
    project: &mut SigilProject,
    scope_path: &[String],
    selected_id: &str,
    form: ContainerForm,
) -> Result<String, String> {
    with_active_scope_mut(project, scope_path, |nodes, edges, containers| {
        if !nodes.iter().any(|n| n.id == selected_id) {
            return Err("Select a node first.".into());
        }
        let cids: Vec<String> = containers.iter().map(|c| c.id.clone()).collect();
        let cid = unique_id(&cids, "link");
        let mut members = vec![selected_id.to_string()];
        if form == ContainerForm::Pipeline {
            if let Some(next_e) = edges.iter().find(|e| e.from_node == selected_id) {
                if !members.contains(&next_e.to_node) {
                    members.push(next_e.to_node.clone());
                }
            }
        }
        let mut params = BTreeMap::new();
        if form == ContainerForm::BoundedRecurse {
            params.insert("max_steps".into(), "8".into());
        }
        containers.push(LinkContainer {
            id: cid.clone(),
            label: format!("{} {cid}", form.label()),
            form,
            members,
            rules: vec![ContainerRule::AllHaveMark { mark: "Pure".into() }, ContainerRule::Acyclic],
            params,
        });
        Ok(cid)
    })
}



#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropField {
    Label,
    ConstExpr,
    Doc,
    OutPortType,
}

#[axiom_zero(no_unsafe)]
impl PropField {
    pub fn label(self) -> &'static str {
        match self {
            Self::Label => "LBL",
            Self::ConstExpr => "VAL",
            Self::Doc => "DOC",
            Self::OutPortType => "OUT",
        }
    }
}

#[axiom_zero(no_unsafe)]
pub fn read_node_property(
    project: &SigilProject,
    scope_path: &[String],
    node_id: &str,
    field: PropField,
) -> Option<String> {
    let (nodes, _, _) = active_scope_ref(project, scope_path);
    let node = nodes.iter().find(|n| n.id == node_id)?;
    match field {
        PropField::Label => Some(node.label.clone()),
        PropField::Doc => Some(node.doc.clone()),
        PropField::ConstExpr => match &node.kind {
            NodeKind::Level0 { const_expr, .. } => Some(const_expr.clone()),
            _ => Option::default(),
        },
        PropField::OutPortType => node.outputs.first().map(|p| p.type_name.clone()),
    }
}

#[axiom_zero(no_unsafe)]
pub fn update_node_property(
    project: &mut SigilProject,
    scope_path: &[String],
    node_id: &str,
    field: PropField,
    raw_value: &str,
) -> Result<String, String> {
    let strict = project.strictness;
    let val = raw_value.trim();
    if field != PropField::Doc && val.is_empty() {
        return Err(format!("Field `{}` cannot be empty.", field.label()));
    }
    with_active_scope_mut(project, scope_path, |nodes, _, _| {
        let Some(node) = nodes.iter_mut().find(|n| n.id == node_id) else {
            return Err(format!("Node `{node_id}` not found."));
        };
        if node.locked_spec && strict == StrictnessMode::ContractLock && field != PropField::Doc {
            return Err(format!("Node `{node_id}` is [LOCKED] in ContractLock."));
        }
        match field {
            PropField::Label => {
                node.label = val.to_string();
                Ok(format!("UPDATED `{node_id}` label -> `{val}`"))
            }
            PropField::Doc => {
                node.doc = val.to_string();
                Ok(format!("UPDATED `{node_id}` doc"))
            }
            PropField::ConstExpr => match &mut node.kind {
                NodeKind::Level0 { const_expr, .. } => {
                    *const_expr = val.to_string();
                    Ok(format!("UPDATED `{node_id}` const -> `{val}`"))
                }
                _ => Err("Only Level0 nodes have ConstExpr.".into()),
            },
            PropField::OutPortType => {
                if let Some(p) = node.outputs.first_mut() {
                    p.type_name = val.to_string();
                    if let NodeKind::Level0 { value_type, .. } = &mut node.kind {
                        *value_type = val.to_string();
                    }
                    Ok(format!("UPDATED `{node_id}` out type -> `{val}`"))
                } else {
                    Err(format!("Node `{node_id}` has no output port."))
                }
            }
        }
    })
}
