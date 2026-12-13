use crate::editor::commands::PropField;
use crate::editor::state::{ActiveLayer, SigilStudioSession, StudioView, ToolbarAction, load_lean_foundation_graph};
use crate::layout::sigil_layout::{
    SigilMacroLayout, build_folded_sigil_project, find_linked_project,
};
use crate::render::composer::{draw_composer_2d, draw_studio_toolbar};
use crate::render::lean_overlay::{compute_lean_underlay_ratio, draw_lean_underlay_2d, find_lean_node_pos};
use crate::render::multi_project::{
    SigilRenderState, collect_sigil_gravity_wells, draw_sigil_3d, draw_sigil_lean_portals_pass,
    draw_sigil_macro, sigil_lens_colors,
};
use crate::render::sigil_inspect::{
    SigilTwinPair, compute_sigil_twins, draw_sigil_blueprint, draw_sigil_single_node,
    sigil_xray_step_info,
};
use crate::rust_parser::{ParsedRustWorkspace, is_rust_path, parse_rust_path};
use crate::studio_helpers::{
    build_sigil_filtered_nodes, export_sigil_svg, fetch_git_rust_only, load_lean_links_sidecar,
    resolve_sigil_vscode_target, save_lean_links_sidecar, smart_auto_link_lean,
};
use axiom_zero::{axiom_zero, total_clamp_f32, total_div_f64};
use sigil_ir::Severity;
use sigil_viewer::audio::{AudioEngine, HarmonyScale};
use sigil_viewer::backend::{
    BackendCmd, BackendOutcome, BackendViewCtx, CodeBackend, HudCodeInfo, HudCodeInspector,
    HudCodeItem, HudPropRow, HudRadarData, HudTextLine,
};
use sigil_viewer::layout::atlas::{AtlasLayout, AtlasStyle};
use sigil_viewer::model::GraphIndex;
use sigil_viewer::render::circle_draw::{HitTarget, Projection3D, draw_warped_grid};
use sigil_viewer::render::framebuffer::Framebuffer;
use sigil_viewer::render::hud::{BOT_BAR_H, TOP_BAR_H};
use sigil_viewer::render::palette;
use sigil_viewer::scene::{AppMode, LeftTab, ListFilter, SortMode};
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

enum LoadedPayload {
    SigilManifest(PathBuf),
    RustWorkspace(ParsedRustWorkspace),
}

pub struct SigilStudioBackend {
    pub session: Option<SigilStudioSession>,
    pub app_mode: AppMode,
    pub single_mode: bool,
    pub code_breadcrumbs: Vec<String>,
    pub twins: Vec<SigilTwinPair>,
    pub filtered_code: Vec<String>,
    pub filtered_lean: Vec<String>,
    pub list_filter: ListFilter,
    pub last_code_node: Option<String>,
}

#[axiom_zero(no_unsafe)]
impl Default for SigilStudioBackend {
    fn default() -> Self {
        Self {
            session: Option::default(),
            app_mode: AppMode::Inspect,
            single_mode: false,
            code_breadcrumbs: Vec::new(),
            twins: Vec::new(),
            filtered_code: Vec::new(),
            filtered_lean: Vec::new(),
            list_filter: ListFilter::All,
            last_code_node: Option::default(),
        }
    }
}

#[axiom_zero(no_unsafe)]
fn fetch_git_rust_bg(url: &str) -> Result<Box<dyn Any + Send>, String> {
    let rres = fetch_git_rust_only(url, Option::default(), false)?;
    let mut parsed = parse_rust_path(&rres.target_path)?;
    parsed.label = format!("{} ({} .rs, {} nodes)", rres.label, rres.file_count, parsed.project.nodes.len());
    Ok(Box::new(LoadedPayload::RustWorkspace(parsed)))
}

#[axiom_zero(no_unsafe)]
fn load_path_bg(path: &Path) -> Result<Box<dyn Any + Send>, String> {
    let is_sigil = (path.is_dir() && path.join("project.sigil.json").is_file())
        || path.file_name().and_then(|s| s.to_str()) == Some("project.sigil.json");
    if is_sigil {
        return Ok(Box::new(LoadedPayload::SigilManifest(path.to_path_buf())));
    }
    if is_rust_path(path) {
        let parsed = parse_rust_path(path)?;
        return Ok(Box::new(LoadedPayload::RustWorkspace(parsed)));
    }
    Err("Not a Rust or SIGIL path".into())
}

#[axiom_zero(no_unsafe)]
fn active_session_view<'a>(
    sess: &'a SigilStudioSession,
    allow_fold: bool,
) -> (&'a sigil_ir::SigilProject, &'a SigilMacroLayout, &'a sigil_ir::Tier0Report) {
    if allow_fold && sess.macro_folded {
        if let Some(ref fc) = sess.folded_cache {
            return (&fc.project, &fc.layout, &fc.tier0);
        }
    }
    (&sess.project, &sess.layout, &sess.tier0)
}

#[axiom_zero(no_unsafe)]
impl SigilStudioBackend {
    fn fold_allowed(&self) -> bool {
        self.app_mode == AppMode::Inspect && !self.single_mode
    }

    fn apply_session(&mut self, mut sess: SigilStudioSession, msg: String, lean: Option<(sigil_viewer::model::ModuleGraph, HashMap<String, PathBuf>)>) -> BackendOutcome {
        let _ = load_lean_links_sidecar(&sess.project_dir, &mut sess.project);
        self.last_code_node = sess.selected_node.clone().filter(|s| !s.starts_with("__"));
        self.twins = compute_sigil_twins(&sess.project);
        self.session = Some(sess);
        self.app_mode = AppMode::Inspect;
        self.single_mode = false;
        self.code_breadcrumbs.clear();
        BackendOutcome {
            handled: true,
            toast: Some(msg),
            reset_camera: true,
            rebuild_lists: true,
            sync_audio: true,
            request_redraw: true,
            loaded_lean_foundation: lean,
            ..BackendOutcome::default()
        }
    }

    fn do_toolbar_action(&mut self, action: ToolbarAction, now_t: f64) -> BackendOutcome {
        let Some(sess) = self.session.as_mut() else { return BackendOutcome::default() };
        let msg = sess.perform_action(action, now_t);
        self.twins = compute_sigil_twins(&sess.project);
        BackendOutcome {
            handled: true,
            toast: Some(msg),
            reset_camera: action == ToolbarAction::ToggleView,
            rebuild_lists: true,
            sync_audio: true,
            request_redraw: true,
            ..BackendOutcome::default()
        }
    }
}

#[axiom_zero(no_unsafe)]
impl CodeBackend for SigilStudioBackend {
    fn has_project(&self) -> bool { self.session.is_some() }

    fn is_code_layer(&self) -> bool {
        self.session.as_ref().map(|s| s.active_layer == ActiveLayer::CodeTop).unwrap_or(false)
    }

    fn set_code_layer(&mut self, active: bool, _focus_lean: Option<String>) {
        if !active && self.app_mode == AppMode::EditDebug {
            self.app_mode = AppMode::Inspect;
            if let Some(sess) = self.session.as_mut() {
                sess.view = StudioView::MacroAstrolabe;
                sess.wiring_from = Option::default();
            }
        }
        if let Some(sess) = self.session.as_mut() {
            sess.active_layer = if active { ActiveLayer::CodeTop } else { ActiveLayer::LeanBottom };
            if active {
                sess.lean_target_pan_x = 0.0;
                sess.lean_target_pan_y = 0.0;
                if let Some(ret) = sess.return_from_lean_node.take() {
                    sess.selected_node = Some(ret);
                }
            }
        }
    }

    fn is_edit_mode(&self) -> bool { self.app_mode == AppMode::EditDebug }
    fn is_composer_active(&self) -> bool {
        self.app_mode == AppMode::EditDebug && self.session.as_ref().map(|s| s.view == StudioView::Composer2D).unwrap_or(false)
    }
    fn is_single_mode(&self) -> bool { self.single_mode }
    fn is_macro_folded(&self) -> bool {
        self.fold_allowed()
            && self.session.as_ref().map(|s| s.macro_folded).unwrap_or(false)
    }
    fn is_prop_editing(&self) -> bool { self.session.as_ref().map(|s| s.prop_edit.is_some()).unwrap_or(false) }
    fn project_tag(&self) -> String { self.session.as_ref().map(|s| s.project.id.clone()).unwrap_or_else(|| "sigil".into()) }
    fn bounds_r(&self) -> f64 {
        let af = self.fold_allowed();
        self.session.as_ref().map(|s| active_session_view(s, af).1.bounds_r).unwrap_or(300.0)
    }
    fn max_layer(&self) -> usize {
        let af = self.fold_allowed();
        self.session.as_ref().map(|s| active_session_view(s, af).1.analysis.max_level).unwrap_or(0)
    }
    fn node_count(&self) -> usize {
        let af = self.fold_allowed();
        self.session.as_ref().map(|s| active_session_view(s, af).0.nodes.len()).unwrap_or(0)
    }

