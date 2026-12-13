use crate::render::sigil_inspect::compute_sigil_twins;
use crate::rust_parser::parse_rust_path;
use crate::studio_helpers::{load_lean_links_sidecar, save_lean_links_sidecar, smart_auto_link_lean};
use axiom_zero::{axiom_zero, total_div_f64, total_get_copy};
use serde_json::{Value, json};
use sigil_ir::{
    EndpointRole, LeanProofRef, SigilProject, analyze_project, compute_blast_radius, load_project,
    save_project,
};
use sigil_viewer::agent::build_integrity_report_scoped;
use sigil_viewer::backend::HeadlessCliRequest;
use sigil_viewer::bridge::collect_lean_files_filtered;
use sigil_viewer::layout::atlas::{AtlasLayout, AtlasStyle, build_atlas};
use sigil_viewer::lean_parser::parse_lean_paths;
use sigil_viewer::model::GraphIndex;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[axiom_zero(no_unsafe)]
pub fn rust_studio_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "sigil_rust_audit",
            "description": "Zero-config architectural audit of any standard Rust crate/workspace (Cargo.toml / src/*.rs) plus attached .lean proofs and `.sigil/lean_links.json`. Returns summary, top bottlenecks by blast radius, #Unsafe boundaries, structural twins, and optional ~300-token focusSlice for one Rust function/node.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "focus": { "type": "string", "description": "Optional node id or function name for focused slice" },
                    "auto_link": { "type": "boolean", "description": "Include heuristic token-based Rust<->Lean links in preview (default: false)" },
                    "lean_source": { "type": "string", "description": "Optional .lean file or directory to attach (useful when Lean files live outside Cargo crate)" }
                },
                "required": ["project_dir"]
            }
        }),
        json!({
            "name": "sigil_link_proof",
            "description": "Binds or unbinds a Lean 4 theorem/declaration to a Rust function/node in `.sigil/lean_links.json` (zero edits to .rs or .lean files!).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "node_id": { "type": "string" },
                    "lean_decl": { "type": "string" },
                    "unlink": { "type": "boolean" }
                },
                "required": ["project_dir", "node_id", "lean_decl"]
            }
        }),
        json!({
            "name": "sigil_coverage_report",
            "description": "Computes formal proof coverage of Rust functions against Lean 4 proofs (from `.sigil/lean_links.json`, `project.sigil.json`, or zero-config heuristic auto-linking when no explicit links exist yet), listing uncovered functions ranked by blastRadius and any links backed by `sorry`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "include_internal": { "type": "boolean", "description": "Include internal private functions in coverage denominator (default: true)" },
                    "auto_link": { "type": "boolean", "description": "Force or disable heuristic auto-linking (defaults to true when no explicit links exist)" },
                    "lean_source": { "type": "string", "description": "Optional .lean file or directory to evaluate proof links against" }
                },
                "required": ["project_dir"]
            }
        }),
        json!({
            "name": "sigil_xref",
            "description": "Cross-references a Lean theorem/tag or Rust function across Rust (.rs), Python (.py), and Markdown (.md) files AND checks numeric constants / `.clamp(a, b)` bounds between linked Rust functions and Lean 4 theorem statements.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "query": { "type": "string", "description": "Theorem name, step tag (e.g. step142), or Rust function name" },
                    "lean_source": { "type": "string", "description": "Optional .lean file or directory to attach for constant comparison" }
                },
                "required": ["project_dir", "query"]
            }
        }),
    ]
}

#[axiom_zero(no_unsafe)]
fn load_lean_world_from_path(lean_path: &Path) -> Option<(GraphIndex, AtlasLayout, usize)> {
    if !lean_path.exists() {
        return Option::default();
    }
    let mut lean_files = Vec::new();
    collect_lean_files_filtered(lean_path, &mut lean_files);
    lean_files.sort();
    let non_ext: Vec<PathBuf> = lean_files
        .iter()
        .filter(|p| !p.to_string_lossy().contains("\\external\\") && !p.to_string_lossy().contains("/external/"))
        .cloned()
        .collect();
    if !non_ext.is_empty() {
        lean_files = non_ext;
    }
    if lean_files.len() > 160 {
        lean_files.truncate(160);
    }
    if lean_files.is_empty() {
        return Option::default();
    }
    let count = lean_files.len();
    let (lg, _, _) = parse_lean_paths(&lean_files).ok()?;
    let idx = GraphIndex::new(lg);
    let atlas = build_atlas(&idx, false, true, AtlasStyle::GrandCircle, false);
    Some((idx, atlas, count))
}

#[axiom_zero(no_unsafe)]
fn load_lean_world_in_dir(dir: &Path) -> Option<(GraphIndex, AtlasLayout, usize)> {
    if !dir.is_dir() {
        return Option::default();
    }
    load_lean_world_from_path(dir)
}

#[axiom_zero(no_unsafe)]
fn load_any_project(dir: &Path) -> Result<(SigilProject, bool, HashMap<String, (PathBuf, usize)>), String> {
    let is_manifest = dir.join("project.sigil.json").is_file()
        || dir.file_name().and_then(|s| s.to_str()) == Some("project.sigil.json");
    if is_manifest {
        let mut proj = load_project(dir)?;
        let pdir = if dir.is_dir() { dir } else { dir.parent().unwrap_or(dir) };
        let _ = load_lean_links_sidecar(pdir, &mut proj);
        Ok((proj, true, HashMap::new()))
    } else {
        let parsed = parse_rust_path(dir)?;
        let mut proj = parsed.project;
        let _ = load_lean_links_sidecar(&parsed.root_dir, &mut proj);
        Ok((proj, false, parsed.source_locs))
    }
}

