pub mod protocol;
pub mod tools;

pub use protocol::{studio_tool_definitions, try_dispatch_studio_tool};
pub use tools::{
    AtomPatchResult, WorkZoneNodeSlice, WorkZoneSliceReport, apply_atom_patch,
    build_workzone_slice, get_pins_json, load_breaker, resolve_pin_json, save_breaker,
    emit_lean_contracts_json, run_plugins_json, verify_tier0_json, verify_tier2_json,
};

#[cfg(test)]
mod tests {
    use super::*;
    use sigil_ir::{AgentPin, PinBoard, PinStatus, PinTag, save_pins};
    use std::path::PathBuf;

    fn copy_demo_to_temp(tag: &str) -> PathBuf {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .expect("workspace root");
        let src_demo = root.join("examples").join("sigil-demo");
        let dst = std::env::temp_dir().join(format!("sigil_mcp_test_{tag}"));
        let _ = std::fs::remove_dir_all(&dst);
        std::fs::create_dir_all(dst.join("atoms")).expect("mkdir atoms");

        let mut proj = sigil_ir::load_project(&src_demo).expect("load demo");
        proj.linked_projects.iter_mut().for_each(|lp| lp.path.clear());
        sigil_ir::save_project(&proj, &dst).expect("save temp demo");

        for entry in std::fs::read_dir(src_demo.join("atoms")).expect("read atoms") {
            let e = entry.expect("entry");
            if e.path().is_file() {
                std::fs::copy(e.path(), dst.join("atoms").join(e.file_name())).expect("copy atom");
            }
        }
        dst
    }

    #[test]
    fn workzone_verifier_isolation_breaker_and_valid_patch_resolve_pin() {
        let dir = copy_demo_to_temp("full_flow");

        let board = PinBoard {
            pins: vec![AgentPin {
                id: "pin-1".into(),
                target_node: Some("refine_atom".into()),
                target_container: None,
                tag: PinTag::ImplementAtom,
                note: "Adjust contraction rate".into(),
                status: PinStatus::Open,
                created_at_epoch: 1,
            }],
        };
        save_pins(&dir, &board).expect("save pins");

        let slice = build_workzone_slice(&dir, None).expect("slice");
        assert!(slice.verifier_readonly_nodes.contains(&"decision_block".to_string()));
        assert_eq!(slice.open_pins.len(), 1);
        assert_eq!(slice.target_slice.as_ref().map(|s| s.id.as_str()), Some("refine_atom"));

        let denied_verif = apply_atom_patch(&dir, "gate_check", "pub fn broken() {}", None).expect("res");
        assert!(!denied_verif.accepted);
        assert!(denied_verif.reason.contains("#Verifier"));

        let denied_out = apply_atom_patch(&dir, "score_atom", "pub fn broken() {}", None).expect("res");
        assert!(!denied_out.accepted);

        let bad_code = "pub fn refine_prob(p: ProbabilityF64) -> ProbabilityF64 { invalid_ident }";
        let r1 = apply_atom_patch(&dir, "refine_atom", bad_code, Some("pin-1")).expect("r1");
        assert!(!r1.accepted && r1.rolled_back && !r1.circuit_breaker.tripped);

        let r2 = apply_atom_patch(&dir, "refine_atom", bad_code, Some("pin-1")).expect("r2");
        assert!(!r2.accepted && r2.rolled_back && r2.circuit_breaker.tripped);

        let r3 = apply_atom_patch(&dir, "refine_atom", "pub fn refine_prob(p: ProbabilityF64) -> ProbabilityF64 { p }", Some("pin-1")).expect("r3");
        assert!(!r3.accepted && !r3.rolled_back && r3.reason.contains("CIRCUIT BREAKER TRIPPED"));

        let mut cb = load_breaker(&dir).expect("load cb");
        cb.record_success();
        save_breaker(&dir, &cb).expect("save cb");

        let good_code = "use axiom_zero::total_clamp_f64;\n#[axiom_zero(no_unsafe)]\npub fn refine_prob(p: ProbabilityF64) -> ProbabilityF64 { ProbabilityF64(total_clamp_f64(0.6 * p.0 + 0.2, 0.0, 1.0)) }\n";
        let ok = apply_atom_patch(&dir, "refine_atom", good_code, Some("pin-1")).expect("ok");
        assert!(ok.accepted, "Expected accept, got: {:?}", ok.reason);
        assert_eq!(ok.pin_resolved.as_deref(), Some("pin-1"));

        let pins_after = get_pins_json(&dir, true).expect("get pins");
        assert_eq!(pins_after.get("count").and_then(|v| v.as_u64()), Some(0));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