    fn list_len(&self, tab: LeftTab) -> usize {
        if tab == LeftTab::Lean { self.filtered_lean.len() } else { self.filtered_code.len() }
    }

    fn first_filtered_id(&self, tab: LeftTab) -> Option<String> {
        if tab == LeftTab::Lean { self.filtered_lean.first().map(|s| format!("__lean__:{s}")) }
        else { self.filtered_code.first().cloned() }
    }

    fn selected_id(&self) -> Option<&str> { self.session.as_ref().and_then(|s| s.selected_node.as_deref()) }
    fn set_selected_id(&mut self, id: Option<String>) {
        if let Some(ref raw) = id {
            if !raw.starts_with("__") {
                self.last_code_node = Some(raw.clone());
            }
        }
        if let Some(s) = self.session.as_mut() { s.selected_node = id; }
    }
    fn focused_lean_decl(&self) -> Option<&str> { self.session.as_ref().and_then(|s| s.focused_lean_decl.as_deref()) }
    fn set_focused_lean_decl(&mut self, decl: Option<String>) { if let Some(s) = self.session.as_mut() { s.focused_lean_decl = decl; } }
    fn set_return_from_lean(&mut self, node_id: Option<String>) { if let Some(s) = self.session.as_mut() { s.return_from_lean_node = node_id; } }

    fn node_focus_coords(&self, id: &str) -> Option<(f64, f64, f64)> {
        let af = self.fold_allowed();
        self.session
            .as_ref()
            .and_then(|s| active_session_view(s, af).1.nodes.iter().find(|n| n.id == id))
            .map(|np| (np.x, np.y, np.r))
    }

    fn can_open_path(&self, path: &Path) -> bool {
        let is_sigil = (path.is_dir() && path.join("project.sigil.json").is_file())
            || path.file_name().and_then(|s| s.to_str()) == Some("project.sigil.json");
        if is_sigil { return true; }
        let mut lean_probe = Vec::new();
        sigil_viewer::bridge::collect_lean_files_filtered(path, &mut lean_probe);
        is_rust_path(path) && (path.is_file() || path.join("Cargo.toml").is_file() || lean_probe.is_empty())
    }

    fn open_path(&mut self, path: &Path, anim_time: f64) -> Result<BackendOutcome, String> {
        let is_sigil = (path.is_dir() && path.join("project.sigil.json").is_file())
            || path.file_name().and_then(|s| s.to_str()) == Some("project.sigil.json");
        if is_sigil {
            let sess = SigilStudioSession::load(path.to_path_buf(), anim_time)?;
            let lean = load_lean_foundation_graph(&sess.project_dir, sess.project.lean_foundation.as_ref());
            let lbl = format!("SIGIL LOADED: {} [INSPECT | F2:Edit/Debug | H:Help]", sess.project.name);
            return Ok(self.apply_session(sess, lbl, lean));
        }
        let parsed = parse_rust_path(path)?;
        let mut lean_opt: Option<(sigil_viewer::model::ModuleGraph, HashMap<String, PathBuf>)> = Option::default();
        let mut lean_note = "+LEAN: Attach Proofs".to_string();
        if path.is_dir() {
            let mut lean_files = Vec::new();
            sigil_viewer::bridge::collect_lean_files_filtered(path, &mut lean_files);
            lean_files.sort();
            let non_ext: Vec<PathBuf> = lean_files
                .iter()
                .filter(|p| !p.to_string_lossy().contains("\\external\\") && !p.to_string_lossy().contains("/external/"))
                .cloned()
                .collect();
            if !non_ext.is_empty() {
                lean_files = non_ext;
            }
            if lean_files.len() > 120 {
                lean_files.truncate(120);
            }
            if !lean_files.is_empty() {
                if let Ok((mut lg, sources, _)) = sigil_viewer::lean_parser::parse_lean_paths(&lean_files) {
                    lg.module_name = format!("{} (Lean 4)", parsed.project.name);
                    lean_note = format!("+{} .lean attached | Alt+Down: Lean", lean_files.len());
                    lean_opt = Some((lg, sources));
                }
            }
        }
        let lbl = format!("{}  [{}]", parsed.label, lean_note);
        let mut sess = SigilStudioSession::from_parsed_rust(parsed, anim_time);
        if lean_opt.is_some() && sess.project.lean_foundation.is_none() {
            sess.project.lean_foundation = Some(sigil_ir::LeanFoundation {
                source: ".".into(),
                label: format!("{} (Lean 4)", sess.project.name),
            });
        }
        Ok(self.apply_session(sess, lbl, lean_opt))
    }

    fn git_fetcher(&self) -> Option<fn(&str) -> Result<Box<dyn Any + Send>, String>> { Some(fetch_git_rust_bg) }
    fn background_loader(&self) -> Option<fn(&Path) -> Result<Box<dyn Any + Send>, String>> { Some(load_path_bg) }

    fn apply_fetched(&mut self, payload: Box<dyn Any + Send>, anim_time: f64) -> Result<BackendOutcome, String> {
        let Ok(lp) = payload.downcast::<LoadedPayload>() else {
            return Err("Unknown backend payload".into());
        };
        match *lp {
            LoadedPayload::SigilManifest(p) => self.open_path(&p, anim_time),
            LoadedPayload::RustWorkspace(parsed) => {
                let lbl = format!("{}  [+LEAN: Attach Proofs]", parsed.label);
                let sess = SigilStudioSession::from_parsed_rust(parsed, anim_time);
                Ok(self.apply_session(sess, lbl, Option::default()))
            }
        }
    }

    fn on_lean_attached(&mut self, index: &GraphIndex, atlas: &AtlasLayout) -> usize {
        let Some(sess) = self.session.as_mut() else { return 0 };
        if sess.project.lean_foundation.is_none() {
            sess.project.lean_foundation = Some(sigil_ir::LeanFoundation {
                source: ".".into(),
                label: index.graph.module_name.clone(),
            });
        }
        let sidecar_cnt = load_lean_links_sidecar(&sess.project_dir, &mut sess.project);
        let auto_linked = smart_auto_link_lean(&mut sess.project, index, atlas);
        if sess.macro_folded {
            sess.folded_cache = Some(build_folded_sigil_project(&sess.project));
        }
        sidecar_cnt.saturating_add(auto_linked)
    }

    fn set_list_filter(&mut self, filter: ListFilter) {
        self.list_filter = filter;
    }

    fn rebuild_filtered(&mut self, query: &str, sort: SortMode, lean_filtered: &[String]) {
        let af = self.fold_allowed();
        if let Some(sess) = &self.session {
            let (proj, lay, t0) = active_session_view(sess, af);
            let mut items = build_sigil_filtered_nodes(proj, lay, query, sort);
            match self.list_filter {
                ListFilter::All => {}
                ListFilter::Issues => {
                    items.retain(|id| {
                        let diag_hit = t0.diagnostics.iter().any(|d| d.node_id.as_deref() == Some(id.as_str()));
                        let t1_hit = sess
                            .last_compile
                            .as_ref()
                            .and_then(|c| c.tier1.as_ref())
                            .map(|t1| t1.diagnostics.iter().any(|d| d.node_id.as_deref() == Some(id.as_str())))
                            .unwrap_or(false);
                        let sorry_hit = proj
                            .node(id)
                            .map(|n| n.lean_refs.iter().any(|l| l.has_sorry))
                            .unwrap_or(false);
                        diag_hit || t1_hit || sorry_hit
                    });
                }
                ListFilter::SorryOrUnproved => {
                    items.retain(|id| {
                        proj.node(id)
                            .map(|n| !n.is_level0() && n.lean_refs.is_empty())
                            .unwrap_or(false)
                    });
                }
                ListFilter::ContractsOrUnsafe => {
                    items.retain(|id| proj.node(id).map(|n| n.is_unsafe()).unwrap_or(false));
                }
                ListFilter::Twins => {
                    items.retain(|id| self.twins.iter().any(|t| t.a == *id || t.b == *id));
                }
            }
            self.filtered_code = items;
            self.filtered_lean = lean_filtered.to_vec();
        }
    }

