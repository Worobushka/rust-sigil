use axiom_zero::{axiom_zero, total_get_copy};
use sigil_ir::{
    CrossProjectRef, Edge, EdgeKind, EndpointRole, EnumVariant, ExternalLib, ExternalProjectObject,
    LibObject, LibObjectRef, LinkedProject, Mark, Node, NodeKind, Port, ProjectDepDir,
    SigilProject, StrictnessMode, StructField, TestAttachment, TestKind, TestStatus, TypeDef,
    TypeDefKind, fnv1a_hex,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RustOpKind {
    Guard,
    Branch,
    Loop,
    Mut,
    Unsafe,
    Clamp,
    Call,
}

#[derive(Debug, Clone)]
pub struct RustOpGate {
    pub kind: RustOpKind,
    pub label: String,
    pub target_node_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RustFieldAccess {
    pub name: String,
    pub is_write: bool,
}

#[derive(Debug, Clone)]
pub struct RustFnAnatomy {
    pub loc: usize,
    pub branches: usize,
    pub loops: usize,
    pub muts: usize,
    pub clamps: usize,
    pub unsafe_ops: usize,
    pub call_count: usize,
    pub ops: Vec<RustOpGate>,
    pub self_fields: Vec<RustFieldAccess>,
    pub clamp_bounds: Vec<String>,
}

pub struct ParsedRustWorkspace {
    pub project: SigilProject,
    pub root_dir: PathBuf,
    pub source_locs: HashMap<String, (PathBuf, usize)>,
    pub rust_anatomy: HashMap<String, RustFnAnatomy>,
    pub label: String,
}

#[axiom_zero(no_unsafe)]
pub fn is_rust_path(p: &Path) -> bool {
    if p.is_file() {
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name.eq_ignore_ascii_case("Cargo.toml") {
            return true;
        }
        return p.extension().and_then(|e| e.to_str()).map(|s| s.eq_ignore_ascii_case("rs")).unwrap_or(false);
    }
    if p.is_dir() {
        if p.join("Cargo.toml").is_file() {
            return true;
        }
        let mut rs = Vec::new();
        collect_rs_files_limited(p, 2, 1, &mut rs);
        return !rs.is_empty();
    }
    false
}

#[axiom_zero(no_unsafe)]
pub fn collect_rs_files_limited(dir: &Path, depth: usize, max_files: usize, out: &mut Vec<PathBuf>) {
    if out.len() >= max_files { return; }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if out.len() >= max_files { return; }
        if p.is_file() {
            if p.extension().and_then(|e| e.to_str()).map(|s| s.eq_ignore_ascii_case("rs")).unwrap_or(false) {
                out.push(p);
            }
        } else if p.is_dir() && depth > 0 {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !name.starts_with('.') && !matches!(name, "target" | "build" | "generated" | "node_modules") {
                collect_rs_files_limited(&p, depth.saturating_sub(1), max_files, out);
            }
        }
    }
}

#[axiom_zero(no_unsafe)]
fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for (i, ch) in raw.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if i == 0 && ch.is_ascii_digit() { out.push('_'); }
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() { "item".to_string() } else { out }
}

#[axiom_zero(no_unsafe)]
fn parse_cargo_toml(cargo_path: &Path) -> (Option<String>, Vec<ExternalLib>, Vec<LinkedProject>) {
    let Ok(raw) = std::fs::read_to_string(cargo_path) else {
        return (Option::default(), Vec::new(), Vec::new());
    };
    let mut pkg_name: Option<String> = Option::default();
    let mut libs: Vec<ExternalLib> = Vec::new();
    let mut linked: Vec<LinkedProject> = Vec::new();
    let mut section = String::new();
    let mut in_members_arr = false;

    for raw_line in raw.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() { continue; }
        if line.starts_with('[') && line.ends_with(']') {
            section = line.trim_matches(|c| c == '[' || c == ']').trim().to_string();
            in_members_arr = false;
            continue;
        }
        if section == "package" {
            if let Some(rest) = line.strip_prefix("name") {
                if let Some((_, val)) = rest.split_once('=') {
                    let clean = val.trim().trim_matches('"').trim_matches('\'');
                    if !clean.is_empty() { pkg_name = Some(clean.to_string()); }
                }
            }
        } else if section == "workspace" {
            if line.starts_with("members") && line.contains('[') { in_members_arr = true; }
            if in_members_arr {
                for seg in line.split('"').skip(1).step_by(2) {
                    let clean = seg.trim().trim_end_matches('/');
                    if !clean.is_empty() && clean != "." && clean != ".." && !clean.contains('*') {
                        let tail = clean.rsplit('/').next().unwrap_or(clean);
                        if tail != "." && tail != ".." && tail.chars().any(|c| c.is_ascii_alphanumeric()) {
                            let id = sanitize_id(tail);
                            if !linked.iter().any(|l| l.id == id) {
                                linked.push(LinkedProject {
                                    id: id.clone(),
                                    name: tail.to_string(),
                                    path: clean.to_string(),
                                    direction: ProjectDepDir::Outgoing,
                                    exported_objects: vec![ExternalProjectObject { name: format!("{id}_crate"), level: 1, kind: "crate".into() }],
                                });
                            }
                        }
                    }
                }
                if line.contains(']') { in_members_arr = false; }
            }
        } else if section == "dependencies" || section == "workspace.dependencies" {
            let Some((k_raw, v_raw)) = line.split_once('=') else { continue };
            let crate_name = k_raw.trim().trim_matches('"').to_string();
            if crate_name.is_empty() { continue; }
            let v = v_raw.trim();
            if v.contains("path") {
                let path_str = v.split("path").nth(1).and_then(|s| s.split('"').nth(1)).unwrap_or("").to_string();
                let id = sanitize_id(&crate_name);
                if crate_name.len() >= 2 && crate_name.chars().any(|c| c.is_ascii_alphanumeric()) && path_str != "." && !linked.iter().any(|l| l.id == id) {
                    linked.push(LinkedProject {
                        id,
                        name: crate_name.clone(),
                        path: path_str,
                        direction: ProjectDepDir::Outgoing,
                        exported_objects: vec![ExternalProjectObject { name: crate_name, level: 1, kind: "crate".into() }],
                    });
                }
            } else {
                let ver = if v.starts_with('"') { v.trim_matches('"').to_string() } else { v.split("version").nth(1).and_then(|s| s.split('"').nth(1)).unwrap_or("*").to_string() };
                let id = sanitize_id(&crate_name);
                if !libs.iter().any(|l| l.id == id) {
                    let is_pure = matches!(crate_name.as_str(), "axiom_zero" | "serde" | "serde_json" | "font8x8" | "core" | "alloc");
                    libs.push(ExternalLib {
                        id,
                        crate_name: crate_name.clone(),
                        version: ver,
                        path: Option::default(),
                        pure_allowed: is_pure,
                        objects: vec![LibObject { name: crate_name, level: 0, signature: "external crate".into(), is_pure_safe: is_pure }],
                    });
                }
            }
        }
    }
    (pkg_name, libs, linked)
}

