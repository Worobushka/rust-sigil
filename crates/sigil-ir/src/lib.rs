pub mod bridge_contract;
pub mod graph;
pub mod plugins;
pub mod io;
pub mod schema;
pub mod verify;
pub mod workspace;
pub mod workzone;

pub use bridge_contract::{
    LEAN_BRIDGE_PROTOCOL_VERSION, LeanBridgeBinding, LeanBridgeManifest, SIGIL_IR_SCHEMA_VERSION,
    build_lean_bridge_manifest,
};
pub use graph::{BlastRadius, GraphAnalysis, analyze_project, analyze_scope, compute_blast_radius};
pub use plugins::{
    PLUGIN_PROTOCOL_VERSION, PluginDiagnostic, PluginKind, PluginManifest, PluginRegistry,
    PluginRequest, PluginResponse, load_plugin_registry, run_plugin_hook, run_project_plugins,
};
pub use io::{append_ledger_entry, compute_file_hash, compute_stale_doc_nodes, count_project_quality, load_ledger, load_pins, load_probes, load_project, resolve_project_manifest, save_pins, save_probes, save_project};
pub use schema::{
    ContainerForm, ContainerRule, Edge, EdgeKind, EndpointRole, LeanFoundation, LeanProofRef,
    LinkContainer, Mark, MarkCategory, Node, NodeKind, Port, SigilProject, StrictnessMode,
    EnumVariant, StructField, TestAttachment, TestKind, TestStatus, TypeDef, TypeDefKind,
};
pub use verify::{
    Diagnostic, LawCode, Severity, Tier0Report, fnv1a_hex, verify_blast_radius_tier0,
    verify_project_tier0,
};
pub use workspace::{
    CrossProjectRef, ExternalLib, ExternalProjectObject, LibLevelSlot, LibObject, LibObjectRef,
    LinkedProject, NodeMiniPolygon, ProjectDepDir, build_node_mini_polygon, group_library_levels,
};
pub use workzone::{AgentPin, CircuitBreaker, LedgerEntry, PinBoard, PinStatus, PinTag, WorkZone, check_anti_regression_ratchet, detect_oscillation};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn sample_valid_project() -> SigilProject {
        let mut p = SigilProject::new("demo", "Sigil Demo");
        p.strictness = StrictnessMode::ContractLock;

        p.libraries.push(ExternalLib {
            id: "axiom_zero".into(),
            crate_name: "axiom_zero".into(),
            version: "0.1".into(),
            path: None,
            pure_allowed: true,
            objects: vec![
                LibObject {
                    name: "total_div_f64".into(),
                    level: 0,
                    signature: "fn(f64, f64, f64) -> f64".into(),
                    is_pure_safe: true,
                },
                LibObject {
                    name: "total_clamp_f64".into(),
                    level: 1,
                    signature: "fn(f64, f64, f64) -> f64".into(),
                    is_pure_safe: true,
                },
            ],
        });

        p.linked_projects.push(LinkedProject {
            id: "math_ext".into(),
            name: "Math Ext".into(),
            path: "../sigil-math-ext".into(),
            direction: ProjectDepDir::Outgoing,
            exported_objects: vec![ExternalProjectObject {
                name: "cayley_step".into(),
                level: 1,
                kind: "atom".into(),
            }],
        });

        p.nodes.push(Node {
            id: "raw_input".into(),
            label: "RAW_SIGNAL".into(),
            kind: NodeKind::Level0 {
                const_expr: "42.0_f64".into(),
                value_type: "f64".into(),
            },
            marks: vec![Mark::role("Level0"), Mark::purity("Pure")],
            inputs: vec![],
            outputs: vec![Port {
                id: "out".into(),
                name: "val".into(),
                type_name: "f64".into(),
                marks: vec![Mark::domain("Raw")],
            }],
            doc: "Uncaused initial signal at Level 0".into(),
            body_hash: "0".into(),
            locked_spec: true,
            lib_refs: vec![],
            endpoint_role: EndpointRole::Internal, cross_project_refs: vec![], lean_refs: vec![], tests: vec![],
        });

        p.nodes.push(Node {
            id: "norm_adapter".into(),
            label: "Normalize".into(),
            kind: NodeKind::TypeAdapter {
                from_marks: vec![Mark::domain("Raw")],
                to_marks: vec![Mark::domain("Normalized")],
                atom_file: "atoms/normalize.rs".into(),
                fn_name: "normalize_signal".into(),
            },
            marks: vec![Mark::purity("Pure"), Mark::role("Target")],
            inputs: vec![Port {
                id: "in".into(),
                name: "raw".into(),
                type_name: "f64".into(),
                marks: vec![Mark::domain("Raw")],
            }],
            outputs: vec![Port {
                id: "out".into(),
                name: "norm".into(),
                type_name: "f64".into(),
                marks: vec![Mark::domain("Normalized")],
            }],
            doc: "Explicitly converts #Raw -> #Normalized".into(),
            body_hash: "abc".into(),
            locked_spec: true,
            lib_refs: vec![LibObjectRef {
                lib_id: "axiom_zero".into(),
                object_name: "total_clamp_f64".into(),
                level: 1,
            }],
            endpoint_role: EndpointRole::Internal, cross_project_refs: vec![], lean_refs: vec![], tests: vec![],
        });

        p.nodes.push(Node {
            id: "score_atom".into(),
            label: "Score".into(),
            kind: NodeKind::Atom {
                atom_file: "atoms/score.rs".into(),
                fn_name: "compute_score".into(),
            },
            marks: vec![Mark::purity("Pure"), Mark::role("Target")],
            inputs: vec![Port {
                id: "in".into(),
                name: "x".into(),
                type_name: "f64".into(),
                marks: vec![Mark::domain("Normalized")],
            }],
            outputs: vec![Port {
                id: "out".into(),
                name: "score".into(),
                type_name: "f64".into(),
                marks: vec![Mark::domain("Probability")],
            }],
            doc: "Computes bounded probability score".into(),
            body_hash: "def".into(),
            locked_spec: false,
            lib_refs: vec![],
            endpoint_role: EndpointRole::Internal, lean_refs: vec![], tests: vec![], cross_project_refs: vec![CrossProjectRef {
                project_id: "math_ext".into(),
                object_name: "cayley_step".into(),
                object_level: 1,
            }],
        });

        p.edges.push(Edge {
            id: "e1".into(),
            from_node: "raw_input".into(),
            from_port: "out".into(),
            to_node: "norm_adapter".into(),
            to_port: "in".into(), edge_kind: EdgeKind::PureData,
        });
        p.edges.push(Edge {
            id: "e2".into(),
            from_node: "norm_adapter".into(),
            from_port: "out".into(),
            to_node: "score_atom".into(),
            to_port: "in".into(), edge_kind: EdgeKind::PureData,
        });

        p.containers.push(LinkContainer {
            id: "pipe_main".into(),
            label: "Main Pipeline".into(),
            form: ContainerForm::Pipeline,
            members: vec!["raw_input".into(), "norm_adapter".into(), "score_atom".into()],
            rules: vec![
                ContainerRule::AllHaveMark { mark: "Pure".into() },
                ContainerRule::ForbidMark { mark: "Unsafe".into() },
                ContainerRule::Acyclic,
            ],
            params: BTreeMap::new(),
        });

        p
    }

    #[test]
    fn valid_project_passes_contract_lock_and_stratifies() {
        let p = sample_valid_project();
        let analysis = analyze_project(&p);
        assert_eq!(analysis.levels.get("raw_input"), Some(&0));
        assert_eq!(analysis.levels.get("norm_adapter"), Some(&1));
        assert_eq!(analysis.levels.get("score_atom"), Some(&2));
        assert!(analysis.cycle_nodes.is_empty());
        assert_eq!(analysis.downstream_load.get("raw_input"), Some(&2));

        let rep = verify_project_tier0(&p);
        assert!(rep.passed, "Expected pass, got: {:?}", rep.diagnostics);
        assert_eq!(rep.error_count, 0);
        assert_eq!(rep.warning_count, 0);
    }

    #[test]
    fn law1_mark_mismatch_warns_in_draft_and_blocks_in_lock() {
        let mut p = sample_valid_project();
        p.edges = vec![Edge {
            id: "bad_wire".into(),
            from_node: "raw_input".into(),
            from_port: "out".into(),
            to_node: "score_atom".into(),
            to_port: "in".into(), edge_kind: EdgeKind::PureData,
        }];
        p.containers.clear();

        p.strictness = StrictnessMode::Draft;
        let rep_draft = verify_project_tier0(&p);
        assert!(rep_draft.passed);
        assert!(rep_draft
            .diagnostics
            .iter()
            .any(|d| d.code == LawCode::Law1MarkMismatch && d.severity == Severity::Warning));

        p.strictness = StrictnessMode::ContractLock;
        let rep_lock = verify_project_tier0(&p);
        assert!(!rep_lock.passed);
        assert!(rep_lock
            .diagnostics
            .iter()
            .any(|d| d.code == LawCode::Law1MarkMismatch && d.severity == Severity::Error));
    }

    #[test]
    fn law4_law5_law6_and_project_cycle_detected() {
        let mut p = sample_valid_project();
        p.edges.push(Edge {
            id: "back_edge".into(),
            from_node: "score_atom".into(),
            from_port: "out".into(),
            to_node: "raw_input".into(),
            to_port: "out".into(), edge_kind: EdgeKind::PureData,
        });
        if let Some(l0) = p.node_mut("raw_input") {
            l0.inputs.push(Port {
                id: "out".into(),
                name: "bad_in".into(),
                type_name: "f64".into(),
                marks: vec![],
            });
        }
        if let Some(n) = p.node_mut("norm_adapter") {
            n.marks.push(Mark::purity("Unsafe"));
        }
        p.linked_projects[0].direction = ProjectDepDir::Bidirectional;

        let rep = verify_project_tier0(&p);
        assert!(!rep.passed);
        assert!(rep.diagnostics.iter().any(|d| d.code == LawCode::Law4Level0Axiom));
        assert!(rep.diagnostics.iter().any(|d| d.code == LawCode::Law5PurityBoundary));
        assert!(rep.diagnostics.iter().any(|d| d.code == LawCode::Law6StratificationCycle));
        assert!(rep.diagnostics.iter().any(|d| d.code == LawCode::Law6ProjectCycle));
    }

    #[test]
    fn library_ring_levels_and_mini_polygon_geometry() {
        let p = sample_valid_project();
        let slots = group_library_levels(&p.libraries);
        assert_eq!(slots.len(), 2);
        assert_eq!(slots[0].level, 0);
        assert_eq!(slots[1].level, 1);

        let score = p.node("score_atom").expect("score_atom exists");
        let mini = build_node_mini_polygon(&score.cross_project_refs, &p.linked_projects)
            .expect("mini polygon");
        assert_eq!(mini.ring_count, 1);
        assert_eq!(mini.touched_project_indices, vec![0]);
        assert_eq!(mini.diamonds_ordered.len(), 1);
    }

    #[test]
    fn workzone_verifier_protection_and_circuit_breaker() {
        let wz = WorkZone {
            active: true,
            writable_nodes: vec!["score_atom".into()],
            locked_nodes: vec![],
            allow_verifier_edit: false,
        };
        assert!(wz.is_writable("score_atom", false, false).is_ok());
        assert!(wz.is_writable("score_atom", true, false).is_err());
        assert!(wz.is_writable("score_atom", false, true).is_err());
        assert!(wz.is_writable("norm_adapter", false, false).is_err());

        let mut cb = CircuitBreaker::default();
        assert!(!cb.record_failure("h1", "first err"));
        assert!(cb.record_failure("h1", "same err again"));
        assert!(cb.tripped);

        cb.record_success();
        assert!(!cb.tripped);
        assert!(!cb.record_failure("a", "e1"));
        assert!(!cb.record_failure("b", "e2"));
        assert!(cb.record_failure("c", "e3"));
        assert!(cb.tripped);
    }

    #[test]
    fn incremental_blast_radius_tier0_and_canonical_json_roundtrip() {
        let mut p = sample_valid_project();
        p.canonicalize();
        let json = serde_json::to_string_pretty(&p).expect("serialize");
        let loaded: SigilProject = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(p, loaded);

        let br = compute_blast_radius(&p.nodes, &p.edges, &p.containers, &["norm_adapter".into()]);
        assert_eq!(br.affected_nodes, vec!["norm_adapter", "score_atom"]);
        assert_eq!(br.affected_containers, vec!["pipe_main"]);

        let rep = verify_blast_radius_tier0(&p, &["norm_adapter".into()]);
        assert!(rep.passed);
        assert_eq!(rep.checked_nodes, vec!["norm_adapter", "score_atom"]);
    }

    #[test]
    fn ledger_oscillation_and_anti_regression_ratchet() {
        let mk = |seq: u64, prev: &str, next: &str| LedgerEntry {
            seq,
            timestamp_epoch: seq,
            actor: "ai-agent".into(),
            action: "apply_atom_patch".into(),
            node_id: "refine_atom".into(),
            pin_id: None,
            prev_body_hash: prev.into(),
            new_body_hash: next.into(),
            prev_level: 3,
            new_level: 3,
            ast_delta: 2,
            passed: true,
            reason: "ok".into(),
            error_hash: None,
            passed_tests_count: 4,
            proved_nodes_count: 3,
        };
        let hist = vec![mk(1, "h0", "h1"), mk(2, "h1", "h2")];
        assert!(detect_oscillation(&hist, "refine_atom", "h1"));
        assert!(detect_oscillation(&hist, "refine_atom", "h2"));
        assert!(!detect_oscillation(&hist, "refine_atom", "h3"));

        assert!(check_anti_regression_ratchet(4, 4, 3, 4).is_ok());
        assert!(check_anti_regression_ratchet(4, 3, 3, 3).is_err());
        assert!(check_anti_regression_ratchet(4, 4, 3, 2).is_err());
    }

    #[test]
    fn lean_bridge_manifest_and_stdio_plugin() {
        let mut p = sample_valid_project();
        p.lean_foundation = Some(LeanFoundation {
            source: "proofs/Demo.lean".into(),
            label: "Demo".into(),
        });
        if let Some(n) = p.node_mut("score_atom") {
            n.lean_refs.push(LeanProofRef {
                decl_name: "Demo.score_ok".into(),
                lean_layer: 2,
                is_constructive: true,
                has_sorry: false,
                module_hint: "Demo".into(),
            });
        }

        let manifest = build_lean_bridge_manifest(&p);
        assert_eq!(manifest.ir_schema_version, SIGIL_IR_SCHEMA_VERSION);
        assert_eq!(manifest.protocol_version, LEAN_BRIDGE_PROTOCOL_VERSION);
        assert_eq!(manifest.bindings.len(), 1);
        assert!(manifest.all_proved_without_sorry);

        #[cfg(target_os = "windows")]
        let plugin = PluginManifest {
            id: "echo_gate".into(),
            name: "Echo Gate".into(),
            kind: PluginKind::GateAuditor,
            command: "powershell".into(),
            args: vec![
                "-NoProfile".into(),
                "-Command".into(),
                "Write-Output '{\"ok\":true,\"diagnostics\":[],\"lensColors\":{},\"notes\":[\"gate_ok\"]}'".into(),
            ],
            enabled: true,
        };
        #[cfg(not(target_os = "windows"))]
        let plugin = PluginManifest {
            id: "echo_gate".into(),
            name: "Echo Gate".into(),
            kind: PluginKind::GateAuditor,
            command: "sh".into(),
            args: vec![
                "-c".into(),
                "echo '{\"ok\":true,\"diagnostics\":[],\"lensColors\":{},\"notes\":[\"gate_ok\"]}'".into(),
            ],
            enabled: true,
        };

        let req = PluginRequest {
            protocol_version: PLUGIN_PROTOCOL_VERSION.into(),
            hook: "pre_compile".into(),
            project_id: p.id.clone(),
            project_dir: ".".into(),
            payload: serde_json::json!({"nodes": 3}),
        };
        let resp = run_plugin_hook(&plugin, &req).expect("stdio plugin roundtrip");
        assert!(resp.ok);
        assert_eq!(resp.notes, vec!["gate_ok".to_string()]);
    }
}