#[axiom_zero(no_unsafe)]
fn resolve_node_id<'a>(project: &'a SigilProject, query: &str) -> Option<&'a str> {
    if let Some(n) = project.node(query) { return Some(n.id.as_str()); }
    let ql = query.to_lowercase();
    project
        .nodes
        .iter()
        .find(|n| n.id.to_lowercase() == ql || n.label.to_lowercase() == ql)
        .or_else(|| project.nodes.iter().find(|n| n.id.to_lowercase().contains(&ql) || n.label.to_lowercase().contains(&ql)))
        .map(|n| n.id.as_str())
}

#[axiom_zero(no_unsafe)]
fn refresh_lean_ref_statuses(project: &mut SigilProject, lean_idx: &GraphIndex, lean_atlas: &AtlasLayout) {
    for node in &mut project.nodes {
        for lr in &mut node.lean_refs {
            let short = lr.decl_name.rsplit('.').next().unwrap_or(&lr.decl_name);
            let found = lean_atlas
                .nodes
                .iter()
                .find(|an| an.name == lr.decl_name || an.name.ends_with(&format!(".{short}")) || an.label == short);
            if let Some(an) = found {
                lr.lean_layer = an.layer;
                if let Some(ln) = lean_idx.get(&an.name) {
                    lr.has_sorry = ln.has_sorry;
                    lr.is_constructive = ln.is_constructive;
                    if lr.module_hint.is_empty() { lr.module_hint = ln.decl_module.clone(); }
                }
            }
        }
    }
}

#[axiom_zero(no_unsafe)]
fn collect_repo_xref_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if out.len() >= 400 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if out.len() >= 400 {
            return;
        }
        if p.is_file() {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if matches!(ext.as_str(), "rs" | "py" | "md") {
                out.push(p);
            }
        } else if p.is_dir() && depth > 0 {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !name.starts_with('.') && !matches!(name, "target" | "build" | "generated" | "node_modules") {
                collect_repo_xref_files(&p, depth.saturating_sub(1), out);
            }
        }
    }
}

#[axiom_zero(no_unsafe)]
fn extract_numeric_tokens(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = total_get_copy(&chars, i, '\0');
        let prev = if i > 0 { total_get_copy(&chars, i.saturating_sub(1), '\0') } else { ' ' };
        if ch.is_ascii_digit() && !prev.is_alphanumeric() && prev != '_' {
            let start = i;
            let mut has_dot = false;
            while i < chars.len() {
                let ci = total_get_copy(&chars, i, '\0');
                if ci.is_ascii_digit() || ci == '_' {
                    i = i.saturating_add(1);
                } else if ci == '.' && !has_dot && total_get_copy(&chars, i.saturating_add(1), '\0').is_ascii_digit() {
                    has_dot = true;
                    i = i.saturating_add(1);
                } else {
                    break;
                }
            }
            let raw: String = chars.get(start..i).unwrap_or(&[]).iter().collect();
            let cleaned = raw.replace('_', "");
            // Skip common trivial 0/1/0.0/1.0 unless paired with larger bounds
            if !matches!(cleaned.as_str(), "0" | "1" | "0.0" | "1.0") && !out.contains(&cleaned) {
                out.push(cleaned);
            }
            continue;
        }
        i = i.saturating_add(1);
    }
    out
}

#[axiom_zero(no_unsafe)]
fn normalize_num_token(tok: &str) -> String {
    if let Ok(v) = tok.parse::<f64>() {
        if (v - v.round()).abs() < 1e-9 {
            return format!("{}", v.round() as i64);
        }
        return format!("{v}");
    }
    tok.to_string()
}

#[axiom_zero(no_unsafe)]
fn extract_rust_fn_body(file: &Path, start_line: usize) -> String {
    let Ok(raw) = std::fs::read_to_string(file) else { return String::new() };
    let mut out = String::new();
    let mut depth = 0i32;
    let mut opened = false;
    for (idx, line) in raw.lines().enumerate() {
        let ln = idx.saturating_add(1);
        if ln < start_line {
            continue;
        }
        out.push_str(line);
        out.push('\n');
        for ch in line.chars() {
            if ch == '{' {
                depth = depth.saturating_add(1);
                opened = true;
            } else if ch == '}' {
                depth = depth.saturating_sub(1);
            }
        }
        if !opened && line.contains(';') {
            break;
        }
        if (opened && depth <= 0) || out.len() > 8000 {
            break;
        }
    }
    out
}

#[axiom_zero(no_unsafe)]
fn extract_clamp_args(snippet: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = snippet;
    while let Some(pos) = rest.find(".clamp(") {
        let after = rest.get(pos.saturating_add(7)..).unwrap_or("");
        if let Some(end_p) = after.find(')') {
            let inner = after.get(..end_p).unwrap_or("");
            for tok in extract_numeric_tokens(inner) {
                if !out.contains(&tok) {
                    out.push(tok);
                }
            }
            rest = after.get(end_p.saturating_add(1)..).unwrap_or("");
        } else {
            break;
        }
    }
    out
}

