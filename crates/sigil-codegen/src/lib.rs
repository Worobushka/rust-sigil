pub mod combinators;
pub mod lean_emit;
pub mod rust_emit;
pub mod tier1_check;
pub mod tier2_runner;

use axiom_zero::axiom_zero;
use serde::{Deserialize, Serialize};
use sigil_ir::{SigilProject, Tier0Report, load_project, verify_project_tier0};
use std::path::{Path, PathBuf};

pub use lean_emit::{LeanEmitReport, emit_lean_contracts, rust_type_to_lean};
pub use rust_emit::emit_rust_crate;
pub use tier1_check::{CompilerDiagnostic, Tier1Report, run_tier1_cargo_check};
pub use tier2_runner::{Tier2Report, run_tier2_stream_verify};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileReport {
    pub project_id: String,
    pub tier0: Tier0Report,
    #[serde(default)]
    pub generated_dir: Option<String>,
    #[serde(default)]
    pub tier1: Option<Tier1Report>,
    pub success: bool,
}

#[axiom_zero(no_unsafe)]
pub fn compile_project(
    project: &SigilProject,
    project_dir: &Path,
    run_tier1: bool,
) -> Result<CompileReport, String> {
    let tier0 = verify_project_tier0(project);
    if !tier0.passed {
        return Ok(CompileReport {
            project_id: project.id.clone(),
            tier0,
            generated_dir: Option::default(),
            tier1: Option::default(),
            success: false,
        });
    }

    let gen_dir: PathBuf = emit_rust_crate(project, project_dir)?;
    let tier1 = if run_tier1 {
        Some(run_tier1_cargo_check(&gen_dir)?)
    } else {
        Option::default()
    };
    let success = tier1.as_ref().map(|r| r.passed).unwrap_or(true);

    Ok(CompileReport {
        project_id: project.id.clone(),
        tier0,
        generated_dir: Some(gen_dir.display().to_string()),
        tier1,
        success,
    })
}

#[axiom_zero(no_unsafe)]
pub fn compile_project_dir(project_dir: &Path, run_tier1: bool) -> Result<CompileReport, String> {
    let project = load_project(project_dir)?;
    compile_project(&project, project_dir, run_tier1)
}
