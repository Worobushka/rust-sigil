use crate::layout::sigil_layout::SigilMacroLayout;
use crate::rust_parser::collect_rs_files_limited;
use axiom_zero::{axiom_zero, total_div_f64};
use sigil_ir::{LeanProofRef, Node, NodeKind, SigilProject};
use sigil_viewer::bridge::{
    GitFetchResult, fnv1a_hex, parse_git_spec, resolve_git_cache_root, run_git_checked,
    run_git_in_isolated_repo,
};
use sigil_viewer::export::{resolve_screenshots_dir, sanitize_tag, unix_secs, xml_escape};
use sigil_viewer::layout::atlas::AtlasLayout;
use sigil_viewer::model::GraphIndex;
use sigil_viewer::scene::SortMode;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[axiom_zero(no_unsafe)]
pub fn build_sigil_filtered_nodes(
    project: &SigilProject,
    layout: &SigilMacroLayout,
    search_query: &str,
    sort_mode: SortMode,
) -> Vec<String> {
    let q = search_query.trim().to_lowercase();
    let mut items: Vec<(String, String, usize, usize)> = layout
        .nodes
        .iter()
        .filter_map(|np| {
            let n = project.node(&np.id)?;
            if !q.is_empty() {
                let in_id = n.id.to_lowercase().contains(&q);
                let in_lbl = n.label.to_lowercase().contains(&q);
                let in_marks = n.marks.iter().any(|m| m.name.to_lowercase().contains(&q));
                let in_kind = n.kind_tag().to_lowercase().contains(&q);
                if !in_id && !in_lbl && !in_marks && !in_kind {
                    return Option::default();
                }
            }
            Some((n.id.clone(), n.label.clone(), np.level, np.downstream_load))
        })
        .collect();

    match sort_mode {
        SortMode::Ast => items.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0))),
        SortMode::Name => items.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()).then_with(|| a.0.cmp(&b.0))),
        SortMode::Raw => items.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.2.cmp(&b.2)).then_with(|| a.0.cmp(&b.0))),
    }
    items.into_iter().map(|x| x.0).collect()
}

#[axiom_zero(no_unsafe)]
fn find_node_recursive<'a>(nodes: &'a [Node], id: &str) -> Option<&'a Node> {
    for n in nodes {
        if n.id == id { return Some(n); }
        if let NodeKind::Composite { inner_nodes, .. } = &n.kind {
            if let Some(found) = find_node_recursive(inner_nodes, id) { return Some(found); }
        }
    }
    Option::default()
}

#[axiom_zero(no_unsafe)]
fn find_json_line_for_id(manifest: &Path, node_id: &str) -> usize {
    let Ok(txt) = std::fs::read_to_string(manifest) else { return 1 };
    let needle = format!("\"id\": \"{node_id}\"");
    for (idx, line) in txt.lines().enumerate() {
        if line.contains(&needle) { return idx.saturating_add(1); }
    }
    1
}

#[axiom_zero(no_unsafe)]
pub fn resolve_sigil_vscode_target(
    project_dir: &Path,
    project: &SigilProject,
    target_id: &str,
    lean_index: Option<&GraphIndex>,
    source_locs: &HashMap<String, (PathBuf, usize)>,
) -> Option<(PathBuf, usize)> {
    if let Some((p, ln)) = source_locs.get(target_id) {
        if p.exists() { return Some((p.clone(), *ln)); }
    }
    if let Some(lean_decl) = target_id.strip_prefix("__lean__:") {
        let lf = project.lean_foundation.as_ref()?;
        let base = project_dir.join(&lf.source);
        let line = lean_index.and_then(|idx| idx.get(lean_decl)).map(|n| n.line).unwrap_or(1);
        if base.is_file() { return Some((base, line)); }
        if base.is_dir() {
            let mut files = Vec::new();
            sigil_viewer::bridge::collect_lean_files_filtered(&base, &mut files);
            if let Some(dmod) = lean_index.and_then(|idx| idx.get(lean_decl)).map(|n| n.decl_module.as_str()) {
                let stem = dmod.rsplit('.').next().unwrap_or(dmod);
                if let Some(found) = files.iter().find(|p| p.file_stem().and_then(|s| s.to_str()) == Some(stem)) {
                    return Some((found.clone(), line));
                }
            }
            if let Some(first) = files.first() { return Some((first.clone(), line)); }
        }
        return Option::default();
    }
    if let Some(prj_id) = target_id.strip_prefix("__prj__:") {
        let lp = project.linked_projects.iter().find(|p| p.id == prj_id)?;
        if !lp.path.trim().is_empty() {
            let cand = project_dir.join(&lp.path).join("project.sigil.json");
            if cand.exists() { return Some((cand, 1)); }
        }
        let manifest = project_dir.join("project.sigil.json");
        if manifest.exists() { return Some((manifest.clone(), find_json_line_for_id(&manifest, prj_id))); }
        return Option::default();
    }
    let node = find_node_recursive(&project.nodes, target_id)?;
    match &node.kind {
        NodeKind::Atom { atom_file, .. } | NodeKind::TypeAdapter { atom_file, .. } => {
            let p = project_dir.join(atom_file);
            if p.exists() { return Some((p, 1)); }
        }
        _ => {}
    }
    let manifest = project_dir.join("project.sigil.json");
    if manifest.exists() { return Some((manifest.clone(), find_json_line_for_id(&manifest, &node.id))); }
    Option::default()
}

