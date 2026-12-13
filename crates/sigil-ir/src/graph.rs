use crate::schema::{Edge, LinkContainer, Node, SigilProject};
use crate::workspace::{LinkedProject, ProjectDepDir};
use axiom_zero::axiom_zero;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphAnalysis {
    /// Computed stratification level (0 for Level0, >= 1 for derived nodes).
    pub levels: BTreeMap<String, usize>,
    pub max_level: usize,
    /// Deterministic topological order of acyclic nodes.
    pub topo_order: Vec<String>,
    /// Node IDs trapped in internal dependency cycles (Law 6 violation).
    pub cycle_nodes: Vec<String>,
    /// Linked external projects with Bidirectional dependency (PROJECT CYCLE).
    pub project_cycles: Vec<String>,
    /// Number of transitive downstream dependents per node (blast radius size).
    pub downstream_load: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlastRadius {
    pub roots: Vec<String>,
    pub affected_nodes: Vec<String>,
    pub affected_edges: Vec<String>,
    pub affected_containers: Vec<String>,
}

#[axiom_zero(no_unsafe)]
pub fn analyze_scope(
    nodes: &[Node],
    edges: &[Edge],
    linked_projects: &[LinkedProject],
) -> GraphAnalysis {
    let mut node_set: HashSet<&str> = HashSet::with_capacity(nodes.len());
    let mut is_l0: HashMap<&str, bool> = HashMap::with_capacity(nodes.len());
    let mut in_deg: BTreeMap<&str, usize> = BTreeMap::new();
    let mut fwd: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut rev: HashMap<&str, Vec<&str>> = HashMap::new();

    for n in nodes {
        node_set.insert(n.id.as_str());
        is_l0.insert(n.id.as_str(), n.is_level0());
        in_deg.insert(n.id.as_str(), 0);
    }

    for e in edges {
        if node_set.contains(e.from_node.as_str()) && node_set.contains(e.to_node.as_str()) {
            fwd.entry(e.from_node.as_str()).or_default().push(e.to_node.as_str());
            rev.entry(e.to_node.as_str()).or_default().push(e.from_node.as_str());
            if let Some(d) = in_deg.get_mut(e.to_node.as_str()) {
                *d = d.saturating_add(1);
            }
        }
    }

    // Kahn's algorithm with deterministic BTreeSet ordering
    let mut ready: BTreeSet<&str> = BTreeSet::new();
    for (&nid, &deg) in &in_deg {
        if deg == 0 {
            ready.insert(nid);
        }
    }

    let mut topo_order: Vec<String> = Vec::with_capacity(nodes.len());
    let mut levels: BTreeMap<String, usize> = BTreeMap::new();

    while let Some(&cur) = ready.iter().next() {
        ready.remove(cur);
        topo_order.push(cur.to_string());

        let lvl = if *is_l0.get(cur).unwrap_or(&false) {
            0
        } else if let Some(deps) = rev.get(cur) {
            let mut best = 0usize;
            for &d in deps {
                let dl = *levels.get(d).unwrap_or(&0);
                best = best.max(dl.saturating_add(1));
            }
            best.max(1)
        } else {
            1
        };
        levels.insert(cur.to_string(), lvl);

        if let Some(users) = fwd.get(cur) {
            for &u in users {
                if let Some(deg) = in_deg.get_mut(u) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.insert(u);
                    }
                }
            }
        }
    }

    let mut max_level = levels.values().copied().max().unwrap_or(0);
    let mut cycle_nodes: Vec<String> = Vec::new();
    for n in nodes {
        if !levels.contains_key(&n.id) {
            cycle_nodes.push(n.id.clone());
        }
    }
    cycle_nodes.sort();
    if !cycle_nodes.is_empty() {
        max_level = max_level.saturating_add(1);
        for cid in &cycle_nodes {
            levels.insert(cid.clone(), max_level);
        }
    }

    let mut project_cycles: Vec<String> = linked_projects
        .iter()
        .filter(|lp| lp.direction == ProjectDepDir::Bidirectional)
        .map(|lp| lp.id.clone())
        .collect();
    project_cycles.sort();

    let mut downstream_load: BTreeMap<String, usize> = BTreeMap::new();
    for n in nodes {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut q = VecDeque::new();
        q.push_back(n.id.as_str());
        while let Some(cur) = q.pop_front() {
            if let Some(users) = fwd.get(cur) {
                for &u in users {
                    if seen.insert(u) {
                        q.push_back(u);
                    }
                }
            }
        }
        downstream_load.insert(n.id.clone(), seen.len());
    }

    GraphAnalysis {
        levels,
        max_level,
        topo_order,
        cycle_nodes,
        project_cycles,
        downstream_load,
    }
}

#[axiom_zero(no_unsafe)]
pub fn analyze_project(project: &SigilProject) -> GraphAnalysis {
    analyze_scope(&project.nodes, &project.edges, &project.linked_projects)
}

#[axiom_zero(no_unsafe)]
pub fn compute_blast_radius(
    nodes: &[Node],
    edges: &[Edge],
    containers: &[LinkContainer],
    root_ids: &[String],
) -> BlastRadius {
    let analysis = analyze_scope(nodes, edges, &[]);
    let mut fwd: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in edges {
        fwd.entry(e.from_node.as_str()).or_default().push(e.to_node.as_str());
    }

    let mut visited: HashSet<String> = HashSet::new();
    let mut q = VecDeque::new();
    for r in root_ids {
        if nodes.iter().any(|n| n.id == *r) && visited.insert(r.clone()) {
            q.push_back(r.clone());
        }
    }

    while let Some(cur) = q.pop_front() {
        if let Some(users) = fwd.get(cur.as_str()) {
            for &u in users {
                if visited.insert(u.to_string()) {
                    q.push_back(u.to_string());
                }
            }
        }
    }

    let mut affected_nodes: Vec<String> = visited.iter().cloned().collect();
    affected_nodes.sort_by(|a, b| {
        let la = *analysis.levels.get(a).unwrap_or(&0);
        let lb = *analysis.levels.get(b).unwrap_or(&0);
        la.cmp(&lb).then_with(|| a.cmp(b))
    });

    let mut affected_edges: Vec<String> = edges
        .iter()
        .filter(|e| visited.contains(&e.from_node) || visited.contains(&e.to_node))
        .map(|e| e.id.clone())
        .collect();
    affected_edges.sort();

    let mut affected_containers: Vec<String> = containers
        .iter()
        .filter(|c| c.members.iter().any(|m| visited.contains(m)))
        .map(|c| c.id.clone())
        .collect();
    affected_containers.sort();

    BlastRadius {
        roots: root_ids.to_vec(),
        affected_nodes,
        affected_edges,
        affected_containers,
    }
}