#[axiom_zero(no_unsafe)]
fn strip_comments_preserving_lines(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_block = 0usize;
    for raw in src.lines() {
        let chars: Vec<char> = raw.chars().collect();
        let mut clean = String::with_capacity(chars.len());
        let mut in_str = false;
        let mut i = 0usize;
        while i < chars.len() {
            let c0 = total_get_copy(&chars, i, '\0');
            let c1 = if i.saturating_add(1) < chars.len() { total_get_copy(&chars, i.saturating_add(1), '\0') } else { '\0' };
            if in_block > 0 {
                if c0 == '/' && c1 == '*' { in_block = in_block.saturating_add(1); i = i.saturating_add(2); }
                else if c0 == '*' && c1 == '/' { in_block = in_block.saturating_sub(1); i = i.saturating_add(2); }
                else { i = i.saturating_add(1); }
                continue;
            }
            if c0 == '"' && (i == 0 || total_get_copy(&chars, i.saturating_sub(1), '\0') != '\\') {
                in_str = !in_str;
                clean.push(c0);
                i = i.saturating_add(1);
                continue;
            }
            if !in_str && c0 == '/' && c1 == '/' { break; }
            if !in_str && c0 == '/' && c1 == '*' { in_block = 1; i = i.saturating_add(2); continue; }
            clean.push(c0);
            i = i.saturating_add(1);
        }
        out.push(clean);
    }
    out
}

#[axiom_zero(no_unsafe)]
fn extract_identifiers(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            cur.push(ch);
        } else if !cur.is_empty() {
            if cur.len() >= 2 && cur.chars().next().map(|c| c.is_ascii_alphabetic() || c == '_').unwrap_or(false) {
                out.push(cur.clone());
            }
            cur.clear();
        }
    }
    if cur.len() >= 2 && cur.chars().next().map(|c| c.is_ascii_alphabetic() || c == '_').unwrap_or(false) {
        out.push(cur);
    }
    out
}