#[axiom_zero(no_unsafe)]
fn compute_constant_checks(
    project: &SigilProject,
    source_locs: &HashMap<String, (PathBuf, usize)>,
    lean_idx: &GraphIndex,
) -> Vec<Value> {
    let mut checks = Vec::new();
    for node in &project.nodes {
        if node.lean_refs.is_empty() {
            continue;
        }
        let Some((src_path, ln)) = source_locs.get(&node.id) else { continue };
        let body = extract_rust_fn_body(src_path, *ln);
        if body.is_empty() {
            continue;
        }
        let rust_nums = extract_numeric_tokens(&body);
        let rust_clamps = extract_clamp_args(&body);
        if rust_nums.is_empty() && rust_clamps.is_empty() {
            continue;
        }

        for lr in &node.lean_refs {
            let short = lr.decl_name.rsplit('.').next().unwrap_or(&lr.decl_name);
            let lean_node = lean_idx
                .get(&lr.decl_name)
                .or_else(|| {
                    lean_idx
                        .graph
                        .nodes
                        .iter()
                        .find(|n| n.short_name == short || n.name.ends_with(&format!(".{short}")))
                });
            let Some(ln_node) = lean_node else { continue };
            let lean_nums = extract_numeric_tokens(&ln_node.type_str);
            let lean_norm: HashSet<String> = lean_nums.iter().map(|s| normalize_num_token(s)).collect();
            let unmatched_clamps: Vec<String> = rust_clamps
                .iter()
                .filter(|c| !lean_norm.contains(&normalize_num_token(c)))
                .cloned()
                .collect();
            let unmatched_nums: Vec<String> = rust_nums
                .iter()
                .filter(|c| !lean_norm.contains(&normalize_num_token(c)))
                .cloned()
                .collect();
            checks.push(json!({
                "rustNode": node.id,
                "rustLocation": format!("{}:{}", src_path.display(), ln),
                "leanDecl": ln_node.name,
                "rustConstants": rust_nums,
                "rustClamps": rust_clamps,
                "leanConstants": lean_nums,
                "unmatchedRustClamps": unmatched_clamps,
                "unmatchedRustConstants": unmatched_nums,
            }));
        }
    }
    checks
}

#[axiom_zero(no_unsafe)]
pub fn run_rust_lean_xref(
    project_dir: &Path,
    query: &str,
    lean_source: Option<&Path>,
) -> Result<Value, String> {
    let root_dir = if project_dir.is_dir() {
        project_dir.to_path_buf()
    } else {
        project_dir.parent().unwrap_or(project_dir).to_path_buf()
    };
    let (mut project, _, source_locs) = load_any_project(project_dir)?;
    let lean_world = match lean_source {
        Some(lp) => load_lean_world_from_path(lp),
        _ => load_lean_world_in_dir(&root_dir),
    };
    if let Some((ref lidx, ref latlas, _)) = lean_world {
        let _ = smart_auto_link_lean(&mut project, lidx, latlas);
        refresh_lean_ref_statuses(&mut project, lidx, latlas);
    }

    let q_short = query.rsplit('.').next().unwrap_or(query);
    let ql = q_short.to_lowercase();
    let step_prefix = if ql.starts_with("step") {
        let digits: String = ql.chars().skip(4).take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() { String::new() } else { format!("step{digits}") }
    } else {
        String::new()
    };

    let resolved_rust = resolve_node_id(&project, query).and_then(|nid| {
        let n = project.node(nid)?;
        let fn_nm = match &n.kind {
            sigil_ir::NodeKind::Atom { fn_name, .. } => fn_name.to_lowercase(),
            _ => n.label.rsplit("::").next().unwrap_or(&n.label).to_lowercase(),
        };
        Some((nid.to_lowercase(), fn_nm))
    });

    let mut files = Vec::new();
    collect_repo_xref_files(&root_dir, 4, &mut files);
    let mut references = Vec::new();
    for f in &files {
        let is_rs = f.extension().and_then(|e| e.to_str()).map(|s| s.eq_ignore_ascii_case("rs")).unwrap_or(false);
        let Ok(txt) = std::fs::read_to_string(f) else { continue };
        let mut cur_fn = String::new();
        for (idx, line) in txt.lines().enumerate() {
            let trimmed = line.trim();
            if is_rs && crate::rust_parser::is_rust_fn_header(trimmed) {
                if let Some(fn_pos) = if trimmed.starts_with("fn ") { Some(0usize) } else { trimmed.find(" fn ").map(|p| p.saturating_add(1)) } {
                    let after_fn = trimmed.get(fn_pos.saturating_add(3)..).unwrap_or("").trim_start();
                    let nm = after_fn.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or("");
                    if !nm.is_empty() {
                        cur_fn = nm.to_string();
                    }
                }
            }
            let ll = line.to_lowercase();
            let hit = ll.contains(&ql)
                || (!step_prefix.is_empty() && ll.contains(&step_prefix))
                || resolved_rust.as_ref().map(|(_, rf)| !rf.is_empty() && ll.contains(rf.as_str())).unwrap_or(false)
                || (ll.contains("idealized-companion") && ll.contains(&ql));
            if hit {
                references.push(json!({
                    "file": f.display().to_string(),
                    "line": idx.saturating_add(1),
                    "enclosingFn": if !is_rs || cur_fn.is_empty() { Value::Null } else { Value::String(cur_fn.clone()) },
                    "snippet": trimmed.chars().take(180).collect::<String>(),
                }));
                if references.len() >= 60 {
                    break;
                }
            }
        }
        if references.len() >= 60 {
            break;
        }
    }

    let mut constant_checks = if let Some((ref lidx, _, _)) = lean_world {
        compute_constant_checks(&project, &source_locs, lidx)
    } else {
        Vec::new()
    };
    constant_checks.retain(|c| {
        let rn = c.get("rustNode").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
        let ld = c.get("leanDecl").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
        rn.contains(&ql)
            || ld.contains(&ql)
            || (!step_prefix.is_empty() && (rn.contains(&step_prefix) || ld.contains(&step_prefix)))
            || resolved_rust
                .as_ref()
                .map(|(rid, rfn)| rn == *rid || (!rfn.is_empty() && rn.contains(rfn.as_str())))
                .unwrap_or(false)
    });

    Ok(json!({
        "query": query,
        "referencesCount": references.len(),
        "references": references,
        "constantChecks": constant_checks,
    }))
}

