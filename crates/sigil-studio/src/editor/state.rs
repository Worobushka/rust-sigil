use crate::editor::commands::{
    EditorHistory, NewNodeTemplate, PropField, active_scope_ref, add_node_in_scope, connect_ports_in_scope,
    delete_node_in_scope, disconnect_input_port, toggle_node_lock_spec, toggle_node_mark,
    read_node_property, update_node_property, wrap_selected_in_container,
};
use crate::layout::sigil_layout::{
    SigilMacroFolded, SigilMacroLayout, build_folded_sigil_project, build_sigil_macro_layout,
};
use crate::rust_parser::RustFnAnatomy;
use sigil_viewer::model::ModuleGraph;
use axiom_zero::axiom_zero;
use sigil_codegen::{CompileReport, Tier2Report};
use sigil_ir::{AgentPin, CircuitBreaker, ContainerForm, LedgerEntry, Mark, NodeKind, PinBoard, PinStatus, PinTag, SigilProject, Tier0Report};
use std::collections::BTreeMap;
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveLayer {
    CodeTop,
    LeanBottom,
}

#[derive(Debug, Clone)]
pub struct PortalHit {
    pub code_node_id: String,
    pub lean_decl: String,
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioView {
    MacroAstrolabe,
    Composer2D,
}

#[axiom_zero(no_unsafe)]
impl StudioView {
    pub fn toggle(self) -> Self {
        match self {
            Self::MacroAstrolabe => Self::Composer2D,
            Self::Composer2D => Self::MacroAstrolabe,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::MacroAstrolabe => "MACRO ASTROLABE",
            Self::Composer2D => "2D COMPOSER",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarAction {
    ToggleView,
    AddLevel0,
    AddAtom,
    AddAdapter,
    AddComposite,
    WrapPipeline,
    WrapBoundedRec,
    TogglePure,
    ToggleVerifier,
    ToggleLockSpec,
    DeleteSelected,
    Undo,
    Redo,
    Save,
    Compile,
    ToggleStrictness,
    PinSelected,
    ResetBreaker,
    RunTier2,
    ToggleProbes,
    ToggleAiDiff,
}

#[derive(Debug, Clone)]
pub struct PortHit {
    pub node_id: String,
    pub port_id: String,
    pub is_output: bool,
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
}

#[derive(Debug, Clone)]
pub struct ToolbarHit {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
    pub action: ToolbarAction,
}

pub struct SigilStudioSession {
    pub project_dir: PathBuf,
    pub source_locs: std::collections::HashMap<String, (PathBuf, usize)>,
    pub rust_anatomy: std::collections::HashMap<String, RustFnAnatomy>,
    pub project: SigilProject,
    pub layout: SigilMacroLayout,
    pub tier0: Tier0Report,
    pub last_compile: Option<CompileReport>,
    pub view: StudioView,
    pub scope_path: Vec<String>,
    pub selected_node: Option<String>,
    pub wiring_from: Option<(String, String)>,
    pub port_hits: Vec<PortHit>,
    pub toolbar_hits: Vec<ToolbarHit>,
    pub history: EditorHistory,
    pub dirty: bool,
    pub pin_board: PinBoard,
    pub breaker: CircuitBreaker,
    pub hide_containers_overlay: bool,
    pub wave_nodes: HashSet<String>,
    pub wave_start: Option<f64>,
    pub active_layer: ActiveLayer,
    pub lean_pan_x: f64,
    pub lean_pan_y: f64,
    pub lean_target_pan_x: f64,
    pub lean_target_pan_y: f64,
    pub focused_lean_decl: Option<String>,
    pub return_from_lean_node: Option<String>,
    pub portal_hits: Vec<PortalHit>,
    pub portal_phases: std::collections::HashMap<String, f64>,
    pub prop_edit: Option<(String, PropField, String)>,
    pub ledger: Vec<LedgerEntry>,
    pub probes: BTreeMap<String, String>,
    pub stale_doc_nodes: HashSet<String>,
    pub last_tier2: Option<Tier2Report>,
    pub ai_diff_only: bool,
    pub show_probes: bool,
    pub macro_folded: bool,
    pub folded_cache: Option<SigilMacroFolded>,
}

#[axiom_zero(no_unsafe)]
impl SigilStudioSession {
    pub fn load(path: PathBuf, now_time: f64) -> Result<Self, String> {
        let project_dir = if path.is_dir() {
            path
        } else {
            path.parent().map(|p| p.to_path_buf()).unwrap_or(path)
        };
        let project = sigil_ir::load_project(&project_dir)?;
        let layout = build_sigil_macro_layout(&project);
        let tier0 = sigil_ir::verify_project_tier0(&project);
        let first_sel = project.nodes.first().map(|n| n.id.clone());
        let pin_board = sigil_ir::load_pins(&project_dir).unwrap_or_default();
        let breaker = sigil_mcp::load_breaker(&project_dir).unwrap_or_default();
        let ledger = sigil_ir::load_ledger(&project_dir).unwrap_or_default();
        let probes = sigil_ir::load_probes(&project_dir).unwrap_or_default();
        let stale_doc_nodes: HashSet<String> = sigil_ir::compute_stale_doc_nodes(&project, &project_dir).into_iter().collect();
        let show_probes = !probes.is_empty();
        Ok(Self {
            project_dir,
            source_locs: std::collections::HashMap::new(),
            rust_anatomy: std::collections::HashMap::new(),
            project,
            layout,
            tier0,
            last_compile: Option::default(),
            view: StudioView::MacroAstrolabe,
            scope_path: Vec::new(),
            selected_node: first_sel,
            wiring_from: Option::default(),
            port_hits: Vec::new(),
            toolbar_hits: Vec::new(),
            history: EditorHistory::default(),
            dirty: false,
            pin_board,
            breaker,
            hide_containers_overlay: false,
            wave_nodes: HashSet::new(),
            wave_start: Some(now_time),
            active_layer: ActiveLayer::CodeTop,
            lean_pan_x: 0.0,
            lean_pan_y: 0.0,
            lean_target_pan_x: 0.0,
            lean_target_pan_y: 0.0,
            focused_lean_decl: Option::default(),
            return_from_lean_node: Option::default(),
            portal_hits: Vec::new(),
            portal_phases: std::collections::HashMap::new(),
            prop_edit: Option::default(),
            ledger,
            probes,
            stale_doc_nodes,
            last_tier2: Option::default(),
            ai_diff_only: false,
            show_probes,
            macro_folded: false,
            folded_cache: Option::default(),
        })
    }

    pub fn from_parsed_rust(parsed: crate::rust_parser::ParsedRustWorkspace, now_time: f64) -> Self {
        let layout = build_sigil_macro_layout(&parsed.project);
        let tier0 = sigil_ir::verify_project_tier0(&parsed.project);
        let first_sel = parsed.project.nodes.first().map(|n| n.id.clone());
        Self {
            project_dir: parsed.root_dir,
            source_locs: parsed.source_locs,
            rust_anatomy: parsed.rust_anatomy,
            project: parsed.project,
            layout,
            tier0,
            last_compile: Option::default(),
            view: StudioView::MacroAstrolabe,
            scope_path: Vec::new(),
            selected_node: first_sel,
            wiring_from: Option::default(),
            port_hits: Vec::new(),
            toolbar_hits: Vec::new(),
            history: EditorHistory::default(),
            dirty: false,
            pin_board: PinBoard::default(),
            breaker: CircuitBreaker::default(),
            hide_containers_overlay: false,
            wave_nodes: HashSet::new(),
            wave_start: Some(now_time),
            active_layer: ActiveLayer::CodeTop,
            lean_pan_x: 0.0,
            lean_pan_y: 0.0,
            lean_target_pan_x: 0.0,
            lean_target_pan_y: 0.0,
            focused_lean_decl: Option::default(),
            return_from_lean_node: Option::default(),
            portal_hits: Vec::new(),
            portal_phases: std::collections::HashMap::new(),
            prop_edit: Option::default(),
            ledger: Vec::new(),
            probes: BTreeMap::new(),
            stale_doc_nodes: HashSet::new(),
            last_tier2: Option::default(),
            ai_diff_only: false,
            show_probes: false,
            macro_folded: false,
            folded_cache: Option::default(),
        }
    }

    pub fn refresh_after_edit(&mut self, changed_node: Option<&str>, now_time: f64) {
        self.layout = build_sigil_macro_layout(&self.project);
        if let Some(nid) = changed_node {
            let br_rep = sigil_ir::verify_blast_radius_tier0(&self.project, &[nid.to_string()]);
            self.wave_nodes = br_rep.checked_nodes.into_iter().collect();
        } else {
            self.wave_nodes = self.project.nodes.iter().map(|n| n.id.clone()).collect();
        }
        self.tier0 = sigil_ir::verify_project_tier0(&self.project);
        if self.macro_folded {
            self.folded_cache = Some(build_folded_sigil_project(&self.project));
        }
        self.wave_start = Some(now_time);
        self.dirty = true;
    }

    pub fn enter_composite(&mut self, node_id: &str) -> bool {
        let (nodes, _, _) = active_scope_ref(&self.project, &self.scope_path);
        if let Some(n) = nodes.iter().find(|n| n.id == node_id) {
            if matches!(n.kind, NodeKind::Composite { .. }) {
                self.scope_path.push(node_id.to_string());
                self.view = StudioView::Composer2D;
                self.wiring_from = Option::default();
                let (inner, _, _) = active_scope_ref(&self.project, &self.scope_path);
                self.selected_node = inner.first().map(|x| x.id.clone());
                return true;
            }
        }
        false
    }

    pub fn step_out_scope(&mut self) -> bool {
        if self.scope_path.pop().is_some() {
            self.wiring_from = Option::default();
            let (nodes, _, _) = active_scope_ref(&self.project, &self.scope_path);
            self.selected_node = nodes.first().map(|x| x.id.clone());
            true
        } else if self.view == StudioView::Composer2D {
            self.view = StudioView::MacroAstrolabe;
            self.wiring_from = Option::default();
            true
        } else {
            false
        }
    }

    pub fn perform_action(&mut self, action: ToolbarAction, now_time: f64) -> String {
        match action {
            ToolbarAction::ToggleView => {
                self.view = self.view.toggle();
                self.wiring_from = Option::default();
                format!("VIEW: {}", self.view.label())
            }
            ToolbarAction::AddLevel0 => {
                self.history.push_snapshot(self.project.clone());
                let id = add_node_in_scope(&mut self.project, &self.scope_path, NewNodeTemplate::Level0);
                self.selected_node = Some(id.clone());
                self.view = StudioView::Composer2D;
                self.refresh_after_edit(Some(&id), now_time);
                format!("ADDED Level0 `{id}`")
            }
            ToolbarAction::AddAtom => {
                self.history.push_snapshot(self.project.clone());
                let id = add_node_in_scope(&mut self.project, &self.scope_path, NewNodeTemplate::Atom);
                self.selected_node = Some(id.clone());
                self.view = StudioView::Composer2D;
                self.refresh_after_edit(Some(&id), now_time);
                format!("ADDED Atom `{id}`")
            }
            ToolbarAction::AddAdapter => {
                self.history.push_snapshot(self.project.clone());
                let id = add_node_in_scope(&mut self.project, &self.scope_path, NewNodeTemplate::TypeAdapter);
                self.selected_node = Some(id.clone());
                self.view = StudioView::Composer2D;
                self.refresh_after_edit(Some(&id), now_time);
                format!("ADDED TypeAdapter `{id}` (#Raw -> #Normalized)")
            }
            ToolbarAction::AddComposite => {
                self.history.push_snapshot(self.project.clone());
                let id = add_node_in_scope(&mut self.project, &self.scope_path, NewNodeTemplate::Composite);
                self.selected_node = Some(id.clone());
                self.view = StudioView::Composer2D;
                self.refresh_after_edit(Some(&id), now_time);
                format!("ADDED Composite `{id}`")
            }
            ToolbarAction::WrapPipeline => {
                let Some(sel) = self.selected_node.clone() else { return "Select a node first.".into(); };
                self.history.push_snapshot(self.project.clone());
                match wrap_selected_in_container(&mut self.project, &self.scope_path, &sel, ContainerForm::Pipeline) {
                    Ok(cid) => { self.refresh_after_edit(Some(&sel), now_time); format!("CREATED Pipeline `{cid}`") }
                    Err(e) => e,
                }
            }
            ToolbarAction::WrapBoundedRec => {
                let Some(sel) = self.selected_node.clone() else { return "Select a node first.".into(); };
                self.history.push_snapshot(self.project.clone());
                match wrap_selected_in_container(&mut self.project, &self.scope_path, &sel, ContainerForm::BoundedRecurse) {
                    Ok(cid) => { self.refresh_after_edit(Some(&sel), now_time); format!("CREATED BoundedRecurse `{cid}`") }
                    Err(e) => e,
                }
            }
            ToolbarAction::TogglePure => {
                let Some(sel) = self.selected_node.clone() else { return "Select a node first.".into(); };
                self.history.push_snapshot(self.project.clone());
                let on = toggle_node_mark(&mut self.project, &self.scope_path, &sel, Mark::purity("Pure")).unwrap_or(false);
                self.refresh_after_edit(Some(&sel), now_time);
                format!("`{sel}` #Pure = {}", if on { "ON" } else { "OFF" })
            }
            ToolbarAction::ToggleVerifier => {
                let Some(sel) = self.selected_node.clone() else { return "Select a node first.".into(); };
                self.history.push_snapshot(self.project.clone());
                let on = toggle_node_mark(&mut self.project, &self.scope_path, &sel, Mark::role("Verifier")).unwrap_or(false);
                self.refresh_after_edit(Some(&sel), now_time);
                format!("`{sel}` #Verifier = {}", if on { "ON" } else { "OFF" })
            }
            ToolbarAction::ToggleLockSpec => {
                let Some(sel) = self.selected_node.clone() else { return "Select a node first.".into(); };
                self.history.push_snapshot(self.project.clone());
                let on = toggle_node_lock_spec(&mut self.project, &self.scope_path, &sel).unwrap_or(false);
                self.refresh_after_edit(Some(&sel), now_time);
                format!("`{sel}` [Lock Spec] = {}", if on { "LOCKED" } else { "UNLOCKED" })
            }
            ToolbarAction::DeleteSelected => {
                let Some(sel) = self.selected_node.clone() else { return "Select a node to delete.".into(); };
                let snap = self.project.clone();
                match delete_node_in_scope(&mut self.project, &self.scope_path, &sel) {
                    Ok(()) => {
                        self.history.push_snapshot(snap);
                        self.selected_node = Option::default();
                        self.wiring_from = Option::default();
                        self.refresh_after_edit(Option::default(), now_time);
                        format!("DELETED `{sel}`")
                    }
                    Err(e) => e,
                }
            }
            ToolbarAction::Undo => {
                if self.history.undo(&mut self.project) {
                    self.wiring_from = Option::default();
                    self.refresh_after_edit(Option::default(), now_time);
                    "UNDO".into()
                } else {
                    "Nothing to undo".into()
                }
            }
            ToolbarAction::Redo => {
                if self.history.redo(&mut self.project) {
                    self.wiring_from = Option::default();
                    self.refresh_after_edit(Option::default(), now_time);
                    "REDO".into()
                } else {
                    "Nothing to redo".into()
                }
            }
            ToolbarAction::Save => match sigil_ir::save_project(&self.project, &self.project_dir) {
                Ok(p) => { self.dirty = false; format!("SAVED -> {}", p.display()) }
                Err(e) => format!("SAVE ERR: {e}"),
            },
            ToolbarAction::Compile => match sigil_codegen::compile_project(&self.project, &self.project_dir, true) {
                Ok(rep) => {
                    self.tier0 = rep.tier0.clone();
                    let msg = if rep.success {
                        format!("COMPILED OK -> {}/generated", self.project_dir.display())
                    } else if !rep.tier0.passed {
                        format!("TIER-0 BLOCKED ({} errors)", rep.tier0.error_count)
                    } else {
                        let e = rep.tier1.as_ref().map(|t| t.error_count).unwrap_or(1);
                        format!("TIER-1 RUSTC FAILED ({e} errors)")
                    };
                    self.last_compile = Some(rep);
                    self.wave_nodes = self.project.nodes.iter().map(|n| n.id.clone()).collect();
                    self.wave_start = Some(now_time);
                    msg
                }
                Err(e) => format!("COMPILE ERR: {e}"),
            },
            ToolbarAction::ToggleStrictness => {
                self.project.strictness = self.project.strictness.toggle();
                self.tier0 = sigil_ir::verify_project_tier0(&self.project);
                self.wave_nodes = self.project.nodes.iter().map(|n| n.id.clone()).collect();
                self.wave_start = Some(now_time);
                format!("MODE: {} | T0: {}E/{}W", self.project.strictness.label(), self.tier0.error_count, self.tier0.warning_count)
            }
            ToolbarAction::PinSelected => {
                let Some(sel) = self.selected_node.clone() else { return "Select a node to Pin-to-Agent.".into(); };
                if sel.starts_with("__prj__:") || sel.starts_with("__lean__:") {
                    return "Select a local code node to Pin-to-Agent (not external project or Lean proof).".into();
                }
                if let Some(pos) = self.pin_board.pins.iter().position(|p| p.target_node.as_deref() == Some(sel.as_str()) && p.status == PinStatus::Open) {
                    self.pin_board.pins.remove(pos);
                    let _ = sigil_ir::save_pins(&self.project_dir, &self.pin_board);
                    format!("UNPINNED `{sel}`")
                } else {
                    let is_ver = self.project.node(&sel).map(|n| n.is_verifier()).unwrap_or(false);
                    let pid = format!("pin-{}-{}", sel, self.pin_board.pins.len().saturating_add(1));
                    self.pin_board.pins.push(AgentPin {
                        id: pid.clone(),
                        target_node: Some(sel.clone()),
                        target_container: Option::default(),
                        tag: if is_ver { PinTag::ModifySpec } else { PinTag::ImplementAtom },
                        note: format!("Pinned from SIGIL Studio on `{sel}`"),
                        status: PinStatus::Open,
                        created_at_epoch: 0,
                    });
                    if !is_ver {
                        self.project.work_zone.active = true;
                        if !self.project.work_zone.writable_nodes.iter().any(|x| x == &sel) {
                            self.project.work_zone.writable_nodes.push(sel.clone());
                        }
                        let _ = sigil_ir::save_project(&self.project, &self.project_dir);
                    }
                    let _ = sigil_ir::save_pins(&self.project_dir, &self.pin_board);
                    format!("PINNED `{sel}` -> .sigil/pins.json ({pid})")
                }
            }
            ToolbarAction::ResetBreaker => {
                self.breaker.record_success();
                let _ = sigil_mcp::save_breaker(&self.project_dir, &self.breaker);
                "CIRCUIT BREAKER RESET".into()
            }
            ToolbarAction::RunTier2 => {
                match sigil_codegen::run_tier2_stream_verify(&mut self.project, &self.project_dir, 60) {
                    Ok(rep) => {
                        let _ = sigil_ir::save_project(&self.project, &self.project_dir);
                        self.probes = rep.data_probes.clone();
                        self.show_probes = true;
                        self.ledger = sigil_ir::load_ledger(&self.project_dir).unwrap_or_default();
                        self.stale_doc_nodes = sigil_ir::compute_stale_doc_nodes(&self.project, &self.project_dir).into_iter().collect();
                        let msg = format!(
                            "TIER-2 {}: {}t | det={} fuzz={} avg={:.1}us ({} probes)",
                            if rep.passed { "PASS" } else { "FAIL" },
                            rep.ticks,
                            rep.deterministic_passed,
                            rep.total_fuzz_passed,
                            rep.avg_step_us,
                            rep.data_probes.len()
                        );
                        self.last_tier2 = Some(rep);
                        self.wave_nodes = self.project.nodes.iter().map(|n| n.id.clone()).collect();
                        self.wave_start = Some(now_time);
                        msg
                    }
                    Err(e) => format!("TIER-2 ERR: {e}"),
                }
            }
            ToolbarAction::ToggleProbes => {
                self.probes = sigil_ir::load_probes(&self.project_dir).unwrap_or_else(|_| self.probes.clone());
                self.show_probes = !self.show_probes;
                format!(
                    "DATA PROBES: {} ({} values)",
                    if self.show_probes { "ON" } else { "OFF" },
                    self.probes.len()
                )
            }
            ToolbarAction::ToggleAiDiff => {
                self.ledger = sigil_ir::load_ledger(&self.project_dir).unwrap_or_default();
                self.stale_doc_nodes = sigil_ir::compute_stale_doc_nodes(&self.project, &self.project_dir).into_iter().collect();
                self.ai_diff_only = !self.ai_diff_only;
                format!(
                    "AI-DIFF / GHOST DIFF: {} ({} ledger entries)",
                    if self.ai_diff_only { "ON" } else { "OFF" },
                    self.ledger.len()
                )
            }

        }
    }

    pub fn try_connect_ports(&mut self, fn_id: &str, fp_id: &str, tn_id: &str, tp_id: &str, now_time: f64) -> String {
        let snap = self.project.clone();
        match connect_ports_in_scope(&mut self.project, &self.scope_path, fn_id, fp_id, tn_id, tp_id) {
            Ok(msg) => {
                self.history.push_snapshot(snap);
                self.refresh_after_edit(Some(tn_id), now_time);
                msg
            }
            Err(e) => e,
        }
    }

    pub fn try_disconnect_port(&mut self, tn_id: &str, tp_id: &str, now_time: f64) -> Option<String> {
        let snap = self.project.clone();
        if disconnect_input_port(&mut self.project, &self.scope_path, tn_id, tp_id) {
            self.history.push_snapshot(snap);
            self.refresh_after_edit(Some(tn_id), now_time);
            Some(format!("DISCONNECTED `{tn_id}.{tp_id}`"))
        } else {
            Option::default()
        }
    }

    pub fn begin_prop_edit(&mut self, field: PropField) -> bool {
        let Some(sel) = self.selected_node.clone() else { return false };
        if sel.starts_with("__prj__:") || sel.starts_with("__lean__:") {
            return false;
        }
        if let Some(cur) = read_node_property(&self.project, &self.scope_path, &sel, field) {
            self.prop_edit = Some((sel, field, cur));
            true
        } else {
            false
        }
    }

    pub fn cycle_prop_edit(&mut self) -> bool {
        let order = [PropField::Label, PropField::ConstExpr, PropField::Doc, PropField::OutPortType];
        let start_idx = self
            .prop_edit
            .as_ref()
            .and_then(|(_, f, _)| order.iter().position(|x| x == f))
            .map(|i| i.saturating_add(1))
            .unwrap_or(0);
        for offset in 0..order.len() {
            let idx = axiom_zero::total_rem_usize(start_idx.saturating_add(offset), order.len(), 0);
            if let Some(&field) = order.get(idx) {
                if self.begin_prop_edit(field) {
                    return true;
                }
            }
        }
        false
    }

    pub fn commit_prop_edit(&mut self, now_time: f64) -> Option<String> {
        let (nid, field, val) = self.prop_edit.take()?;
        let snap = self.project.clone();
        match update_node_property(&mut self.project, &self.scope_path, &nid, field, &val) {
            Ok(msg) => {
                self.history.push_snapshot(snap);
                self.refresh_after_edit(Some(&nid), now_time);
                Some(msg)
            }
            Err(e) => Some(e),
        }
    }
}
#[axiom_zero(no_unsafe)]
pub fn load_lean_foundation_graph(
    project_dir: &std::path::Path,
    found: Option<&sigil_ir::LeanFoundation>,
) -> Option<(ModuleGraph, std::collections::HashMap<String, PathBuf>)> {
    let lf = found?;
    let target = project_dir.join(&lf.source);
    if !target.exists() {
        return Option::default();
    }
    let res = if target.is_file()
        && target
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.eq_ignore_ascii_case("json"))
            .unwrap_or(false)
    {
        sigil_viewer::bridge::load_graph_from_json(&target).map(|g| (g, std::collections::HashMap::new()))
    } else {
        let mut files = Vec::new();
        sigil_viewer::bridge::collect_lean_files_filtered(&target, &mut files);
        files.sort();
        sigil_viewer::lean_parser::parse_lean_paths(&files).map(|(g, sources, _)| (g, sources))
    };
    match res {
        Ok((mut g, sources)) => {
            if !lf.label.trim().is_empty() {
                g.module_name = lf.label.clone();
            }
            Some((g, sources))
        }
        Err(_) => Option::default(),
    }
}


