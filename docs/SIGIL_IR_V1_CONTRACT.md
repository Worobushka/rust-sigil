# SigilIR v1 & LeanBridge v1.0.0 — Frozen Interoperability Contract

> **Status:** FROZEN (`SIGIL_IR_SCHEMA_VERSION = 1`, `LEAN_BRIDGE_PROTOCOL_VERSION = "1.0.0"`, `PLUGIN_PROTOCOL_VERSION = "1.0.0"`)

## 1. Purpose: Unified Window Across Autonomous `sigil-rust` & `sigil-lean`

This contract guarantees that `sigil-rust` (`crates/sigil-ir`, `crates/sigil-codegen`, `crates/sigil-mcp`, Rust composition layer) and `sigil-lean` (Lean 4 parser, proof circuit & astrolabe) can be split into independent repositories while still operating seamlessly inside a **single unified window**:

- **Autonomous `sigil-lean`**: opens `.lean` / folders / `.json` / Git URLs in `InspectMode`.
- **Autonomous `sigil-rust`**: opens `project.sigil.json` in `InspectMode` (1-to-1 `sigil-lean` standard UI & hotkeys) and toggles `EditDebugMode` via `F2`.
- **Combined Two-Layer Mode**: when `project.leanFoundation` is present, the Lean 4 foundation renders beneath the code circle (2D dimmed + 3D lower plane) with Koch proof triangles, magnetic hexagonal portals, and `Alt+Down` / `Alt+Up` layer traversal.

## 2. Core Data Contracts (`crates/sigil-ir`)

| Artifact | Path | Format | Stability |
|---|---|---|---|
| Project Manifest (SSOT) | `project.sigil.json` | Canonical JSON (`schemaVersion: 1`) | Frozen v1 |
| Human Pin Board | `.sigil/pins.json` | JSON (`PinBoard`) | Frozen v1 |
| Circuit Breaker State | `.sigil/breaker.json` | JSON (`CircuitBreaker`) | Frozen v1 |
| Append-Only Audit Ledger | `.sigil/ledger.jsonl` | JSON Lines (`LedgerEntry`) | Frozen v1 |
| Live Tier-2 Data Probes | `.sigil/probes.json` | JSON map `nodeId -> DebugValue` | Frozen v1 |
| External Plugin Registry | `.sigil/plugins.json` | JSON (`PluginRegistry`) | Frozen v1 |
| LeanBridge Manifest | In-memory / MCP JSON | `LeanBridgeManifest` (`1.0.0`) | Frozen v1 |

## 3. Dual Codegen Backends (`crates/sigil-codegen`)

1. **Rust Backend (`generated/`)**:
   - `types.rs`: `TypeDef` (`struct`, `enum`, `type`) + Law-1 Domain newtypes.
   - `externals.rs`: typed bridges to `Outgoing` linked projects on the outer N-gon.
   - `level0.rs`, `atoms/*.rs`, `combinators.rs`, `composites.rs` (multi-output tuples, `&[T]` slice deref coercion, `#[axiom_zero(no_unsafe)]`).
   - **Tier-1**: `cargo check --message-format=json` mapped back to `// @sigil-node:<id>`.
   - **Tier-2**: `sigil_tier2_harness` streaming ticks, `#Deterministic` FNV-1a digest, `#Total` extreme-value fuzzing, `ShadowDiff`, `#Budget`, live `Data Probes`, and `TestAttachment` status sync.
2. **Lean 4 Contract Backend (`generated/lean/`)**:
   - `<Project>Contracts.lean`: `structure` / `inductive` / `abbrev`, Domain newtypes, stratified `0 -> k` contract theorems, optional auto-binding into `node.lean_refs`.

## 4. External `stdio` Plugin Protocol (`PLUGIN_PROTOCOL_VERSION = "1.0.0"`)

Plugins are declared in `.sigil/plugins.json` with `kind` in:
- `languageProvider`
- `gateAuditor`
- `visualLens`
- `workflowHook`

Each invocation writes a single JSON line (`PluginRequest`) to `stdin` and reads a single JSON line (`PluginResponse`) from `stdout`:

    { "ok": true, "diagnostics": [], "lensColors": {}, "notes": ["..."] }

## 5. Native MCP Gateway (17 Tools over JSON-RPC 2.0 `stdio`)

- **Lean 4 (7):** `sigil_audit`, `sigil_focus_slice`, `sigil_blast_radius`, `sigil_integrity_check`, `sigil_spec_diff`, `sigil_hole_radar`, `sigil_open_visual`
- **SIGIL WorkZone, Tier-0/1/2, Ledger, Lean Backend & Plugins (10):**
  `sigil_get_pins`, `sigil_resolve_pin`, `sigil_workzone_slice`, `sigil_verify_tier0`, `sigil_compile_project`, `sigil_apply_atom_patch`, `sigil_get_ledger`, `sigil_verify_tier2`, `sigil_emit_lean_contracts`, `sigil_run_plugins`

## 6. Extraction Guide for Standalone `sigil-rust` Repo

1. Move `crates/sigil-ir`, `crates/sigil-codegen`, `crates/sigil-mcp`, and `examples/` into `sigil-rust` (keeping exact crate names and `SigilIR v1` schema).
2. In `sigil-lean`'s `Cargo.toml`, reference `sigil-ir`, `sigil-codegen`, and `sigil-mcp` via git/path or crates.io dependency behind an optional feature `sigil-rust` (enabled by default in the unified studio build).
3. Neither side ever duplicates HUD chrome or hotkeys — `AppMode::Inspect` remains 100% `sigil-lean` standard, and `AppMode::EditDebug` (`F2`) activates composition editing.
