# AGENTS.md — RUST-SIGIL (`sigil-studio` v3.1)

`sigil-studio` is a unified **Rust + Lean 4** architectural studio, cross-language constant/clamp verifier, `SigilIR v1` WorkZone gateway, and **26-tool MCP server** (`4` Rust+Lean Studio tools + `12` Lean 4 tools from [`sigil-lean`](https://github.com/Worobushka/sigil-lean) + `10` SigilIR WorkZone/Tier-2 tools).

## Task -> Tool Decision Table

| Agent Task | Preferred MCP Tool | Headless CLI Equivalent |
|---|---|---|
| Zero-config Rust crate audit + Lean linkage | `sigil_rust_audit(project_dir, focus?, auto_link?, lean_source?)` | `sigil-studio --rust <dir> --attach-lean <proofs.lean> --agent-md` |
| Verify `.clamp()` / numeric constants vs Lean proofs | `sigil_xref(project_dir, query, lean_source?)` | — |
| Check formal proof coverage & `sorry`-backed links | `sigil_coverage_report(project_dir, include_internal?, auto_link?, lean_source?)` | — |
| Link Rust function <-> Lean theorem non-invasively | `sigil_link_proof(project_dir, node_id, lean_decl, unlink?)` | Edits `.sigil/lean_links.json` |
| Audit / slice / guard Lean 4 proofs | `sigil_context_pack`, `sigil_slice_export`, `sigil_guard(kernel=true)` | `sigil-studio <before.lean> --guard-with <after.lean> --kernel` |
| Read human Pin-to-Agent tasks & Circuit Breaker | `sigil_get_pins(project_dir)` / `sigil_workzone_slice(project_dir, target_node?)` | — |
| Patch a leaf `SigilIR` Atom safely | `sigil_apply_atom_patch(project_dir, node_id, code, pin_id?)` | Enforces `#Verifier` isolation, Tier-0/1 & rollback |
| Fuzz `#Total` contracts & check `#Budget` | `sigil_verify_tier2(project_dir, ticks?)` | — |

## Agent Rules & Exit Codes
- **Zero-edit Rust/Lean auditing:** Never modify `.rs`, `.lean`, or `Cargo.toml` just to inspect architecture or add proof links — store links in `.sigil/lean_links.json` via `sigil_link_proof`.
- **Safe constant refactoring:** Always run `sigil_xref` before or after changing clamp bounds or physical constants shared across Rust, Python, docs, and Lean theorems.
- **Deterministic CLI Exit Codes:** `0` = PASS, `1` = usage/parse/I/O error, `2` = integrity violation, spec drift, or missing focus target.