#[axiom_zero(no_unsafe)]
fn run_rust_audit(project_dir: &Path, focus: Option<&str>, auto_link: bool, lean_source: Option<&Path>) -> Result<Value, String> {
    let (mut project, is_sigil_manifest, source_locs) = load_any_project(project_dir)?;
    let root_dir = if project_dir.is_dir() { project_dir } else { project_dir.parent().unwrap_or(project_dir) };
    let lean_world = match lean_source {
        Some(lp) => load_lean_world_from_path(lp),
        _ => load_lean_world_in_dir(root_dir),
    };
    let lean_files_found = lean_world.as_ref().map(|x| x.2).unwrap_or(0);
    if let Some((ref lidx, ref latlas, _)) = lean_world {
        if auto_link { let _ = smart_auto_link_lean(&mut project, lidx, latlas); }
        refresh_lean_ref_statuses(&mut project, lidx, latlas);
    }

    let analysis = analyze_project(&project);
    let twins = compute_sigil_twins(&project);

    let mut bottlenecks: Vec<Value> = project
        .nodes
        .iter()
        .map(|n| {
            let lvl = *analysis.levels.get(&n.id).unwrap_or(&0);
            let load = *analysis.downstream_load.get(&n.id).unwrap_or(&0);
            let file_loc = source_locs.get(&n.id).map(|(p, ln)| format!("{}:{}", p.display(), ln));
            let lrefs: Vec<&str> = n.lean_refs.iter().map(|r| r.decl_name.as_str()).collect();
            json!({
                "id": n.id, "label": n.label, "kind": n.kind_tag(), "level": lvl,
                "blastRadius": load, "isPure": n.is_pure(), "location": file_loc, "leanRefs": lrefs,
            })
        })
        .collect();
    bottlenecks.sort_by(|a, b| {
        let ba = a.get("blastRadius").and_then(|v| v.as_u64()).unwrap_or(0);
        let bb = b.get("blastRadius").and_then(|v| v.as_u64()).unwrap_or(0);
        bb.cmp(&ba)
    });
    bottlenecks.truncate(15);

    let unsafe_nodes: Vec<&str> = project.nodes.iter().filter(|n| n.is_unsafe()).map(|n| n.id.as_str()).collect();
    let proved_nodes = project.nodes.iter().filter(|n| !n.lean_refs.is_empty() && n.lean_refs.iter().all(|l| !l.has_sorry)).count();
    let uncovered_pub = project.nodes.iter().filter(|n| matches!(n.endpoint_role, EndpointRole::PublicExport | EndpointRole::EntryPoint) && n.lean_refs.is_empty()).count();

    let focus_slice = focus.and_then(|q| {
        let tid = resolve_node_id(&project, q)?.to_string();
        let node = project.node(&tid)?;
        let lvl = *analysis.levels.get(&tid).unwrap_or(&0);
        let br = compute_blast_radius(&project.nodes, &project.edges, &project.containers, std::slice::from_ref(&tid));
        let deps: Vec<&str> = project.edges.iter().filter(|e| e.to_node == tid).map(|e| e.from_node.as_str()).collect();
        let users: Vec<&str> = project.edges.iter().filter(|e| e.from_node == tid).map(|e| e.to_node.as_str()).collect();
        let file_loc = source_locs.get(&tid).map(|(p, ln)| format!("{}:{}", p.display(), ln));
        Some(json!({
            "id": node.id, "label": node.label, "kind": node.kind_tag(), "level": lvl, "location": file_loc,
            "doc": node.doc, "marks": node.marks.iter().map(|m| m.tag()).collect::<Vec<_>>(),
            "inputs": node.inputs.iter().map(|p| format!("{}: {}", p.name, p.type_name)).collect::<Vec<_>>(),
            "outputs": node.outputs.iter().map(|p| format!("{}: {}", p.name, p.type_name)).collect::<Vec<_>>(),
            "directDeps": deps, "directUsers": users, "blastRadiusNodes": br.affected_nodes,
            "leanRefs": node.lean_refs, "tests": node.tests,
        }))
    });

    let twin_items: Vec<Value> = twins.iter().take(12).map(|t| json!({ "a": t.a, "b": t.b, "similarity": t.similarity })).collect();
    Ok(json!({
        "summary": {
            "projectName": project.name, "isSigilManifest": is_sigil_manifest,
            "nodes": project.nodes.len(), "edges": project.edges.len(), "typeDefs": project.type_defs.len(),
            "libraries": project.libraries.len(), "linkedProjects": project.linked_projects.len(),
            "maxLevel": analysis.max_level, "unsafeNodes": unsafe_nodes.len(), "twinPairs": twins.len(),
            "leanFilesFound": lean_files_found, "provedNodes": proved_nodes, "uncoveredPublicNodes": uncovered_pub,
        },
        "unsafeBoundaries": unsafe_nodes, "topBottlenecks": bottlenecks, "twins": twin_items, "focusSlice": focus_slice,
    }))
}

