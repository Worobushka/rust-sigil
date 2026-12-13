use crate::schema::SigilProject;
use crate::verify::fnv1a_hex;
use crate::schema::{Node, NodeKind, TestStatus};
use crate::workzone::{LedgerEntry, PinBoard};
use std::collections::BTreeMap;
use std::io::Write as _;
use axiom_zero::axiom_zero;
use std::path::{Path, PathBuf};

#[axiom_zero(no_unsafe)]
pub fn resolve_project_manifest(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.join("project.sigil.json")
    } else {
        path.to_path_buf()
    }
}

#[axiom_zero(no_unsafe)]
pub fn load_project(path: &Path) -> Result<SigilProject, String> {
    let manifest = resolve_project_manifest(path);
    let raw = std::fs::read_to_string(&manifest)
        .map_err(|e| format!("Failed to read {}: {e}", manifest.display()))?;
    let clean = raw.trim_start_matches('\u{FEFF}');
    serde_json::from_str(clean)
        .map_err(|e| format!("Failed to parse {}: {e}", manifest.display()))
}

#[axiom_zero(no_unsafe)]
pub fn save_project(project: &SigilProject, path: &Path) -> Result<PathBuf, String> {
    let manifest = resolve_project_manifest(path);
    if let Some(parent) = manifest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create dir {}: {e}", parent.display()))?;
        }
    }
    let mut canonical = project.clone();
    canonical.canonicalize();
    let json = serde_json::to_string_pretty(&canonical)
        .map_err(|e| format!("Serialize project failed: {e}"))?;
    std::fs::write(&manifest, json)
        .map_err(|e| format!("Failed to write {}: {e}", manifest.display()))?;
    Ok(manifest)
}

#[axiom_zero(no_unsafe)]
pub fn load_pins(project_dir: &Path) -> Result<PinBoard, String> {
    let p = project_dir.join(".sigil").join("pins.json");
    if !p.exists() {
        return Ok(PinBoard::default());
    }
    let raw = std::fs::read_to_string(&p)
        .map_err(|e| format!("Failed to read {}: {e}", p.display()))?;
    let clean = raw.trim_start_matches('\u{FEFF}');
    serde_json::from_str(clean).map_err(|e| format!("Failed to parse pins.json: {e}"))
}

#[axiom_zero(no_unsafe)]
pub fn save_pins(project_dir: &Path, board: &PinBoard) -> Result<PathBuf, String> {
    let dir = project_dir.join(".sigil");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create {}: {e}", dir.display()))?;
    let p = dir.join("pins.json");
    let json = serde_json::to_string_pretty(board)
        .map_err(|e| format!("Serialize pins failed: {e}"))?;
    std::fs::write(&p, json).map_err(|e| format!("Failed to write {}: {e}", p.display()))?;
    Ok(p)
}

#[axiom_zero(no_unsafe)]
pub fn compute_file_hash(path: &Path) -> Result<String, String> {
    let txt = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed to read {} for hashing: {e}", path.display()))?;
    Ok(fnv1a_hex(&txt))
}

#[axiom_zero(no_unsafe)]
pub fn load_ledger(project_dir: &Path) -> Result<Vec<LedgerEntry>, String> {
    let p = project_dir.join(".sigil").join("ledger.jsonl");
    if !p.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&p)
        .map_err(|e| format!("Failed to read {}: {e}", p.display()))?;
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim().trim_start_matches('\u{FEFF}');
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<LedgerEntry>(trimmed) {
            out.push(entry);
        }
    }
    Ok(out)
}

#[axiom_zero(no_unsafe)]
pub fn append_ledger_entry(project_dir: &Path, entry: &LedgerEntry) -> Result<PathBuf, String> {
    let dir = project_dir.join(".sigil");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create {}: {e}", dir.display()))?;
    let p = dir.join("ledger.jsonl");
    let line = serde_json::to_string(entry)
        .map_err(|e| format!("Serialize ledger entry failed: {e}"))?;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&p)
        .map_err(|e| format!("Open {} failed: {e}", p.display()))?;
    writeln!(f, "{line}").map_err(|e| format!("Write {} failed: {e}", p.display()))?;
    Ok(p)
}

#[axiom_zero(no_unsafe)]
pub fn load_probes(project_dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let p = project_dir.join(".sigil").join("probes.json");
    if !p.exists() {
        return Ok(BTreeMap::new());
    }
    let raw = std::fs::read_to_string(&p)
        .map_err(|e| format!("Failed to read {}: {e}", p.display()))?;
    serde_json::from_str(raw.trim_start_matches('\u{FEFF}'))
        .map_err(|e| format!("Failed to parse probes.json: {e}"))
}

#[axiom_zero(no_unsafe)]
pub fn save_probes(project_dir: &Path, probes: &BTreeMap<String, String>) -> Result<PathBuf, String> {
    let dir = project_dir.join(".sigil");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create {}: {e}", dir.display()))?;
    let p = dir.join("probes.json");
    let json = serde_json::to_string_pretty(probes)
        .map_err(|e| format!("Serialize probes failed: {e}"))?;
    std::fs::write(&p, json).map_err(|e| format!("Failed to write {}: {e}", p.display()))?;
    Ok(p)
}

#[axiom_zero(no_unsafe)]
fn collect_quality_rec(nodes: &[Node], tests_ok: &mut usize, proved_ok: &mut usize) {
    for n in nodes {
        let pass_t = n.tests.iter().filter(|t| t.status == TestStatus::Pass).count();
        *tests_ok = tests_ok.saturating_add(pass_t);
        if !n.lean_refs.is_empty() && n.lean_refs.iter().all(|l| !l.has_sorry) {
            *proved_ok = proved_ok.saturating_add(1);
        }
        if let NodeKind::Composite { inner_nodes, .. } = &n.kind {
            collect_quality_rec(inner_nodes, tests_ok, proved_ok);
        }
    }
}

/// Counts `(passing_tests, proved_nodes_without_sorry)` for Anti-Regression Ratchet.
#[axiom_zero(no_unsafe)]
pub fn count_project_quality(project: &SigilProject) -> (usize, usize) {
    let mut t = 0usize;
    let mut p = 0usize;
    collect_quality_rec(&project.nodes, &mut t, &mut p);
    (t, p)
}

#[axiom_zero(no_unsafe)]
fn collect_stale_docs_rec(nodes: &[Node], project_dir: &Path, out: &mut Vec<String>) {
    for n in nodes {
        match &n.kind {
            NodeKind::Atom { atom_file, .. } | NodeKind::TypeAdapter { atom_file, .. } => {
                if n.body_hash.len() == 16 {
                    let full = project_dir.join(atom_file);
                    if let Ok(txt) = std::fs::read_to_string(&full) {
                        let cur = fnv1a_hex(txt.trim_start_matches('\u{FEFF}'));
                        if cur != n.body_hash {
                            out.push(n.id.clone());
                        }
                    }
                }
            }
            NodeKind::Composite { inner_nodes, .. } => {
                collect_stale_docs_rec(inner_nodes, project_dir, out);
            }
            NodeKind::Level0 { .. } => {}
        }
    }
}

/// Returns node IDs whose `atoms/*.rs` body diverged from recorded 16-hex `body_hash`.
#[axiom_zero(no_unsafe)]
pub fn compute_stale_doc_nodes(project: &SigilProject, project_dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    collect_stale_docs_rec(&project.nodes, project_dir, &mut out);
    out.sort();
    out
}