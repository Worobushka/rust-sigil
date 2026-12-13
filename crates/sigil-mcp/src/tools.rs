use axiom_zero::axiom_zero;
use serde::Serialize;
use serde_json::{Value, json};
use sigil_codegen::{CompileReport, Tier2Report, compile_project, run_tier2_stream_verify};
use sigil_ir::{
    AgentPin, CircuitBreaker, LedgerEntry, Node, NodeKind, PinBoard, PinStatus, SigilProject,
    WorkZone, analyze_project, append_ledger_entry, check_anti_regression_ratchet,
    compute_blast_radius, compute_stale_doc_nodes, count_project_quality, detect_oscillation,
    fnv1a_hex, load_ledger, load_pins, load_probes, load_project, save_pins, save_project,
    verify_blast_radius_tier0, verify_project_tier0,
};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[axiom_zero(no_unsafe)]
fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[axiom_zero(no_unsafe)]
pub fn load_breaker(project_dir: &Path) -> Result<CircuitBreaker, String> {
    let p = project_dir.join(".sigil").join("breaker.json");
    if !p.exists() {
        return Ok(CircuitBreaker::default());
    }
    let raw = std::fs::read_to_string(&p)
        .map_err(|e| format!("Failed to read {}: {e}", p.display()))?;
    serde_json::from_str(raw.trim_start_matches('\u{FEFF}'))
        .map_err(|e| format!("Failed to parse breaker.json: {e}"))
}

#[axiom_zero(no_unsafe)]
pub fn save_breaker(project_dir: &Path, cb: &CircuitBreaker) -> Result<PathBuf, String> {
    let dir = project_dir.join(".sigil");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create {}: {e}", dir.display()))?;
    let p = dir.join("breaker.json");
    let json = serde_json::to_string_pretty(cb)
        .map_err(|e| format!("Serialize breaker failed: {e}"))?;
    std::fs::write(&p, json).map_err(|e| format!("Failed to write {}: {e}", p.display()))?;
    Ok(p)
}

#[axiom_zero(no_unsafe)]
fn find_node_recursive<'a>(nodes: &'a [Node], id: &str) -> Option<&'a Node> {
    for n in nodes {
        if n.id == id {
            return Some(n);
        }
        if let NodeKind::Composite { inner_nodes, .. } = &n.kind {
            if let Some(found) = find_node_recursive(inner_nodes, id) {
                return Some(found);
            }
        }
    }
    Option::default()
}

#[axiom_zero(no_unsafe)]
fn update_node_body_hash_recursive(nodes: &mut [Node], id: &str, new_hash: &str) -> bool {
    for n in nodes.iter_mut() {
        if n.id == id {
            n.body_hash = new_hash.to_string();
            return true;
        }
        if let NodeKind::Composite { inner_nodes, .. } = &mut n.kind {
            if update_node_body_hash_recursive(inner_nodes, id, new_hash) {
                return true;
            }
        }
    }
    false
}