#[axiom_zero(no_unsafe)]
pub fn run_headless_rust_report(req: &HeadlessCliRequest) -> Result<i32, String> {
    let target_dir = req
        .project
        .as_ref()
        .or(req.rust_path.as_ref())
        .ok_or_else(|| "Missing `--rust` or `--project` path".to_string())?;
    let (mut project, is_sigil_manifest, source_locs) = load_any_project(target_dir)?;
    let root_dir = if target_dir.is_dir() {
        target_dir.to_path_buf()
    } else {
        target_dir.parent().unwrap_or(target_dir).to_path_buf()
    };

    let lean_world = match req.attach_lean.as_ref() {
        Some(lp) => {
            let res = load_lean_world_from_path(lp)
                .ok_or_else(|| format!("Failed to parse attached Lean source: {}", lp.display()))?;
            Some(res)
        }
        _ => load_lean_world_in_dir(&root_dir),
    };

    let mut lean_integrity: Option<sigil_viewer::agent::IntegrityReport> = Option::default();
    let mut constant_checks: Vec<Value> = Vec::new();
    let mut lean_files_found = 0usize;
    let mut lean_decls_count = 0usize;

    if let Some((ref lidx, ref latlas, fcnt)) = lean_world {
        lean_files_found = fcnt;
        lean_decls_count = lidx.graph.nodes.len();
        let _ = smart_auto_link_lean(&mut project, lidx, latlas);
        refresh_lean_ref_statuses(&mut project, lidx, latlas);
        lean_integrity = Some(build_integrity_report_scoped(
            lidx,
            latlas,
            &[],
            Option::default(),
            req.line_range,
            0,
            0,
        ));
        constant_checks = compute_constant_checks(&project, &source_locs, lidx);
    }

    let analysis = analyze_project(&project);
    let twins = compute_sigil_twins(&project);
    let mut bottlenecks: Vec<Value> = project
        .nodes
        .iter()
        .map(|n| {
            let lvl = *analysis.levels.get(&n.id).unwrap_or(&0);
            let load = *analysis.downstream_load.get(&n.id).unwrap_or(&0);
            let file_loc = source_locs.get(&n.id).map(|(p, ln)| format!("{}:{}", p.display(), ln));
            let lrefs: Vec<&str> = n.lean_refs.iter().map(|r| r.decl_name.as_str()).collect();
            json!({
                "id": n.id, "label": n.label, "kind": n.kind_tag(), "level": lvl,
                "blastRadius": load, "isPure": n.is_pure(), "location": file_loc, "leanRefs": lrefs,
            })
        })
        .collect();
    bottlenecks.sort_by(|a, b| {
        let ba = a.get("blastRadius").and_then(|v| v.as_u64()).unwrap_or(0);
        let bb = b.get("blastRadius").and_then(|v| v.as_u64()).unwrap_or(0);
        bb.cmp(&ba)
    });
    bottlenecks.truncate(15);

    let unsafe_nodes: Vec<&str> = project.nodes.iter().filter(|n| n.is_unsafe()).map(|n| n.id.as_str()).collect();
    let proved_nodes = project.nodes.iter().filter(|n| !n.lean_refs.is_empty() && n.lean_refs.iter().all(|l| !l.has_sorry)).count();
    let sorry_links = project.nodes.iter().filter(|n| n.lean_refs.iter().any(|l| l.has_sorry)).count();
    let uncovered_pub = project.nodes.iter().filter(|n| matches!(n.endpoint_role, EndpointRole::PublicExport | EndpointRole::EntryPoint) && n.lean_refs.is_empty()).count();

    let focus_slice = req.agent_focus.as_deref().and_then(|q| {
        let tid = resolve_node_id(&project, q)?.to_string();
        let node = project.node(&tid)?;
        let lvl = *analysis.levels.get(&tid).unwrap_or(&0);
        let br = compute_blast_radius(&project.nodes, &project.edges, &project.containers, std::slice::from_ref(&tid));
        let deps: Vec<&str> = project.edges.iter().filter(|e| e.to_node == tid).map(|e| e.from_node.as_str()).collect();
        let users: Vec<&str> = project.edges.iter().filter(|e| e.from_node == tid).map(|e| e.to_node.as_str()).collect();
        let file_loc = source_locs.get(&tid).map(|(p, ln)| format!("{}:{}", p.display(), ln));
        Some(json!({
            "id": node.id, "label": node.label, "kind": node.kind_tag(), "level": lvl, "location": file_loc,
            "doc": node.doc, "marks": node.marks.iter().map(|m| m.tag()).collect::<Vec<_>>(),
            "inputs": node.inputs.iter().map(|p| format!("{}: {}", p.name, p.type_name)).collect::<Vec<_>>(),
            "outputs": node.outputs.iter().map(|p| format!("{}: {}", p.name, p.type_name)).collect::<Vec<_>>(),
            "directDeps": deps, "directUsers": users, "blastRadiusNodes": br.affected_nodes,
            "leanRefs": node.lean_refs,
        }))
    });

    let lean_passed = lean_integrity.as_ref().map(|r| r.passed).unwrap_or(true);
    let overall_passed = lean_passed && sorry_links == 0;

    let payload = json!({
        "schemaVersion": "3.1",
        "mode": "rust-lean-joint",
        "passed": overall_passed,
        "summary": {
            "projectName": project.name,
            "isSigilManifest": is_sigil_manifest,
            "nodes": project.nodes.len(),
            "edges": project.edges.len(),
            "typeDefs": project.type_defs.len(),
            "libraries": project.libraries.len(),
            "linkedProjects": project.linked_projects.len(),
            "maxLevel": analysis.max_level,
            "unsafeNodes": unsafe_nodes.len(),
            "twinPairs": twins.len(),
            "leanFilesFound": lean_files_found,
            "leanDecls": lean_decls_count,
            "provedNodes": proved_nodes,
            "sorryBackedLinks": sorry_links,
            "uncoveredPublicNodes": uncovered_pub,
        },
        "unsafeBoundaries": unsafe_nodes,
        "topBottlenecks": bottlenecks,
        "leanIntegrity": lean_integrity,
        "constantChecks": constant_checks,
        "focusSlice": focus_slice,
    });

    if let Some(ref out_p) = req.agent_report {
        let s = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
        std::fs::write(out_p, s).map_err(|e| format!("Failed writing {}: {e}", out_p.display()))?;
    }

    if req.integrity_check || req.agent_json {
        if req.agent_focus.is_some() && (!req.raw || req.only_focus) {
            let compact = json!({
                "schemaVersion": "3.1",
                "projectName": project.name,
                "focusSlice": focus_slice,
            });
            println!("{}", serde_json::to_string_pretty(&compact).unwrap_or_default());
        } else {
            println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
        }
    }

    if req.agent_md {
        println!("# SIGIL-RUST + LEAN JOINT DIGEST: {}", project.name);
        println!(
            "- Rust Nodes: **{}** | Edges: **{}** | Layers: **{}** | Unsafe: **{}** | Twins: **{}**",
            project.nodes.len(),
            project.edges.len(),
            analysis.max_level,
            unsafe_nodes.len(),
            twins.len()
        );
        println!(
            "- Lean Foundation: **{}** files, **{}** decls | Proved Rust Nodes: **{}** | Sorry-backed: **{}** | Lean Integrity: **{}**\n",
            lean_files_found,
            lean_decls_count,
            proved_nodes,
            sorry_links,
            if lean_passed { "PASS" } else { "FAIL" }
        );
        println!("## Top Rust Bottlenecks (Blast Radius)");
        for b in bottlenecks.iter().take(8) {
            let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let kind = b.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            let lvl = b.get("level").and_then(|v| v.as_u64()).unwrap_or(0);
            let br = b.get("blastRadius").and_then(|v| v.as_u64()).unwrap_or(0);
            println!("- `{id}` [{kind} L{lvl:02}] -> blast_radius: **{br}**");
        }
        if !constant_checks.is_empty() {
            println!("\n## Rust <-> Lean Constant Cross-Checks");
            for cc in constant_checks.iter().take(12) {
                let rn = cc.get("rustNode").and_then(|v| v.as_str()).unwrap_or("");
                let ld = cc.get("leanDecl").and_then(|v| v.as_str()).unwrap_or("");
                let uc: Vec<&str> = cc
                    .get("unmatchedRustClamps")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|x| x.as_str()).collect())
                    .unwrap_or_default();
                println!("- `{rn}` <-> `{ld}` | unmatched clamps: [{}]", uc.join(", "));
            }
        }
    }

    if req.integrity_check && !overall_passed {
        Ok(2)
    } else {
        Ok(0)
    }
}