    fn sync_audio(&self, audio: &mut AudioEngine, has_collapse: bool) {
        let Some(sess) = &self.session else { return };
        let (proj, lay, t0) = active_session_view(sess, self.fold_allowed());
        let any_sorry = has_collapse || !t0.passed || proj.nodes.iter().any(|n| n.lean_refs.iter().any(|l| l.has_sorry));
        let any_warn = t0.warning_count > 0 || proj.nodes.iter().any(|n| n.is_unsafe());
        let l0_cnt = proj.nodes.iter().filter(|n| n.is_level0()).count();
        let scale = if any_sorry { HarmonyScale::TritoneBroken } else if any_warn { HarmonyScale::DorianClassic } else { HarmonyScale::LydianPure };
        let richness = 0.20 + (l0_cnt as f32) * 0.08;
        let step_period = 0.30 + (lay.analysis.max_level as f32) * 0.03;
        let max_x = lay.nodes.iter().map(|n| n.x.abs()).fold(1.0_f64, f64::max);
        let mut ordered: Vec<_> = lay.nodes.iter().collect();
        ordered.sort_by(|a, b| a.level.cmp(&b.level).then_with(|| a.angle.partial_cmp(&b.angle).unwrap_or(std::cmp::Ordering::Equal)));
        let notes = ordered.into_iter().take(64).filter_map(|np| {
            let n = proj.node(&np.id)?;
            let kind_id = match n.kind {
                sigil_ir::NodeKind::Atom { .. } => 0,
                sigil_ir::NodeKind::TypeAdapter { .. } => 1,
                sigil_ir::NodeKind::Level0 { .. } => 2,
                sigil_ir::NodeKind::Composite { .. } => 3,
            };
            let err = n.lean_refs.iter().any(|l| l.has_sorry)
                || t0.diagnostics.iter().any(|d| d.severity == Severity::Error && d.node_id.as_deref() == Some(n.id.as_str()));
            Some((np.level, n.marks.len().min(3), ((np.depth_weight * 12.0).round() as usize).max(4), total_div_f64(np.x, max_x, 0.0) as f32, kind_id, err))
        }).collect();
        audio.sync_custom_theory(scale, l0_cnt.saturating_add(proj.containers.len()), richness, step_period, notes);
    }

    fn play_node_sfx(&self, audio: &mut AudioEngine, node_id: &str, force_err: bool, vol: f32, rate_limit: bool) {
        let Some(sess) = &self.session else { return };
        let (proj, lay, t0) = active_session_view(sess, self.fold_allowed());
        let Some(node) = proj.node(node_id) else { return };
        let lvl = *lay.analysis.levels.get(node_id).unwrap_or(&0);
        let has_err = force_err
            || node.lean_refs.iter().any(|l| l.has_sorry)
            || t0.diagnostics.iter().any(|d| d.severity == Severity::Error && d.node_id.as_deref() == Some(node_id));
        let kind_id = match node.kind {
            sigil_ir::NodeKind::Atom { .. } => 0,
            sigil_ir::NodeKind::TypeAdapter { .. } => 1,
            sigil_ir::NodeKind::Level0 { .. } => 2,
            sigil_ir::NodeKind::Composite { .. } => 3,
        };
        let w = (node.inputs.len().saturating_add(node.outputs.len()).saturating_add(2)) as f32;
        let dur = total_clamp_f32(0.18 + w.log2() * 0.08, 0.16, 0.62);
        let amp = total_clamp_f32(0.075 * vol, 0.03, 0.13);
        audio.play_custom_note(lvl.saturating_add(node.marks.len().min(3)), kind_id, has_err, dur, amp, lvl as u32, rate_limit);
    }

    fn play_genesis_chord(&self, audio: &mut AudioEngine, layer: usize) {
        let Some(sess) = &self.session else { return };
        let (_, lay, _) = active_session_view(sess, self.fold_allowed());
        let ids: Vec<String> = lay.nodes.iter().filter(|np| np.level == layer).take(3).map(|np| np.id.clone()).collect();
        for (i, id) in ids.into_iter().enumerate() {
            self.play_node_sfx(audio, &id, false, if i == 0 { 0.85 } else { 0.45 }, false);
        }
    }

    fn compute_blast_radius(&self, root_id: &str) -> (HashSet<String>, usize) {
        let Some(sess) = &self.session else { return (HashSet::new(), 0) };
        let (proj, _, _) = active_session_view(sess, self.fold_allowed());
        let br = sigil_ir::compute_blast_radius(&proj.nodes, &proj.edges, &proj.containers, &[root_id.to_string()]);
        let set: HashSet<String> = br.affected_nodes.into_iter().collect();
        let linked_lean: usize = proj.nodes.iter().filter(|n| set.contains(&n.id)).map(|n| n.lean_refs.len()).sum();
        (set, linked_lean)
    }

    fn count_rust_dependents_on_lean(&self, collapsed_lean: &HashSet<String>) -> usize {
        let Some(sess) = &self.session else { return 0 };
        sess.project.nodes.iter().filter(|cn| {
            cn.lean_refs.iter().any(|lr| {
                let sh = lr.decl_name.rsplit('.').next().unwrap_or(&lr.decl_name);
                collapsed_lean.iter().any(|col| col == &lr.decl_name || col.ends_with(&format!(".{sh}")))
            })
        }).count()
    }

    fn lean_dependents_labels(&self, lean_name: &str, lean_short: &str) -> Vec<String> {
        let Some(sess) = &self.session else { return Vec::new() };
        sess.project.nodes.iter().filter(|cn| {
            cn.lean_refs.iter().any(|lr| {
                lr.decl_name == lean_name || lr.decl_name.ends_with(&format!(".{lean_short}")) || lr.decl_name.rsplit('.').next() == Some(lean_short)
            })
        }).map(|cn| format!("{} [{}]", cn.label, cn.kind_tag())).collect()
    }

    fn link_button_state(&self, lean_name: &str) -> Option<(String, bool)> {
        let sess = self.session.as_ref()?;
        let code_id = self
            .last_code_node
            .as_deref()
            .or_else(|| sess.return_from_lean_node.as_deref())
            .or_else(|| sess.project.nodes.first().map(|n| n.id.as_str()))?;
        let node = sess.project.node(code_id)?;
        let short = lean_name.rsplit('.').next().unwrap_or(lean_name);
        let linked = node.lean_refs.iter().any(|lr| {
            lr.decl_name == lean_name || lr.decl_name.ends_with(&format!(".{short}")) || lr.decl_name.rsplit('.').next() == Some(short)
        });
        let lbl = if linked {
            format!("Ctrl+B: UNLINK <-> {}", node.label)
        } else {
            format!("Ctrl+B: LINK <-> {}", node.label)
        };
        Some((lbl, linked))
    }

    fn tick(&mut self, step: f64) {
        if let Some(sess) = self.session.as_mut() {
            let alpha = (step * 7.5).min(1.0);
            sess.lean_pan_x += (sess.lean_target_pan_x - sess.lean_pan_x) * alpha;
            sess.lean_pan_y += (sess.lean_target_pan_y - sess.lean_pan_y) * alpha;
        }
    }