#[axiom_zero(no_unsafe)]
fn collect_verifiers_recursive(nodes: &[Node], out: &mut Vec<String>) {
    for n in nodes {
        if n.is_verifier() {
            out.push(n.id.clone());
        }
        if let NodeKind::Composite { inner_nodes, .. } = &n.kind {
            collect_verifiers_recursive(inner_nodes, out);
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkZoneNodeSlice {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub level: usize,
    pub marks: Vec<String>,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub doc: String,
    pub locked_spec: bool,
    pub atom_file: Option<String>,
    pub fn_name: Option<String>,
    pub current_code: Option<String>,
    pub live_probe: Option<String>,
    pub direct_deps: Vec<String>,
    pub direct_users: Vec<String>,
    pub blast_radius_nodes: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkZoneSliceReport {
    pub project_id: String,
    pub project_name: String,
    pub strictness: String,
    pub work_zone: WorkZone,
    pub verifier_readonly_nodes: Vec<String>,
    pub circuit_breaker: CircuitBreaker,
    pub open_pins: Vec<AgentPin>,
    pub stale_doc_nodes: Vec<String>,
    pub target_slice: Option<WorkZoneNodeSlice>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AtomPatchResult {
    pub accepted: bool,
    pub rolled_back: bool,
    pub node_id: String,
    pub pin_resolved: Option<String>,
    pub reason: String,
    pub error_hash: Option<String>,
    pub circuit_breaker: CircuitBreaker,
    pub compile_report: Option<CompileReport>,
}

#[axiom_zero(no_unsafe)]
pub fn get_pins_json(project_dir: &Path, only_open: bool) -> Result<Value, String> {
    let board: PinBoard = load_pins(project_dir)?;
    let pins: Vec<AgentPin> = if only_open {
        board.pins.into_iter().filter(|p| p.status == PinStatus::Open).collect()
    } else {
        board.pins
    };
    let breaker = load_breaker(project_dir)?;
    Ok(json!({
        "projectDir": project_dir.display().to_string(),
        "count": pins.len(),
        "circuitBreakerTripped": breaker.tripped,
        "pins": pins,
    }))
}

#[axiom_zero(no_unsafe)]
pub fn resolve_pin_json(project_dir: &Path, pin_id: &str, status: PinStatus) -> Result<Value, String> {
    let mut board = load_pins(project_dir)?;
    let Some(pin) = board.pins.iter_mut().find(|p| p.id == pin_id) else {
        return Err(format!("Pin `{pin_id}` not found in .sigil/pins.json"));
    };
    pin.status = status;
    let updated = pin.clone();
    save_pins(project_dir, &board)?;
    Ok(json!({ "updated": true, "pin": updated }))
}

#[axiom_zero(no_unsafe)]
pub fn get_ledger_json(project_dir: &Path, limit: usize) -> Result<Value, String> {
    let project = load_project(project_dir)?;
    let entries = load_ledger(project_dir)?;
    let stale_docs = compute_stale_doc_nodes(&project, project_dir);
    let (passing_tests, proved_nodes) = count_project_quality(&project);
    let total = entries.len();
    let cap = limit.clamp(1, 200);
    let tail: Vec<LedgerEntry> = entries
        .into_iter()
        .rev()
        .take(cap)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    Ok(json!({
        "projectId": project.id,
        "totalEntries": total,
        "passingTests": passing_tests,
        "provedNodes": proved_nodes,
        "staleDocNodes": stale_docs,
        "entries": tail,
    }))
}

#[axiom_zero(no_unsafe)]
pub fn verify_tier2_json(project_dir: &Path, ticks: usize) -> Result<Value, String> {
    let mut project = load_project(project_dir)?;
    let (prev_tests, prev_proved) = count_project_quality(&project);
    let rep: Tier2Report = run_tier2_stream_verify(&mut project, project_dir, ticks)?;
    let (next_tests, next_proved) = count_project_quality(&project);
    let ratchet = check_anti_regression_ratchet(prev_tests, next_tests, prev_proved, next_proved);
    let _ = save_project(&project, project_dir);

    let ledger = load_ledger(project_dir).unwrap_or_default();
    let entry = LedgerEntry {
        seq: (ledger.len() as u64).saturating_add(1),
        timestamp_epoch: now_epoch(),
        actor: "tier2-runner".into(),
        action: "verify_tier2".into(),
        node_id: "__project__".into(),
        pin_id: Option::default(),
        prev_body_hash: rep.deterministic_hash.clone(),
        new_body_hash: rep.deterministic_hash.clone(),
        prev_level: 0,
        new_level: 0,
        ast_delta: 0,
        passed: rep.passed && ratchet.is_ok(),
        reason: match &ratchet {
            Ok(()) => format!(
                "Tier-2 {} ticks | det={} fuzz={} shadow={} avg={:.1}us",
                rep.ticks, rep.deterministic_passed, rep.total_fuzz_passed, rep.shadow_diff_passed, rep.avg_step_us
            ),
            Err(e) => e.clone(),
        },
        error_hash: Option::default(),
        passed_tests_count: next_tests,
        proved_nodes_count: next_proved,
    };
    let _ = append_ledger_entry(project_dir, &entry);

    Ok(json!({
        "report": rep,
        "antiRegressionOk": ratchet.is_ok(),
        "antiRegressionNote": ratchet.err(),
        "passingTests": next_tests,
        "provedNodes": next_proved,
    }))
}

#[axiom_zero(no_unsafe)]
pub fn build_workzone_slice(project_dir: &Path, target_node: Option<&str>) -> Result<WorkZoneSliceReport, String> {
    let project: SigilProject = load_project(project_dir)?;
    let board = load_pins(project_dir)?;
    let breaker = load_breaker(project_dir)?;
    let probes = load_probes(project_dir).unwrap_or_default();
    let stale_doc_nodes = compute_stale_doc_nodes(&project, project_dir);
    let analysis = analyze_project(&project);

    let mut verifier_readonly_nodes = Vec::new();
    collect_verifiers_recursive(&project.nodes, &mut verifier_readonly_nodes);
    verifier_readonly_nodes.sort();

    let open_pins: Vec<AgentPin> = board
        .pins
        .into_iter()
        .filter(|p| p.status == PinStatus::Open)
        .collect();

    let resolved_target = target_node
        .map(|s| s.to_string())
        .or_else(|| open_pins.first().and_then(|p| p.target_node.clone()))
        .or_else(|| project.work_zone.writable_nodes.first().cloned());

    let target_slice = resolved_target.and_then(|tid| {
        let node = find_node_recursive(&project.nodes, &tid)?;
        let (atom_file, fn_name) = match &node.kind {
            NodeKind::Atom { atom_file, fn_name } | NodeKind::TypeAdapter { atom_file, fn_name, .. } => {
                (Some(atom_file.clone()), Some(fn_name.clone()))
            }
            _ => (Option::default(), Option::default()),
        };
        let current_code = atom_file
            .as_ref()
            .and_then(|rel| std::fs::read_to_string(project_dir.join(rel)).ok())
            .map(|s| s.trim_start_matches('\u{FEFF}').to_string());

        let direct_deps = project.edges.iter().filter(|e| e.to_node == node.id).map(|e| e.from_node.clone()).collect();
        let direct_users = project.edges.iter().filter(|e| e.from_node == node.id).map(|e| e.to_node.clone()).collect();
        let br = compute_blast_radius(&project.nodes, &project.edges, &project.containers, std::slice::from_ref(&node.id));

        let fmt_port = |p: &sigil_ir::Port| -> String {
            let ms = p.marks.iter().map(|m| m.tag()).collect::<Vec<_>>().join(" ");
            if ms.is_empty() { format!("{}: {}", p.name, p.type_name) } else { format!("{}: {} [{}]", p.name, p.type_name, ms) }
        };

        Some(WorkZoneNodeSlice {
            id: node.id.clone(),
            label: node.label.clone(),
            kind: node.kind_tag().to_string(),
            level: *analysis.levels.get(&node.id).unwrap_or(&0),
            marks: node.marks.iter().map(|m| m.tag()).collect(),
            inputs: node.inputs.iter().map(fmt_port).collect(),
            outputs: node.outputs.iter().map(fmt_port).collect(),
            doc: node.doc.clone(),
            locked_spec: node.locked_spec,
            atom_file,
            fn_name,
            current_code,
            live_probe: probes.get(&node.id).cloned(),
            direct_deps,
            direct_users,
            blast_radius_nodes: br.affected_nodes,
        })
    });

    Ok(WorkZoneSliceReport {
        project_id: project.id,
        project_name: project.name,
        strictness: project.strictness.label().to_string(),
        work_zone: project.work_zone,
        verifier_readonly_nodes,
        circuit_breaker: breaker,
        open_pins,
        stale_doc_nodes,
        target_slice,
    })
}

#[axiom_zero(no_unsafe)]
pub fn apply_atom_patch(
    project_dir: &Path,
    node_id: &str,
    new_code: &str,
    pin_id: Option<&str>,
) -> Result<AtomPatchResult, String> {
    let mut breaker = load_breaker(project_dir)?;
    if breaker.tripped {
        return Ok(AtomPatchResult {
            accepted: false,
            rolled_back: false,
            node_id: node_id.to_string(),
            pin_resolved: Option::default(),
            reason: format!(
                "CIRCUIT BREAKER TRIPPED (human intervention required): {}",
                breaker.tripped_reason.clone().unwrap_or_else(|| "Repeated failures".into())
            ),
            error_hash: Option::default(),
            circuit_breaker: breaker,
            compile_report: Option::default(),
        });
    }

    let mut project = load_project(project_dir)?;
    let prev_analysis = analyze_project(&project);
    let prev_level = *prev_analysis.levels.get(node_id).unwrap_or(&0);
    let (prev_tests, prev_proved) = count_project_quality(&project);

    let Some(node) = find_node_recursive(&project.nodes, node_id) else {
        return Err(format!("Node `{node_id}` not found in project."));
    };
    let prev_body_hash = node.body_hash.clone();

    if let Err(denied) = project.work_zone.is_writable(&node.id, node.is_verifier(), node.locked_spec) {
        return Ok(AtomPatchResult {
            accepted: false,
            rolled_back: false,
            node_id: node_id.to_string(),
            pin_resolved: Option::default(),
            reason: format!("WORKZONE DENIED: {denied}"),
            error_hash: Option::default(),
            circuit_breaker: breaker,
            compile_report: Option::default(),
        });
    }

    let atom_file = match &node.kind {
        NodeKind::Atom { atom_file, .. } | NodeKind::TypeAdapter { atom_file, .. } => atom_file.clone(),
        _ => {
            return Ok(AtomPatchResult {
                accepted: false,
                rolled_back: false,
                node_id: node_id.to_string(),
                pin_resolved: Option::default(),
                reason: format!("Node `{node_id}` is `{}` — only Atom/TypeAdapter leaf bodies may be patched.", node.kind_tag()),
                error_hash: Option::default(),
                circuit_breaker: breaker,
                compile_report: Option::default(),
            });
        }
    };

    let clean_code = new_code.trim_start_matches('\u{FEFF}');
    let candidate_hash = fnv1a_hex(clean_code);
    let ledger = load_ledger(project_dir).unwrap_or_default();

    // Oscillation detector: block A -> B -> A looping patches
    if detect_oscillation(&ledger, node_id, &candidate_hash) {
        let reason = format!(
            "OSCILLATION DETECTED: candidate body hash `{candidate_hash}` repeats a recently attempted state for `{node_id}`."
        );
        let entry = LedgerEntry {
            seq: (ledger.len() as u64).saturating_add(1),
            timestamp_epoch: now_epoch(),
            actor: "ai-agent".into(),
            action: "apply_atom_patch".into(),
            node_id: node_id.to_string(),
            pin_id: pin_id.map(|s| s.to_string()),
            prev_body_hash,
            new_body_hash: candidate_hash,
            prev_level,
            new_level: prev_level,
            ast_delta: 0,
            passed: false,
            reason: reason.clone(),
            error_hash: Some(fnv1a_hex("oscillation")),
            passed_tests_count: prev_tests,
            proved_nodes_count: prev_proved,
        };
        let _ = append_ledger_entry(project_dir, &entry);
        return Ok(AtomPatchResult {
            accepted: false,
            rolled_back: false,
            node_id: node_id.to_string(),
            pin_resolved: Option::default(),
            reason,
            error_hash: Some(fnv1a_hex("oscillation")),
            circuit_breaker: breaker,
            compile_report: Option::default(),
        });
    }

    let target_path = project_dir.join(&atom_file);
    let prev_content = std::fs::read_to_string(&target_path).ok();
    let prev_lines = prev_content.as_deref().map(|s| s.lines().count() as i64).unwrap_or(0);
    let new_lines = clean_code.lines().count() as i64;
    let ast_delta = new_lines.saturating_sub(prev_lines);

    if let Some(parent) = target_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
    }

    std::fs::write(&target_path, clean_code)
        .map_err(|e| format!("Failed to write {}: {e}", target_path.display()))?;

    let comp = compile_project(&project, project_dir, true)?;
    let (next_tests, next_proved) = count_project_quality(&project);
    let ratchet_res = check_anti_regression_ratchet(prev_tests, next_tests, prev_proved, next_proved);

    if comp.success && ratchet_res.is_ok() {
        let _ = update_node_body_hash_recursive(&mut project.nodes, node_id, &candidate_hash);
        let _ = save_project(&project, project_dir);

        breaker.record_success();
        let _ = save_breaker(project_dir, &breaker);

        let mut resolved_pin = Option::default();
        if let Some(pid) = pin_id {
            if let Ok(mut board) = load_pins(project_dir) {
                if let Some(p) = board.pins.iter_mut().find(|p| p.id == pid) {
                    p.status = PinStatus::Resolved;
                    let _ = save_pins(project_dir, &board);
                    resolved_pin = Some(pid.to_string());
                }
            }
        }

        let new_level = *analyze_project(&project).levels.get(node_id).unwrap_or(&prev_level);
        let entry = LedgerEntry {
            seq: (ledger.len() as u64).saturating_add(1),
            timestamp_epoch: now_epoch(),
            actor: "ai-agent".into(),
            action: "apply_atom_patch".into(),
            node_id: node_id.to_string(),
            pin_id: pin_id.map(|s| s.to_string()),
            prev_body_hash,
            new_body_hash: candidate_hash,
            prev_level,
            new_level,
            ast_delta,
            passed: true,
            reason: "ACCEPTED: Tier-0 & Tier-1 rustc passed cleanly.".into(),
            error_hash: Option::default(),
            passed_tests_count: next_tests,
            proved_nodes_count: next_proved,
        };
        let _ = append_ledger_entry(project_dir, &entry);

        return Ok(AtomPatchResult {
            accepted: true,
            rolled_back: false,
            node_id: node_id.to_string(),
            pin_resolved: resolved_pin,
            reason: "ACCEPTED: Tier-0 & Tier-1 rustc passed cleanly.".into(),
            error_hash: Option::default(),
            circuit_breaker: breaker,
            compile_report: Some(comp),
        });
    }

    if let Some(old) = prev_content {
        let _ = std::fs::write(&target_path, old);
    } else {
        let _ = std::fs::remove_file(&target_path);
    }

    let (err_hash, summary) = if let Err(re) = ratchet_res {
        (fnv1a_hex("ratchet_err"), re)
    } else if !comp.tier0.passed {
        comp.tier0
            .diagnostics
            .first()
            .map(|d| (d.error_hash.clone(), d.message.clone()))
            .unwrap_or_else(|| (fnv1a_hex("tier0_err"), "Tier-0 gate failed".into()))
    } else if let Some(t1) = &comp.tier1 {
        let msg = t1.diagnostics.iter().filter(|d| d.level == "error").take(3).map(|d| d.message.clone()).collect::<Vec<_>>().join(" | ");
        (t1.combined_error_hash.clone(), if msg.is_empty() { "Tier-1 cargo check failed".into() } else { msg })
    } else {
        (fnv1a_hex("compile_err"), "Compilation failed".into())
    };

    let tripped_now = breaker.record_failure(&err_hash, &summary);
    let _ = save_breaker(project_dir, &breaker);

    if tripped_now {
        if let Some(pid) = pin_id {
            if let Ok(mut board) = load_pins(project_dir) {
                if let Some(p) = board.pins.iter_mut().find(|p| p.id == pid) {
                    p.status = PinStatus::BlockedByBreaker;
                    let _ = save_pins(project_dir, &board);
                }
            }
        }
    }

    let entry = LedgerEntry {
        seq: (ledger.len() as u64).saturating_add(1),
        timestamp_epoch: now_epoch(),
        actor: "ai-agent".into(),
        action: "apply_atom_patch".into(),
        node_id: node_id.to_string(),
        pin_id: pin_id.map(|s| s.to_string()),
        prev_body_hash,
        new_body_hash: candidate_hash,
        prev_level,
        new_level: prev_level,
        ast_delta,
        passed: false,
        reason: summary.clone(),
        error_hash: Some(err_hash.clone()),
        passed_tests_count: prev_tests,
        proved_nodes_count: prev_proved,
    };
    let _ = append_ledger_entry(project_dir, &entry);

    Ok(AtomPatchResult {
        accepted: false,
        rolled_back: true,
        node_id: node_id.to_string(),
        pin_resolved: Option::default(),
        reason: if tripped_now {
            format!("REJECTED & ROLLED BACK (CIRCUIT BREAKER TRIPPED): {summary}")
        } else {
            format!("REJECTED & ROLLED BACK: {summary}")
        },
        error_hash: Some(err_hash),
        circuit_breaker: breaker,
        compile_report: Some(comp),
    })
}

#[axiom_zero(no_unsafe)]
pub fn verify_tier0_json(project_dir: &Path, changed_nodes: &[String]) -> Result<Value, String> {
    let project = load_project(project_dir)?;
    let rep = if changed_nodes.is_empty() {
        verify_project_tier0(&project)
    } else {
        verify_blast_radius_tier0(&project, changed_nodes)
    };
    serde_json::to_value(rep).map_err(|e| format!("Serialize Tier-0 report failed: {e}"))
}

#[axiom_zero(no_unsafe)]
pub fn emit_lean_contracts_json(project_dir: &Path, auto_bind_refs: bool) -> Result<Value, String> {
    let mut project = load_project(project_dir)?;
    let rep = sigil_codegen::emit_lean_contracts(&mut project, project_dir, auto_bind_refs)?;
    if auto_bind_refs {
        let _ = save_project(&project, project_dir);
    }
    let bridge = sigil_ir::build_lean_bridge_manifest(&project);
    Ok(json!({
        "leanEmit": rep,
        "bridgeManifest": bridge,
    }))
}

#[axiom_zero(no_unsafe)]
pub fn run_plugins_json(
    project_dir: &Path,
    hook: &str,
    kind: Option<sigil_ir::PluginKind>,
) -> Result<Value, String> {
    let project = load_project(project_dir)?;
    let req = sigil_ir::PluginRequest {
        protocol_version: sigil_ir::PLUGIN_PROTOCOL_VERSION.to_string(),
        hook: hook.to_string(),
        project_id: project.id.clone(),
        project_dir: project_dir.display().to_string(),
        payload: json!({
            "nodeCount": project.nodes.len(),
            "edgeCount": project.edges.len(),
        }),
    };
    let outcomes = sigil_ir::run_project_plugins(project_dir, kind, &req)?;
    let items: Vec<Value> = outcomes
        .into_iter()
        .map(|(id, res)| match res {
            Ok(resp) => json!({ "pluginId": id, "ok": resp.ok, "response": resp }),
            Err(err) => json!({ "pluginId": id, "ok": false, "error": err }),
        })
        .collect();
    Ok(json!({
        "hook": hook,
        "count": items.len(),
        "results": items,
    }))
}