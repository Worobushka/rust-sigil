<h1 align="center">RUST-SIGIL v3.1 (<code>sigil-studio</code>)</h1>

<p align="center">
  <strong>Built for AI Coding Agents First — Zero-Config Rust + Lean 4 Joint Architectural Auditor, Cross-Language <code>.clamp()</code> / Constant Verifier, Transactional WorkZone Patcher &amp; 26-Tool MCP Server (plus Native Visual Glass Cockpit).</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2024-193048?style=flat-square" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/Lean-4_Bridge-78C2E8?style=flat-square" alt="Lean 4 Bridge" />
  <img src="https://img.shields.io/badge/MCP-26_Tools_v3.1-4E6D85?style=flat-square" alt="MCP 26 Tools" />
  <img src="https://img.shields.io/badge/Axiom_Zero-100%25_Verified-B01038?style=flat-square" alt="Axiom Zero 100% Verified" />
  <img src="https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-3B5978?style=flat-square" alt="License" />
</p>

---

**RUST-SIGIL (`sigil-studio`)** extends [`sigil-lean`](https://github.com/Worobushka/sigil-lean) into full-stack **Rust + Lean 4** verification for autonomous AI coding agents:

1. **Zero-Config Rust + Lean Joint Audit (~1s on 1,050 Rust fns + 1,160 Lean decls):** Point it at any standard `Cargo.toml` crate + `.lean` directory. Maps call graphs, blast radius, `unsafe` boundaries (`pub unsafe extern "C" fn` and inline `unsafe { ... }`), `#[cfg(test)]` isolation, and proof coverage without touching a single line of your `.rs` or `.lean` files.
2. **Cross-Language Constant & `.clamp()` Verification (`sigil_xref`):** Finds symbol occurrences across `.rs`, `.py`, and `.md` AND detects numeric constant / `.clamp(lo, hi)` drift between Rust implementations and linked Lean 4 theorems.
3. **Transactional AI-Agent WorkZone (`sigil_apply_atom_patch`):** Enforces `#Verifier` read-only locks, rejects `A -> B -> A` oscillation, validates Tier-0 laws + Tier-1 `rustc`, rolls back broken patches automatically, records an append-only `.sigil/ledger.jsonl`, and trips a Circuit Breaker on repeated failures.
4. **All 12 `sigil-lean` Tools Included:** Minimal compilable Lean slice extraction (`sigil_slice_export`), token-budgeted context packs (`sigil_context_pack`), real Lean kernel verification (`--kernel`), and anti-cheat guardrails (`sigil_guard`).

---

## 30-Second MCP Setup (Claude Code / Cursor / Windsurf / Codex / Antigravity)

```powershell
cargo build --release -p sigil-studio
```

Add [`mcp-config.example.json`](mcp-config.example.json) to your MCP client (`sigil-studio --mcp`):

```json
{
  "mcpServers": {
    "rust-sigil": {
      "command": "sigil-studio",
      "args": ["--mcp"]
    }
  }
}
```

Machine-readable agent onboarding files included in this repository:
- [`llms.txt`](llms.txt) — ultra-compact 26-tool machine index for LLM crawlers & coding agents
- [`AGENTS.md`](AGENTS.md) — Task -> Tool playbook & deterministic exit codes
- [`SKILL.md`](SKILL.md) — end-to-end Rust + Lean verification workflow

---

## Complete 26-Tool MCP Reference (`stdio` JSON-RPC 2.0)

### 1. Rust + Lean Studio Tools (4 Tools — `crates/sigil-studio`)

| Tool | Required Args | Optional Args | Purpose |
|---|---|---|---|
| `sigil_rust_audit` | `project_dir` | `focus`, `auto_link`, `lean_source` | Zero-config crate architecture, blast radius, `#Unsafe` boundaries, twins & `focusSlice` |
| `sigil_xref` | `project_dir`, `query` | `lean_source` | Cross-references `.rs`/`.py`/`.md` AND checks numeric constants / `.clamp()` vs Lean theorems |
| `sigil_link_proof` | `project_dir`, `node_id`, `lean_decl` | `unlink` | Binds/unbinds Rust functions <-> Lean decls in `.sigil/lean_links.json` (zero source edits) |
| `sigil_coverage_report` | `project_dir` | `include_internal`, `auto_link`, `lean_source` | Ranked proof coverage by blast radius + flags links backed by `sorry` |

### 2. Lean 4 Auditor & Slice Tools (12 Tools — inherited from [`sigil-lean`](https://github.com/Worobushka/sigil-lean), `schemaVersion: "3.1"`)

| Tool | Purpose |
|---|---|
| `sigil_audit`, `sigil_context_pack`, `sigil_focus_slice` | Macro architecture, `300..8000` token-budgeted editing bundles, signature & `didYouMean` lookup |
| `sigil_slice_export` | Extracts minimal self-contained compilable `.lean` slice (cuts ~42s monolith rebuilds to ~2–7s) |
| `sigil_lemma_search`, `sigil_hole_radar` | Finds proved local lemmas by `takes`/`returns`/`name_like` & scouts open `sorry` goals |
| `sigil_impact_checklist`, `sigil_blast_radius` | Depth-1 consumers, affected `#print axioms` contracts & transitive collapse cascade |
| `sigil_integrity_check`, `sigil_spec_diff`, `sigil_guard` | Kernel-truth anti-cheat gate (`--kernel`), signature drift check (`weakened`/`strengthened`), combined guard (`delta_only`) |
| `sigil_open_visual` | Opens the interactive Glass Cockpit GUI on a target declaration |

### 3. `SigilIR v1` WorkZone & Circuit-Breaker Tools (10 Tools — `crates/sigil-mcp`)

| Tool | Purpose |
|---|---|
| `sigil_get_pins`, `sigil_resolve_pin` | Read & resolve human-placed Pin-to-Agent tasks in `.sigil/pins.json` |
| `sigil_workzone_slice` | Compact ~300-token WorkZone slice: writable/locked boundaries, `#Verifier` locks, Circuit Breaker & live probes |
| `sigil_apply_atom_patch` | Transactional Atom patcher: blocks `#Verifier`/locked writes, runs Tier-0 + Tier-1 `rustc`, rolls back on error |
| `sigil_verify_tier0`, `sigil_compile_project`, `sigil_verify_tier2` | Fast 6-law Tier-0 check (<10 ms), Rust crate codegen + `cargo check`, deterministic/extreme-value Tier-2 fuzzer |
| `sigil_emit_lean_contracts`, `sigil_get_ledger`, `sigil_run_plugins` | Emit Lean 4 contract skeletons (`LeanBridge v1`), inspect `.sigil/ledger.jsonl`, run external stdio plugins |

---

## Headless CLI & CI Gates

```powershell
cargo test --workspace
cargo build --release -p sigil-studio

# Zero-config joint Rust + Lean 4 architectural audit
.\target\release\sigil-studio.exe --rust path\to\crate --attach-lean path\to\Proofs.lean --agent-md
.\target\release\sigil-studio.exe --rust path\to\crate --attach-lean path\to\Proofs.lean --agent-json

# Standalone telemetry example
.\target\release\sigil-studio.exe --rust examples\sigil-telemetry --attach-lean examples\sigil-telemetry\TelemetryProofs.lean --agent-md

# Lean kernel guard & exit-code CI gate (inherited directly by sigil-studio)
.\target\release\sigil-studio.exe before.lean --guard-with after.lean --kernel --delta-only

# Start the 26-tool MCP server
.\target\release\sigil-studio.exe --mcp
```

**Deterministic Exit Codes:** `0` = PASS | `1` = usage/parse/I/O error | `2` = integrity violation, spec drift, or missing target.

---

## Workspace Architecture & Companion Repositories

- **`crates/sigil-ir`**: `SigilIR v1` schema ([`docs/SIGIL_IR_V1_CONTRACT.md`](docs/SIGIL_IR_V1_CONTRACT.md)), DAG stratification, library rings, outer N-gon linked projects, WorkZone, PinBoard, Circuit Breaker, append-only ledger, Tier-0 laws & stdio plugin protocol.
- **`crates/sigil-codegen`**: Dual codegen backends — Rust (`#[axiom_zero(no_unsafe)]`, Tier-1 `cargo check`, Tier-2 deterministic/extreme-value fuzzer) + Lean 4 contract generation (`generated/lean/`).
- **`crates/sigil-mcp`**: 10 WorkZone, Pin, Tier-0/1/2, Ledger, Lean-emit & Plugin MCP tools.
- **`crates/sigil-studio`**: Unified binary integrating `sigil-viewer` (`sigil-lean`), zero-config Rust parser (`RustFnAnatomy`), two-layer Rust<->Lean visual navigation, and 4 Rust+Lean Studio MCP tools.

| Companion Repository | Role |
|---|---|
| [**`sigil-lean`** (`lean-sigil`)](https://github.com/Worobushka/sigil-lean) | Upstream `sigil-viewer` Lean 4 proof engine, slice compiler, kernel-truth auditor & visual core |
| [**`axiom-zero`**](https://github.com/Worobushka/axiom-zero) | Compile-time Rust safety/totality checker enforced across the workspace |

### Co-Developing with Local `sigil-lean`

`crates/sigil-studio/Cargo.toml` pulls `sigil-viewer` directly from `https://github.com/Worobushka/sigil-lean.git`.
When hacking on both repos side by side in a sibling `../lean-sigil` directory, copy `.cargo/config.toml.example` to `.cargo/config.toml` (gitignored) to activate the local `[patch]` override.

---

## Visual Glass Cockpit (for Humans)

- Launch interactively: `.\sigil-rust.cmd telemetry` or `.\target\release\sigil-studio.exe --rust path\to\crate --attach-lean path\to\Proofs.lean`
- **Dual-Layer Rust <-> Lean 4 Astrolabe:** Outer Lean 4 underlay rings linked directly to Rust functions via theorem portals.
- **`K` Module Macro-Folding:** Collapses module directories (e.g. an 80-fn engine module) into an acyclic cluster DAG with a clean non-overlapping concentric sub-ring interior and double-click unfold.
- **Rust Function Anatomy (`draw_sigil_single_node` & Telemetry Mandala):**
  - Inside Single View: **Rust Execution Circuit** showing `[!UNSAFE]`, `[CLAMP]`, `[GUARD]`, `[BR]`, `[LOOP]`, `[MUT]`, clickable `[CALL]` nodes, and left inner-rim **`self.<field>` `[R]`/`[W]`** chips; plus full `RUST ANATOMY:` breakdown in the Right Inspector.
  - Inside Macro Atlas: **4-quadrant telemetry mandala** on each Atom + zoomed metric summary line.
- **Clean Hover Edges (`E`):** `HoverOnly` (`CONE`) edge mode strictly follows the hovered node without pinning previous selections.
