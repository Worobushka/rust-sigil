use axiom_zero::axiom_zero;
use serde::{Deserialize, Serialize};
use sigil_ir::fnv1a_hex;
use std::path::Path;
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompilerDiagnostic {
    pub level: String,
    pub message: String,
    #[serde(default)]
    pub node_id: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub line: Option<usize>,
    pub error_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tier1Report {
    pub passed: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub diagnostics: Vec<CompilerDiagnostic>,
    pub combined_error_hash: String,
}

#[axiom_zero(no_unsafe)]
fn find_sigil_node_marker(gen_dir: &Path, rel_file: &str, line_1based: usize) -> Option<String> {
    let full = gen_dir.join(rel_file);
    let txt = std::fs::read_to_string(&full).ok()?;
    let lines: Vec<&str> = txt.lines().collect();
    let max_idx = line_1based.min(lines.len());
    for i in (0..max_idx).rev() {
        if let Some(l) = lines.get(i) {
            let trimmed = l.trim();
            if let Some(rest) = trimmed.strip_prefix("// @sigil-node:") {
                let id = rest.trim();
                if !id.is_empty() {
                    return Some(id.to_string());
                }
            }
        }
    }
    Option::default()
}

#[axiom_zero(no_unsafe)]
pub fn run_tier1_cargo_check(gen_dir: &Path) -> Result<Tier1Report, String> {
    let mut cmd = Command::new("cargo");
    cmd.args(["check", "--message-format=json"])
        .current_dir(gen_dir);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let out = cmd
        .output()
        .map_err(|e| format!("Failed to run `cargo check` in {}: {e}", gen_dir.display()))?;

    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut diagnostics: Vec<CompilerDiagnostic> = Vec::new();

    for line in stdout.lines() {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if val.get("reason").and_then(|v| v.as_str()) != Some("compiler-message") {
            continue;
        }
        let Some(msg_obj) = val.get("message") else { continue };
        let level = msg_obj
            .get("level")
            .and_then(|v| v.as_str())
            .unwrap_or("note")
            .to_string();
        if level != "error" && level != "warning" {
            continue;
        }
        let message = msg_obj
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if message.starts_with("aborting due to") {
            continue;
        }

        let primary_span = msg_obj
            .get("spans")
            .and_then(|s| s.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|sp| sp.get("is_primary").and_then(|b| b.as_bool()) == Some(true))
                    .or_else(|| arr.first())
            });

        let file = primary_span
            .and_then(|sp| sp.get("file_name"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let line_num = primary_span
            .and_then(|sp| sp.get("line_start"))
            .and_then(|v| v.as_u64())
            .map(|n| n as usize);

        let node_id = match (&file, line_num) {
            (Some(f), Some(ln)) => find_sigil_node_marker(gen_dir, f, ln),
            _ => Option::default(),
        };

        let hash_src = format!(
            "{}|{}|{}",
            level,
            node_id.as_deref().unwrap_or(""),
            message
        );
        diagnostics.push(CompilerDiagnostic {
            level,
            message,
            node_id,
            file,
            line: line_num,
            error_hash: fnv1a_hex(&hash_src),
        });
    }

    let error_count = diagnostics.iter().filter(|d| d.level == "error").count();
    let warning_count = diagnostics.iter().filter(|d| d.level == "warning").count();
    let passed = out.status.success() && error_count == 0;

    let mut err_join = String::new();
    for d in diagnostics.iter().filter(|d| d.level == "error") {
        err_join.push_str(&d.error_hash);
        err_join.push('|');
    }
    if err_join.is_empty() && !passed {
        err_join.push_str(&String::from_utf8_lossy(&out.stderr));
    }

    Ok(Tier1Report {
        passed,
        error_count,
        warning_count,
        diagnostics,
        combined_error_hash: fnv1a_hex(&err_join),
    })
}