    fn render_canvas(&mut self, fb: &mut Framebuffer, ctx: &BackendViewCtx, hits: &mut Vec<HitTarget>) {
        let fold_allowed = self.fold_allowed();
        let Some(sess) = self.session.as_mut() else { return };
        let is_composer = self.app_mode == AppMode::EditDebug && sess.view == StudioView::Composer2D;
        let is_3d = !is_composer && ctx.proj_3d != Projection3D::Flat2D;
        let bot_y = (fb.height as i32).saturating_sub(BOT_BAR_H);

        let use_folded = fold_allowed && sess.macro_folded && sess.folded_cache.is_some();
        let (view_project, view_layout, view_tier0) = match sess.folded_cache.as_ref() {
            Some(fc) if use_folded => (&fc.project, &fc.layout, &fc.tier0),
            _ => (&sess.project, &sess.layout, &sess.tier0),
        };

        if ctx.show_grid && !is_3d {
            let wells = if !is_composer && ctx.warp_enabled && !self.single_mode {
                collect_sigil_gravity_wells(view_layout, ctx.collapsed_nodes, ctx.base_scale * 0.50)
            } else { Vec::new() };
            draw_warped_grid(fb, ctx.origin_x, ctx.origin_y, ctx.zoom, TOP_BAR_H, bot_y, &wells, !is_composer && ctx.warp_enabled && !self.single_mode);
        }

        if is_composer {
            let mut phits = Vec::new();
            draw_composer_2d(fb, sess, ctx.origin_x, ctx.origin_y, ctx.zoom, ctx.cursor_lx, ctx.cursor_ly, ctx.hovered_node, ctx.anim_time, hits, &mut phits);
            sess.port_hits = phits;
            sess.portal_hits.clear();
            return;
        }

        sess.port_hits.clear();
        let xray_node_id = if ctx.xray_active {
            sigil_xray_step_info(view_project, view_layout, ctx.xray_index, &sess.probes).map(|(_, _, nid, _)| nid.to_string())
        } else { Option::default() };

        if self.single_mode {
            sess.portal_hits.clear();
            let target_id = self.code_breadcrumbs.last().cloned().or_else(|| sess.selected_node.clone()).or_else(|| sess.project.nodes.first().map(|n| n.id.clone())).unwrap_or_default();
            let avail_w = ctx.safe_right.saturating_sub(ctx.safe_left).max(80) as f64;
            let avail_h = ctx.fb_h - (TOP_BAR_H + BOT_BAR_H) as f64;
            let single_r = avail_w.min(avail_h) * 0.30 * ctx.zoom;
            draw_sigil_single_node(fb, &sess.project, &sess.layout, &sess.tier0, &target_id, sess.rust_anatomy.get(&target_id), ctx.origin_x, ctx.origin_y, single_r, ctx.lens, ctx.hovered_node, ctx.collapsed_nodes, &sess.probes, ctx.anim_time, hits);
            return;
        }

        let wave_progress = sess.wave_start.and_then(|st| {
            let el = ctx.anim_time - st;
            if (0.0..1.1).contains(&el) { Some(total_div_f64(el, 1.1, 0.0)) } else { Option::default() }
        });

        if is_3d {
            sess.portal_hits.clear();
            let rstate = SigilRenderState {
                project: view_project, layout: view_layout, tier0: view_tier0, last_compile: sess.last_compile.as_ref(),
                app_mode: self.app_mode, selected_node: sess.selected_node.as_deref(), hovered_node: ctx.hovered_node,
                lens: ctx.lens, edge_mode: ctx.edge_mode, proj_3d: ctx.proj_3d, cam_3d: ctx.cam_3d,
                collapsed_nodes: ctx.collapsed_nodes, shattered_roots: ctx.shattered_roots, wave_nodes: &sess.wave_nodes,
                wave_progress, genesis_layer: ctx.genesis_layer, time: ctx.anim_time, zoom: ctx.zoom,
                lean_index: ctx.lean_index, lean_atlas: ctx.lean_atlas, lean_pan_x: sess.lean_pan_x, lean_pan_y: sess.lean_pan_y,
                focused_lean_decl: sess.focused_lean_decl.as_deref(), fold_containers: sess.hide_containers_overlay,
                ledger: &sess.ledger, probes: &sess.probes, stale_doc_nodes: &sess.stale_doc_nodes,
                ai_diff_only: sess.ai_diff_only, show_probes: sess.show_probes, show_twins: ctx.show_twins,
                twins: &self.twins, xray_node: xray_node_id.as_deref(),
                rust_anatomy: &sess.rust_anatomy,
            };
            draw_sigil_3d(fb, &rstate, ctx.origin_x, ctx.origin_y, ctx.base_scale, hits);
            return;
        }

        if ctx.atlas_style == AtlasStyle::Ziggurat {
            sess.portal_hits.clear();
            let sel_eff = xray_node_id.as_deref().or(sess.selected_node.as_deref());
            draw_sigil_blueprint(fb, view_project, view_layout, view_tier0, ctx.origin_x, ctx.origin_y, ctx.zoom, ctx.lens, sel_eff, ctx.hovered_node, ctx.collapsed_nodes, xray_node_id.as_deref(), ctx.show_twins, &self.twins, &sess.probes, ctx.anim_time, hits);
            return;
        }

        let cur_scale = ctx.base_scale * ctx.zoom;
        let lean_target_screen = if let (Some(l_idx), Some(l_atlas)) = (ctx.lean_index, ctx.lean_atlas) {
            draw_lean_underlay_2d(fb, l_idx, l_atlas, ctx.origin_x, ctx.origin_y, sess.lean_pan_x, sess.lean_pan_y, cur_scale, view_layout.inner_rim_r, sess.focused_lean_decl.as_deref(), ctx.anim_time)
        } else { Option::default() };

        let mut new_portal_hits = Vec::new();
        let mut phases = std::mem::take(&mut sess.portal_phases);
        let hovered_portal = {
            let rstate = SigilRenderState {
                project: view_project, layout: view_layout, tier0: view_tier0, last_compile: sess.last_compile.as_ref(),
                app_mode: self.app_mode, selected_node: sess.selected_node.as_deref(), hovered_node: ctx.hovered_node,
                lens: ctx.lens, edge_mode: ctx.edge_mode, proj_3d: ctx.proj_3d, cam_3d: ctx.cam_3d,
                collapsed_nodes: ctx.collapsed_nodes, shattered_roots: ctx.shattered_roots, wave_nodes: &sess.wave_nodes,
                wave_progress, genesis_layer: ctx.genesis_layer, time: ctx.anim_time, zoom: ctx.zoom,
                lean_index: ctx.lean_index, lean_atlas: ctx.lean_atlas, lean_pan_x: sess.lean_pan_x, lean_pan_y: sess.lean_pan_y,
                focused_lean_decl: sess.focused_lean_decl.as_deref(), fold_containers: sess.hide_containers_overlay,
                ledger: &sess.ledger, probes: &sess.probes, stale_doc_nodes: &sess.stale_doc_nodes,
                ai_diff_only: sess.ai_diff_only, show_probes: sess.show_probes, show_twins: ctx.show_twins,
                twins: &self.twins, xray_node: xray_node_id.as_deref(),
                rust_anatomy: &sess.rust_anatomy,
            };
            draw_sigil_macro(fb, &rstate, ctx.origin_x, ctx.origin_y, cur_scale, hits);
            draw_sigil_lean_portals_pass(fb, &rstate, ctx.origin_x, ctx.origin_y, cur_scale, ctx.frame_dt, ctx.cursor_lx, ctx.cursor_ly, &mut phases, &mut new_portal_hits)
        };
        sess.portal_phases = phases;
        sess.portal_hits = new_portal_hits;

        if let Some((code_id, lean_decl, hx, hy)) = hovered_portal {
            sess.focused_lean_decl = Some(lean_decl.clone());
            if let (Some(l_atlas), Some(code_np)) = (ctx.lean_atlas, view_layout.nodes.iter().find(|n| n.id == code_id)) {
                if let Some(ln) = find_lean_node_pos(l_atlas, &lean_decl) {
                    let ratio = compute_lean_underlay_ratio(l_atlas, view_layout.inner_rim_r);
                    sess.lean_target_pan_x = code_np.x - ln.x * ratio;
                    sess.lean_target_pan_y = code_np.y + code_np.r * 1.45 - ln.y * ratio;
                }
            }
            if let Some((lx, ly)) = lean_target_screen {
                sigil_viewer::render::raster::draw_line_f64(fb, hx, hy, lx, ly, palette::THM, 0xCCCC, (ctx.anim_time * 16.0) as u32);
            }
        } else {
            sess.focused_lean_decl = Option::default();
            sess.lean_target_pan_x = 0.0;
            sess.lean_target_pan_y = 0.0;
        }
    }