#[axiom_zero(no_unsafe)]
fn run_link_proof(project_dir: &Path, node_query: &str, lean_decl: &str, unlink: bool) -> Result<Value, String> {
    let (mut project, is_sigil_manifest, _) = load_any_project(project_dir)?;
    let root_dir = if project_dir.is_dir() { project_dir.to_path_buf() } else { project_dir.parent().unwrap_or(project_dir).to_path_buf() };
    let node_id = resolve_node_id(&project, node_query)
        .ok_or_else(|| format!("Node matching `{node_query}` not found in {}", root_dir.display()))?
        .to_string();

    let mut resolved_decl = lean_decl.to_string();
    let mut layer = 0usize;
    let mut is_constructive = true;
    let mut has_sorry = false;
    let mut module_hint = String::new();

    if let Some((lidx, latlas, _)) = load_lean_world_in_dir(&root_dir) {
        let short = lean_decl.rsplit('.').next().unwrap_or(lean_decl);
        if let Some(an) = latlas.nodes.iter().find(|n| n.name == lean_decl || n.name.ends_with(&format!(".{short}")) || n.label == short) {
            resolved_decl = an.name.clone();
            layer = an.layer;
            if let Some(ln) = lidx.get(&an.name) {
                is_constructive = ln.is_constructive;
                has_sorry = ln.has_sorry;
                module_hint = ln.decl_module.clone();
            }
        }
    }

    let short_res = resolved_decl.rsplit('.').next().unwrap_or(&resolved_decl).to_string();
    let mut status = "linked";
    let mut total_refs = 0usize;

    if let Some(node) = project.node_mut(&node_id) {
        if unlink {
            let before = node.lean_refs.len();
            node.lean_refs.retain(|lr| {
                !(lr.decl_name == resolved_decl
                    || lr.decl_name.ends_with(&format!(".{short_res}"))
                    || lr.decl_name.rsplit('.').next() == Some(short_res.as_str()))
            });
            status = if node.lean_refs.len() < before { "unlinked" } else { "not_found" };
        } else if !node.lean_refs.iter().any(|lr| lr.decl_name == resolved_decl) {
            node.lean_refs.push(LeanProofRef { decl_name: resolved_decl.clone(), lean_layer: layer, is_constructive, has_sorry, module_hint });
            status = "linked";
        } else { status = "already_linked"; }
        total_refs = node.lean_refs.len();
    }

    save_lean_links_sidecar(&root_dir, &project)?;
    if is_sigil_manifest { let _ = save_project(&project, &root_dir); }

    Ok(json!({
        "status": status, "nodeId": node_id, "leanDecl": resolved_decl, "hasSorry": has_sorry,
        "totalLeanRefsOnNode": total_refs, "savedTo": root_dir.join(".sigil").join("lean_links.json").display().to_string(),
    }))
}