#[axiom_zero(no_unsafe)]
fn split_top_level_commas(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    for ch in s.chars() {
        match ch {
            '<' | '(' | '[' | '{' => { depth = depth.saturating_add(1); cur.push(ch); }
            '>' | ')' | ']' | '}' => { depth = depth.saturating_sub(1).max(0); cur.push(ch); }
            ',' if depth == 0 => {
                let t = cur.trim();
                if !t.is_empty() { parts.push(t.to_string()); }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let t = cur.trim();
    if !t.is_empty() { parts.push(t.to_string()); }
    parts
}

#[axiom_zero(no_unsafe)]
pub(crate) fn is_rust_fn_header(trimmed: &str) -> bool {
    let fn_pos = if trimmed.starts_with("fn ") {
        0usize
    } else if let Some(p) = trimmed.find(" fn ") {
        p.saturating_add(1)
    } else {
        return false;
    };
    let after = trimmed.get(fn_pos.saturating_add(3)..).unwrap_or("").trim_start();
    if !after
        .chars()
        .next()
        .map(|c| c.is_ascii_alphabetic() || c == '_')
        .unwrap_or(false)
    {
        return false;
    }
    let prefix = trimmed.get(..fn_pos).unwrap_or("").trim();
    if prefix.is_empty() {
        return true;
    }
    let mut stripped = String::with_capacity(prefix.len());
    let mut pdepth = 0i32;
    for ch in prefix.chars() {
        if ch == '(' {
            pdepth = pdepth.saturating_add(1);
        } else if ch == ')' {
            pdepth = pdepth.saturating_sub(1).max(0);
        } else if pdepth == 0 {
            stripped.push(ch);
        }
    }
    if pdepth != 0 {
        return false;
    }
    let mut prev_extern = false;
    for tok in stripped.split_whitespace() {
        if prev_extern && tok.starts_with('"') && tok.ends_with('"') {
            prev_extern = false;
            continue;
        }
        prev_extern = tok == "extern";
        if !matches!(tok, "pub" | "default" | "const" | "async" | "unsafe" | "extern") {
            return false;
        }
    }
    true
}

#[axiom_zero(no_unsafe)]
fn body_has_unsafe_block(body: &str) -> bool {
    let bytes = body.as_bytes();
    let needle = b"unsafe";
    if bytes.len() < needle.len() {
        return false;
    }
    let mut i = 0usize;
    while i.saturating_add(needle.len()) <= bytes.len() {
        if bytes.get(i..i.saturating_add(needle.len())) == Some(needle) {
            let left_ok = i == 0
                || !bytes
                    .get(i.saturating_sub(1))
                    .map(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .unwrap_or(false);
            if left_ok {
                let mut k = i.saturating_add(needle.len());
                while let Some(&b) = bytes.get(k) {
                    if b.is_ascii_whitespace() {
                        k = k.saturating_add(1);
                    } else {
                        if b == b'{' {
                            return true;
                        }
                        break;
                    }
                }
            }
        }
        i = i.saturating_add(1);
    }
    false
}

#[axiom_zero(no_unsafe)]
fn parse_fn_signature(sig: &str) -> Option<(String, bool, bool, Vec<Port>, Vec<Port>)> {
    let s = sig.trim();
    let is_pub = s.starts_with("pub ") || s.starts_with("pub(");
    let fn_pos = if s.starts_with("fn ") {
        0usize
    } else {
        s.find(" fn ").map(|p| p.saturating_add(1))?
    };
    let is_unsafe = s
        .get(..fn_pos)
        .map(|p| p.split_whitespace().any(|w| w == "unsafe"))
        .unwrap_or(false);
    let after_fn = s.get(fn_pos.saturating_add(3)..)?.trim_start();
    let name_end = after_fn.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(after_fn.len());
    let fn_name = after_fn.get(..name_end)?.to_string();
    if fn_name.is_empty() { return Option::default(); }

    let open_p = after_fn.find('(')?;
    let chars: Vec<char> = after_fn.chars().collect();
    let mut depth = 0i32;
    let mut close_p = open_p;
    for i in open_p..chars.len() {
        let ch = total_get_copy(&chars, i, '\0');
        if ch == '(' { depth = depth.saturating_add(1); }
        else if ch == ')' {
            depth = depth.saturating_sub(1);
            if depth == 0 { close_p = i; break; }
        }
    }
    let params_str: String = chars.get(open_p.saturating_add(1)..close_p).unwrap_or(&[]).iter().collect();
    let mut inputs = Vec::new();
    for (pi, raw_p) in split_top_level_commas(&params_str).iter().enumerate() {
        if inputs.len() >= 8 { break; }
        let p = raw_p.trim();
        if p.contains("self") && !p.contains(':') {
            inputs.push(Port { id: "self".into(), name: "self".into(), type_name: p.into(), marks: Vec::new() });
            continue;
        }
        if let Some((pname, pty)) = p.split_once(':') {
            let clean = pname.trim().trim_start_matches("mut ").trim_start_matches('_').to_string();
            let nm = if clean.is_empty() { format!("arg{pi}") } else { clean };
            inputs.push(Port { id: format!("in_{pi}"), name: nm, type_name: pty.trim().into(), marks: Vec::new() });
        }
    }
    let tail: String = chars.get(close_p.saturating_add(1)..).unwrap_or(&[]).iter().collect();
    let ret_ty = if let Some(arrow) = tail.find("->") {
        let r = tail.get(arrow.saturating_add(2)..).unwrap_or("");
        let r_end = r.find("where").or_else(|| r.find('{')).or_else(|| r.find(';')).unwrap_or(r.len());
        r.get(..r_end).unwrap_or("").trim().to_string()
    } else {
        "()".to_string()
    };
    let outputs = if ret_ty.is_empty() || ret_ty == "()" {
        Vec::new()
    } else {
        vec![Port { id: "out".into(), name: "ret".into(), type_name: ret_ty, marks: Vec::new() }]
    };
    Some((fn_name, is_pub, is_unsafe, inputs, outputs))
}

#[axiom_zero(no_unsafe)]
fn parse_impl_target(trimmed: &str) -> Option<String> {
    let rest = trimmed.strip_prefix("impl")?.trim_start();
    let after_gen = if rest.starts_with('<') {
        let mut d = 0i32;
        let mut end = 0usize;
        for (i, ch) in rest.char_indices() {
            if ch == '<' { d = d.saturating_add(1); }
            else if ch == '>' { d = d.saturating_sub(1); if d == 0 { end = i.saturating_add(1); break; } }
        }
        rest.get(end..).unwrap_or("").trim_start()
    } else { rest };
    let head = after_gen.split('{').next().unwrap_or("").split("where").next().unwrap_or("").trim();
    let target = if let Some((_, rhs)) = head.rsplit_once(" for ") { rhs.trim() } else { head };
    let clean = target.split('<').next().unwrap_or(target).rsplit("::").next().unwrap_or(target).trim();
    if clean.is_empty() || !clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Option::default();
    }
    Some(clean.to_string())
}

struct RawRustFn {
    id: String,
    fn_name: String,
    label: String,
    module_region: String,
    rel_file: String,
    abs_file: PathBuf,
    line: usize,
    is_pub: bool,
    is_unsafe: bool,
    is_test: bool,
    doc: String,
    inputs: Vec<Port>,
    outputs: Vec<Port>,
    body: String,
}

#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
fn scan_rust_file(
    file: &Path,
    root_dir: &Path,
    project: &mut SigilProject,
    raw_fns: &mut Vec<RawRustFn>,
    source_locs: &mut HashMap<String, (PathBuf, usize)>,
    seen_ids: &mut HashSet<String>,
    lib_imports: &mut HashMap<String, Vec<String>>,
) {
    let Ok(src) = std::fs::read_to_string(file) else { return };
    let rel_file = file.strip_prefix(root_dir).unwrap_or(file).to_string_lossy().replace('\\', "/");
    let raw_stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("mod");
    let mod_region = if rel_file.starts_with("benches/") || raw_stem.starts_with("bench_") {
        "benches".to_string()
    } else if rel_file.starts_with("tests/") || raw_stem.starts_with("test_") {
        "tests".to_string()
    } else {
        raw_stem.to_string()
    };
    let raw_lines: Vec<&str> = src.lines().collect();
    let clean_lines = strip_comments_preserving_lines(&src);
    let mut brace_depth = 0i32;
    let mut impl_stack: Vec<(i32, String)> = Vec::new();
    let mut mod_stack: Vec<i32> = Vec::new();
    let mut cfg_test_depth: Option<i32> = Option::default();
    let mut pending_doc: Vec<String> = Vec::new();
    let mut pending_test = false;
    let mut pending_cfg_test = false;
    let mut i = 0usize;

    while i < clean_lines.len() {
        let raw_t = raw_lines.get(i).map(|s| s.trim()).unwrap_or("");
        if let Some(doc_l) = raw_t.strip_prefix("///") {
            if pending_doc.len() < 3 { pending_doc.push(doc_l.trim().to_string()); }
        }
        if raw_t.starts_with("#[test]") || raw_t.contains("::test]") { pending_test = true; }
        if raw_t.contains("cfg(test)") { pending_cfg_test = true; }

        let trimmed = clean_lines.get(i).map(|s| s.trim()).unwrap_or("");
        if let Some(rest) = trimmed.strip_prefix("use ") {
            if let Some((crate_seg, tail)) = rest.split_once("::") {
                let cname = crate_seg.trim().trim_start_matches("::");
                if !matches!(cname, "crate" | "self" | "super" | "std" | "core" | "alloc") {
                    let item = tail.trim_end_matches(';').split(|c| c == '{' || c == ';' || c == ' ').next().unwrap_or("").trim_end_matches("::");
                    if !item.is_empty() { lib_imports.entry(sanitize_id(cname)).or_default().push(item.to_string()); }
                }
            }
        }

        let cur_impl = impl_stack.last().map(|(_, nm)| nm.as_str());
        let at_mod_level = brace_depth == 0 || mod_stack.last().map(|d| brace_depth == *d).unwrap_or(false);
        let at_item = at_mod_level || impl_stack.last().map(|(d, _)| brace_depth == *d).unwrap_or(false);

        let mod_hdr = trimmed
            .strip_prefix("pub ")
            .or_else(|| trimmed.strip_prefix("pub(crate) "))
            .unwrap_or(trimmed);
        if at_mod_level && mod_hdr.starts_with("mod ") && trimmed.contains('{') {
            let opens = trimmed.matches('{').count() as i32;
            let closes = trimmed.matches('}').count() as i32;
            if opens > closes {
                let nd = brace_depth.saturating_add(1);
                mod_stack.push(nd);
                if pending_cfg_test && cfg_test_depth.is_none() {
                    cfg_test_depth = Some(nd);
                }
            }
            brace_depth = brace_depth.saturating_add(opens).saturating_sub(closes).max(0);
            pending_doc.clear();
            pending_test = false;
            pending_cfg_test = false;
            i = i.saturating_add(1);
            continue;
        }

        if at_mod_level && trimmed.starts_with("impl") {
            if let Some(target) = parse_impl_target(trimmed) {
                let opens = trimmed.matches('{').count() as i32;
                let closes = trimmed.matches('}').count() as i32;
                if opens > closes { impl_stack.push((brace_depth.saturating_add(1), target)); }
            }
            brace_depth = brace_depth.saturating_add(trimmed.matches('{').count() as i32).saturating_sub(trimmed.matches('}').count() as i32).max(0);
            pending_doc.clear();
            pending_test = false;
            pending_cfg_test = false;
            i = i.saturating_add(1);
            continue;
        }

        if at_mod_level && (trimmed.contains("struct ") || trimmed.contains("enum "))
            && (trimmed.starts_with("pub ") || trimmed.starts_with("pub(") || trimmed.starts_with("struct ") || trimmed.starts_with("enum "))
        {
            let is_struct = trimmed.contains("struct ");
            let kw = if is_struct { "struct " } else { "enum " };
            if let Some(pos) = trimmed.find(kw) {
                let after = trimmed.get(pos.saturating_add(kw.len())..).unwrap_or("").trim();
                let ne = after.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(after.len());
                let tname = after.get(..ne).unwrap_or("").to_string();
                if !tname.is_empty() && !project.type_defs.iter().any(|td| td.name == tname) {
                    let mut fields = Vec::new();
                    let mut variants = Vec::new();
                    if trimmed.contains('{') && !trimmed.contains('}') {
                        let mut j = i.saturating_add(1);
                        while j < clean_lines.len() && j < i.saturating_add(36) {
                            let fl = clean_lines.get(j).map(|s| s.trim()).unwrap_or("");
                            if fl.starts_with('}') { break; }
                            if is_struct {
                                if let Some((fnm, fty)) = fl.split_once(':') {
                                    let cn = fnm.trim().trim_start_matches("pub ").trim_start_matches("pub(crate) ").trim();
                                    if !cn.is_empty() && !cn.starts_with('#') {
                                        fields.push(StructField { name: cn.into(), type_name: fty.trim().trim_end_matches(',').into() });
                                    }
                                }
                            } else {
                                let vn = fl.trim_end_matches(',').split(|c| c == '(' || c == '{' || c == '=').next().unwrap_or("").trim();
                                if !vn.is_empty() && !vn.starts_with('#') {
                                    variants.push(EnumVariant { name: vn.into(), payload_type: Option::default() });
                                }
                            }
                            j = j.saturating_add(1);
                        }
                    }
                    let kind = if is_struct { TypeDefKind::Struct { fields } } else { TypeDefKind::Enum { variants } };
                    project.type_defs.push(TypeDef { name: tname, kind, doc: pending_doc.join(" ") });
                }
            }
            pending_doc.clear();
            pending_test = false;
        }

        if at_mod_level && (trimmed.starts_with("const ") || trimmed.starts_with("pub const ") || trimmed.starts_with("static ") || trimmed.starts_with("pub static ")) {
            if let Some((lhs, rhs)) = trimmed.split_once('=') {
                let kw = if lhs.contains("const ") { "const " } else { "static " };
                if let Some(pos) = lhs.find(kw) {
                    let after = lhs.get(pos.saturating_add(kw.len())..).unwrap_or("").trim();
                    if let Some((cname, cty)) = after.split_once(':') {
                        let cname = cname.trim().trim_start_matches("mut ").trim();
                        let id = sanitize_id(&format!("{mod_region}_{cname}"));
                        if !cname.is_empty() && seen_ids.insert(id.clone()) && project.nodes.len() < 300 {
                            let val = rhs.trim().trim_end_matches(';').trim().to_string();
                            let ty = cty.trim().to_string();
                            source_locs.insert(id.clone(), (file.to_path_buf(), i.saturating_add(1)));
                            project.nodes.push(Node {
                                id, label: cname.into(),
                                kind: NodeKind::Level0 { const_expr: val, value_type: ty.clone() },
                                marks: vec![Mark::role("Level0"), Mark::purity("Pure"), Mark::region(&mod_region)],
                                endpoint_role: EndpointRole::Internal, inputs: Vec::new(),
                                outputs: vec![Port { id: "out".into(), name: "val".into(), type_name: ty, marks: Vec::new() }],
                                doc: if pending_doc.is_empty() { format!("{rel_file}:{}", i.saturating_add(1)) } else { pending_doc.join(" ") },
                                body_hash: fnv1a_hex(trimmed), locked_spec: false,
                                lib_refs: Vec::new(), cross_project_refs: Vec::new(), lean_refs: Vec::new(), tests: Vec::new(),
                            });
                        }
                    }
                }
            }
            pending_doc.clear();
            pending_test = false;
        }

        let is_fn_start = at_item && is_rust_fn_header(trimmed);

        if is_fn_start {
            let start_line = i.saturating_add(1);
            let mut sig_buf = String::from(trimmed);
            let mut j = i;
            while !sig_buf.contains('{') && !sig_buf.contains(';') && j.saturating_add(1) < clean_lines.len() && j < i.saturating_add(12) {
                j = j.saturating_add(1);
                sig_buf.push(' ');
                sig_buf.push_str(clean_lines.get(j).map(|s| s.trim()).unwrap_or(""));
            }
            let mut body = String::new();
            let mut fn_end = j;
            if sig_buf.contains('{') {
                let mut bd = 0i32;
                for k in i..clean_lines.len() {
                    let lk = clean_lines.get(k).map(|s| s.as_str()).unwrap_or("");
                    if k >= j { body.push_str(lk); body.push('\n'); }
                    bd = bd.saturating_add(lk.matches('{').count() as i32).saturating_sub(lk.matches('}').count() as i32);
                    fn_end = k;
                    if k >= j && bd <= 0 { break; }
                }
            }
            if let Some((fn_name, is_pub, is_unsafe_sig, inputs, outputs)) = parse_fn_signature(&sig_buf) {
                let has_unsafe = is_unsafe_sig || body_has_unsafe_block(&body);
                let label = cur_impl.map(|imp| format!("{imp}::{fn_name}")).unwrap_or_else(|| fn_name.clone());
                let base_id = cur_impl.map(|imp| sanitize_id(&format!("{imp}_{fn_name}"))).unwrap_or_else(|| sanitize_id(&fn_name));
                let id = if seen_ids.contains(&base_id) { sanitize_id(&format!("{mod_region}_{base_id}_{start_line}")) } else { base_id };
                seen_ids.insert(id.clone());
                let in_test_mod = cfg_test_depth.map(|d| brace_depth >= d).unwrap_or(false);
                raw_fns.push(RawRustFn {
                    id, fn_name, label, module_region: mod_region.clone(), rel_file: rel_file.clone(),
                    abs_file: file.to_path_buf(), line: start_line, is_pub, is_unsafe: has_unsafe,
                    is_test: pending_test || in_test_mod,
                    doc: if pending_doc.is_empty() { format!("{rel_file}:{start_line}") } else { pending_doc.join(" ") },
                    inputs, outputs, body,
                });
            }
            pending_doc.clear();
            pending_test = false;
            pending_cfg_test = false;
            i = fn_end.saturating_add(1);
            continue;
        }

        if !trimmed.is_empty() && !trimmed.starts_with('#') { pending_doc.clear(); pending_test = false; pending_cfg_test = false; }
        brace_depth = brace_depth.saturating_add(trimmed.matches('{').count() as i32).saturating_sub(trimmed.matches('}').count() as i32).max(0);
        while impl_stack.last().map(|(d, _)| brace_depth < *d).unwrap_or(false) { let _ = impl_stack.pop(); }
        while mod_stack.last().map(|d| brace_depth < *d).unwrap_or(false) { let _ = mod_stack.pop(); }
        if cfg_test_depth.map(|d| brace_depth < d).unwrap_or(false) { cfg_test_depth = Option::default(); }
        i = i.saturating_add(1);
    }
}

#[axiom_zero(no_unsafe)]
pub fn parse_rust_path(path: &Path) -> Result<ParsedRustWorkspace, String> {
    let (root_dir, cargo_path, files) = if path.is_file() {
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name.eq_ignore_ascii_case("Cargo.toml") {
            let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
            let mut fs = Vec::new();
            collect_rs_files_limited(&dir, 6, 300, &mut fs);
            (dir, Some(path.to_path_buf()), fs)
        } else {
            let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
            let c1 = dir.join("Cargo.toml");
            let c2 = dir.parent().map(|p| p.join("Cargo.toml"));
            let cp = if c1.is_file() { Some(c1) } else { c2.filter(|p| p.is_file()) };
            (dir, cp, vec![path.to_path_buf()])
        }
    } else if path.is_dir() {
        let cp = Some(path.join("Cargo.toml")).filter(|p| p.is_file());
        let mut fs = Vec::new();
        collect_rs_files_limited(path, 6, 300, &mut fs);
        (path.to_path_buf(), cp, fs)
    } else {
        return Err(format!("Rust path does not exist: {}", path.display()));
    };

    if files.is_empty() {
        return Err(format!("No .rs files found in {}", path.display()));
    }

    let (pkg_opt, mut libs, linked_projects) = cargo_path
        .as_deref()
        .map(parse_cargo_toml)
        .unwrap_or_else(|| (Option::default(), Vec::new(), Vec::new()));

    let proj_name = pkg_opt.unwrap_or_else(|| {
        path.file_stem().and_then(|s| s.to_str()).unwrap_or("rust_project").to_string()
    });
    let mut project = SigilProject::new(&sanitize_id(&proj_name), &proj_name);
    project.strictness = StrictnessMode::Draft;
    project.linked_projects = linked_projects;

    let mut raw_fns: Vec<RawRustFn> = Vec::new();
    let mut source_locs: HashMap<String, (PathBuf, usize)> = HashMap::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut lib_imports: HashMap<String, Vec<String>> = HashMap::new();

    for file in &files {
        scan_rust_file(file, &root_dir, &mut project, &mut raw_fns, &mut source_locs, &mut seen_ids, &mut lib_imports);
    }

    let mut prod_fns: Vec<RawRustFn> = Vec::new();
    let mut test_fns: Vec<RawRustFn> = Vec::new();
    for rf in raw_fns {
        if rf.is_test { test_fns.push(rf); } else { prod_fns.push(rf); }
    }
    if prod_fns.len() > 2000 {
        let lib_tier = |p: &str| -> u8 {
            if p.starts_with("benches/") || p.starts_with("tests/") || p.starts_with("examples/") || p.starts_with("src/bin/") {
                0
            } else if p.starts_with("src/") || p.starts_with("crates/") {
                2
            } else {
                1
            }
        };
        prod_fns.sort_by(|a, b| {
            let ka = (lib_tier(&a.rel_file), a.is_unsafe as u8, if a.fn_name == "main" { 2u8 } else if a.is_pub { 1u8 } else { 0u8 }, a.body.len());
            let kb = (lib_tier(&b.rel_file), b.is_unsafe as u8, if b.fn_name == "main" { 2u8 } else if b.is_pub { 1u8 } else { 0u8 }, b.body.len());
            kb.cmp(&ka)
        });
        prod_fns.truncate(2000);
    }

    for lib in &mut libs {
        if let Some(items) = lib_imports.get(&lib.id) {
            let mut uniq: Vec<String> = items.clone();
            uniq.sort();
            uniq.dedup();
            for (oi, item) in uniq.into_iter().take(6).enumerate() {
                if !lib.objects.iter().any(|o| o.name == item) {
                    lib.objects.push(LibObject { name: item, level: oi.min(3), signature: format!("{}::*", lib.crate_name), is_pure_safe: lib.pure_allowed });
                }
            }
        }
    }
    project.libraries = libs;

    let mut name_to_id: HashMap<String, String> = HashMap::new();
    for n in &project.nodes { name_to_id.insert(n.label.clone(), n.id.clone()); }
    for rf in &prod_fns { name_to_id.entry(rf.fn_name.clone()).or_insert_with(|| rf.id.clone()); }

    let mut rust_anatomy: HashMap<String, RustFnAnatomy> = HashMap::with_capacity(prod_fns.len());
    for rf in &prod_fns {
        rust_anatomy.insert(rf.id.clone(), extract_rust_fn_anatomy(rf, &name_to_id));
    }

    for rf in &prod_fns {
        let mut marks = vec![Mark::region(&rf.module_region)];
        if rf.is_unsafe { marks.push(Mark::purity("Unsafe")); } else { marks.push(Mark::purity("Pure")); }
        let endpoint_role = if rf.fn_name == "main" { EndpointRole::EntryPoint } else if rf.is_pub { EndpointRole::PublicExport } else { EndpointRole::Internal };
        let mut lib_refs = Vec::new();
        for lib in &project.libraries {
            if rf.body.contains(&lib.crate_name) {
                if let Some(obj) = lib.objects.first() {
                    lib_refs.push(LibObjectRef { lib_id: lib.id.clone(), object_name: obj.name.clone(), level: obj.level });
                }
            }
        }
        let mut cross_project_refs = Vec::new();
        for lp in &project.linked_projects {
            let needle = lp.name.replace('-', "_");
            if needle.len() >= 2 && rf.body.contains(&needle) {
                cross_project_refs.push(CrossProjectRef { project_id: lp.id.clone(), object_name: lp.name.clone(), object_level: 1 });
            }
        }
        let mut tests = Vec::new();
        for tf in &test_fns {
            if tf.body.contains(&rf.fn_name) && tests.len() < 4 {
                tests.push(TestAttachment { id: tf.id.clone(), name: tf.fn_name.clone(), kind: TestKind::Unit, status: TestStatus::Pass });
            }
        }
        source_locs.insert(rf.id.clone(), (rf.abs_file.clone(), rf.line));
        project.nodes.push(Node {
            id: rf.id.clone(), label: rf.label.clone(),
            kind: NodeKind::Atom { atom_file: rf.rel_file.clone(), fn_name: rf.fn_name.clone() },
            marks, endpoint_role, inputs: rf.inputs.clone(), outputs: rf.outputs.clone(),
            doc: rf.doc.clone(), body_hash: fnv1a_hex(&rf.body), locked_spec: false,
            lib_refs, cross_project_refs, lean_refs: Vec::new(), tests,
        });
    }

    let mut adj: HashMap<String, HashSet<String>> = HashMap::new();
    let mut edge_seen: HashSet<(String, String)> = HashSet::new();
    let mut edge_idx = 0usize;
    let is_reachable = |start: &str, target: &str, g: &HashMap<String, HashSet<String>>| -> bool {
        let mut stack = vec![start.to_string()];
        let mut vis = HashSet::new();
        while let Some(cur) = stack.pop() {
            if cur == target { return true; }
            if vis.insert(cur.clone()) {
                if let Some(nbs) = g.get(&cur) { for nb in nbs { stack.push(nb.clone()); } }
            }
        }
        false
    };

    for rf in &prod_fns {
        let mut uniq_callees: HashSet<String> = HashSet::new();
        for tok in extract_identifiers(&rf.body) {
            if let Some(cid) = name_to_id.get(&tok) {
                if cid != &rf.id { uniq_callees.insert(cid.clone()); }
            }
        }
        let mut sorted: Vec<String> = uniq_callees.into_iter().collect();
        sorted.sort();
        for callee_id in sorted {
            if !edge_seen.insert((callee_id.clone(), rf.id.clone())) || is_reachable(&rf.id, &callee_id, &adj) {
                continue;
            }
            let (is_unsafe_c, is_branch_c, matched_ports) = {
                let Some(cn) = project.node(&callee_id) else { continue };
                let Some(caller_n) = project.node(&rf.id) else { continue };
                let u_flag = cn.is_unsafe();
                let b_flag = cn.outputs.first().map(|p| p.type_name.starts_with("Result") || p.type_name.starts_with("Option") || p.type_name == "bool").unwrap_or(false);
                let direct = cn.outputs.first().and_then(|op| {
                    caller_n.inputs.iter().find(|ip| ip.type_name == op.type_name).map(|ip| (op.id.clone(), ip.id.clone()))
                });
                (u_flag, b_flag, direct)
            };
            let (from_port, to_port) = if let Some((fp, tp)) = matched_ports {
                (fp, tp)
            } else {
                if let Some(cn) = project.node_mut(&callee_id) {
                    if !cn.outputs.iter().any(|p| p.id == "flow_out") {
                        cn.outputs.push(Port { id: "flow_out".into(), name: "flow".into(), type_name: "Flow".into(), marks: Vec::new() });
                    }
                }
                if let Some(caller_n) = project.node_mut(&rf.id) {
                    if !caller_n.inputs.iter().any(|p| p.id == "flow_in") {
                        caller_n.inputs.push(Port { id: "flow_in".into(), name: "flow".into(), type_name: "Flow".into(), marks: Vec::new() });
                    }
                }
                ("flow_out".to_string(), "flow_in".to_string())
            };
            let edge_kind = if is_unsafe_c {
                EdgeKind::UnsafeEffect
            } else if is_branch_c {
                EdgeKind::BranchOrError
            } else {
                EdgeKind::PureData
            };
            adj.entry(callee_id.clone()).or_default().insert(rf.id.clone());
            edge_idx = edge_idx.saturating_add(1);
            project.edges.push(Edge { id: format!("re_{edge_idx}"), from_node: callee_id, from_port, to_node: rf.id.clone(), to_port, edge_kind });
        }
    }

    let label = format!("RUST: {} ({} files, {} nodes, {} edges)", project.name, files.len(), project.nodes.len(), project.edges.len());
    Ok(ParsedRustWorkspace { project, root_dir, source_locs, rust_anatomy, label })
}

#[axiom_zero(no_unsafe)]
fn extract_clamp_inner(trimmed: &str) -> Option<String> {
    let pos = trimmed.find(".clamp(")?;
    let after = trimmed.get(pos.saturating_add(7)..)?;
    let mut depth = 1i32;
    let mut end_idx = 0usize;
    for (idx, ch) in after.char_indices() {
        if ch == '(' {
            depth = depth.saturating_add(1);
        } else if ch == ')' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                end_idx = idx;
                break;
            }
        }
    }
    if end_idx == 0 {
        return Option::default();
    }
    let inner = after.get(..end_idx)?.trim();
    if inner.is_empty() {
        Option::default()
    } else {
        Some(inner.to_string())
    }
}

#[axiom_zero(no_unsafe)]
fn scan_line_self_fields(
    trimmed: &str,
    fields: &mut Vec<RustFieldAccess>,
) -> Option<String> {
    let mut wrote_label: Option<String> = Option::default();
    let mut rest = trimmed;
    while let Some(pos) = rest.find("self.") {
        let left_ok = pos == 0
            || !rest
                .get(..pos)
                .and_then(|s| s.chars().last())
                .map(|c| c.is_ascii_alphanumeric() || c == '_')
                .unwrap_or(false);
        let after_dot = rest.get(pos.saturating_add(5)..).unwrap_or("");
        if left_ok {
            let name_end = after_dot
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(after_dot.len());
            let fname = after_dot.get(..name_end).unwrap_or("");
            let tail = after_dot.get(name_end..).unwrap_or("").trim_start();
            let is_valid = !fname.is_empty()
                && fname
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_alphabetic() || c == '_')
                    .unwrap_or(false);
            let is_method_call = tail.starts_with('(') || tail.starts_with("::<");
            if is_valid && !is_method_call {
                let is_assign = (tail.starts_with('=') && !tail.starts_with("=="))
                    || tail.starts_with("+=")
                    || tail.starts_with("-=")
                    || tail.starts_with("*=")
                    || tail.starts_with("/=")
                    || tail.starts_with("|=")
                    || tail.starts_with("&=")
                    || tail.starts_with("^=");
                let is_mut_method = tail.starts_with(".push(")
                    || tail.starts_with(".clear(")
                    || tail.starts_with(".insert(")
                    || tail.starts_with(".swap(")
                    || tail.starts_with(".copy_from_slice(")
                    || tail.starts_with(".fill(");
                let is_write = is_assign || is_mut_method;
                if is_write && wrote_label.is_none() {
                    wrote_label = Some(format!("self.{fname}"));
                }
                if let Some(existing) = fields.iter_mut().find(|f| f.name == fname) {
                    if is_write {
                        existing.is_write = true;
                    }
                } else if fields.len() < 8 {
                    fields.push(RustFieldAccess {
                        name: fname.to_string(),
                        is_write,
                    });
                }
            }
        }
        rest = after_dot;
    }
    wrote_label
}

