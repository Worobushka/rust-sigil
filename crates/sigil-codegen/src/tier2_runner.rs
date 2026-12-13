use crate::combinators::{is_slice_type, rust_port_type, sanitize_ident};
use crate::rust_emit::emit_rust_crate;
use axiom_zero::axiom_zero;
use serde::{Deserialize, Serialize};
use sigil_ir::{
    ContainerForm, MarkCategory, Node, NodeKind, SigilProject, TestKind, TestStatus,
    analyze_scope, save_probes,
};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tier2Report {
    pub passed: bool,
    pub ticks: usize,
    pub deterministic_passed: bool,
    pub deterministic_hash: String,
    pub total_fuzz_passed: bool,
    pub total_fuzz_checked_nodes: Vec<String>,
    pub total_fuzz_failures: Vec<String>,
    pub shadow_diff_passed: bool,
    pub shadow_diff_max_delta: f64,
    pub avg_step_us: f64,
    pub budget_passed: bool,
    pub data_probes: BTreeMap<String, String>,
}

#[axiom_zero(no_unsafe)]
fn is_f64_port(p: &sigil_ir::Port) -> bool {
    p.type_name.trim() == "f64"
}

#[axiom_zero(no_unsafe)]
fn wrap_f64_expr(pkg: &str, p: &sigil_ir::Port, expr: &str) -> String {
    if p.marks.iter().any(|m| m.category == MarkCategory::Domain) {
        format!("{pkg}::types::{}({expr})", rust_port_type(p))
    } else {
        expr.to_string()
    }
}

#[axiom_zero(no_unsafe)]
fn unwrap_f64_expr(p: &sigil_ir::Port, expr: &str) -> String {
    if p.marks.iter().any(|m| m.category == MarkCategory::Domain) {
        format!("({expr}).0")
    } else {
        expr.to_string()
    }
}

#[axiom_zero(no_unsafe)]
fn node_ext_call_path(pkg: &str, node: &Node) -> String {
    match &node.kind {
        NodeKind::Level0 { .. } => format!("{pkg}::level0::{}", sanitize_ident(&node.id)),
        NodeKind::Atom { fn_name, .. } | NodeKind::TypeAdapter { fn_name, .. } => {
            format!("{pkg}::atoms::{}::{}", sanitize_ident(&node.id), sanitize_ident(fn_name))
        }
        NodeKind::Composite { .. } => format!("{pkg}::composites::comp_{}", sanitize_ident(&node.id)),
    }
}

#[axiom_zero(no_unsafe)]
fn emit_tier2_harness_rs(project: &SigilProject, ticks: usize) -> String {
    let pkg = format!("sigil_gen_{}", sanitize_ident(&project.id));
    let analysis = analyze_scope(&project.nodes, &project.edges, &[]);
    let node_map: HashMap<&str, &Node> = project.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let ticks = ticks.clamp(1, 2000);

    let mut out = String::with_capacity(8192);
    let _ = writeln!(out, "// AUTO-GENERATED TIER-2 VERIFICATION HARNESS. DO NOT EDIT.");
    let _ = writeln!(out, "#![allow(dead_code, unused_imports, unused_variables, clippy::clone_on_copy)]");
    let _ = writeln!(out, "use std::time::Instant;\n");

    let _ = writeln!(
        out,
        r#"fn fnv1a_update(mut h: u64, s: &str) -> u64 {{
    for b in s.bytes() {{
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }}
    h
}}

fn json_esc(s: &str) -> String {{
    let mut r = String::with_capacity(s.len() + 8);
    for ch in s.chars() {{
        match ch {{
            '"' => r.push_str("\\\""),
            '\\' => r.push_str("\\\\"),
            '\n' => r.push_str("\\n"),
            '\r' => r.push_str("\\r"),
            '\t' => r.push_str("\\t"),
            c if c.is_control() => r.push(' '),
            c => r.push(c),
        }}
    }}
    r
}}