    fn build_hud_info(&self, ctx: &BackendViewCtx, left_tab: LeftTab, _cam_x: f64, _cam_y: f64, has_lean: bool) -> HudCodeInfo {
        let af = self.fold_allowed();
        let Some(sess) = &self.session else {
            return HudCodeInfo {
                project_name: String::new(), project_id: String::new(), linked_count: 0, dirty: false,
                app_mode: AppMode::Inspect, is_composer: false, is_lean_layer: false, left_tab,
                code_count: 0, filtered_code_items: Vec::new(), filtered_lean_decls: Vec::new(),
                containers: Vec::new(), selected_id: Option::default(), focused_lean_decl: Option::default(),
                return_from_lean_node: Option::default(), single_mode: false, code_breadcrumbs: Vec::new(),
                xray_bar: Option::default(), top_right_tag: String::new(), top_right_col: palette::THM,
                inspector: Option::default(), diagnostics_header: (String::new(), palette::THM),
                diagnostics_lines: Vec::new(), workzone_status: Option::default(), tier2_status: Option::default(),
                radar: Option::default(), has_lean_foundation: has_lean,
            };
        };
        let (view_project, view_layout, view_tier0) = active_session_view(sess, af);

        let mut filtered_code_items = Vec::with_capacity(self.filtered_code.len());
        for nid in &self.filtered_code {
            let Some(n) = view_project.node(nid) else { continue };
            let np = view_layout.nodes.iter().find(|x| &x.id == nid);
            let lvl = np.map(|x| x.level).unwrap_or(0);
            let load = np.map(|x| x.downstream_load).unwrap_or(0);
            let err = view_tier0.diagnostics.iter().any(|d| d.severity == Severity::Error && d.node_id.as_deref() == Some(n.id.as_str()));
            let warn = view_tier0.diagnostics.iter().any(|d| d.severity == Severity::Warning && d.node_id.as_deref() == Some(n.id.as_str()));
            let (col, _) = sigil_lens_colors(n, ctx.lens, load, err, warn, ctx.collapsed_nodes.contains(&n.id));
            filtered_code_items.push(HudCodeItem {
                id: n.id.clone(),
                tag: format!("L{:02}[{}]", lvl, n.kind_tag()),
                label: n.label.clone(),
                color: col,
                selected: sess.selected_node.as_deref() == Some(n.id.as_str()),
            });
        }

        let target_id = ctx.hovered_node.or(sess.selected_node.as_deref());
        let inspector = if let Some(prj_id) = target_id.and_then(|s| s.strip_prefix("__prj__:")) {
            find_linked_project(view_project, prj_id).map(|lp| {
                let objs = lp.exported_objects.iter().map(|o| HudTextLine {
                    text: format!("L{:02} {} [{}]", o.level, o.name, o.kind), color: palette::TEXT_MAIN,
                }).collect();
                HudCodeInspector {
                    title: lp.name.clone(), title_color: palette::THM,
                    subtitle: format!("LINKED PROJECT | DIR: {:?}", lp.direction),
                    probe: Option::default(), stale_doc: false, marks: String::new(),
                    doc: format!("PATH: {}", lp.path), prop_rows: Vec::new(),
                    sections: vec![(format!("EXPORTED OBJECTS ({}):", lp.exported_objects.len()), palette::DEFN, objs)],
                }
            })
        } else if let Some(node) = target_id.and_then(|id| view_project.node(id)) {
            let lvl = *view_layout.analysis.levels.get(&node.id).unwrap_or(&0);
            let load = *view_layout.analysis.downstream_load.get(&node.id).unwrap_or(&0);
            let mut prop_rows = Vec::new();
            if self.app_mode == AppMode::EditDebug {
                let mut flds: Vec<(usize, PropField, String)> = vec![(0, PropField::Label, node.label.clone()), (2, PropField::Doc, node.doc.clone())];
                if let sigil_ir::NodeKind::Level0 { const_expr, .. } = &node.kind {
                    flds.insert(1, (1, PropField::ConstExpr, const_expr.clone()));
                }
                if let Some(op) = node.outputs.first() {
                    flds.push((3, PropField::OutPortType, op.type_name.clone()));
                }
                for (fidx, fld, cur_val) in flds {
                    let editing = sess.prop_edit.as_ref().map(|(eid, ef, _)| eid == &node.id && ef == &fld).unwrap_or(false);
                    let value = if editing { sess.prop_edit.as_ref().map(|(_, _, b)| b.clone()).unwrap_or_default() } else { cur_val };
                    prop_rows.push(HudPropRow { field_idx: fidx, label: fld.label().into(), value, editing });
                }
            }
            let mut sections = Vec::new();
            if node.id.starts_with("__cluster__:") {
                if let sigil_ir::NodeKind::Composite { ref inner_nodes, .. } = node.kind {
                    let mut m_sorted: Vec<&sigil_ir::Node> = inner_nodes.iter().collect();
                    m_sorted.sort_by(|a, b| {
                        let ba = sess.layout.analysis.downstream_load.get(&a.id).copied().unwrap_or(0);
                        let bb = sess.layout.analysis.downstream_load.get(&b.id).copied().unwrap_or(0);
                        bb.cmp(&ba).then_with(|| a.label.cmp(&b.label))
                    });
                    let mem_lines = m_sorted.into_iter().take(10).map(|m| {
                        let tag = if m.is_unsafe() { "[U]" } else if !m.lean_refs.is_empty() { "[P]" } else { "   " };
                        HudTextLine {
                            text: format!(" {tag} {} [{}]", m.label, m.kind_tag()),
                            color: if m.is_unsafe() { palette::SORRY } else if !m.lean_refs.is_empty() { palette::DEFN } else { palette::TEXT_MAIN },
                        }
                    }).collect();
                    sections.push((format!("FOLDED MEMBERS ({}) [DblClick:Unfold]:", inner_nodes.len()), palette::INDUCT, mem_lines));
                }
            }
            let mut port_lines: Vec<HudTextLine> = node.inputs.iter().map(|p| {
                let ms = p.marks.iter().map(|m| m.tag()).collect::<Vec<_>>().join(" ");
                HudTextLine { text: format!(" IN  {}: {} {}", p.name, p.type_name, ms), color: palette::TEXT_MAIN }
            }).collect();
            for p in &node.outputs {
                let ms = p.marks.iter().map(|m| m.tag()).collect::<Vec<_>>().join(" ");
                port_lines.push(HudTextLine { text: format!(" OUT {}: {} {}", p.name, p.type_name, ms), color: palette::THM });
            }
            sections.push((format!("PORTS ({} in -> {} out):", node.inputs.len(), node.outputs.len()), palette::DEFN, port_lines));
            if !node.lib_refs.is_empty() {
                sections.push(("LIBRARY RING REFS:".into(), palette::AXIOM, node.lib_refs.iter().take(4).map(|lr| HudTextLine { text: format!(" L{:02} {}::{}", lr.level, lr.lib_id, lr.object_name), color: palette::TEXT_MAIN }).collect()));
            }
            if !node.tests.is_empty() {
                sections.push((format!("TESTS ({}):", node.tests.len()), palette::THM, node.tests.iter().take(4).map(|t| {
                    let tc = match t.status { sigil_ir::TestStatus::Pass => palette::THM, sigil_ir::TestStatus::Fail => palette::SORRY, sigil_ir::TestStatus::Stale => palette::AXIOM };
                    HudTextLine { text: format!(" [{:?}] {} ({:?})", t.status, t.name, t.kind), color: tc }
                }).collect()));
            }
            if !node.lean_refs.is_empty() {
                sections.push((format!("LEAN 4 PROOFS ({}):", node.lean_refs.len()), palette::THM, node.lean_refs.iter().take(4).map(|lr| {
                    let sh = lr.decl_name.rsplit('.').next().unwrap_or(&lr.decl_name);
                    HudTextLine { text: format!(" L{:02} {} [{}]", lr.lean_layer, sh, if lr.has_sorry { "SORRY!" } else { "OK" }), color: if lr.has_sorry { palette::SORRY } else { palette::DEFN } }
                }).collect()));
            }
            let ntwins: Vec<HudTextLine> = self.twins.iter().filter_map(|tp| {
                if tp.a == node.id { Some(HudTextLine { text: format!(" {:4.1}% {}", tp.similarity * 100.0, tp.b), color: palette::INDUCT }) }
                else if tp.b == node.id { Some(HudTextLine { text: format!(" {:4.1}% {}", tp.similarity * 100.0, tp.a), color: palette::INDUCT }) }
                else { Option::default() }
            }).take(3).collect();
            if !ntwins.is_empty() { sections.push((format!("STRUCTURAL TWINS ({}):", ntwins.len()), palette::INDUCT, ntwins)); }
            if !node.cross_project_refs.is_empty() {
                sections.push(("EXTERNAL PROJECT REFS:".into(), palette::DEFN, node.cross_project_refs.iter().take(5).map(|xr| HudTextLine { text: format!(" L{:02} {}::{}", xr.object_level, xr.project_id, xr.object_name), color: palette::THM }).collect()));
            }
            if let Some(an) = sess.rust_anatomy.get(&node.id) {
                let mut alines = vec![HudTextLine {
                    text: format!(" {}L | BR:{} | LP:{} | MUT:{} | CLP:{} | CL:{}", an.loc, an.branches, an.loops, an.muts, an.clamps, an.call_count),
                    color: if an.unsafe_ops > 0 { palette::SORRY } else { palette::TEXT_MAIN },
                }];
                if !an.self_fields.is_empty() {
                    let fl: Vec<String> = an.self_fields.iter().take(5).map(|f| format!("{}:{}", if f.is_write { "W" } else { "R" }, f.name)).collect();
                    alines.push(HudTextLine { text: format!(" self: {}", fl.join(", ")), color: palette::DEFN });
                }
                if !an.clamp_bounds.is_empty() {
                    alines.push(HudTextLine { text: format!(" clamp: {}", an.clamp_bounds.join(" | ")), color: palette::AXIOM });
                }
                sections.push(("RUST ANATOMY:".into(), if an.unsafe_ops > 0 { palette::SORRY } else { palette::AXIOM }, alines));
            }
            Some(HudCodeInspector {
                title: node.label.clone(), title_color: palette::THM,
                subtitle: format!("ID:{}  {}  L{:02}  BLAST:{}", node.id, node.kind_tag(), lvl, load),
                probe: sess.probes.get(&node.id).cloned(),
                stale_doc: sess.stale_doc_nodes.contains(&node.id),
                marks: node.marks.iter().map(|m| m.tag()).collect::<Vec<_>>().join(" "),
                doc: node.doc.clone(), prop_rows, sections,
            })
        } else { Option::default() };

        let t0_tag = if view_tier0.passed { format!("T0:OK({}W)", view_tier0.warning_count) } else { format!("T0:ERR({})", view_tier0.error_count) };
        let t1_tag = match &sess.last_compile { Some(c) if c.success => "T1:OK ", Some(_) => "T1:ERR ", _ => "" };
        let top_right_col = if !view_tier0.passed || sess.last_compile.as_ref().map(|c| !c.success).unwrap_or(false) { palette::SORRY } else if view_tier0.warning_count > 0 { palette::AXIOM } else { palette::THM };
        let open_pins = sess.pin_board.pins.iter().filter(|p| p.status == sigil_ir::PinStatus::Open).count();
        let wz = if self.app_mode == AppMode::EditDebug || sess.breaker.tripped || open_pins > 0 {
            Some((format!("M:{} PIN:{} LDG:{} BRK:{}", sess.project.strictness.label(), open_pins, sess.ledger.len(), if sess.breaker.tripped { "TRIP!" } else { "OK" }), if sess.breaker.tripped { palette::SORRY } else { palette::AXIOM }))
        } else { Option::default() };
        let t2 = sess.last_tier2.as_ref().map(|t| (format!("T2:{} {}t avg:{:.1}us", if t.passed { "OK" } else { "FAIL" }, t.ticks, t.avg_step_us), if t.passed { palette::THM } else { palette::SORRY }));
        let d_hdr = (format!("TIER-0 DIAGNOSTICS ({}):", view_tier0.diagnostics.len()), if view_tier0.passed { palette::THM } else { palette::SORRY });
        let d_lines = if view_tier0.diagnostics.is_empty() {
            vec![HudTextLine { text: "ALL 6 LAWS VERIFIED (0 ms)".into(), color: palette::THM }]
        } else {
            view_tier0.diagnostics.iter().take(4).map(|d| HudTextLine {
                text: d.message.clone(), color: if d.severity == Severity::Error { palette::SORRY } else { palette::AXIOM },
            }).collect()
        };
        let xray_bar = if sess.active_layer == ActiveLayer::CodeTop && !self.is_composer_active() && ctx.xray_active {
            sigil_xray_step_info(view_project, view_layout, ctx.xray_index, &sess.probes).map(|(_, _, _, m)| m)
        } else { Option::default() };

        HudCodeInfo {
            project_name: view_project.name.clone(), project_id: view_project.id.clone(),
            linked_count: view_project.linked_projects.len(), dirty: sess.dirty,
            app_mode: self.app_mode, is_composer: self.is_composer_active(),
            is_lean_layer: sess.active_layer == ActiveLayer::LeanBottom, left_tab,
            code_count: view_project.nodes.len(), filtered_code_items,
            filtered_lean_decls: self.filtered_lean.clone(),
            containers: view_project.containers.iter().map(|c| format!("[{}] {}", c.form.label(), c.label)).collect(),
            selected_id: sess.selected_node.clone(), focused_lean_decl: sess.focused_lean_decl.clone(),
            return_from_lean_node: sess.return_from_lean_node.clone(), single_mode: self.single_mode,
            code_breadcrumbs: self.code_breadcrumbs.clone(), xray_bar,
            top_right_tag: format!("{t1_tag}{t0_tag}"), top_right_col, inspector,
            diagnostics_header: d_hdr, diagnostics_lines: d_lines, workzone_status: wz, tier2_status: t2,
            radar: Some(HudRadarData {
                inner_rim_r: view_layout.inner_rim_r, lib_outer_r: view_layout.lib_ring_outer_r,
                bounds_r: view_layout.bounds_r, dots: view_layout.nodes.iter().map(|n| (n.x, n.y)).collect(),
            }),
            has_lean_foundation: has_lean,
        }
    }