#[axiom_zero(no_unsafe)]
fn run_coverage_report(
    project_dir: &Path,
    include_internal: bool,
    auto_link: Option<bool>,
    lean_source: Option<&Path>,
) -> Result<Value, String> {
    let (mut project, _, _) = load_any_project(project_dir)?;
    let root_dir = if project_dir.is_dir() { project_dir } else { project_dir.parent().unwrap_or(project_dir) };
    let had_explicit = project.nodes.iter().any(|n| !n.lean_refs.is_empty());
    let do_auto = auto_link.unwrap_or(!had_explicit);
    let lean_world = match lean_source {
        Some(lp) => load_lean_world_from_path(lp),
        _ => load_lean_world_in_dir(root_dir),
    };
    if let Some((ref lidx, ref latlas, _)) = lean_world {
        if do_auto {
            let _ = smart_auto_link_lean(&mut project, lidx, latlas);
        }
        refresh_lean_ref_statuses(&mut project, lidx, latlas);
    }
    let analysis = analyze_project(&project);
    let mut proved = Vec::new();
    let mut sorry_backed = Vec::new();
    let mut uncovered = Vec::new();

    for n in &project.nodes {
        if n.is_level0() { continue; }
        if !include_internal && matches!(n.endpoint_role, EndpointRole::Internal) { continue; }
        let lvl = *analysis.levels.get(&n.id).unwrap_or(&0);
        let load = *analysis.downstream_load.get(&n.id).unwrap_or(&0);
        let item = json!({
            "nodeId": n.id, "label": n.label, "kind": n.kind_tag(), "endpointRole": n.endpoint_role,
            "level": lvl, "blastRadius": load, "isPure": n.is_pure(), "leanRefs": n.lean_refs,
        });
        if n.lean_refs.is_empty() { uncovered.push((load, item)); }
        else if n.lean_refs.iter().any(|l| l.has_sorry) { sorry_backed.push(item); }
        else { proved.push(item); }
    }

    uncovered.sort_by(|a, b| b.0.cmp(&a.0));
    let uncovered_items: Vec<Value> = uncovered.into_iter().map(|x| x.1).collect();
    let total = proved.len().saturating_add(sorry_backed.len()).saturating_add(uncovered_items.len());
    let cov_pct = total_div_f64((proved.len() as f64) * 100.0, total.max(1) as f64, 100.0);

    Ok(json!({
        "projectName": project.name,
        "linkMode": if had_explicit && !auto_link.unwrap_or(false) { "explicit" } else if do_auto { "auto_heuristic" } else { "explicit" },
        "totalEvaluatedNodes": total, "provedCount": proved.len(),
        "sorryBackedCount": sorry_backed.len(), "uncoveredCount": uncovered_items.len(),
        "coveragePct": cov_pct, "sorryBackedNodes": sorry_backed, "uncoveredNodes": uncovered_items, "provedNodes": proved,
    }))
}

