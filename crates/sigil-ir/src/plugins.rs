use axiom_zero::axiom_zero;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const PLUGIN_PROTOCOL_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PluginKind {
    LanguageProvider,
    GateAuditor,
    VisualLens,
    WorkflowHook,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub kind: PluginKind,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRegistry {
    #[serde(default)]
    pub plugins: Vec<PluginManifest>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRequest {
    pub protocol_version: String,
    pub hook: String,
    pub project_id: String,
    pub project_dir: String,
    #[serde(default)]
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginDiagnostic {
    #[serde(default)]
    pub node_id: Option<String>,
    pub severity: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginResponse {
    pub ok: bool,
    #[serde(default)]
    pub diagnostics: Vec<PluginDiagnostic>,
    #[serde(default)]
    pub lens_colors: BTreeMap<String, String>,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[axiom_zero(no_unsafe)]
pub fn load_plugin_registry(project_dir: &Path) -> Result<PluginRegistry, String> {
    let p = project_dir.join(".sigil").join("plugins.json");
    if !p.exists() {
        return Ok(PluginRegistry::default());
    }
    let raw = std::fs::read_to_string(&p)
        .map_err(|e| format!("Failed to read {}: {e}", p.display()))?;
    serde_json::from_str(raw.trim_start_matches('\u{FEFF}'))
        .map_err(|e| format!("Failed to parse plugins.json: {e}"))
}

#[axiom_zero(no_unsafe)]
pub fn run_plugin_hook(
    manifest: &PluginManifest,
    req: &PluginRequest,
) -> Result<PluginResponse, String> {
    let mut cmd = Command::new(&manifest.command);
    cmd.args(&manifest.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn plugin `{}` ({}): {e}", manifest.id, manifest.command))?;

    let req_json = serde_json::to_string(req)
        .map_err(|e| format!("Serialize plugin request failed: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "{req_json}");
    }

    let out = child
        .wait_with_output()
        .map_err(|e| format!("Plugin `{}` wait failed: {e}", manifest.id))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("Plugin `{}` exited with error: {stderr}", manifest.id));
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let json_line = stdout
        .lines()
        .rev()
        .find(|l| l.trim().starts_with('{'))
        .ok_or_else(|| format!("Plugin `{}` produced no JSON response", manifest.id))?;

    serde_json::from_str(json_line.trim())
        .map_err(|e| format!("Invalid JSON from plugin `{}`: {e}", manifest.id))
}

#[axiom_zero(no_unsafe)]
pub fn run_project_plugins(
    project_dir: &Path,
    kind: Option<PluginKind>,
    req: &PluginRequest,
) -> Result<Vec<(String, Result<PluginResponse, String>)>, String> {
    let reg = load_plugin_registry(project_dir)?;
    let mut results = Vec::new();
    for m in &reg.plugins {
        if !m.enabled {
            continue;
        }
        if let Some(k) = kind {
            if m.kind != k {
                continue;
            }
        }
        results.push((m.id.clone(), run_plugin_hook(m, req)));
    }
    Ok(results)
}