    fn draw_edit_toolbar(&mut self, fb: &mut Framebuffer, show_left: bool, show_right: bool) {
        if let Some(sess) = self.session.as_mut() {
            sess.toolbar_hits = draw_studio_toolbar(fb, sess, show_left, show_right);
        }
    }

    fn select_item(&mut self, item_id: &str, audio: &mut AudioEngine) -> BackendOutcome {
        self.play_node_sfx(audio, item_id, false, 0.85, false);
        if !item_id.starts_with("__") {
            self.last_code_node = Some(item_id.to_string());
        }
        if let Some(sess) = self.session.as_mut() {
            sess.selected_node = Some(item_id.to_string());
        }
        BackendOutcome { handled: true, request_redraw: true, ..BackendOutcome::default() }
    }

    fn step_item(&mut self, delta: isize, vis_rows: usize, left_scroll: &mut usize) -> Option<String> {
        let list: Vec<String> = if self.filtered_code.is_empty() {
            self.filtered_lean.iter().map(|s| format!("__lean__:{s}")).collect()
        } else { self.filtered_code.clone() };
        if list.is_empty() { return Option::default(); }
        let cur = self.selected_id().and_then(|c| list.iter().position(|d| d == c)).unwrap_or(0);
        let next = (cur as isize + delta).rem_euclid(list.len() as isize) as usize;
        if next < *left_scroll { *left_scroll = next; }
        else if vis_rows > 0 && next >= left_scroll.saturating_add(vis_rows) { *left_scroll = next.saturating_add(1).saturating_sub(vis_rows); }
        list.get(next).cloned()
    }

    fn handle_left_click(&mut self, lx: i32, ly: i32, lxf: f64, lyf: f64, anim_time: f64) -> BackendOutcome {
        let Some(sess) = self.session.as_mut() else { return BackendOutcome::default() };
        if self.app_mode == AppMode::EditDebug {
            if let Some(act) = sess.toolbar_hits.iter().find(|t| lx >= t.x0 && lx <= t.x1 && ly >= t.y0 && ly <= t.y1).map(|t| t.action) {
                return self.do_toolbar_action(act, anim_time);
            }
            if let Some(ph) = sess.port_hits.iter().find(|p| (lxf - p.cx).hypot(lyf - p.cy) <= p.r).cloned() {
                let msg = if ph.is_output {
                    sess.wiring_from = Some((ph.node_id.clone(), ph.port_id.clone()));
                    format!("WIRING FROM {}.{} -> click IN port", ph.node_id, ph.port_id)
                } else if let Some((fn_id, fp_id)) = sess.wiring_from.take() {
                    sess.try_connect_ports(&fn_id, &fp_id, &ph.node_id, &ph.port_id, anim_time)
                } else { return BackendOutcome::default() };
                self.twins = compute_sigil_twins(&sess.project);
                return BackendOutcome { handled: true, toast: Some(msg), rebuild_lists: true, sync_audio: true, request_redraw: true, ..BackendOutcome::default() };
            } else if sess.wiring_from.take().is_some() {
                return BackendOutcome { handled: true, request_redraw: true, ..BackendOutcome::default() };
            }
        }
        if !(self.app_mode == AppMode::EditDebug && sess.view == StudioView::Composer2D) {
            if let Some(ph) = sess.portal_hits.iter().find(|p| (lxf - p.cx).hypot(lyf - p.cy) <= p.r).cloned() {
                sess.return_from_lean_node = Some(ph.code_node_id);
                return BackendOutcome { handled: true, descend_to_lean: Some(ph.lean_decl), ..BackendOutcome::default() };
            }
        }
        BackendOutcome::default()
    }

    fn handle_right_click(&mut self, lxf: f64, lyf: f64, anim_time: f64) -> BackendOutcome {
        if self.app_mode != AppMode::EditDebug { return BackendOutcome::default(); }
        let Some(sess) = self.session.as_mut() else { return BackendOutcome::default() };
        if let Some(ph) = sess.port_hits.iter().find(|p| !p.is_output && (lxf - p.cx).hypot(lyf - p.cy) <= p.r).cloned() {
            if let Some(msg) = sess.try_disconnect_port(&ph.node_id, &ph.port_id, anim_time) {
                return BackendOutcome { handled: true, toast: Some(msg), rebuild_lists: true, sync_audio: true, request_redraw: true, ..BackendOutcome::default() };
            }
        }
        BackendOutcome::default()
    }

