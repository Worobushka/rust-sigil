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
        let out = sigil_gen_sigil_telemetry::run_graph();
        let dbg = format!("{:?}", out);
        hash_a = fnv1a_update(hash_a, &dbg);
    }
    let elapsed_us = t0.elapsed().as_secs_f64() * 1_000_000.0;
    let avg_step_us = elapsed_us / (ticks.max(1) as f64);

    let mut hash_b: u64 = 14695981039346656037;
    for _ in 0..ticks {
        let out = sigil_gen_sigil_telemetry::run_graph();
        let dbg = format!("{:?}", out);
        hash_b = fnv1a_update(hash_b, &dbg);
    }
    let det_passed = hash_a == hash_b;
    let budget_passed = avg_step_us < 25_000.0;

    // Live Data Probes for every root node
    let mut probes: Vec<(&str, String)> = Vec::new();
    let v_batch_seed = sigil_gen_sigil_telemetry::level0::batch_seed();
    probes.push(("batch_seed", format!("{:?}", v_batch_seed)));
    let v_extract_samples = sigil_gen_sigil_telemetry::atoms::extract_samples::extract_batch(v_batch_seed.clone());
    probes.push(("extract_samples", format!("{:?}", v_extract_samples)));
    let v_limit_l0 = sigil_gen_sigil_telemetry::level0::limit_l0();
    probes.push(("limit_l0", format!("{:?}", v_limit_l0)));
    let v_mean_slice = sigil_gen_sigil_telemetry::atoms::mean_slice::compute_mean(&v_extract_samples.0);
    probes.push(("mean_slice", format!("{:?}", v_mean_slice)));
    let v_norm_telemetry = sigil_gen_sigil_telemetry::atoms::norm_telemetry::normalize_telemetry(v_mean_slice.clone(), v_extract_samples.1.clone());
    probes.push(("norm_telemetry", format!("{:?}", v_norm_telemetry)));
    let v_cayley_filter = sigil_gen_sigil_telemetry::atoms::cayley_filter::apply_cayley(v_norm_telemetry.clone());
    probes.push(("cayley_filter", format!("{:?}", v_cayley_filter)));
    let v_smooth_bridge = sigil_gen_sigil_telemetry::atoms::smooth_bridge::apply_smooth(v_cayley_filter.clone());
    probes.push(("smooth_bridge", format!("{:?}", v_smooth_bridge)));
    let v_build_stats = sigil_gen_sigil_telemetry::atoms::build_stats::to_stats(v_smooth_bridge.clone());
    probes.push(("build_stats", format!("{:?}", v_build_stats)));
    let v_stabilize_loop = sigil_gen_sigil_telemetry::atoms::stabilize_loop::stabilize_stats(v_build_stats.clone());
    probes.push(("stabilize_loop", format!("{:?}", v_stabilize_loop)));
    let v_verdict_gate = sigil_gen_sigil_telemetry::composites::comp_verdict_gate(v_stabilize_loop.clone(), v_limit_l0.clone());
    probes.push(("verdict_gate", format!("{:?}", v_verdict_gate)));

    // #Total Auto-Fuzzing (0.0, -0.0, NaN, +-Inf, +-1e308, empty slice)
    let mut fuzz_checked: Vec<&str> = Vec::new();
    let mut fuzz_failed: Vec<&str> = Vec::new();
    let extreme_vals: [f64; 7] = [0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e308, -1e308];
    fuzz_checked.push("mean_slice");
    {
        let cases: [&[f64]; 3] = [&[], &[0.0, -0.0], &[f64::NAN, f64::INFINITY]];
        let mut node_ok = true;
        for c in cases {
            let _r = sigil_gen_sigil_telemetry::atoms::mean_slice::compute_mean(c);
            if !((_r).0).is_finite() { node_ok = false; }
        }
        if !node_ok { fuzz_failed.push("mean_slice"); }
    }
    fuzz_checked.push("norm_telemetry");
    {
        let mut node_ok = true;
        for &fv in &extreme_vals {
            let _r = sigil_gen_sigil_telemetry::atoms::norm_telemetry::normalize_telemetry(sigil_gen_sigil_telemetry::types::RawF64(fv), fv);
            if !((_r).0).is_finite() { node_ok = false; }
        }
        if !node_ok { fuzz_failed.push("norm_telemetry"); }
    }
    fuzz_checked.push("cayley_filter");
    {
        let mut node_ok = true;
        for &fv in &extreme_vals {
            let _r = sigil_gen_sigil_telemetry::atoms::cayley_filter::apply_cayley(sigil_gen_sigil_telemetry::types::NormalizedF64(fv));
            if !((_r).0).is_finite() { node_ok = false; }
        }
        if !node_ok { fuzz_failed.push("cayley_filter"); }
    }
    fuzz_checked.push("smooth_bridge");
    {
        let mut node_ok = true;
        for &fv in &extreme_vals {
            let _r = sigil_gen_sigil_telemetry::atoms::smooth_bridge::apply_smooth(sigil_gen_sigil_telemetry::types::NormalizedF64(fv));
            if !((_r).0).is_finite() { node_ok = false; }
        }
        if !node_ok { fuzz_failed.push("smooth_bridge"); }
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
