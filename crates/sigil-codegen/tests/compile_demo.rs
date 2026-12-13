use sigil_codegen::{compile_project_dir, emit_lean_contracts, run_tier2_stream_verify};
use sigil_ir::load_project;
use std::path::Path;

#[test]
fn compiles_demo_projects_to_valid_rust_with_tier0_and_tier1() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");

    for rel in [
        "examples/sigil-math-ext",
        "examples/sigil-signal-ext",
        "examples/sigil-demo",
        "examples/sigil-telemetry",
    ] {
        let dir = root.join(rel);
        let rep = compile_project_dir(&dir, true).expect("compile_project_dir failed");
        assert!(
            rep.tier0.passed,
            "Tier-0 failed for {rel}: {:?}",
            rep.tier0.diagnostics
        );
        let t1 = rep.tier1.as_ref().expect("tier1 report present");
        assert!(
            t1.passed,
            "Tier-1 cargo check failed for {rel}: {:?}",
            t1.diagnostics
        );
        assert!(rep.success);
    }

    let ext_rs = std::fs::read_to_string(
        root.join("examples/sigil-telemetry/generated/src/externals.rs"),
    )
    .expect("read generated externals.rs");
    assert!(ext_rs.contains("pub fn math_ext_cayley_step"));
    assert!(ext_rs.contains("pub fn signal_ext_window_smooth"));

    // Tier-2 streaming verification + #Total extreme-value fuzzing + live Data Probes
    for rel in ["examples/sigil-demo", "examples/sigil-telemetry"] {
        let dir = root.join(rel);
        let mut proj = load_project(&dir).expect("load project for tier2");
        let t2 = run_tier2_stream_verify(&mut proj, &dir, 40).expect("run_tier2_stream_verify");
        assert!(t2.passed, "Tier-2 failed for {rel}: {t2:?}");
        assert!(t2.deterministic_passed);
        assert!(t2.total_fuzz_passed, "Total fuzz failures for {rel}: {:?}", t2.total_fuzz_failures);
        assert!(!t2.total_fuzz_checked_nodes.is_empty());
        assert!(!t2.data_probes.is_empty());
    }

    // Lean 4 contract backend check on examples/sigil-telemetry
    let tel_dir = root.join("examples/sigil-telemetry");
    let mut tel_proj = load_project(&tel_dir).expect("load telemetry");
    let lean_rep = emit_lean_contracts(&mut tel_proj, &tel_dir, false).expect("emit_lean_contracts");
    assert_eq!(lean_rep.emitted_theorems, 10);
    assert!(lean_rep.emitted_types >= 6);
    let lean_txt = std::fs::read_to_string(&lean_rep.lean_file).expect("read generated lean");
    assert!(lean_txt.contains("structure TelemetryBatch where"));
    assert!(lean_txt.contains("inductive RiskVerdict where"));
    assert!(lean_txt.contains("theorem verdict_gate_contract"));
}