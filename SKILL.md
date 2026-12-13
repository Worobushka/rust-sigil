# RUST-SIGIL v3.1 MCP Skill (Rust + Lean 4 Joint Studio & 26-Tool Gateway)

Use `sigil-studio --mcp` when an AI coding agent works on Rust crates paired with Lean 4 formal specifications, `SigilIR` modular graphs, or safety-critical numeric invariants:

1. **Map Architecture & `unsafe` Boundaries (Zero-Config):**
   - `sigil_rust_audit(project_dir, focus?, auto_link?, lean_source?)`
   - CLI: `sigil-studio --rust <crate_dir> --attach-lean <proofs.lean> --agent-md` (or `--agent-json`)
2. **Audit Proof Coverage Without Editing Source Files:**
   - `sigil_coverage_report(project_dir, include_internal?, auto_link?, lean_source?)` — ranks uncovered functions by `blastRadius` and flags any linked Lean proof tainted by `sorry`.
   - `sigil_link_proof(project_dir, node_id, lean_decl, unlink?)` — persists links in `.sigil/lean_links.json`.
3. **Catch Constant & `.clamp()` Drift Across Rust, Python, Docs & Lean:**
   - `sigil_xref(project_dir, query, lean_source?)` — finds symbol references across `.rs`/`.py`/`.md` and compares numeric constants & `.clamp(lo, hi)` bounds against linked Lean theorem signatures.
4. **Verify & Iterate on Lean 4 Proofs:**
   - All 12 [`sigil-lean`](https://github.com/Worobushka/sigil-lean) tools (`sigil_audit`, `sigil_context_pack`, `sigil_slice_export`, `sigil_lemma_search`, `sigil_impact_checklist`, `sigil_integrity_check`, `sigil_spec_diff`, `sigil_guard`, etc.) are built directly into `sigil-studio`.
5. **Safe WorkZone Patching (`SigilIR v1` Projects):**
   - `sigil_get_pins` -> `sigil_workzone_slice` -> `sigil_apply_atom_patch` (blocks `#Verifier`/locked writes, detects `A->B->A` oscillation, runs Tier-0 & Tier-1 `rustc`, rolls back on error, logs `.sigil/ledger.jsonl`, trips Circuit Breaker after repeated failures) -> `sigil_verify_tier2`.