    fn handle_node_click(&mut self, node_id: &str, double_click: bool) -> BackendOutcome {
        let Some(sess) = self.session.as_mut() else { return BackendOutcome::default() };
        if !node_id.starts_with("__") {
            self.last_code_node = Some(node_id.to_string());
        }
        if !double_click {
            sess.selected_node = Some(node_id.to_string());
            return BackendOutcome { handled: true, request_redraw: true, ..BackendOutcome::default() };
        }
        if node_id.starts_with("__cluster__:") {
            let best_member = sess
                .folded_cache
                .as_ref()
                .and_then(|fc| fc.cluster_members.get(node_id))
                .and_then(|members| {
                    members
                        .iter()
                        .max_by_key(|m| sess.layout.analysis.downstream_load.get(*m).copied().unwrap_or(0))
                        .cloned()
                });
            sess.macro_folded = false;
            sess.folded_cache = Option::default();
            sess.hide_containers_overlay = false;
            if let Some(bm) = best_member {
                self.last_code_node = Some(bm.clone());
                sess.selected_node = Some(bm.clone());
                return BackendOutcome {
                    handled: true,
                    toast: Some(format!("UNFOLDED CLUSTER -> {bm}")),
                    reset_camera: true,
                    rebuild_lists: true,
                    sync_audio: true,
                    request_redraw: true,
                    ..BackendOutcome::default()
                };
            }
            return BackendOutcome {
                handled: true,
                reset_camera: true,
                rebuild_lists: true,
                sync_audio: true,
                request_redraw: true,
                ..BackendOutcome::default()
            };
        }
        if self.app_mode == AppMode::EditDebug {
            if sess.enter_composite(node_id) {
                return BackendOutcome { handled: true, reset_camera: true, toast: Some(format!("ENTERED COMPOSITE `{node_id}` [ESC:UP]")), request_redraw: true, ..BackendOutcome::default() };
            }
            return BackendOutcome { handled: true, ..BackendOutcome::default() };
        }
        if !node_id.starts_with("__prj__:") {
            if !self.single_mode {
                self.single_mode = true;
                self.code_breadcrumbs = vec![node_id.to_string()];
            } else if self.code_breadcrumbs.last().map(|s| s.as_str()) != Some(node_id) {
                self.code_breadcrumbs.push(node_id.to_string());
            }
            sess.selected_node = Some(node_id.to_string());
            return BackendOutcome { handled: true, reset_camera: true, request_redraw: true, ..BackendOutcome::default() };
        }
        BackendOutcome { handled: true, ..BackendOutcome::default() }
    }

    fn handle_enter(&mut self) -> BackendOutcome {
        let Some(sel) = self.session.as_ref().and_then(|s| s.selected_node.clone()) else { return BackendOutcome::default() };
        self.handle_node_click(&sel, true)
    }

    fn handle_escape(&mut self) -> BackendOutcome {
        if self.single_mode && self.code_breadcrumbs.len() > 1 {
            let _ = self.code_breadcrumbs.pop();
            if let (Some(last), Some(sess)) = (self.code_breadcrumbs.last().cloned(), self.session.as_mut()) {
                sess.selected_node = Some(last);
            }
            return BackendOutcome { handled: true, reset_camera: true, request_redraw: true, ..BackendOutcome::default() };
        }
        if self.single_mode {
            self.single_mode = false;
            return BackendOutcome { handled: true, reset_camera: true, request_redraw: true, ..BackendOutcome::default() };
        }
        if let Some(sess) = self.session.as_mut() {
            if sess.wiring_from.take().is_some() {
                return BackendOutcome { handled: true, toast: Some("WIRING CANCELED".into()), request_redraw: true, ..BackendOutcome::default() };
            }
            if self.app_mode == AppMode::EditDebug && sess.step_out_scope() {
                return BackendOutcome { handled: true, reset_camera: true, request_redraw: true, ..BackendOutcome::default() };
            }
        }
        BackendOutcome::default()
    }

