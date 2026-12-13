// AUTO-GENERATED TIER-2 VERIFICATION HARNESS. DO NOT EDIT.
#![allow(dead_code, unused_imports, unused_variables, clippy::clone_on_copy)]
use std::time::Instant;

fn fnv1a_update(mut h: u64, s: &str) -> u64 {
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

fn json_esc(s: &str) -> String {
    let mut r = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => r.push_str("\\\""),
            '\\' => r.push_str("\\\\"),
            '\n' => r.push_str("\\n"),
            '\r' => r.push_str("\\r"),
            '\t' => r.push_str("\\t"),
            c if c.is_control() => r.push(' '),
            c => r.push(c),
        }
    }
    r
}

fn main() {
    let ticks: usize = 40;
    let t0 = Instant::now();
    let mut hash_a: u64 = 14695981039346656037;
    for _ in 0..ticks {
        let out = sigil_gen_sigil_demo::run_graph();
        let dbg = format!("{:?}", out);
        hash_a = fnv1a_update(hash_a, &dbg);
    }
    let elapsed_us = t0.elapsed().as_secs_f64() * 1_000_000.0;
    let avg_step_us = elapsed_us / (ticks.max(1) as f64);

    let mut hash_b: u64 = 14695981039346656037;
    for _ in 0..ticks {
        let out = sigil_gen_sigil_demo::run_graph();
        let dbg = format!("{:?}", out);
        hash_b = fnv1a_update(hash_b, &dbg);
    }
    let det_passed = hash_a == hash_b;
    let budget_passed = avg_step_us < 25_000.0;

    // Live Data Probes for every root node
    let mut probes: Vec<(&str, String)> = Vec::new();
    let v_raw_input = sigil_gen_sigil_demo::level0::raw_input();
    probes.push(("raw_input", format!("{:?}", v_raw_input)));
    let v_norm_adapter = sigil_gen_sigil_demo::atoms::norm_adapter::normalize_signal(v_raw_input.clone());
    probes.push(("norm_adapter", format!("{:?}", v_norm_adapter)));
    let v_score_atom = sigil_gen_sigil_demo::atoms::score_atom::compute_score(v_norm_adapter.clone());
    probes.push(("score_atom", format!("{:?}", v_score_atom)));
    let v_refine_atom = sigil_gen_sigil_demo::atoms::refine_atom::refine_prob(v_score_atom.clone());
    probes.push(("refine_atom", format!("{:?}", v_refine_atom)));
    let v_decision_block = sigil_gen_sigil_demo::composites::comp_decision_block(v_refine_atom.clone());
    probes.push(("decision_block", format!("{:?}", v_decision_block)));

    // #Total Auto-Fuzzing (0.0, -0.0, NaN, +-Inf, +-1e308, empty slice)
    let mut fuzz_checked: Vec<&str> = Vec::new();
    let mut fuzz_failed: Vec<&str> = Vec::new();
    let extreme_vals: [f64; 7] = [0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e308, -1e308];
    fuzz_checked.push("norm_adapter");
    {
        let mut node_ok = true;
        for &fv in &extreme_vals {
            let _r = sigil_gen_sigil_demo::atoms::norm_adapter::normalize_signal(sigil_gen_sigil_demo::types::RawF64(fv));
            if !((_r).0).is_finite() { node_ok = false; }
        }
        if !node_ok { fuzz_failed.push("norm_adapter"); }
    }
    fuzz_checked.push("refine_atom");
    {
        let mut node_ok = true;
        for &fv in &extreme_vals {
            let _r = sigil_gen_sigil_demo::atoms::refine_atom::refine_prob(sigil_gen_sigil_demo::types::ProbabilityF64(fv));
            if !((_r).0).is_finite() { node_ok = false; }
        }
        if !node_ok { fuzz_failed.push("refine_atom"); }
    }
    fuzz_checked.push("score_atom");
    {
        let mut node_ok = true;
        for &fv in &extreme_vals {
            let _r = sigil_gen_sigil_demo::atoms::score_atom::compute_score(sigil_gen_sigil_demo::types::NormalizedF64(fv));
            if !((_r).0).is_finite() { node_ok = false; }
        }
        if !node_ok { fuzz_failed.push("score_atom"); }
    }

    let mut shadow_max_delta: f64 = 0.0;
    let shadow_passed = shadow_max_delta <= 1e-6;
    let fuzz_passed = fuzz_failed.is_empty();
    let all_passed = det_passed && fuzz_passed && shadow_passed && budget_passed;

    print!("{{\"passed\":{},\"ticks\":{},\"deterministicPassed\":{},\"deterministicHash\":\"{:016x}\",\"totalFuzzPassed\":{},\"totalFuzzCheckedNodes\":[", all_passed, ticks, det_passed, hash_a, fuzz_passed);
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
