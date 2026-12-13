use crate::tools::{
    apply_atom_patch, build_workzone_slice, emit_lean_contracts_json, get_ledger_json, get_pins_json, resolve_pin_json, run_plugins_json,
    verify_tier0_json, verify_tier2_json,
};
use axiom_zero::axiom_zero;
use serde_json::{Value, json};
use sigil_codegen::compile_project_dir;
use sigil_ir::PinStatus;
use std::path::PathBuf;

#[axiom_zero(no_unsafe)]
pub fn studio_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "sigil_get_pins",
            "description": "Reads human-placed Pin-to-Agent tasks from `.sigil/pins.json` in a SIGIL project, along with Circuit Breaker status.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "only_open": { "type": "boolean" }
                },
                "required": ["project_dir"]
            }
        }),
        json!({
            "name": "sigil_resolve_pin",
            "description": "Marks a Pin-to-Agent item in `.sigil/pins.json` as resolved or open.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "pin_id": { "type": "string" },
                    "status": { "type": "string", "enum": ["resolved", "open"] }
                },
                "required": ["project_dir", "pin_id"]
            }
        }),
        json!({
            "name": "sigil_workzone_slice",
            "description": "Returns a compact ~300-token WorkZone slice: writable/locked boundaries, read-only #Verifier nodes, Circuit Breaker state, open pins, live Data Probe, stale doc markers, and target Atom contract + current code.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "target_node": { "type": "string" }
                },
                "required": ["project_dir"]
            }
        }),
        json!({
            "name": "sigil_verify_tier0",
            "description": "Runs fast (<10 ms, 0-token) Tier-0 verification of all 6 SIGIL laws.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "changed_nodes": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["project_dir"]
            }
        }),
        json!({
            "name": "sigil_compile_project",
            "description": "Compiles a SIGIL project into `generated/` Rust crate and runs Tier-1 `cargo check` with NodeId diagnostics.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "run_tier1": { "type": "boolean" }
                },
                "required": ["project_dir"]
            }
        }),
        json!({
            "name": "sigil_apply_atom_patch",
            "description": "Transactional WorkZone gateway for patching a leaf Atom/TypeAdapter. Blocks #Verifier/locked/out-of-WorkZone writes, detects A->B->A oscillation, enforces Anti-Regression Ratchet, runs Tier-0 + Tier-1 rustc, rolls back on failure, logs to `.sigil/ledger.jsonl` and enforces Circuit Breaker.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "node_id": { "type": "string" },
                    "code": { "type": "string" },
                    "pin_id": { "type": "string" }
                },
                "required": ["project_dir", "node_id", "code"]
            }
        }),
        json!({
            "name": "sigil_get_ledger",
            "description": "Reads the append-only `.sigil/ledger.jsonl` history, passing tests / proved nodes quality counters, and `[STALE DOC]` nodes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "required": ["project_dir"]
            }
        }),
        json!({
            "name": "sigil_emit_lean_contracts",
            "description": "Emits Lean 4 contract & theorem skeletons into `generated/lean/` and returns the frozen LeanBridge v1 manifest.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "auto_bind_refs": { "type": "boolean" }
                },
                "required": ["project_dir"]
            }
        }),
        json!({
            "name": "sigil_run_plugins",
            "description": "Executes enabled external stdio plugins declared in `.sigil/plugins.json` for a given hook.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "hook": { "type": "string" },
                    "kind": { "type": "string", "enum": ["languageProvider", "gateAuditor", "visualLens", "workflowHook"] }
                },
                "required": ["project_dir", "hook"]
            }
        }),
        json!({
            "name": "sigil_verify_tier2",
            "description": "Runs Tier-2 streaming verification (deterministic FNV-1a tick runs, #Total extreme-value fuzzing, ShadowDiff delta check, #Budget timing, live Data Probes -> `.sigil/probes.json`, and TestAttachment status updates).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_dir": { "type": "string" },
                    "ticks": { "type": "integer" }
                },
                "required": ["project_dir"]
            }
        }),
    ]
}

#[axiom_zero(no_unsafe)]
pub fn try_dispatch_studio_tool(name: &str, args: &Value) -> Option<Result<String, String>> {
    let get_str = |k: &str| -> Result<&str, String> {
        args.get(k).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()).ok_or_else(|| format!("Missing `{k}`"))
    };
    let opt_str = |k: &str| -> Option<&str> {
        args.get(k).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty())
    };
    let opt_bool = |k: &str, default: bool| -> bool {
        args.get(k).and_then(|v| v.as_bool()).unwrap_or(default)
    };
    let opt_usize = |k: &str, default: usize| -> usize {
        args.get(k).and_then(|v| v.as_u64()).map(|n| n as usize).unwrap_or(default)
    };

    let res = match name {
        "sigil_get_pins" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let val = get_pins_json(&dir, opt_bool("only_open", true))?;
            serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
        })(),
        "sigil_resolve_pin" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let pid = get_str("pin_id")?;
            let status = if opt_str("status") == Some("open") { PinStatus::Open } else { PinStatus::Resolved };
            let val = resolve_pin_json(&dir, pid, status)?;
            serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
        })(),
        "sigil_workzone_slice" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let rep = build_workzone_slice(&dir, opt_str("target_node"))?;
            serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())
        })(),
        "sigil_verify_tier0" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let changed: Vec<String> = args.get("changed_nodes").and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            let val = verify_tier0_json(&dir, &changed)?;
            serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
        })(),
        "sigil_compile_project" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let rep = compile_project_dir(&dir, opt_bool("run_tier1", true))?;
            serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())
        })(),
        "sigil_apply_atom_patch" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let nid = get_str("node_id")?;
            let code = get_str("code")?;
            let rep = apply_atom_patch(&dir, nid, code, opt_str("pin_id"))?;
            serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())
        })(),
        "sigil_get_ledger" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let val = get_ledger_json(&dir, opt_usize("limit", 30))?;
            serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
        })(),
        "sigil_emit_lean_contracts" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let val = emit_lean_contracts_json(&dir, opt_bool("auto_bind_refs", false))?;
            serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
        })(),
        "sigil_run_plugins" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let hook = get_str("hook")?;
            let kind = match opt_str("kind") {
                Some("languageProvider") => Some(sigil_ir::PluginKind::LanguageProvider),
                Some("gateAuditor") => Some(sigil_ir::PluginKind::GateAuditor),
                Some("visualLens") => Some(sigil_ir::PluginKind::VisualLens),
                Some("workflowHook") => Some(sigil_ir::PluginKind::WorkflowHook),
                _ => Option::default(),
            };
            let val = run_plugins_json(&dir, hook, kind)?;
            serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
        })(),
        "sigil_verify_tier2" => (|| {
            let dir = PathBuf::from(get_str("project_dir")?);
            let val = verify_tier2_json(&dir, opt_usize("ticks", 100))?;
            serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
        })(),
        _ => return Option::default(),
    };
    Some(res)
}