fn main() {{
    let ticks: usize = {ticks};
    let t0 = Instant::now();
    let mut hash_a: u64 = 14695981039346656037;
    for _ in 0..ticks {{
        let out = {pkg}::run_graph();
        let dbg = format!("{{:?}}", out);
        hash_a = fnv1a_update(hash_a, &dbg);
    }}
    let elapsed_us = t0.elapsed().as_secs_f64() * 1_000_000.0;
    let avg_step_us = elapsed_us / (ticks.max(1) as f64);

    let mut hash_b: u64 = 14695981039346656037;
    for _ in 0..ticks {{
        let out = {pkg}::run_graph();
        let dbg = format!("{{:?}}", out);
        hash_b = fnv1a_update(hash_b, &dbg);
    }}
    let det_passed = hash_a == hash_b;
    let budget_passed = avg_step_us < 25_000.0;

    // Live Data Probes for every root node
    let mut probes: Vec<(&str, String)> = Vec::new();"#
    );

    for nid in &analysis.topo_order {
        let Some(&n) = node_map.get(nid.as_str()) else { continue };
        let var = format!("v_{}", sanitize_ident(&n.id));
        let call = node_ext_call_path(&pkg, n);
        if n.is_level0() {
            let _ = writeln!(out, "    let {var} = {call}();");
        } else {
            let mut args: Vec<String> = Vec::with_capacity(n.inputs.len());
            for inp in &n.inputs {
                let target_is_slice = is_slice_type(&rust_port_type(inp));
                if let Some(edge) = project
                    .edges
                    .iter()
                    .find(|e| e.to_node == n.id && e.to_port == inp.id)
                {
                    let src_var = format!("v_{}", sanitize_ident(&edge.from_node));
                    let val_expr = if let Some(&src_n) = node_map.get(edge.from_node.as_str()) {
                        if src_n.outputs.len() >= 2 {
                            let idx = src_n
                                .outputs
                                .iter()
                                .position(|p| p.id == edge.from_port)
                                .unwrap_or(0);
                            format!("{src_var}.{idx}")
                        } else {
                            src_var
                        }
                    } else {
                        src_var
                    };
                    if target_is_slice {
                        args.push(format!("&{val_expr}"));
                    } else {
                        args.push(format!("{val_expr}.clone()"));
                    }
                }
            }
            let _ = writeln!(out, "    let {var} = {call}({});", args.join(", "));
        }
        let _ = writeln!(out, "    probes.push((\"{}\", format!(\"{{:?}}\", {var})));", n.id);
    }

    // #Total auto-fuzzing for pure/total f64 & &[f64] atoms
    let _ = writeln!(out, "\n    // #Total Auto-Fuzzing (0.0, -0.0, NaN, +-Inf, +-1e308, empty slice)");
    let _ = writeln!(out, "    let mut fuzz_checked: Vec<&str> = Vec::new();");
    let _ = writeln!(out, "    let mut fuzz_failed: Vec<&str> = Vec::new();");
    let _ = writeln!(
        out,
        "    let extreme_vals: [f64; 7] = [0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e308, -1e308];"
    );

    for n in &project.nodes {
        let is_leaf = matches!(n.kind, NodeKind::Atom { .. } | NodeKind::TypeAdapter { .. });
        if !is_leaf || n.inputs.is_empty() || n.outputs.len() != 1 {
            continue;
        }
        let Some(out_p) = n.outputs.first() else { continue };
        let call = node_ext_call_path(&pkg, n);

        let all_f64_in = n.inputs.iter().all(is_f64_port);
        let single_slice_f64 = n.inputs.len() == 1
            && n.inputs
                .first()
                .map(|p| p.type_name.trim() == "&[f64]")
                .unwrap_or(false);

        if all_f64_in && is_f64_port(out_p) {
            let _ = writeln!(out, "    fuzz_checked.push(\"{}\");", n.id);
            let _ = writeln!(out, "    {{");
            let _ = writeln!(out, "        let mut node_ok = true;");
            let _ = writeln!(out, "        for &fv in &extreme_vals {{");
            let arg_list = n
                .inputs
                .iter()
                .map(|ip| wrap_f64_expr(&pkg, ip, "fv"))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(out, "            let _r = {call}({arg_list});");
            let check_val = unwrap_f64_expr(out_p, "_r");
            let _ = writeln!(out, "            if !({check_val}).is_finite() {{ node_ok = false; }}");
            let _ = writeln!(out, "        }}");
            let _ = writeln!(out, "        if !node_ok {{ fuzz_failed.push(\"{}\"); }}", n.id);
            let _ = writeln!(out, "    }}");
        } else if single_slice_f64 && is_f64_port(out_p) {
            let _ = writeln!(out, "    fuzz_checked.push(\"{}\");", n.id);
            let _ = writeln!(out, "    {{");
            let _ = writeln!(out, "        let cases: [&[f64]; 3] = [&[], &[0.0, -0.0], &[f64::NAN, f64::INFINITY]];");
            let _ = writeln!(out, "        let mut node_ok = true;");
            let _ = writeln!(out, "        for c in cases {{");
            let _ = writeln!(out, "            let _r = {call}(c);");
            let check_val = unwrap_f64_expr(out_p, "_r");
            let _ = writeln!(out, "            if !({check_val}).is_finite() {{ node_ok = false; }}");
            let _ = writeln!(out, "        }}");
            let _ = writeln!(out, "        if !node_ok {{ fuzz_failed.push(\"{}\"); }}", n.id);
            let _ = writeln!(out, "    }}");
        }
    }

    // ShadowDiff container verification
    let _ = writeln!(out, "\n    let mut shadow_max_delta: f64 = 0.0;");
    for c in &project.containers {
        if c.form == ContainerForm::ShadowDiffContainer && c.members.len() >= 2 {
            if let (Some(a_id), Some(b_id)) = (c.members.first(), c.members.get(1)) {
                if let (Some(&na), Some(&nb)) = (node_map.get(a_id.as_str()), node_map.get(b_id.as_str())) {
                    if na.inputs.len() == 1
                        && nb.inputs.len() == 1
                        && na.outputs.len() == 1
                        && nb.outputs.len() == 1
                    {
                        if let (Some(ia), Some(oa), Some(ib), Some(ob)) = (
                            na.inputs.first(),
                            na.outputs.first(),
                            nb.inputs.first(),
                            nb.outputs.first(),
                        ) {
                            if is_f64_port(ia) && is_f64_port(oa) && is_f64_port(ib) && is_f64_port(ob) {
                                let ca = node_ext_call_path(&pkg, na);
                                let cb = node_ext_call_path(&pkg, nb);
                                let aa = wrap_f64_expr(&pkg, ia, "x");
                                let ab = wrap_f64_expr(&pkg, ib, "x");
                                let ra = unwrap_f64_expr(oa, &format!("{ca}({aa})"));
                                let rb = unwrap_f64_expr(ob, &format!("{cb}({ab})"));
                                let _ = writeln!(out, "    for step in 0..100usize {{");
                                let _ = writeln!(out, "        let x = -1.0 + 2.0 * (step as f64) / 99.0;");
                                let _ = writeln!(out, "        let d = (({ra}) - ({rb})).abs();");
                                let _ = writeln!(out, "        if d > shadow_max_delta {{ shadow_max_delta = d; }}");
                                let _ = writeln!(out, "    }}");
                            }
                        }
                    }
                }
            }
        }
    }
    let _ = writeln!(out, "    let shadow_passed = shadow_max_delta <= 1e-6;");
    let _ = writeln!(out, "    let fuzz_passed = fuzz_failed.is_empty();");
    let _ = writeln!(out, "    let all_passed = det_passed && fuzz_passed && shadow_passed && budget_passed;\n");

    out.push_str(
        r#"    print!("{{\"passed\":{},\"ticks\":{},\"deterministicPassed\":{},\"deterministicHash\":\"{:016x}\",\"totalFuzzPassed\":{},\"totalFuzzCheckedNodes\":[", all_passed, ticks, det_passed, hash_a, fuzz_passed);
    for (i, n) in fuzz_checked.iter().enumerate() {
        if i > 0 { print!(","); }
        print!("\"{}\"", json_esc(n));
    }
    print!("],\"totalFuzzFailures\":[");
    for (i, n) in fuzz_failed.iter().enumerate() {
        if i > 0 { print!(","); }
        print!("\"{}\"", json_esc(n));
    }
    print!("],\"shadowDiffPassed\":{},\"shadowDiffMaxDelta\":{:.9},\"avgStepUs\":{:.3},\"budgetPassed\":{},\"dataProbes\":{{", shadow_passed, shadow_max_delta, avg_step_us, budget_passed);
    for (i, (k, v)) in probes.iter().enumerate() {
        if i > 0 { print!(","); }
        print!("\"{}\":\"{}\"", json_esc(k), json_esc(v));
    }
    println!("}}}}");
}
"#,
    );

    out
}