#[axiom_zero(no_unsafe)]
pub fn fetch_git_rust_only(raw_url: &str, extra_subdir: Option<&str>, refresh: bool) -> Result<GitFetchResult, String> {
    let spec = parse_git_spec(raw_url, extra_subdir)?;
    let cache_root = resolve_git_cache_root()?;
    let key_src = format!("rs|{}|{}|{}", spec.repo_url, spec.branch.as_deref().unwrap_or(""), spec.subdir.as_deref().unwrap_or(""));
    let slug: String = spec.display_label.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(36).collect();
    let repo_dir = cache_root.join(format!("rs_{}_{}", slug, fnv1a_hex(&key_src)));
    let target_path = if let Some(sub) = &spec.subdir { repo_dir.join(sub.replace('/', std::path::MAIN_SEPARATOR_STR)) } else { repo_dir.clone() };

    if !refresh && target_path.exists() {
        let mut files = Vec::new();
        collect_rs_files_limited(&target_path, 4, 80, &mut files);
        if !files.is_empty() {
            let bytes: u64 = files.iter().filter_map(|f| std::fs::metadata(f).ok().map(|m| m.len())).sum();
            return Ok(GitFetchResult { target_path, label: spec.display_label, file_count: files.len(), total_bytes: bytes, from_cache: true });
        }
    }

    if repo_dir.exists() { let _ = std::fs::remove_dir_all(&repo_dir); }
    let dir_str = repo_dir.to_string_lossy().to_string();
    run_git_checked(&["clone", "--filter=blob:none", "--depth=1", "--no-checkout", "--single-branch", &spec.repo_url, &dir_str], Option::default(), "clone")?;
    run_git_in_isolated_repo(&["sparse-checkout", "init", "--no-cone"], &repo_dir, "sparse-checkout init")?;
    let patterns: Vec<String> = if let Some(sub) = &spec.subdir {
        vec!["/Cargo.toml".into(), format!("/{sub}"), format!("/{sub}/*.rs"), format!("/{sub}/**/*.rs"), format!("/{sub}/**/Cargo.toml")]
    } else {
        vec!["*.rs".into(), "Cargo.toml".into(), "**/Cargo.toml".into()]
    };
    let mut set_args: Vec<&str> = vec!["sparse-checkout", "set", "--no-cone"];
    for p in &patterns { set_args.push(p.as_str()); }
    run_git_in_isolated_repo(&set_args, &repo_dir, "sparse-checkout set")?;
    run_git_in_isolated_repo(&["checkout", "-f", "--quiet"], &repo_dir, "checkout")?;

    let mut files = Vec::new();
    collect_rs_files_limited(&target_path, 4, 80, &mut files);
    if files.is_empty() {
        let _ = std::fs::remove_dir_all(&repo_dir);
        return Err(format!("Zero .rs files matched in {}", spec.display_label));
    }
    let bytes: u64 = files.iter().filter_map(|f| std::fs::metadata(f).ok().map(|m| m.len())).sum();
    Ok(GitFetchResult { target_path, label: spec.display_label, file_count: files.len(), total_bytes: bytes, from_cache: false })
}