    fn handle_cmd(&mut self, cmd: BackendCmd, ctx: &BackendViewCtx, _twin_count_lean: usize) -> BackendOutcome {
        if self.session.is_none() {
            if matches!(cmd, BackendCmd::ToggleEditMode) {
                return BackendOutcome { handled: true, toast: Some("EDIT/DEBUG requires a Rust/SIGIL project.".into()), request_redraw: true, ..BackendOutcome::default() };
            }
            return BackendOutcome::default();
        }
        match cmd {
            BackendCmd::ToggleEditMode => {
                self.app_mode = self.app_mode.toggle();
                let mut reset_cam = false;
                if self.app_mode == AppMode::Inspect {
                    if let Some(s) = self.session.as_mut() {
                        s.view = StudioView::MacroAstrolabe; s.scope_path.clear(); s.wiring_from = Option::default(); s.toolbar_hits.clear(); s.port_hits.clear();
                    }
                    reset_cam = true;
                } else {
                    self.single_mode = false;
                    if let Some(s) = self.session.as_mut() {
                        s.macro_folded = false;
                        s.folded_cache = Option::default();
                        s.hide_containers_overlay = false;
                    }
                }
                let msg = if self.app_mode == AppMode::Inspect { "MODE: INSPECT".into() } else { "MODE: EDIT/DEBUG (M:2D, F5:Compile, F6:Lock, P:Pin)".into() };
                BackendOutcome { handled: true, toast: Some(msg), reset_camera: reset_cam, request_redraw: true, ..BackendOutcome::default() }
            }
            BackendCmd::BeginPropEdit(idx) => {
                let fld = match idx { 0 => PropField::Label, 1 => PropField::ConstExpr, 2 => PropField::Doc, _ => PropField::OutPortType };
                if let Some(s) = self.session.as_mut() { let _ = s.begin_prop_edit(fld); }
                BackendOutcome { handled: true, request_redraw: true, ..BackendOutcome::default() }
            }
            BackendCmd::CyclePropEdit => { if let Some(s) = self.session.as_mut() { let _ = s.cycle_prop_edit(); } BackendOutcome { handled: true, request_redraw: true, ..BackendOutcome::default() } }
            BackendCmd::CancelPropEdit => { if let Some(s) = self.session.as_mut() { s.prop_edit = Option::default(); } BackendOutcome { handled: true, toast: Some("EDIT CANCELED".into()), request_redraw: true, ..BackendOutcome::default() } }
            BackendCmd::CommitPropEdit => {
                let msg = self.session.as_mut().and_then(|s| s.commit_prop_edit(ctx.anim_time));
                BackendOutcome { handled: true, toast: msg, rebuild_lists: true, sync_audio: true, request_redraw: true, ..BackendOutcome::default() }
            }
            BackendCmd::BackspacePropEdit => { if let Some(s) = self.session.as_mut() { if let Some((_, _, ref mut b)) = s.prop_edit { let _ = b.pop(); } } BackendOutcome { handled: true, request_redraw: true, ..BackendOutcome::default() } }
            BackendCmd::CharPropEdit(ch) => { if let Some(s) = self.session.as_mut() { if let Some((_, _, ref mut b)) = s.prop_edit { if b.chars().count() < 80 { b.push(ch); } } } BackendOutcome { handled: true, request_redraw: true, ..BackendOutcome::default() } }
            BackendCmd::ToggleView2D => {
                if self.app_mode == AppMode::EditDebug { return self.do_toolbar_action(ToolbarAction::ToggleView, ctx.anim_time); }
                self.single_mode = !self.single_mode;
                if self.single_mode && self.code_breadcrumbs.is_empty() {
                    if let Some(sel) = self.session.as_ref().and_then(|s| s.selected_node.clone().or_else(|| s.project.nodes.first().map(|n| n.id.clone()))) {
                        self.code_breadcrumbs = vec![sel];
                    }
                }
                BackendOutcome { handled: true, reset_camera: true, request_redraw: true, ..BackendOutcome::default() }
            }
            BackendCmd::Compile => if self.app_mode == AppMode::EditDebug { self.do_toolbar_action(ToolbarAction::Compile, ctx.anim_time) } else { BackendOutcome { toast: Some("Press F2 for EDIT/DEBUG -> F5:Compile".into()), request_redraw: true, ..BackendOutcome::default() } },
            BackendCmd::ToggleStrictness => if self.app_mode == AppMode::EditDebug { self.do_toolbar_action(ToolbarAction::ToggleStrictness, ctx.anim_time) } else { BackendOutcome { toast: Some("Press F2 for EDIT/DEBUG -> F6:Draft/Lock".into()), request_redraw: true, ..BackendOutcome::default() } },
            BackendCmd::RunTier2 => if self.app_mode == AppMode::EditDebug { self.do_toolbar_action(ToolbarAction::RunTier2, ctx.anim_time) } else { BackendOutcome { toast: Some("Press F2 for EDIT/DEBUG -> F4:Tier-2".into()), request_redraw: true, ..BackendOutcome::default() } },
            BackendCmd::ResetBreaker => if self.app_mode == AppMode::EditDebug { self.do_toolbar_action(ToolbarAction::ResetBreaker, ctx.anim_time) } else { BackendOutcome::default() },
            BackendCmd::BlastWave => {
                if let Some(sess) = self.session.as_mut() {
                    let rid = ctx.hovered_node.filter(|s| !s.starts_with("__prj__:")).map(|s| s.to_string()).or_else(|| sess.selected_node.clone()).or_else(|| sess.project.nodes.first().map(|n| n.id.clone()));
                    if let Some(r) = rid {
                        let rep = sigil_ir::verify_blast_radius_tier0(&sess.project, std::slice::from_ref(&r));
                        sess.wave_nodes = rep.checked_nodes.iter().cloned().collect();
                        sess.wave_start = Some(ctx.anim_time);
                        sess.tier0 = sigil_ir::verify_project_tier0(&sess.project);
                        return BackendOutcome { handled: true, toast: Some(format!("TIER-0 BLAST WAVE `{r}` -> {} nodes", rep.checked_nodes.len())), request_redraw: true, ..BackendOutcome::default() };
                    }
                }
                BackendOutcome::default()
            }
            BackendCmd::DeleteSelected => self.do_toolbar_action(ToolbarAction::DeleteSelected, ctx.anim_time),
            BackendCmd::PinSelected => self.do_toolbar_action(ToolbarAction::PinSelected, ctx.anim_time),
            BackendCmd::Undo => self.do_toolbar_action(ToolbarAction::Undo, ctx.anim_time),
            BackendCmd::Redo => self.do_toolbar_action(ToolbarAction::Redo, ctx.anim_time),
            BackendCmd::Save => self.do_toolbar_action(ToolbarAction::Save, ctx.anim_time),
            BackendCmd::ToggleAiDiff => self.do_toolbar_action(ToolbarAction::ToggleAiDiff, ctx.anim_time),
            BackendCmd::ToggleFoldContainers => {
                if let Some(s) = self.session.as_mut() {
                    s.macro_folded = !s.macro_folded;
                    if s.macro_folded {
                        self.single_mode = false;
                        s.hide_containers_overlay = true;
                        let fc = build_folded_sigil_project(&s.project);
                        let raw_cnt = s.project.nodes.len();
                        let cl_cnt = fc.project.nodes.len();
                        let next_sel = s
                            .selected_node
                            .as_deref()
                            .and_then(|cur| {
                                fc.cluster_members
                                    .iter()
                                    .find(|(_, mems)| mems.iter().any(|m| m == cur))
                                    .map(|(cid, _)| cid.clone())
                            })
                            .or_else(|| fc.project.nodes.first().map(|n| n.id.clone()));
                        s.selected_node = next_sel;
                        s.folded_cache = Some(fc);
                        return BackendOutcome {
                            handled: true,
                            toast: Some(format!("MACRO FOLD: ON ({raw_cnt} nodes -> {cl_cnt} clusters) [DblClick cluster to unfold]")),
                            reset_camera: true,
                            rebuild_lists: true,
                            sync_audio: true,
                            request_redraw: true,
                            ..BackendOutcome::default()
                        };
                    } else {
                        s.folded_cache = Option::default();
                        s.hide_containers_overlay = false;
                        s.selected_node = self
                            .last_code_node
                            .clone()
                            .filter(|id| s.project.node(id).is_some())
                            .or_else(|| s.project.nodes.first().map(|n| n.id.clone()));
                        let raw_cnt = s.project.nodes.len();
                        return BackendOutcome {
                            handled: true,
                            toast: Some(format!("MACRO FOLD: OFF ({raw_cnt} nodes)")),
                            reset_camera: true,
                            rebuild_lists: true,
                            sync_audio: true,
                            request_redraw: true,
                            ..BackendOutcome::default()
                        };
                    }
                }
                BackendOutcome::default()
            }
            BackendCmd::StepXRay(delta) => {
                if delta == 0 {
                    return BackendOutcome { handled: true, toast: Some(format!("STRUCTURAL TWINS: {} ({} pairs)", if ctx.show_twins { "ON" } else { "OFF" }, self.twins.len())), request_redraw: true, ..BackendOutcome::default() };
                }
                if let Some(s) = self.session.as_mut() {
                    if let Some(nid) = s.layout.analysis.topo_order.get(ctx.xray_index).cloned() { s.selected_node = Some(nid); }
                }
                BackendOutcome { handled: true, request_redraw: true, ..BackendOutcome::default() }
            }
            BackendCmd::ExportAuditJson => {
                if let Some(s) = &self.session {
                    let dir = sigil_viewer::export::resolve_screenshots_dir().unwrap_or_else(|_| PathBuf::from("."));
                    let p = dir.join(format!("sigil_audit_{}.json", s.project.id));
                    let res = sigil_mcp::build_workzone_slice(&s.project_dir, s.selected_node.as_deref()).and_then(|slice| {
                        let payload = serde_json::json!({ "projectId": s.project.id, "tier0": s.tier0, "workZoneSlice": slice });
                        let txt = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
                        std::fs::write(&p, txt).map_err(|e| e.to_string())
                    });
                    let msg = match res { Ok(()) => format!("SIGIL AUDIT SAVED: {}", p.display()), Err(e) => format!("AUDIT ERR: {e}") };
                    return BackendOutcome { handled: true, toast: Some(msg), request_redraw: true, ..BackendOutcome::default() };
                }
                BackendOutcome::default()
            }
            BackendCmd::ExportSvg => {
                if let Some(s) = &self.session {
                    let msg = match export_sigil_svg(&s.project, &s.layout, ctx.collapsed_nodes, &s.project.id) {
                        Ok(p) => format!("SAVED SIGIL SVG: {}", p.display()),
                        Err(e) => format!("SVG ERR: {e}"),
                    };
                    return BackendOutcome { handled: true, toast: Some(msg), request_redraw: true, ..BackendOutcome::default() };
                }
                BackendOutcome::default()
            }
            BackendCmd::ToggleLinkLean(lean_decl, layer, constr) => {
                let Some(sess) = self.session.as_mut() else { return BackendOutcome::default() };
                let Some(code_id) = self
                    .last_code_node
                    .clone()
                    .or_else(|| sess.return_from_lean_node.clone())
                    .or_else(|| sess.project.nodes.first().map(|n| n.id.clone()))
                else {
                    return BackendOutcome { handled: true, toast: Some("Select a Rust node first.".into()), request_redraw: true, ..BackendOutcome::default() };
                };
                let short = lean_decl.rsplit('.').next().unwrap_or(&lean_decl);
                let mut action_lbl = "";
                if let Some(node) = sess.project.node_mut(&code_id) {
                    if let Some(pos) = node.lean_refs.iter().position(|lr| {
                        lr.decl_name == lean_decl || lr.decl_name.ends_with(&format!(".{short}")) || lr.decl_name.rsplit('.').next() == Some(short)
                    }) {
                        node.lean_refs.remove(pos);
                        action_lbl = "UNLINKED";
                    } else {
                        node.lean_refs.push(sigil_ir::LeanProofRef {
                            decl_name: lean_decl.clone(),
                            lean_layer: layer,
                            is_constructive: constr,
                            has_sorry: false,
                            module_hint: String::new(),
                        });
                        action_lbl = "LINKED";
                    }
                }
                let save_note = match save_lean_links_sidecar(&sess.project_dir, &sess.project) {
                    Ok(()) => "saved .sigil/lean_links.json",
                    Err(_) => "session only",
                };
                if sess.macro_folded {
                    sess.folded_cache = Some(build_folded_sigil_project(&sess.project));
                }
                return BackendOutcome {
                    handled: true,
                    toast: Some(format!("{action_lbl}: {code_id} <-> {short} ({save_note})")),
                    sync_audio: true,
                    request_redraw: true,
                    ..BackendOutcome::default()
                };
            }
        }
    }

    fn resolve_vscode(&self, target_id: &str, lean_index: Option<&GraphIndex>) -> Option<(PathBuf, usize)> {
        let s = self.session.as_ref()?;
        let eff_id = if target_id.starts_with("__cluster__:") {
            s.folded_cache
                .as_ref()
                .and_then(|fc| fc.cluster_members.get(target_id))
                .and_then(|mems| mems.first())
                .map(|x| x.as_str())
                .unwrap_or(target_id)
        } else {
            target_id
        };
        resolve_sigil_vscode_target(&s.project_dir, &s.project, eff_id, lean_index, &s.source_locs)
    }

    fn run_headless_cli(&self, req: &sigil_viewer::backend::HeadlessCliRequest) -> Option<Result<i32, String>> {
        Some(crate::studio_mcp::run_headless_rust_report(req))
    }
}