#[axiom_zero(no_unsafe)]
pub fn try_dispatch_rust_studio_tool(name: &str, args: &Value) -> Option<Result<String, String>> {
    let get_str = |k: &str| -> Result<&str, String> {
        args.get(k).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()).ok_or_else(|| format!("Missing `{k}`"))
    };
    let opt_str = |k: &str| -> Option<&str> {
        args.get(k).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty())
    };
    let opt_bool = |k: &str, default: bool| -> bool {
        args.get(k).and_then(|v| v.as_bool()).unwrap_or(default)
    };
    let opt_bool_opt = |k: &str| -> Option<bool> {
        args.get(k).and_then(|v| v.as_bool())
    };

    let res = match name {
        "sigil_rust_audit" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let lean_p = opt_str("lean_source").map(PathBuf::from);
            let val = run_rust_audit(&dir, opt_str("focus"), opt_bool("auto_link", false), lean_p.as_deref())?;
            serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
        })(),
        "sigil_link_proof" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let val = run_link_proof(&dir, get_str("node_id")?, get_str("lean_decl")?, opt_bool("unlink", false))?;
            serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
        })(),
        "sigil_coverage_report" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let lean_p = opt_str("lean_source").map(PathBuf::from);
            let val = run_coverage_report(&dir, opt_bool("include_internal", true), opt_bool_opt("auto_link"), lean_p.as_deref())?;
            serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
        })(),
        "sigil_xref" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let lean_p = opt_str("lean_source").map(PathBuf::from);
            let val = run_rust_lean_xref(&dir, get_str("query")?, lean_p.as_deref())?;
            serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
        })(),
        _ => return Option::default(),
    };
    Some(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_audit_link_proof_and_coverage_roundtrip() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(|p| p.parent()).expect("workspace root");
        let ir_dir = root.join("crates").join("sigil-ir");
        let audit = run_rust_audit(&ir_dir, Some("analyze_scope"), false, Option::default()).expect("audit sigil-ir");
        assert!(audit["summary"]["nodes"].as_u64().unwrap_or(0) >= 10);
        assert_eq!(audit["focusSlice"]["id"].as_str(), Some("analyze_scope"));

        let tmp = std::env::temp_dir().join("sigil_studio_mcp_link_test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("src")).expect("mkdir");
        std::fs::write(tmp.join("Cargo.toml"), "[package]\nname = \"demo_auto\"\nversion = \"0.1.0\"\n").expect("cargo");
        std::fs::write(tmp.join("src").join("lib.rs"), "pub fn safe_step(x: f64) -> f64 { x }\n").expect("lib.rs");
        std::fs::write(tmp.join("Proofs.lean"), "theorem step_ok : True := trivial\n").expect("lean");

        let linked = run_link_proof(&tmp, "safe_step", "step_ok", false).expect("link proof");
        assert_eq!(linked["status"].as_str(), Some("linked"));
        let cov = run_coverage_report(&tmp, true, Option::default(), Option::default()).expect("coverage");
        assert_eq!(cov["provedCount"].as_u64(), Some(1));
        assert_eq!(cov["uncoveredCount"].as_u64(), Some(0));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn xref_constant_mismatch_and_headless_joint_report() {
        let tmp = std::env::temp_dir().join("sigil_studio_xref_headless_test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("src")).expect("mkdir");
        std::fs::write(tmp.join("Cargo.toml"), "[package]\nname = \"core_sim\"\nversion = \"0.1.0\"\n").expect("cargo");
        std::fs::write(
            tmp.join("src").join("lib.rs"),
            "// step140 integrator bound\npub fn step140_clamp(x: f32) -> f32 {\n    x.clamp(0.0, 512.0)\n}\n",
        )
        .expect("lib.rs");
        let lean_clean = tmp.join("Clean.lean");
        std::fs::write(
            &lean_clean,
            "theorem step140_clamp_ok (x : Nat) (hx : x ≤ 8) : x ≤ 8 := hx\n",
        )
        .expect("clean lean");
        run_link_proof(&tmp, "step140_clamp", "step140_clamp_ok", false).expect("link");

        let xref = run_rust_lean_xref(&tmp, "step140", Some(&lean_clean)).expect("xref");
        assert!(xref["referencesCount"].as_u64().unwrap_or(0) >= 1);
        let cc = xref["constantChecks"].as_array().expect("constantChecks");
        assert!(!cc.is_empty());
        let unmatched = cc[0]["unmatchedRustClamps"].as_array().expect("unmatched");
        assert!(unmatched.iter().any(|v| v.as_str() == Some("512.0")));

        let req_ok = HeadlessCliRequest {
            project: Option::default(),
            rust_path: Some(tmp.clone()),
            attach_lean: Some(lean_clean.clone()),
            agent_md: true,
            agent_json: false,
            agent_report: Option::default(),
            integrity_check: true,
            agent_focus: Option::default(),
            only_focus: false,
            raw: false,
            verbose: false,
            line_range: Option::default(),
        };
        assert_eq!(run_headless_rust_report(&req_ok).expect("headless ok"), 0);

        let lean_bad = tmp.join("Bad.lean");
        std::fs::write(&lean_bad, "theorem step140_clamp_ok : True := by sorry\n").expect("bad lean");
        let mut req_bad = req_ok;
        req_bad.attach_lean = Some(lean_bad);
        assert_eq!(run_headless_rust_report(&req_bad).expect("headless bad"), 2);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn field_hotfix_rust_regressions() {
        let tmp = std::env::temp_dir().join("sigil_studio_hotfix_regressions");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("src")).expect("mkdir");
        std::fs::write(tmp.join("Cargo.toml"), "[package]\nname = \"hotfix_demo\"\nversion = \"0.1.0\"\n").expect("cargo");
        let lib_src = "\
const LIMIT_VAL: f32 = 4.0;
const EXTRA_BOUND: f32 = 999.0;

mod simd {
    pub unsafe fn avx_kernel(x: f32) -> f32 {
        x
    }
}

pub fn safe_wrapper_step140(x: f32) -> f32 {
    let clamped = x.clamp(0.0, 8.0);
    unsafe { simd::avx_kernel(clamped) }
}

pub unsafe extern \"C\" fn ffi_destroy(ptr: *mut u8) {
    let _ = ptr;
}
";
        let lib_path = tmp.join("src").join("lib.rs");
        std::fs::write(&lib_path, lib_src).expect("lib.rs");
        std::fs::write(tmp.join("README.md"), "fn fake_md_heading() -> mentions step140\n").expect("md");
        let lean_path = tmp.join("Proofs.lean");
        std::fs::write(
            &lean_path,
            "theorem step140_safe_wrapper_ok (x : Nat) (hx : x ≤ 8) : x ≤ 8 := hx\n",
        )
        .expect("lean");

        // 1. 1-line const body extraction stops at `;`
        let cbody = extract_rust_fn_body(&lib_path, 1);
        assert!(!cbody.contains("999.0"), "1-line const extraction leaked next lines:\n{cbody}");

        // 2. Unsafe FFI + mod unsafe fn + inline unsafe block all detected
        let audit = run_rust_audit(&tmp, None, false, Some(&lean_path)).expect("audit");
        assert!(audit["summary"]["unsafeNodes"].as_u64().unwrap_or(0) >= 3, "expected >=3 unsafe nodes: {audit}");

        // 3. Zero-config coverage works via auto_link without prior .sigil/lean_links.json
        let cov = run_coverage_report(&tmp, true, None, Some(&lean_path)).expect("coverage");
        assert!(cov["provedCount"].as_u64().unwrap_or(0) >= 1, "expected auto-linked proved node: {cov}");

        // 4. xref filters constantChecks by query and ignores fn-like text in .md
        let xref = run_rust_lean_xref(&tmp, "step140", Some(&lean_path)).expect("xref");
        let refs = xref["references"].as_array().expect("refs");
        let md_ref = refs.iter().find(|r| r["file"].as_str().unwrap_or("").ends_with("README.md")).expect("md ref");
        assert!(md_ref["enclosingFn"].is_null(), "markdown file must not report enclosingFn");
        let empty_xref = run_rust_lean_xref(&tmp, "unrelated_symbol_zzz", Some(&lean_path)).expect("empty xref");
        assert_eq!(empty_xref["constantChecks"].as_array().map(|a| a.len()), Some(0));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