#[axiom_zero(no_unsafe)]
fn update_tests_from_tier2_rec(nodes: &mut [Node], rep: &Tier2Report) {
    for n in nodes.iter_mut() {
        let fuzz_failed = rep.total_fuzz_failures.iter().any(|f| f == &n.id);
        for t in n.tests.iter_mut() {
            t.status = match t.kind {
                TestKind::Unit => {
                    if rep.passed { TestStatus::Pass } else { TestStatus::Fail }
                }
                TestKind::TotalFuzz => {
                    if !fuzz_failed { TestStatus::Pass } else { TestStatus::Fail }
                }
                TestKind::Deterministic => {
                    if rep.deterministic_passed { TestStatus::Pass } else { TestStatus::Fail }
                }
                TestKind::ShadowDiff => {
                    if rep.shadow_diff_passed { TestStatus::Pass } else { TestStatus::Fail }
                }
            };
        }
        if let NodeKind::Composite { inner_nodes, .. } = &mut n.kind {
            update_tests_from_tier2_rec(inner_nodes, rep);
        }
    }
}

/// Runs Tier-2 streaming verification (deterministic ticks, #Total fuzzing, ShadowDiff, #Budget & live Data Probes),
/// persists `.sigil/probes.json`, and updates `TestAttachment` statuses in `project`.
#[axiom_zero(no_unsafe)]
pub fn run_tier2_stream_verify(
    project: &mut SigilProject,
    project_dir: &Path,
    ticks: usize,
) -> Result<Tier2Report, String> {
    let gen_dir = emit_rust_crate(project, project_dir)?;
    let bin_dir = gen_dir.join("src").join("bin");
    std::fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("Failed to create {}: {e}", bin_dir.display()))?;

    let harness_src = emit_tier2_harness_rs(project, ticks);
    let harness_path = bin_dir.join("sigil_tier2_harness.rs");
    std::fs::write(&harness_path, harness_src)
        .map_err(|e| format!("Failed to write {}: {e}", harness_path.display()))?;

    let mut cmd = Command::new("cargo");
    cmd.args(["run", "--quiet", "--bin", "sigil_tier2_harness"])
        .current_dir(&gen_dir);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let out = cmd
        .output()
        .map_err(|e| format!("Failed to run Tier-2 harness in {}: {e}", gen_dir.display()))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("Tier-2 harness failed: {stderr}"));
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let json_line = stdout
        .lines()
        .rev()
        .find(|l| l.trim().starts_with('{'))
        .ok_or_else(|| format!("Tier-2 harness produced no JSON output: {stdout}"))?;

    let report: Tier2Report = serde_json::from_str(json_line.trim())
        .map_err(|e| format!("Failed to parse Tier-2 JSON: {e} (raw: {json_line})"))?;

    update_tests_from_tier2_rec(&mut project.nodes, &report);
    let _ = save_probes(project_dir, &report.data_probes);

    Ok(report)
}