#[axiom_zero(no_unsafe)]
fn short_clause(s: &str, max_len: usize) -> String {
    let cleaned: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let clipped = cleaned.split('{').next().unwrap_or(&cleaned).trim();
    clipped.chars().take(max_len).collect()
}

#[axiom_zero(no_unsafe)]
fn extract_rust_fn_anatomy(
    rf: &RawRustFn,
    name_to_id: &HashMap<String, String>,
) -> RustFnAnatomy {
    let mut loc = 0usize;
    let mut branches = 0usize;
    let mut loops = 0usize;
    let mut muts = 0usize;
    let mut clamps = 0usize;
    let mut unsafe_ops = 0usize;
    let mut call_count = 0usize;
    let mut ops: Vec<RustOpGate> = Vec::new();
    let mut self_fields: Vec<RustFieldAccess> = Vec::new();
    let mut clamp_bounds: Vec<String> = Vec::new();

    let push_gate = |ops: &mut Vec<RustOpGate>, kind: RustOpKind, label: String, tgt: Option<String>| {
        if ops.len() >= 10 {
            return;
        }
        if kind != RustOpKind::Call {
            if let Some(last) = ops.last() {
                if last.kind == kind && last.label == label {
                    return;
                }
            }
        }
        ops.push(RustOpGate {
            kind,
            label,
            target_node_id: tgt,
        });
    };

    for line in rf.body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        loc = loc.saturating_add(1);

        let wrote_field = scan_line_self_fields(trimmed, &mut self_fields);

        if body_has_unsafe_block(trimmed) || trimmed.contains("from_raw") || trimmed.contains("transmute") {
            unsafe_ops = unsafe_ops.saturating_add(1);
            let lbl = if trimmed.contains("from_raw") {
                "from_raw".to_string()
            } else if trimmed.contains("transmute") {
                "transmute".to_string()
            } else {
                "unsafe { ... }".to_string()
            };
            push_gate(&mut ops, RustOpKind::Unsafe, lbl, Option::default());
        }

        if let Some(bounds) = extract_clamp_inner(trimmed) {
            clamps = clamps.saturating_add(1);
            if clamp_bounds.len() < 6 && !clamp_bounds.contains(&bounds) {
                clamp_bounds.push(bounds.clone());
            }
            push_gate(&mut ops, RustOpKind::Clamp, format!("clamp({bounds})"), Option::default());
        } else if trimmed.contains("total_clamp") || trimmed.contains("total_div") {
            clamps = clamps.saturating_add(1);
            let lbl = if trimmed.contains("total_clamp") { "total_clamp" } else { "total_div" };
            push_gate(&mut ops, RustOpKind::Clamp, lbl.to_string(), Option::default());
        }

        let is_guard = (trimmed.starts_with("if ")
            && (trimmed.contains("return") || trimmed.contains("Err(") || trimmed.contains("break")))
            || trimmed.contains(".ok_or")
            || trimmed.contains('?');
        if is_guard {
            branches = branches.saturating_add(1);
            let lbl = if trimmed.starts_with("if ") {
                short_clause(trimmed, 24)
            } else {
                short_clause(trimmed, 22)
            };
            push_gate(&mut ops, RustOpKind::Guard, lbl, Option::default());
        } else if trimmed.starts_with("if ")
            || trimmed.contains(" if ")
            || trimmed.starts_with("match ")
            || trimmed.contains(" match ")
        {
            branches = branches.saturating_add(1);
            push_gate(&mut ops, RustOpKind::Branch, short_clause(trimmed, 24), Option::default());
        }

        if trimmed.starts_with("for ")
            || trimmed.starts_with("while ")
            || trimmed == "loop {"
            || trimmed.starts_with("loop ")
            || trimmed.contains(".iter(")
            || trimmed.contains(".iter_mut(")
        {
            loops = loops.saturating_add(1);
            let lbl = if trimmed.contains(".iter_mut(") {
                ".iter_mut()".to_string()
            } else if trimmed.contains(".iter(") {
                ".iter()".to_string()
            } else {
                short_clause(trimmed, 24)
            };
            push_gate(&mut ops, RustOpKind::Loop, lbl, Option::default());
        }

        if let Some(wf) = wrote_field {
            muts = muts.saturating_add(1);
            push_gate(&mut ops, RustOpKind::Mut, format!("{wf} ="), Option::default());
        } else if trimmed.contains(".push(")
            || trimmed.contains(".insert(")
            || trimmed.contains(".copy_from_slice(")
            || trimmed.contains(".fill(")
        {
            muts = muts.saturating_add(1);
            push_gate(&mut ops, RustOpKind::Mut, short_clause(trimmed, 22), Option::default());
        }

        for tok in extract_identifiers(trimmed) {
            if let Some(cid) = name_to_id.get(&tok) {
                if cid != &rf.id {
                    call_count = call_count.saturating_add(1);
                    let lbl = format!("{tok}()");
                    let dup_call = ops
                        .iter()
                        .any(|g| g.kind == RustOpKind::Call && g.target_node_id.as_deref() == Some(cid.as_str()));
                    if !dup_call {
                        push_gate(&mut ops, RustOpKind::Call, lbl, Some(cid.clone()));
                    }
                }
            }
        }
    }

    if rf.is_unsafe && unsafe_ops == 0 {
        unsafe_ops = 1;
        if ops.len() >= 10 {
            let _ = ops.pop();
        }
        ops.insert(
            0,
            RustOpGate {
                kind: RustOpKind::Unsafe,
                label: "unsafe fn".to_string(),
                target_node_id: Option::default(),
            },
        );
    }

    RustFnAnatomy {
        loc: loc.max(1),
        branches,
        loops,
        muts,
        clamps,
        unsafe_ops,
        call_count,
        ops,
        self_fields,
        clamp_bounds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_rust_crate_sigil_ir() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(|p| p.parent()).expect("workspace root");
        let ir_dir = root.join("crates").join("sigil-ir");
        assert!(is_rust_path(&ir_dir));
        let parsed = parse_rust_path(&ir_dir).expect("parse sigil-ir crate");
        assert_eq!(parsed.project.name, "sigil-ir");
        assert!(parsed.project.nodes.len() >= 10);
        assert!(!parsed.project.edges.is_empty());
        assert!(!parsed.project.type_defs.is_empty());
        assert!(!parsed.project.libraries.is_empty());
    }

    #[test]
    fn extracts_rust_fn_anatomy_fields_clamps_and_calls() {
        let rf = RawRustFn {
            id: "Engine_step".to_string(),
            fn_name: "step".to_string(),
            label: "Engine::step".to_string(),
            module_region: "engine".to_string(),
            rel_file: "src/engine.rs".to_string(),
            abs_file: PathBuf::from("src/engine.rs"),
            line: 10,
            is_pub: true,
            is_unsafe: false,
            is_test: false,
            doc: String::new(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            body: "\
if self.weights.is_empty() { return 0.0; }
for w in self.weights.iter() {
    let x = w.clamp(0.0, 8.0);
    self.acc += helper_dot(x);
}
self.tau = unsafe { raw_ptr_read() };
"
            .to_string(),
        };
        let mut map = HashMap::new();
        map.insert("helper_dot".to_string(), "helper_dot".to_string());
        let an = extract_rust_fn_anatomy(&rf, &map);
        assert!(an.loc >= 6);
        assert!(an.branches >= 1);
        assert!(an.loops >= 1);
        assert!(an.muts >= 2);
        assert_eq!(an.clamps, 1);
        assert_eq!(an.clamp_bounds, vec!["0.0, 8.0".to_string()]);
        assert_eq!(an.unsafe_ops, 1);
        assert_eq!(an.call_count, 1);
        assert!(an.self_fields.iter().any(|f| f.name == "weights" && !f.is_write));
        assert!(an.self_fields.iter().any(|f| f.name == "tau" && f.is_write));
        assert!(an.ops.iter().any(|g| g.kind == RustOpKind::Call && g.target_node_id.as_deref() == Some("helper_dot")));
    }
}



