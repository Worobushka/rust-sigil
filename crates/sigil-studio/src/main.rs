mod backend_impl;
mod editor;
mod layout;
mod render;
mod rust_parser;
mod studio_helpers;
mod studio_mcp;

use crate::backend_impl::SigilStudioBackend;
use axiom_zero::axiom_zero;
use serde_json::Value;
use std::process::ExitCode;

#[axiom_zero(no_unsafe)]
fn studio_mcp_hook(name: &str, args: &Value) -> Option<Result<String, String>> {
    if let Some(r) = studio_mcp::try_dispatch_rust_studio_tool(name, args) {
        return Some(r);
    }
    sigil_mcp::try_dispatch_studio_tool(name, args)
}

#[axiom_zero(no_unsafe)]
fn main() -> ExitCode {
    let mut extra_tools = sigil_mcp::studio_tool_definitions();
    extra_tools.extend(studio_mcp::rust_studio_tool_definitions());
    let backend = Box::new(SigilStudioBackend::default());
    sigil_viewer::run_cli_with_backend(Some(backend), &extra_tools, Some(studio_mcp_hook))
}