#[axiom_zero(no_unsafe)]
pub fn export_sigil_svg(
    project: &SigilProject,
    layout: &SigilMacroLayout,
    collapsed: &HashSet<String>,
    tag: &str,
) -> Result<PathBuf, String> {
    let dir = resolve_screenshots_dir()?;
    let path = dir.join(format!("sigil_project_{}_{}.svg", sanitize_tag(tag), unix_secs()));
    let half = layout.bounds_r + 64.0;
    let vb = half * 2.0;
    let mut svg = String::with_capacity(32 * 1024);
    let _ = writeln!(svg, r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{:.1} {:.1} {:.1} {:.1}" width="2400" height="2400" style="background:#0B1520">"##, -half, -half, vb, vb);
    let _ = writeln!(svg, r##"<style>text {{ font-family: 'Courier New', monospace; font-weight: bold; }}</style>"##);
    if layout.project_vertices.len() >= 3 {
        let mut pts = String::new();
        for v in &layout.project_vertices { let _ = write!(pts, "{:.1},{:.1} ", v.x, v.y); }
        let _ = writeln!(svg, r##"<polygon points="{}" fill="none" stroke="#2E5873" stroke-width="1.5"/>"##, pts.trim());
    }
    let _ = writeln!(svg, r##"<circle cx="0" cy="0" r="{:.1}" fill="none" stroke="#634C28" stroke-width="1.3"/>"##, layout.lib_ring_inner_r);
    let _ = writeln!(svg, r##"<circle cx="0" cy="0" r="{:.1}" fill="none" stroke="#634C28" stroke-width="1.3" stroke-dasharray="6 4"/>"##, layout.lib_ring_outer_r);
    let _ = writeln!(svg, r##"<circle cx="0" cy="0" r="{:.1}" fill="none" stroke="#2E5873" stroke-width="1.6"/>"##, layout.inner_rim_r);
    let mut pos: HashMap<&str, (f64, f64, f64)> = HashMap::new();
    for np in &layout.nodes { pos.insert(np.id.as_str(), (np.x, np.y, np.r)); }
    for e in &project.edges {
        if let (Some(&(fx, fy, fr)), Some(&(tx, ty, tr))) = (pos.get(e.from_node.as_str()), pos.get(e.to_node.as_str())) {
            let dx = tx - fx; let dy = ty - fy; let d = dx.hypot(dy);
            if d > fr + tr + 2.0 {
                let ux = total_div_f64(dx, d, 0.0); let uy = total_div_f64(dy, d, 0.0);
                let _ = writeln!(svg, r##"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="#78C2E8" stroke-width="1.5"/>"##, fx + ux * fr, fy + uy * fr, tx - ux * tr, ty - uy * tr);
            }
        }
    }
    for np in &layout.nodes {
        let Some(node) = project.node(&np.id) else { continue };
        let stroke = if collapsed.contains(&node.id) { "#D91E48" } else {
            match node.kind {
                sigil_ir::NodeKind::Level0 { .. } => "#E6B86A",
                sigil_ir::NodeKind::TypeAdapter { .. } => "#CFE8FA",
                sigil_ir::NodeKind::Composite { .. } => "#9FA8FF",
                sigil_ir::NodeKind::Atom { .. } => "#78C2E8",
            }
        };
        let _ = writeln!(svg, r##"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="#0B1520" stroke="{}" stroke-width="1.8"/>"##, np.x, np.y, np.r, stroke);
        let _ = writeln!(svg, r#"<text x="{:.1}" y="{:.1}" fill="{}" font-size="11" text-anchor="middle" dominant-baseline="middle">{}</text>"#, np.x, np.y, stroke, xml_escape(&node.label));
    }
    let _ = writeln!(svg, "</svg>");
    std::fs::write(&path, svg).map_err(|e| format!("{:?} ({})", e.kind(), path.display()))?;
    Ok(path)
}

#[axiom_zero(no_unsafe)]
pub fn load_lean_links_sidecar(project_dir: &Path, project: &mut SigilProject) -> usize {
    let p = project_dir.join(".sigil").join("lean_links.json");
    let Ok(raw) = std::fs::read_to_string(&p) else { return 0 };
    let Ok(map) = serde_json::from_str::<BTreeMap<String, Vec<LeanProofRef>>>(raw.trim_start_matches('\u{FEFF}')) else {
        return 0;
    };
    let mut count = 0usize;
    for (nid, refs) in map {
        if let Some(node) = project.node_mut(&nid) {
            for lr in refs {
                if !node.lean_refs.iter().any(|x| x.decl_name == lr.decl_name) {
                    node.lean_refs.push(lr);
                    count = count.saturating_add(1);
                }
            }
        }
    }
    count
}

#[axiom_zero(no_unsafe)]
pub fn save_lean_links_sidecar(project_dir: &Path, project: &SigilProject) -> Result<(), String> {
    let dir = project_dir.join(".sigil");
    std::fs::create_dir_all(&dir).map_err(|e| format!("mkdir .sigil failed: {e}"))?;
    let mut map: BTreeMap<String, Vec<LeanProofRef>> = BTreeMap::new();
    for n in &project.nodes {
        if !n.lean_refs.is_empty() {
            map.insert(n.id.clone(), n.lean_refs.clone());
        }
    }
    let json = serde_json::to_string_pretty(&map).map_err(|e| format!("serialize lean_links failed: {e}"))?;
    std::fs::write(dir.join("lean_links.json"), json).map_err(|e| format!("write lean_links.json failed: {e}"))
}

#[axiom_zero(no_unsafe)]
fn tokenize_domain(s: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for seg in s.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut cur = String::new();
        for ch in seg.chars() {
            if ch.is_ascii_uppercase() && !cur.is_empty() {
                let low = cur.to_lowercase();
                if low.len() >= 4 && !matches!(low.as_str(), "core" | "from" | "into" | "with" | "data" | "impl" | "test" | "eval" | "init" | "type" | "prop" | "true" | "false" | "proof" | "theorem" | "lemma" | "step" | "compute" | "update" | "state" | "frame") {
                    out.insert(low);
                }
                cur.clear();
            }
            cur.push(ch);
        }
        let low = cur.to_lowercase();
        if low.len() >= 4 && !matches!(low.as_str(), "core" | "from" | "into" | "with" | "data" | "impl" | "test" | "eval" | "init" | "type" | "prop" | "true" | "false" | "proof" | "theorem" | "lemma" | "step" | "compute" | "update" | "state" | "frame") {
            out.insert(low);
        }
    }
    out
}

#[axiom_zero(no_unsafe)]
pub fn smart_auto_link_lean(project: &mut SigilProject, index: &GraphIndex, atlas: &AtlasLayout) -> usize {
    let mut lean_tokens: Vec<(&str, &str, usize, bool, bool, &str, HashSet<String>)> = Vec::new();
    for an in &atlas.nodes {
        if let Some(ln) = index.get(&an.name) {
            if ln.kind != "thm" && ln.kind != "axiom" && ln.kind != "defn" { continue; }
            let mut toks = tokenize_domain(&ln.short_name);
            toks.extend(tokenize_domain(&ln.decl_module));
            if toks.is_empty() { continue; }
            lean_tokens.push((ln.name.as_str(), ln.short_name.as_str(), an.layer, ln.is_constructive, ln.has_sorry, ln.decl_module.as_str(), toks));
        }
    }

    let mut linked = 0usize;
    for node in &mut project.nodes {
        if !node.lean_refs.is_empty() { continue; }
        let mut rtoks = tokenize_domain(&node.id);
        rtoks.extend(tokenize_domain(&node.label));
        rtoks.extend(tokenize_domain(&node.doc));
        if rtoks.is_empty() { continue; }

        let mut scored: Vec<(usize, usize)> = Vec::new();
        for (li, (lname, lshort, _, _, _, _, ltoks)) in lean_tokens.iter().enumerate() {
            let l_low = lshort.to_lowercase();
            let id_low = node.id.to_lowercase();
            let lbl_low = node.label.to_lowercase();
            if (id_low.len() >= 5 && l_low.contains(&id_low)) || (lbl_low.len() >= 5 && l_low.contains(&lbl_low)) {
                scored.push((100, li));
                continue;
            }
            let _ = lname;
            let mut score = 0usize;
            for rt in &rtoks {
                if ltoks.contains(rt) {
                    score = score.saturating_add(if rt.starts_with("step") { 10 } else { 2 });
                } else if ltoks.iter().any(|lt| lt.len() >= 5 && rt.len() >= 5 && (lt.contains(rt.as_str()) || rt.contains(lt.as_str()))) {
                    score = score.saturating_add(1);
                }
            }
            if score >= 3 {
                scored.push((score, li));
            }
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (_, li) in scored.into_iter().take(2) {
            if let Some(&(lname, _, layer, constr, sorry, mod_hint, _)) = lean_tokens.get(li) {
                node.lean_refs.push(LeanProofRef {
                    decl_name: lname.to_string(),
                    lean_layer: layer,
                    is_constructive: constr,
                    has_sorry: sorry,
                    module_hint: mod_hint.to_string(),
                });
                linked = linked.saturating_add(1);
            }
        }
    }
    linked
}
