use crate::editor::state::PortalHit;
use sigil_viewer::layout::atlas::AtlasLayout;
use crate::layout::sigil_layout::{
    SigilMacroLayout, SigilNodePos, outer_vertex_angle,
};
use crate::rust_parser::RustFnAnatomy;
use sigil_viewer::model::GraphIndex;
use crate::render::alphabet::{
    draw_container_health_passport, draw_endpoint_badges, draw_node_test_figures,
    draw_region_sectors, draw_semantic_edge,
};
use sigil_viewer::render::circle_draw::{
    AnalysisLens, AtlasEdgeMode, Cam3D, GravityWell, HitKind, HitTarget, Projection3D,
};
use sigil_viewer::render::font::{draw_text, draw_text_boxed, draw_text_centered, truncate_chars};
use sigil_viewer::render::framebuffer::Framebuffer;
use sigil_viewer::render::hud::{BOT_BAR_H, TOP_BAR_H};
use crate::render::lean_overlay::{draw_lean_foundation_3d, draw_node_lean_triangles_and_portals};
use sigil_viewer::render::palette;
use sigil_viewer::render::raster::{
    draw_arc_f64, draw_arrow_f64, draw_circle_f64, draw_diamond_f64, draw_line_f64,
    draw_medallion_f64, draw_polygon_f64, draw_radial_teeth_f64, draw_runic_glyph_f64,
    draw_signal_pulse, draw_square_f64, draw_star_polygon_f64, draw_triangle_down_f64,
};
use sigil_viewer::scene::AppMode;
use axiom_zero::{
    axiom_zero, total_clamp_f64, total_div_f64, total_div_i32, total_get_copy, total_rem_usize,
    total_set,
};
use sigil_codegen::CompileReport;
use sigil_ir::{
    ContainerForm, Edge, LedgerEntry, Node, NodeKind, NodeMiniPolygon, ProjectDepDir, Severity, SigilProject,
    Tier0Report,
};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::f64::consts::PI;

pub struct SigilRenderState<'a> {
    pub project: &'a SigilProject,
    pub layout: &'a SigilMacroLayout,
    pub tier0: &'a Tier0Report,
    pub last_compile: Option<&'a CompileReport>,
    pub app_mode: AppMode,
    pub selected_node: Option<&'a str>,
    pub hovered_node: Option<&'a str>,
    pub lens: AnalysisLens,
    pub edge_mode: AtlasEdgeMode,
    pub proj_3d: Projection3D,
    pub cam_3d: Cam3D,
    pub collapsed_nodes: &'a HashSet<String>,
    pub shattered_roots: &'a HashSet<String>,
    pub wave_nodes: &'a HashSet<String>,
    pub wave_progress: Option<f64>,
    pub genesis_layer: Option<f64>,
    pub time: f64,
    pub zoom: f64,
    pub lean_index: Option<&'a GraphIndex>,
    pub lean_atlas: Option<&'a AtlasLayout>,
    pub lean_pan_x: f64,
    pub lean_pan_y: f64,
    pub focused_lean_decl: Option<&'a str>,
    pub fold_containers: bool,
    pub ledger: &'a [LedgerEntry],
    pub probes: &'a BTreeMap<String, String>,
    pub stale_doc_nodes: &'a HashSet<String>,
    pub ai_diff_only: bool,
    pub show_probes: bool,
    pub show_twins: bool,
    pub twins: &'a [crate::render::sigil_inspect::SigilTwinPair],
    pub xray_node: Option<&'a str>,
    pub rust_anatomy: &'a HashMap<String, RustFnAnatomy>,
}

#[axiom_zero(no_unsafe)]
pub fn collect_sigil_gravity_wells(
    layout: &SigilMacroLayout,
    collapsed: &HashSet<String>,
    ref_scale_50: f64,
) -> Vec<GravityWell> {
    let mut wells = Vec::with_capacity(layout.nodes.len());
    for np in &layout.nodes {
        if collapsed.contains(&np.id) {
            continue;
        }
        if np.depth_weight > 1.0 {
            wells.push(GravityWell {
                rx: np.x * ref_scale_50,
                ry: np.y * ref_scale_50,
                rr: (np.r * ref_scale_50).max(8.0),
                mass: np.depth_weight * 1.35,
            });
        }
    }
    wells
}

#[axiom_zero(no_unsafe)]
pub fn sigil_lens_colors(
    node: &Node,
    lens: AnalysisLens,
    load: usize,
    has_err: bool,
    has_warn: bool,
    is_collapsed: bool,
) -> (u32, u32) {
    if is_collapsed || has_err {
        return (palette::SORRY, palette::SORRY_DIM);
    }
    if has_warn && lens == AnalysisLens::Kind {
        return (palette::AXIOM, palette::AXIOM_DIM);
    }
    match lens {
        AnalysisLens::Kind => match node.kind {
            NodeKind::Level0 { .. } => (palette::AXIOM, palette::AXIOM_DIM),
            NodeKind::TypeAdapter { .. } => (palette::DEFN, palette::DEFN_DIM),
            NodeKind::Composite { .. } => (palette::INDUCT, palette::INDUCT_DIM),
            NodeKind::Atom { .. } => (palette::THM, palette::THM_DIM),
        },
        AnalysisLens::Heat | AnalysisLens::Heartbeats => {
            let weight = node
                .inputs
                .len()
                .saturating_add(node.outputs.len())
                .saturating_add(node.cross_project_refs.len().saturating_mul(2));
            if matches!(node.kind, NodeKind::Composite { .. }) || weight >= 6 {
                (0x00FF_B000, 0x0066_4600)
            } else if weight >= 3 {
                (palette::THM, palette::THM_DIM)
            } else {
                (0x002B_62A8, 0x0015_2F52)
            }
        }
        AnalysisLens::Load => {
            if load >= 4 {
                (0x00FF_FFF0, 0x007A_7040)
            } else if load >= 2 {
                (palette::AXIOM, palette::AXIOM_DIM)
            } else if load >= 1 {
                (palette::THM, palette::THM_DIM)
            } else {
                (palette::OTHER, palette::OTHER_DIM)
            }
        }
        AnalysisLens::Purity => {
            if node.is_unsafe() {
                (palette::SORRY, palette::SORRY_DIM)
            } else if node.is_verifier() {
                (palette::AXIOM, palette::AXIOM_DIM)
            } else if node.is_pure() {
                (0x0078_D4FF, 0x002E_5B75)
            } else {
                (palette::INDUCT, palette::INDUCT_DIM)
            }
        }
    }
}

#[axiom_zero(no_unsafe)]
fn compute_sigil_cone<'a>(
    edges: &'a [Edge],
    target: &'a str,
) -> (HashSet<&'a str>, HashSet<&'a str>) {
    let mut rev: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut fwd: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in edges {
        rev.entry(e.to_node.as_str()).or_default().push(e.from_node.as_str());
        fwd.entry(e.from_node.as_str()).or_default().push(e.to_node.as_str());
    }

    let mut up: HashSet<&str> = HashSet::new();
    let mut q = VecDeque::new();
    q.push_back(target);
    while let Some(cur) = q.pop_front() {
        if let Some(ds) = rev.get(cur) {
            for &d in ds {
                if up.insert(d) {
                    q.push_back(d);
                }
            }
        }
    }

    let mut down: HashSet<&str> = HashSet::new();
    q.push_back(target);
    while let Some(cur) = q.pop_front() {
        if let Some(us) = fwd.get(cur) {
            for &u in us {
                if down.insert(u) {
                    q.push_back(u);
                }
            }
        }
    }

    (up, down)
}

#[axiom_zero(no_unsafe)]
fn collect_diag_sets<'a>(
    state: &'a SigilRenderState<'a>,
) -> (HashSet<&'a str>, HashSet<&'a str>, HashSet<&'a str>, HashSet<&'a str>) {
    let mut err_nodes: HashSet<&str> = HashSet::new();
    let mut warn_nodes: HashSet<&str> = HashSet::new();
    let mut err_edges: HashSet<&str> = HashSet::new();
    let mut err_containers: HashSet<&str> = HashSet::new();

    for d in &state.tier0.diagnostics {
        let is_err = d.severity == Severity::Error;
        if let Some(nid) = &d.node_id {
            if is_err {
                err_nodes.insert(nid.as_str());
            } else {
                warn_nodes.insert(nid.as_str());
            }
        }
        if let Some(eid) = &d.edge_id {
            if is_err {
                err_edges.insert(eid.as_str());
            }
        }
        if let Some(cid) = &d.container_id {
            if is_err {
                err_containers.insert(cid.as_str());
            }
        }
    }
    if let Some(comp) = state.last_compile {
        if let Some(t1) = &comp.tier1 {
            for d in &t1.diagnostics {
                if d.level == "error" {
                    if let Some(nid) = &d.node_id {
                        err_nodes.insert(nid.as_str());
                    }
                }
            }
        }
    }
    (err_nodes, warn_nodes, err_edges, err_containers)
}

#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
pub fn draw_sigil_macro(
    fb: &mut Framebuffer,
    state: &SigilRenderState,
    origin_x: f64,
    origin_y: f64,
    scale: f64,
    hits: &mut Vec<HitTarget>,
) {
    let layout = state.layout;
    let project = state.project;
    let dash_phase = (state.time * 6.0) as u32;
    let slow_rot = state.time * 0.03;
    let w = fb.width as f64;
    let h = fb.height as f64;

    let (err_nodes, warn_nodes, err_edges, err_containers) = collect_diag_sets(state);

    // 1. OUTER N-GON OF LINKED EXTERNAL PROJECTS
    let poly_sr = layout.outer_poly_r * scale;
    let n_proj = layout.project_vertices.len();
    if n_proj == 0 {
        draw_circle_f64(fb, origin_x, origin_y, poly_sr, palette::HUD_BORDER, 0xCCCC, 0);
    } else if n_proj == 1 {
        draw_circle_f64(fb, origin_x, origin_y, poly_sr, 0x001B_3147, 0x8888, 0);
    } else if n_proj == 2 {
        if let (Some(v0), Some(v1)) = (layout.project_vertices.first(), layout.project_vertices.get(1)) {
            draw_line_f64(
                fb,
                origin_x + v0.x * scale,
                origin_y + v0.y * scale,
                origin_x + v1.x * scale,
                origin_y + v1.y * scale,
                palette::THM_DIM,
                0xCCCC,
                dash_phase,
            );
        }
    } else {
        for i in 0..n_proj {
            let next_i = if i.saturating_add(1) < n_proj { i.saturating_add(1) } else { 0 };
            if let (Some(a), Some(b)) = (
                layout.project_vertices.get(i),
                layout.project_vertices.get(next_i),
            ) {
                draw_line_f64(
                    fb,
                    origin_x + a.x * scale,
                    origin_y + a.y * scale,
                    origin_x + b.x * scale,
                    origin_y + b.y * scale,
                    palette::THM_DIM,
                    0xFFFF,
                    0,
                );
            }
        }
    }

    let lib_outer_sr = layout.lib_ring_outer_r * scale;
    for v in &layout.project_vertices {
        let vx = origin_x + v.x * scale;
        let vy = origin_y + v.y * scale;
        let vr = (v.r * scale).max(6.0);
        let is_cycle = v.direction == ProjectDepDir::Bidirectional;
        let v_hit_id = format!("__prj__:{}", v.id);
        let is_hov = state.hovered_node == Some(v_hit_id.as_str()) || state.selected_node == Some(v_hit_id.as_str());
        let (v_col, v_dim) = if is_hov {
            (palette::WHITE, palette::THM)
        } else if is_cycle {
            (palette::SORRY, palette::SORRY_DIM)
        } else if v.direction == ProjectDepDir::Incoming {
            (palette::DEFN, palette::DEFN_DIM)
        } else {
            (palette::THM, palette::THM_DIM)
        };

        let rim_x = origin_x + v.angle.cos() * (lib_outer_sr + 3.0);
        let rim_y = origin_y + v.angle.sin() * (lib_outer_sr + 3.0);
        let edge_x = vx - v.angle.cos() * (vr + 3.0);
        let edge_y = vy - v.angle.sin() * (vr + 3.0);

        match v.direction {
            ProjectDepDir::Outgoing => {
                draw_arrow_f64(fb, rim_x, rim_y, edge_x, edge_y, v_col, 0xFFFF, 0);
                let t = (state.time * 0.30 + (v.index as f64) * 0.25).fract();
                draw_signal_pulse(fb, rim_x, rim_y, edge_x, edge_y, t, palette::THM, is_hov);
            }
            ProjectDepDir::Incoming => {
                draw_arrow_f64(fb, edge_x, edge_y, rim_x, rim_y, v_col, 0xFFFF, 0);
                let t = (state.time * 0.30 + (v.index as f64) * 0.25).fract();
                draw_signal_pulse(fb, edge_x, edge_y, rim_x, rim_y, t, palette::DEFN, is_hov);
            }
            ProjectDepDir::Bidirectional => {
                draw_arrow_f64(fb, rim_x, rim_y, edge_x, edge_y, palette::SORRY, 0xCCCC, dash_phase);
                draw_arrow_f64(fb, edge_x, edge_y, rim_x, rim_y, palette::SORRY, 0xCCCC, dash_phase);
                let mx = 0.5 * (rim_x + edge_x);
                let my = 0.5 * (rim_y + edge_y);
                draw_text_boxed(
                    fb,
                    (mx.round() as i32).saturating_sub(52),
                    (my.round() as i32).saturating_sub(5),
                    "PROJECT CYCLE",
                    palette::SORRY,
                    0x002E_0A18,
                    palette::SORRY,
                );
            }
        }

        if vx + vr + 20.0 >= 0.0 && vx - vr - 20.0 <= w && vy + vr + 20.0 >= 0.0 && vy - vr - 20.0 <= h {
            draw_circle_f64(fb, vx, vy, vr, v_col, 0xFFFF, 0);
            if vr >= 14.0 {
                draw_circle_f64(fb, vx, vy, vr - 3.0, v_dim, 0xCCCC, dash_phase);
                let max_c = total_div_f64(vr * 1.7, 8.0, 3.0).floor().max(3.0) as usize;
                draw_text_centered(fb, vx.round() as i32, (vy.round() as i32).saturating_sub(5), &truncate_chars(&v.name, max_c), v_col);
                let sub = format!("P{} [{}]", v.index.saturating_add(1), v.exported_count);
                draw_text_centered(fb, vx.round() as i32, (vy.round() as i32).saturating_add(6), &truncate_chars(&sub, max_c), palette::TEXT_DIM);
            }
            hits.push(HitTarget {
                kind: HitKind::Node {
                    name: v_hit_id,
                    depth: 0,
                },
                cx: vx,
                cy: vy,
                r: vr,
            });
        }
    }

    // 2. ENCLOSING LIBRARY RING (clockwise 0 -> k; macro = levels only, zoom = objects)
    let lib_in_sr = layout.lib_ring_inner_r * scale;
    let lib_out_sr = layout.lib_ring_outer_r * scale;
    let lib_mid_sr = 0.5 * (lib_in_sr + lib_out_sr);
    let band_px = lib_out_sr - lib_in_sr;

    draw_circle_f64(fb, origin_x, origin_y, lib_in_sr, palette::AXIOM_DIM, 0xFFFF, 0);
    draw_circle_f64(fb, origin_x, origin_y, lib_out_sr, palette::AXIOM_DIM, 0xCCCC, 0);

    if lib_out_sr >= 70.0 && lib_out_sr <= 2200.0 {
        for k in 0..72usize {
            let a = slow_rot + total_div_f64((2.0 * PI) * (k as f64), 72.0, 0.0);
            let major = total_rem_usize(k, 6, 1) == 0;
            let r0 = lib_out_sr;
            let r1 = lib_out_sr + if major { 8.0 } else { 4.0 };
            let col = if major { palette::THM_DIM } else { 0x001B_3046 };
            draw_line_f64(fb, origin_x + a.cos() * r0, origin_y + a.sin() * r0, origin_x + a.cos() * r1, origin_y + a.sin() * r1, col, 0xFFFF, 0);
        }
    }

    for slot in &layout.lib_slots {
        let x0a = origin_x + slot.start_angle.cos() * lib_in_sr;
        let y0a = origin_y + slot.start_angle.sin() * lib_in_sr;
        let x1a = origin_x + slot.start_angle.cos() * lib_out_sr;
        let y1a = origin_y + slot.start_angle.sin() * lib_out_sr;
        draw_line_f64(fb, x0a, y0a, x1a, y1a, palette::AXIOM_DIM, 0xFFFF, 0);

        draw_arc_f64(
            fb,
            origin_x,
            origin_y,
            lib_mid_sr,
            slot.start_angle,
            slot.end_angle,
            0x0026_3222,
            0xAAAA,
            0,
            false,
        );

        let arc_span_px = (slot.end_angle - slot.start_angle).max(0.05) * lib_mid_sr;
        let expand_objects = band_px >= 42.0 && arc_span_px >= 130.0;

        if !expand_objects {
            let lx = origin_x + slot.mid_angle.cos() * lib_mid_sr;
            let ly = origin_y + slot.mid_angle.sin() * lib_mid_sr;
            if lx >= -80.0 && lx <= w + 80.0 && ly >= -20.0 && ly <= h + 20.0 && band_px >= 12.0 {
                let lbl = format!("L{:02} [{}]", slot.level, slot.entries.len());
                draw_text_centered(fb, lx.round() as i32, ly.round() as i32, &lbl, palette::AXIOM);
            }
        } else {
            let hdr_x = origin_x + slot.mid_angle.cos() * (lib_out_sr - 9.0);
            let hdr_y = origin_y + slot.mid_angle.sin() * (lib_out_sr - 9.0);
            if hdr_x >= -80.0 && hdr_x <= w + 80.0 && hdr_y >= -20.0 && hdr_y <= h + 20.0 {
                draw_text_centered(
                    fb,
                    hdr_x.round() as i32,
                    hdr_y.round() as i32,
                    &format!("LIB L{:02}", slot.level),
                    palette::AXIOM_DIM,
                );
            }

            let cnt = slot.entries.len().max(1);
            for (oi, (lib_id, obj)) in slot.entries.iter().enumerate() {
                let frac = total_div_f64((oi as f64) + 0.5, cnt as f64, 0.5);
                let a = slot.start_angle + frac * (slot.end_angle - slot.start_angle);
                let ox = origin_x + a.cos() * lib_mid_sr;
                let oy = origin_y + a.sin() * lib_mid_sr;
                if ox < -100.0 || ox > w + 100.0 || oy < -40.0 || oy > h + 40.0 {
                    continue;
                }
                let obj_col = if obj.is_pure_safe { palette::AXIOM } else { palette::SORRY };
                draw_square_f64(fb, ox, oy, 3.5, obj_col, true);
                let tag = format!("{}::{}", lib_id, obj.name);
                draw_text_boxed(
                    fb,
                    (ox.round() as i32).saturating_sub(42),
                    (oy.round() as i32).saturating_add(7),
                    &truncate_chars(&tag, 20),
                    obj_col,
                    palette::HUD_BG,
                    palette::AXIOM_DIM,
                );
            }
        }
    }

    // 3. INNER ACTIVE PROJECT CIRCLE (0 -> k) + SECTORS + CONTAINERS + EDGES
    let inner_rim_sr = layout.inner_rim_r * scale;
    draw_circle_f64(fb, origin_x, origin_y, inner_rim_sr, palette::THM_DIM, 0xFFFF, 0);
    if inner_rim_sr >= 85.0 && inner_rim_sr <= 2200.0 {
        draw_star_polygon_f64(fb, origin_x, origin_y, inner_rim_sr, 8, 3, -PI * 0.5 - slow_rot * 0.4, 0x0015_273B, 0xCCCC, dash_phase);
    }

    draw_region_sectors(fb, project, layout, origin_x, origin_y, scale);
    for ring in &layout.level_rings {
        let rr = ring.radius * scale;
        if rr < 5.0 {
            continue;
        }
        let is_wave = state
            .genesis_layer
            .map(|gl| (ring.level as f64 - gl).abs() <= 0.7)
            .unwrap_or(false);
        let col = if is_wave {
            palette::THM
        } else if ring.level == 0 {
            palette::AXIOM_DIM
        } else {
            0x001B_3248
        };
        draw_circle_f64(fb, origin_x, origin_y, rr, col, if is_wave { 0xFFFF } else { 0x8888 }, 0);
        let ly = (origin_y - rr).round() as i32;
        if ly > TOP_BAR_H + 8 && ly < (fb.height as i32).saturating_sub(BOT_BAR_H + 8) {
            draw_text(
                fb,
                (origin_x.round() as i32).saturating_add(6),
                ly.saturating_sub(4),
                &ring.label,
                if is_wave {
                    palette::WHITE
                } else if ring.level == 0 {
                    palette::AXIOM
                } else {
                    palette::TEXT_DIM
                },
            );
        }
    }

    let mut pos_map: HashMap<&str, (&SigilNodePos, f64, f64, f64)> =
        HashMap::with_capacity(layout.nodes.len());
    for np in &layout.nodes {
        pos_map.insert(
            np.id.as_str(),
            (np, origin_x + np.x * scale, origin_y + np.y * scale, (np.r * scale).max(4.0)),
        );
    }

    let focus_target = state.hovered_node;
    let cone = focus_target.and_then(|t| {
        if pos_map.contains_key(t) {
            Some((t, compute_sigil_cone(&project.edges, t)))
        } else {
            Option::default()
        }
    });

    let mut flat_pos: HashMap<&str, (f64, f64, f64)> = HashMap::with_capacity(pos_map.len());
    for (&k, &(_, x, y, r)) in &pos_map {
        flat_pos.insert(k, (x, y, r));
    }
    for c in &project.containers {
        if state.fold_containers {
            draw_container_health_passport(fb, project, c, &flat_pos, err_containers.contains(c.id.as_str()), dash_phase);
            continue;
        }
        let is_c_err = err_containers.contains(c.id.as_str());
        let c_col = if is_c_err { palette::SORRY } else { palette::INDUCT_DIM };
        for i in 0..c.members.len().saturating_sub(1) {
            if let (Some(a_id), Some(b_id)) = (c.members.get(i), c.members.get(i.saturating_add(1))) {
                if let (Some(&(_, ax, ay, _)), Some(&(_, bx, by, _))) =
                    (pos_map.get(a_id.as_str()), pos_map.get(b_id.as_str()))
                {
                    draw_line_f64(fb, ax, ay, bx, by, c_col, 0xF0F0, dash_phase);
                }
            }
        }
        if matches!(c.form, ContainerForm::BoundedRecurse | ContainerForm::FoldStream) {
            if let Some(mid) = c.members.first() {
                if let Some(&(_, mx, my, mr)) = pos_map.get(mid.as_str()) {
                    draw_arc_f64(fb, mx, my, mr + 9.0, state.time * 0.6, state.time * 0.6 + PI * 1.4, palette::INDUCT, 0xCCCC, dash_phase, false);
                }
            }
        }
        if let Some(first_id) = c.members.first() {
            if let Some(&(_, fx, fy, fr)) = pos_map.get(first_id.as_str()) {
                if fx >= -120.0 && fx <= w + 120.0 && fy >= -40.0 && fy <= h + 40.0 {
                    let tag = format!("[{}: {}]", c.form.label(), c.label);
                    draw_text_centered(
                        fb,
                        fx.round() as i32,
                        (fy - fr - 15.0).round() as i32,
                        &truncate_chars(&tag, 24),
                        if is_c_err { palette::SORRY } else { palette::INDUCT },
                    );
                }
            }
        }
    }

    if state.edge_mode != AtlasEdgeMode::Off {
        for (ei, e) in project.edges.iter().enumerate() {
            let Some(&(_, fx, fy, fr)) = pos_map.get(e.from_node.as_str()) else { continue };
            let Some(&(to_np, tx, ty, tr)) = pos_map.get(e.to_node.as_str()) else { continue };
            if let Some(gl) = state.genesis_layer {
                if (to_np.level as f64) > gl {
                    continue;
                }
            }
            let dx = tx - fx;
            let dy = ty - fy;
            let d = dx.hypot(dy);
            if d <= fr + tr + 4.0 {
                continue;
            }

            let is_e_err = err_edges.contains(e.id.as_str())
                || (state.collapsed_nodes.contains(&e.from_node) && state.collapsed_nodes.contains(&e.to_node));

            let (in_up, in_down, is_direct) = if let Some((tgt, (up, down))) = &cone {
                let d_in = e.to_node == *tgt;
                let d_out = e.from_node == *tgt;
                let u = (d_in || up.contains(e.to_node.as_str())) && up.contains(e.from_node.as_str());
                let dn = (d_out || down.contains(e.to_node.as_str())) && down.contains(e.from_node.as_str());
                (u, dn, d_in || d_out)
            } else {
                (false, false, false)
            };

            if state.edge_mode == AtlasEdgeMode::Cone && !in_up && !in_down && !is_e_err {
                continue;
            }

            let ux = total_div_f64(dx, d, 0.0);
            let uy = total_div_f64(dy, d, 0.0);
            let sx = fx + ux * (fr + 2.0);
            let sy = fy + uy * (fr + 2.0);
            let ex = tx - ux * (tr + 2.0);
            let ey = ty - uy * (tr + 2.0);

            let mx = 0.5 * (sx + ex) + (origin_x - 0.5 * (sx + ex)) * 0.14;
            let my = 0.5 * (sy + ey) + (origin_y - 0.5 * (sy + ey)) * 0.14;
            let igniting_edge = state
                .genesis_layer
                .map(|gl| (to_np.level as f64) <= gl && (to_np.level as f64) > gl - 1.05)
                .unwrap_or(false);
            draw_semantic_edge(
                fb,
                sx,
                sy,
                mx,
                my,
                ex,
                ey,
                e.edge_kind,
                is_e_err,
                in_up,
                in_down,
                is_direct || igniting_edge,
                state.time,
                ei,
            );
        }
    }

    if state.show_twins {
        let twin_phase = (state.time * 12.0) as u32;
        for tp in state.twins {
            let Some(&(_, ax, ay, ar)) = pos_map.get(tp.a.as_str()) else { continue };
            let Some(&(_, bx, by, br)) = pos_map.get(tp.b.as_str()) else { continue };
            let hi = state.hovered_node == Some(tp.a.as_str()) || state.hovered_node == Some(tp.b.as_str());
            let dx = bx - ax;
            let dy = by - ay;
            let d = dx.hypot(dy);
            if d <= ar + br + 4.0 { continue; }
            let ux = total_div_f64(dx, d, 0.0);
            let uy = total_div_f64(dy, d, 0.0);
            let sx = ax + ux * (ar + 2.0);
            let sy = ay + uy * (ar + 2.0);
            let ex = bx - ux * (br + 2.0);
            let ey = by - uy * (br + 2.0);
            draw_line_f64(fb, sx, sy, ex, ey, if hi { palette::WHITE } else { 0x00CC_44FF }, 0xCCCC, twin_phase);
            if hi {
                let t = (state.time * 0.4).fract();
                draw_signal_pulse(fb, sx, sy, ex, ey, t, palette::INDUCT, true);
                draw_signal_pulse(fb, ex, ey, sx, sy, t, palette::INDUCT, true);
            }
        }
    }

    if let Some(wp) = state.wave_progress {
        let wave_r = inner_rim_sr * total_clamp_f64(wp, 0.0, 1.0);
        let wave_col = if state.tier0.passed { palette::THM } else { palette::SORRY };
        draw_circle_f64(fb, origin_x, origin_y, wave_r, wave_col, 0xCCCC, (state.time * 24.0) as u32);
    }

    // 4. NODES + FRACTAL COMPOSITES + MINI-N-GONS
    for np in &layout.nodes {
        let Some(node) = project.node(&np.id) else { continue };
        let sx = origin_x + np.x * scale;
        let sy = origin_y + np.y * scale;
        let sr = (np.r * scale).max(4.0);
        let cull = sr * 1.9 + 40.0;
        if sx + cull < 0.0 || sx - cull > w || sy + cull < 0.0 || sy - cull > h {
            continue;
        }

        let is_col = state.collapsed_nodes.contains(&node.id);
        let ghost = !is_col && state.genesis_layer.map(|gl| (np.level as f64) > gl).unwrap_or(false);
        let igniting = !is_col
            && state
                .genesis_layer
                .map(|gl| (np.level as f64) <= gl && (np.level as f64) > gl - 1.0)
                .unwrap_or(false);

        if ghost {
            draw_circle_f64(fb, sx, sy, sr, 0x0016_2024, 0x8888, 0);
            hits.push(HitTarget {
                kind: HitKind::Node {
                    name: node.id.clone(),
                    depth: 0,
                },
                cx: sx,
                cy: sy,
                r: sr.max(8.0),
            });
            continue;
        }

        // AI-DIFF ONLY + Ghost Diff + Data Probes + [STALE DOC] (EditDebugMode)
        let latest_ledger = if state.app_mode == AppMode::EditDebug && state.ai_diff_only {
            state.ledger.iter().rev().find(|e| e.node_id == node.id)
        } else {
            Option::default()
        };
        if state.app_mode == AppMode::EditDebug && state.ai_diff_only && latest_ledger.is_none() {
            draw_circle_f64(fb, sx, sy, sr, 0x001A_2A3A, 0x8888, 0);
            hits.push(HitTarget {
                kind: HitKind::Node { name: node.id.clone(), depth: 0 },
                cx: sx,
                cy: sy,
                r: sr.max(8.0),
            });
            continue;
        }
        if let Some(le) = latest_ledger {
            let ghost_r = layout
                .level_rings
                .iter()
                .find(|r| r.level == le.prev_level)
                .map(|r| r.radius * scale)
                .unwrap_or_else(|| (np.x.hypot(np.y) * scale).max(sr + 12.0));
            let gx = if le.prev_level == le.new_level {
                sx - 10.0
            } else {
                origin_x + np.angle.cos() * ghost_r
            };
            let gy = if le.prev_level == le.new_level {
                sy - 10.0
            } else {
                origin_y + np.angle.sin() * ghost_r
            };
            draw_circle_f64(fb, gx, gy, sr * 0.88, palette::INDUCT_DIM, 0xAAAA, dash_phase);
            draw_arrow_f64(fb, gx, gy, sx, sy, palette::AXIOM, 0xCCCC, dash_phase);
            let dtag = format!("AI-DIFF d{:+}", le.ast_delta);
            draw_text_boxed(
                fb,
                (sx.round() as i32).saturating_sub(42),
                (sy - sr - 22.0).round() as i32,
                &dtag,
                palette::AXIOM,
                palette::HUD_BG,
                palette::AXIOM_DIM,
            );
        }
        if state.app_mode == AppMode::EditDebug && state.stale_doc_nodes.contains(&node.id) && sr >= 14.0 {
            draw_text_boxed(
                fb,
                (sx.round() as i32).saturating_sub(44),
                (sy - sr - 14.0).round() as i32,
                "[STALE DOC]",
                palette::AXIOM,
                0x0024_1C0E,
                palette::AXIOM,
            );
        }
        if state.app_mode == AppMode::EditDebug && state.show_probes && sr >= 14.0 {
            if let Some(pval) = state.probes.get(&node.id) {
                let ptag = format!("= {}", truncate_chars(pval, 22));
                let pw = (ptag.chars().count() as i32).saturating_mul(8);
                draw_text_boxed(
                    fb,
                    (sx.round() as i32).saturating_sub(total_div_i32(pw, 2, 0)),
                    (sy + sr + 10.0).round() as i32,
                    &ptag,
                    palette::DEFN,
                    palette::HUD_BG,
                    palette::THM_DIM,
                );
            }
        }

        let is_shat = state.shattered_roots.contains(&node.id);
        let is_err = err_nodes.contains(np.id.as_str());
        let is_warn = warn_nodes.contains(np.id.as_str());
        let is_sel = state.selected_node == Some(np.id.as_str());
        let is_hov = state.hovered_node == Some(np.id.as_str()) || state.xray_node == Some(np.id.as_str());
        let in_wave = state.wave_nodes.contains(&np.id);
        let (main_col, dim_col) = sigil_lens_colors(node, state.lens, np.downstream_load, is_err, is_warn, is_col);
        let stroke = if is_sel || is_hov || igniting { palette::WHITE } else { main_col };

        if let Some(mini) = &np.mini_polygon {
            draw_fractal_mini_ngon(fb, sx, sy, sr, mini, dash_phase);
        }

        if let Some((_, (up, down))) = &cone {
            if up.contains(node.id.as_str()) {
                draw_circle_f64(fb, sx, sy, sr + 3.0, palette::AXIOM, 0xFFFF, 0);
            } else if down.contains(node.id.as_str()) {
                draw_circle_f64(fb, sx, sy, sr + 3.0, palette::DEFN, 0xFFFF, 0);
            }
        }

        if igniting {
            draw_circle_f64(fb, sx, sy, sr + 4.0, main_col, 0xFFFF, 0);
        }

        // WorkZone writable halo only in Edit/Debug mode so Inspect stays pure
        if state.app_mode == AppMode::EditDebug
            && project.work_zone.active
            && project.work_zone.writable_nodes.iter().any(|x| x == &node.id)
        {
            draw_circle_f64(fb, sx, sy, sr + 5.0, palette::THM, 0xCCCC, dash_phase);
        }
        if state.xray_node == Some(node.id.as_str()) {
            draw_circle_f64(fb, sx, sy, sr + 8.0, palette::DEFN, 0xFFFF, 0);
        }
        if in_wave && state.wave_progress.is_some() {
            draw_circle_f64(fb, sx, sy, sr + 7.0, if is_err { palette::SORRY } else { palette::THM }, 0xFFFF, 0);
        }

        let is_dead = np.downstream_load == 0
            && node.endpoint_role == sigil_ir::EndpointRole::Internal
            && !project.edges.iter().any(|e| e.from_node == node.id);
        draw_node_test_figures(fb, node, sx, sy, sr, state.time);
        draw_endpoint_badges(fb, node, sx, sy, sr, is_dead);

        draw_sigil_node_detailed(
            fb,
            node,
            np.level,
            np.angle,
            np.downstream_load,
            state.rust_anatomy.get(&node.id),
            sx,
            sy,
            sr,
            0,
            stroke,
            main_col,
            dim_col,
            is_sel || is_hov || igniting,
            is_shat,
            state.time,
            dash_phase,
            hits,
        );
    }
}

#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
fn draw_sigil_node_detailed(
    fb: &mut Framebuffer,
    node: &Node,
    level: usize,
    node_angle: f64,
    load: usize,
    anatomy: Option<&RustFnAnatomy>,
    cx: f64,
    cy: f64,
    r: f64,
    rec_depth: usize,
    stroke: u32,
    main_col: u32,
    dim_col: u32,
    highlighted: bool,
    shattered: bool,
    time: f64,
    dash_phase: u32,
    hits: &mut Vec<HitTarget>,
) {
    let w = fb.width as f64;
    let h = fb.height as f64;
    if r < 3.0 || rec_depth > 3 || cx + r + 30.0 < 0.0 || cx - r - 30.0 > w || cy + r + 30.0 < 0.0 || cy - r - 30.0 > h {
        return;
    }

    match &node.kind {
        NodeKind::Level0 { .. } => {
            draw_polygon_f64(fb, cx, cy, r, 8, PI * 0.125, stroke, 0xFFFF, 0);
            if r >= 14.0 {
                draw_circle_f64(fb, cx, cy, r * 0.84, dim_col, 0xCCCC, 0);
                draw_radial_teeth_f64(fb, cx, cy, r, r + (3.0 + (load as f64).sqrt()).min(7.0), 8, PI * 0.125, dim_col);
            }
        }
        NodeKind::TypeAdapter { .. } => {
            draw_diamond_f64(fb, cx, cy, r.round() as i32, stroke, false);
            if r >= 14.0 {
                draw_circle_f64(fb, cx, cy, r * 0.68, dim_col, 0xFFFF, 0);
            }
        }
        NodeKind::Composite { .. } => {
            draw_circle_f64(fb, cx, cy, r, stroke, 0xFFFF, 0);
            if r >= 14.0 {
                draw_polygon_f64(fb, cx, cy, r * 0.92, 6, -PI * 0.5 + time * 0.04, dim_col, 0xCCCC, dash_phase);
            }
            if r >= 46.0 {
                let mr = total_clamp_f64(r * 0.05, 3.0, 6.0);
                for k in 0..4 {
                    let ma = -PI * 0.5 + (k as f64) * (PI * 0.5);
                    draw_medallion_f64(fb, cx + ma.cos() * r, cy + ma.sin() * r, mr, stroke, palette::BG, dim_col);
                }
            }
        }
        NodeKind::Atom { .. } => {
            draw_circle_f64(fb, cx, cy, r, stroke, 0xFFFF, 0);
            if r >= 14.0 {
                draw_circle_f64(fb, cx, cy, r - 3.0, dim_col, 0xFFFF, 0);
            }
            if r >= 24.0 {
                if let Some(an) = anatomy {
                    let any_metric = an.branches > 0 || an.loops > 0 || an.muts > 0 || an.unsafe_ops > 0 || an.clamps > 0;
                    if any_metric {
                        let arc_r = r * 0.82;
                        let max_span = PI * 0.42;
                        if an.branches > 0 {
                            let sp = max_span * total_div_f64(an.branches.min(6) as f64, 6.0, 0.25);
                            draw_arc_f64(fb, cx, cy, arc_r, -PI * 0.46, -PI * 0.46 + sp, palette::AXIOM, 0xFFFF, 0, true);
                        }
                        if an.loops > 0 {
                            let sp = max_span * total_div_f64(an.loops.min(4) as f64, 4.0, 0.25);
                            draw_arc_f64(fb, cx, cy, arc_r, PI * 0.04, PI * 0.04 + sp, palette::INDUCT, 0xFFFF, 0, true);
                        }
                        if an.muts > 0 {
                            let sp = max_span * total_div_f64(an.muts.min(6) as f64, 6.0, 0.25);
                            draw_arc_f64(fb, cx, cy, arc_r, PI * 0.54, PI * 0.54 + sp, 0x00C0_78FF, 0xFFFF, 0, true);
                        }
                        if an.unsafe_ops > 0 {
                            let sp = max_span * total_div_f64(an.unsafe_ops.min(3) as f64, 3.0, 0.5);
                            draw_arc_f64(fb, cx, cy, arc_r, PI * 1.04, PI * 1.04 + sp, palette::SORRY, 0xE38E, dash_phase, true);
                        } else if an.clamps > 0 {
                            let sp = max_span * total_div_f64(an.clamps.min(4) as f64, 4.0, 0.35);
                            draw_arc_f64(fb, cx, cy, arc_r, PI * 1.04, PI * 1.04 + sp, palette::AXIOM, 0xFFFF, 0, true);
                        }
                    } else if r >= 34.0 {
                        draw_star_polygon_f64(fb, cx, cy, r * 0.90, 6, 2, node_angle + time * 0.05, 0x0018_2D42, 0xFFFF, 0);
                    }
                } else if r >= 34.0 {
                    draw_star_polygon_f64(fb, cx, cy, r * 0.90, 6, 2, node_angle + time * 0.05, 0x0018_2D42, 0xFFFF, 0);
                }
            }
        }
    }

    if r >= 42.0 && r <= 1800.0 {
        let tick_n = node.marks.len().saturating_mul(3).saturating_add(6).min(32);
        for ti in 0..tick_n {
            let ang = time * 0.06 - PI * 0.5 + total_div_f64((2.0 * PI) * (ti as f64), tick_n as f64, 0.0);
            let tag = total_rem_usize(ti.saturating_add(level), 6, 0) as u8;
            draw_runic_glyph_f64(fb, cx, cy, r + 2.0, r + 7.0, ang, tag, palette::BYTECODE);
        }
    }

    if node.is_pure() && r >= 22.0 {
        draw_arc_f64(fb, cx, cy, r + 3.0, -PI * 0.72, -PI * 0.28, palette::THM, 0xFFFF, 0, true);
    }
    if node.locked_spec && r >= 12.0 {
        draw_square_f64(fb, cx, cy - r, 2.5, palette::AXIOM, true);
    }
    if shattered {
        draw_line_f64(fb, cx - r * 0.7, cy - r * 0.7, cx + r * 0.7, cy + r * 0.7, palette::SORRY, 0xFFFF, 0);
        draw_line_f64(fb, cx + r * 0.7, cy - r * 0.7, cx - r * 0.7, cy + r * 0.7, palette::SORRY, 0xFFFF, 0);
    }

    if r >= 36.0 {
        let in_cnt = node.inputs.len();
        for (i, inp) in node.inputs.iter().enumerate() {
            let frac = if in_cnt <= 1 {
                0.0
            } else {
                -0.5 + total_div_f64(i as f64, in_cnt.saturating_sub(1) as f64, 0.0)
            };
            let a = -PI * 0.5 + frac * 0.9;
            let px = cx + a.cos() * r;
            let py = cy + a.sin() * r;
            draw_triangle_down_f64(fb, px, py, 3.0, palette::DEFN, true);
            if r >= 82.0 {
                let tag = format!("IN:{}", inp.name);
                draw_text_centered(fb, px.round() as i32, (py - 9.0).round() as i32, &truncate_chars(&tag, 12), palette::DEFN);
            }
        }
        let out_cnt = node.outputs.len();
        for (i, outp) in node.outputs.iter().enumerate() {
            let frac = if out_cnt <= 1 {
                0.0
            } else {
                -0.5 + total_div_f64(i as f64, out_cnt.saturating_sub(1) as f64, 0.0)
            };
            let a = PI * 0.5 + frac * 0.9;
            let px = cx + a.cos() * r;
            let py = cy + a.sin() * r;
            draw_diamond_f64(fb, px, py, 3, palette::THM, true);
            if r >= 82.0 {
                let tag = format!("OUT:{}", outp.name);
                draw_text_centered(fb, px.round() as i32, (py + 10.0).round() as i32, &truncate_chars(&tag, 12), palette::THM);
            }
        }
    }

    hits.push(HitTarget {
        kind: HitKind::Node {
            name: node.id.clone(),
            depth: rec_depth,
        },
        cx,
        cy,
        r: r.max(8.0),
    });

    if let NodeKind::Composite {
        inner_nodes,
        inner_edges,
        ..
    } = &node.kind
    {
        if r >= 52.0 && !inner_nodes.is_empty() && rec_depth == 0 {
            let mut deg_map: HashMap<&str, usize> = HashMap::new();
            for ie in inner_edges {
                *deg_map.entry(ie.from_node.as_str()).or_insert(0) += 1;
                *deg_map.entry(ie.to_node.as_str()).or_insert(0) += 1;
            }
            let mut sorted: Vec<&Node> = inner_nodes.iter().collect();
            sorted.sort_by(|a, b| {
                let ka = (
                    a.is_unsafe() as u8,
                    (!a.lean_refs.is_empty()) as u8,
                    deg_map.get(a.id.as_str()).copied().unwrap_or(0),
                    !matches!(a.endpoint_role, sigil_ir::EndpointRole::Internal) as u8,
                );
                let kb = (
                    b.is_unsafe() as u8,
                    (!b.lean_refs.is_empty()) as u8,
                    deg_map.get(b.id.as_str()).copied().unwrap_or(0),
                    !matches!(b.endpoint_role, sigil_ir::EndpointRole::Internal) as u8,
                );
                kb.cmp(&ka).then_with(|| a.label.cmp(&b.label))
            });
            let vis_nodes: Vec<&Node> = sorted.into_iter().take(32).collect();
            let vis_cnt = vis_nodes.len();

            let (ring1_n, ring2_n, rad1, rad2) = if vis_cnt <= 10 {
                (
                    vis_cnt,
                    0usize,
                    if vis_cnt <= 1 { 0.0 } else { r * 0.56 },
                    0.0_f64,
                )
            } else {
                let r1n = vis_cnt.min(12);
                (r1n, vis_cnt.saturating_sub(r1n), r * 0.44, r * 0.74)
            };
            let sub_r1 = total_clamp_f64(
                total_div_f64(2.0 * PI * rad1.max(12.0), ring1_n.max(1) as f64, r * 0.14) * 0.34,
                2.5,
                (r * 0.14).max(2.5),
            )
            .min(18.0);
            let sub_r2 = total_clamp_f64(
                total_div_f64(2.0 * PI * rad2.max(12.0), ring2_n.max(1) as f64, r * 0.12) * 0.34,
                2.5,
                (r * 0.12).max(2.5),
            )
            .min(16.0);

            let mut sub_pos: HashMap<&str, (f64, f64, f64)> = HashMap::with_capacity(vis_cnt);
            for (si, sn) in vis_nodes.iter().enumerate() {
                if si < ring1_n {
                    let a = -PI * 0.5 + total_div_f64((2.0 * PI) * (si as f64), ring1_n.max(1) as f64, 0.0);
                    sub_pos.insert(sn.id.as_str(), (cx + a.cos() * rad1, cy + a.sin() * rad1, sub_r1));
                } else {
                    let i2 = si.saturating_sub(ring1_n);
                    let a = -PI * 0.5 + 0.14 + total_div_f64((2.0 * PI) * (i2 as f64), ring2_n.max(1) as f64, 0.0);
                    sub_pos.insert(sn.id.as_str(), (cx + a.cos() * rad2, cy + a.sin() * rad2, sub_r2));
                }
            }

            if vis_cnt > 1 {
                draw_circle_f64(fb, cx, cy, rad1, 0x0015_283D, 0x8888, 0);
                if ring2_n > 0 {
                    draw_circle_f64(fb, cx, cy, rad2, 0x0015_283D, 0x8888, 0);
                }
            }

            for ie in inner_edges.iter().take(40) {
                if let (Some(&(ax, ay, ar)), Some(&(bx, by, br))) =
                    (sub_pos.get(ie.from_node.as_str()), sub_pos.get(ie.to_node.as_str()))
                {
                    let dx = bx - ax;
                    let dy = by - ay;
                    let d = dx.hypot(dy);
                    if d > ar + br + 2.0 {
                        let ux = total_div_f64(dx, d, 0.0);
                        let uy = total_div_f64(dy, d, 0.0);
                        draw_line_f64(
                            fb,
                            ax + ux * ar,
                            ay + uy * ar,
                            bx - ux * br,
                            by - uy * br,
                            0x001F_3D58,
                            0xCCCC,
                            0,
                        );
                    }
                }
            }

            for sn in &vis_nodes {
                if let Some(&(sx, sy, sr_i)) = sub_pos.get(sn.id.as_str()) {
                    let is_u = sn.is_unsafe();
                    let is_p = !sn.lean_refs.is_empty();
                    let scol = if is_u {
                        palette::SORRY
                    } else if is_p {
                        palette::DEFN
                    } else {
                        palette::THM
                    };
                    draw_circle_f64(fb, sx, sy, sr_i, scol, 0xFFFF, 0);
                    if sr_i >= 5.0 && (is_u || is_p) {
                        draw_diamond_f64(fb, sx, sy, 2, scol, true);
                    }
                    if sr_i >= 13.0 {
                        let max_sub = total_div_f64(sr_i * 1.5, 8.0, 2.0).floor().max(2.0) as usize;
                        draw_text_centered(
                            fb,
                            sx.round() as i32,
                            sy.round() as i32,
                            &truncate_chars(&sn.label, max_sub),
                            palette::TEXT_MAIN,
                        );
                    }
                }
            }

            let u_cnt = inner_nodes.iter().filter(|m| m.is_unsafe()).count();
            let p_cnt = inner_nodes.iter().filter(|m| !m.lean_refs.is_empty()).count();
            let base_lbl = node.label.split(" [").next().unwrap_or(&node.label);
            let short_mod = base_lbl.rsplit('/').next().unwrap_or(base_lbl);
            let stats = if u_cnt > 0 && p_cnt > 0 {
                format!("{}f U:{} P:{}", inner_nodes.len(), u_cnt, p_cnt)
            } else if u_cnt > 0 {
                format!("{}fn U:{}", inner_nodes.len(), u_cnt)
            } else if p_cnt > 0 {
                format!("{}fn P:{}", inner_nodes.len(), p_cnt)
            } else {
                format!("{} items", inner_nodes.len())
            };
            let hub_w = ((short_mod.chars().count().max(stats.chars().count()).min(12) as i32).saturating_mul(8)).saturating_add(12);
            let hub_h = 26i32;
            let hx0 = (cx.round() as i32).saturating_sub(total_div_i32(hub_w, 2, 0));
            let hy0 = (cy.round() as i32).saturating_sub(total_div_i32(hub_h, 2, 0));
            fb.fill_rect(hx0, hy0, hub_w, hub_h, palette::HUD_BG);
            fb.draw_rect_outline(hx0, hy0, hub_w, hub_h, dim_col);
            draw_text_centered(fb, cx.round() as i32, hy0.saturating_add(4), &truncate_chars(short_mod, 12), stroke);
            draw_text_centered(fb, cx.round() as i32, hy0.saturating_add(15), &truncate_chars(&stats, 12), if u_cnt > 0 { palette::SORRY } else { main_col });

            let hdr = if node.label.ends_with(']') {
                node.label.clone()
            } else {
                format!("{} [COMP {}]", node.label, inner_nodes.len())
            };
            let ty = (cy - r - 12.0).round() as i32;
            if ty > TOP_BAR_H && ty < (fb.height as i32).saturating_sub(BOT_BAR_H) {
                let tw = (hdr.chars().count() as i32).saturating_mul(8);
                draw_text_boxed(fb, (cx.round() as i32).saturating_sub(total_div_i32(tw, 2, 0)), ty, &hdr, stroke, palette::HUD_BG, dim_col);
            }
            return;
        }
    }

    if r >= 15.0 {
        let max_c = total_div_f64(r * 1.62, 8.0, 2.0).floor().max(2.0) as usize;
        let icx = cx.round() as i32;
        let icy = cy.round() as i32;
        draw_text_centered(
            fb,
            icx,
            if r >= 28.0 { icy.saturating_sub(6) } else { icy },
            &truncate_chars(&node.label, max_c),
            if highlighted { palette::WHITE } else { palette::TEXT_MAIN },
        );
        if r >= 28.0 {
            let sub = match &node.kind {
                NodeKind::Level0 { const_expr, .. } => const_expr.clone(),
                NodeKind::Composite { inner_nodes, .. } => format!("COMP [{}]", inner_nodes.len()),
                _ => format!("{} L{:02}", node.kind_tag(), level),
            };
            draw_text_centered(fb, icx, icy.saturating_add(6), &truncate_chars(&sub, max_c), main_col);
            if r >= 46.0 {
                if let Some(an) = anatomy {
                    let tline = if an.unsafe_ops > 0 {
                        format!("{}L BR:{} !UNS", an.loc, an.branches)
                    } else if an.clamps > 0 {
                        format!("{}L BR:{} CLP:{}", an.loc, an.branches, an.clamps)
                    } else if an.branches > 0 || an.loops > 0 || an.muts > 0 {
                        format!("{}L BR:{} LP:{}", an.loc, an.branches, an.loops)
                    } else {
                        format!("{}L PURE", an.loc)
                    };
                    draw_text_centered(
                        fb,
                        icx,
                        icy.saturating_add(16),
                        &truncate_chars(&tline, max_c),
                        if an.unsafe_ops > 0 { palette::SORRY } else { palette::TEXT_DIM },
                    );
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
pub fn draw_sigil_3d(
    fb: &mut Framebuffer,
    state: &SigilRenderState,
    screen_cx: f64,
    screen_cy: f64,
    base_scale: f64,
    hits: &mut Vec<HitTarget>,
) {
    let layout = state.layout;
    let project = state.project;
    let ref_scale = base_scale * 0.50;
    let u = state.zoom * 2.0;
    let fov = 1150.0_f64;
    let cos_y = state.cam_3d.yaw.cos();
    let sin_y = state.cam_3d.yaw.sin();
    let cos_p = state.cam_3d.pitch.cos();
    let sin_p = state.cam_3d.pitch.sin();
    let dash_phase = (state.time * 6.0) as u32;

    let project_ref = |rx: f64, ry: f64, rz: f64| -> (f64, f64, f64, f64, bool) {
        let wx = rx * u;
        let wy = ry * u;
        let wz = rz * u;
        let x1 = wx * cos_y - wy * sin_y;
        let y1 = wx * sin_y + wy * cos_y;
        let ty = y1 * cos_p - wz * sin_p;
        let tz = y1 * sin_p + wz * cos_p;
        let behind = tz < -fov + 150.0;
        let persp = total_div_f64(fov, (fov + tz).max(150.0), 1.0);
        (screen_cx + x1 * persp, screen_cy + ty * persp, persp, tz, behind)
    };

    let (err_nodes, warn_nodes, err_edges, _) = collect_diag_sets(state);

    let ref_wells: Vec<(f64, f64, f64, f64)> = if state.proj_3d == Projection3D::GravityWell3D {
        layout
            .nodes
            .iter()
            .filter(|np| !state.collapsed_nodes.contains(&np.id))
            .map(|np| (np.x * ref_scale, np.y * ref_scale, (np.r * ref_scale).max(8.0), np.depth_weight))
            .collect()
    } else {
        Vec::new()
    };

    let gravity_z_ref = |rx: f64, ry: f64| -> f64 {
        let mut depth = 0.0_f64;
        for &(gx, gy, gr, gm) in &ref_wells {
            let dx = rx - gx;
            let dy = ry - gy;
            let d = (dx * dx + dy * dy + gr * gr * 2.2 + 110.0).sqrt();
            depth += total_div_f64(gm * gr * 2.2, d, 0.0);
        }
        -(155.0 * total_div_f64(depth, 70.0, 0.0).tanh())
    };

    let tower_step_ref = total_clamp_f64(
        total_div_f64(145.0, layout.analysis.max_level.max(1) as f64, 22.0),
        12.0,
        32.0,
    );
    let tower_base_ref = -50.0_f64;
    let node_z_ref = |rx: f64, ry: f64, lvl: usize| -> f64 {
        match state.proj_3d {
            Projection3D::GravityWell3D => gravity_z_ref(rx, ry),
            Projection3D::OrbitTower3D => (lvl as f64) * tower_step_ref + tower_base_ref,
            Projection3D::Flat2D => 0.0,
        }
    };

    if let (Some(l_idx), Some(l_atlas)) = (state.lean_index, state.lean_atlas) {
        let mut code_links: Vec<(f64, f64, f64, &sigil_ir::LeanProofRef)> = Vec::new();
        for np in &layout.nodes {
            if let Some(node) = project.node(&np.id) {
                let is_relevant = state.selected_node == Some(node.id.as_str())
                    || state.hovered_node == Some(node.id.as_str())
                    || state.focused_lean_decl.is_some();
                if is_relevant || layout.nodes.len() <= 12 {
                    let rx = np.x * ref_scale;
                    let ry = np.y * ref_scale;
                    let rz = node_z_ref(rx, ry, np.level);
                    for lr in &node.lean_refs {
                        code_links.push((rx, ry, rz, lr));
                    }
                }
            }
        }
        draw_lean_foundation_3d(
            fb,
            l_idx,
            l_atlas,
            screen_cx,
            screen_cy,
            ref_scale,
            layout.inner_rim_r,
            state.zoom,
            state.cam_3d,
            state.lean_pan_x,
            state.lean_pan_y,
            state.focused_lean_decl,
            &code_links,
            state.time,
        );
    }

    let half_ext_ref = total_clamp_f64(layout.bounds_r * 1.05 * ref_scale, 130.0, 520.0);
    let grid_n = 24usize;
    let stride = grid_n.saturating_add(1);
    let mut mesh = vec![(0.0_f64, 0.0_f64, 0.0_f64, true); stride.saturating_mul(stride)];
    for gy in 0..=grid_n {
        let ry = -half_ext_ref + total_div_f64((2.0 * half_ext_ref) * (gy as f64), grid_n as f64, 0.0);
        for gx in 0..=grid_n {
            let rx = -half_ext_ref + total_div_f64((2.0 * half_ext_ref) * (gx as f64), grid_n as f64, 0.0);
            let rz = if state.proj_3d == Projection3D::GravityWell3D {
                gravity_z_ref(rx, ry)
            } else {
                tower_base_ref
            };
            let (sx, sy, _, _, behind) = project_ref(rx, ry, rz);
            let _ = total_set(&mut mesh, gy.saturating_mul(stride).saturating_add(gx), (sx, sy, rz, behind));
        }
    }
    for gy in 0..=grid_n {
        for gx in 0..=grid_n {
            let (sx0, sy0, z0, b0) = total_get_copy(&mesh, gy.saturating_mul(stride).saturating_add(gx), (0.0, 0.0, 0.0, true));
            if gx < grid_n {
                let (sx1, sy1, z1, b1) = total_get_copy(&mesh, gy.saturating_mul(stride).saturating_add(gx.saturating_add(1)), (0.0, 0.0, 0.0, true));
                if !b0 && !b1 {
                    let dip = (-0.5 * (z0 + z1)).max(0.0);
                    let col = if state.proj_3d == Projection3D::GravityWell3D && dip > 34.0 {
                        0x002B_597D
                    } else if state.proj_3d == Projection3D::GravityWell3D && dip > 14.0 {
                        0x001C_3852
                    } else {
                        0x0013_2334
                    };
                    draw_line_f64(fb, sx0, sy0, sx1, sy1, col, 0xFFFF, 0);
                }
            }
            if gy < grid_n {
                let (sx1, sy1, z1, b1) = total_get_copy(&mesh, gy.saturating_add(1).saturating_mul(stride).saturating_add(gx), (0.0, 0.0, 0.0, true));
                if !b0 && !b1 {
                    let dip = (-0.5 * (z0 + z1)).max(0.0);
                    let col = if state.proj_3d == Projection3D::GravityWell3D && dip > 34.0 {
                        0x002B_597D
                    } else if state.proj_3d == Projection3D::GravityWell3D && dip > 14.0 {
                        0x001C_3852
                    } else {
                        0x0013_2334
                    };
                    draw_line_f64(fb, sx0, sy0, sx1, sy1, col, 0xFFFF, 0);
                }
            }
        }
    }

    let draw_circle_3d = |fb: &mut Framebuffer, r_ref: f64, rz: f64, col: u32, pat: u16| {
        let segs = 56usize;
        let mut prev = project_ref(r_ref, 0.0, rz);
        for s in 1..=segs {
            let a = total_div_f64((2.0 * PI) * (s as f64), segs as f64, 0.0);
            let cur = project_ref(a.cos() * r_ref, a.sin() * r_ref, rz);
            if !prev.4 && !cur.4 {
                draw_line_f64(fb, prev.0, prev.1, cur.0, cur.1, col, pat, 0);
            }
            prev = cur;
        }
    };

    let plane_z = if state.proj_3d == Projection3D::OrbitTower3D { tower_base_ref } else { 0.0 };

    for ring in &layout.level_rings {
        let rz = if state.proj_3d == Projection3D::OrbitTower3D {
            (ring.level as f64) * tower_step_ref + tower_base_ref
        } else {
            0.0
        };
        let is_wave = state
            .genesis_layer
            .map(|gl| (ring.level as f64 - gl).abs() <= 0.7)
            .unwrap_or(false);
        let col = if is_wave {
            palette::THM
        } else if ring.level == 0 {
            palette::AXIOM_DIM
        } else {
            0x001D_354E
        };
        draw_circle_3d(fb, ring.radius * ref_scale, rz, col, if is_wave { 0xFFFF } else { 0xCCCC });
    }
    draw_circle_3d(fb, layout.lib_ring_inner_r * ref_scale, plane_z, palette::AXIOM_DIM, 0xFFFF);
    draw_circle_3d(fb, layout.lib_ring_outer_r * ref_scale, plane_z, palette::AXIOM_DIM, 0xCCCC);

    let n_proj = layout.project_vertices.len();
    if n_proj >= 3 {
        for i in 0..n_proj {
            let next_i = if i.saturating_add(1) < n_proj { i.saturating_add(1) } else { 0 };
            if let (Some(a), Some(b)) = (layout.project_vertices.get(i), layout.project_vertices.get(next_i)) {
                let p0 = project_ref(a.x * ref_scale, a.y * ref_scale, plane_z);
                let p1 = project_ref(b.x * ref_scale, b.y * ref_scale, plane_z);
                if !p0.4 && !p1.4 {
                    draw_line_f64(fb, p0.0, p0.1, p1.0, p1.1, palette::THM_DIM, 0xFFFF, 0);
                }
            }
        }
    }

    for v in &layout.project_vertices {
        let p = project_ref(v.x * ref_scale, v.y * ref_scale, plane_z);
        if p.4 {
            continue;
        }
        let vr = (v.r * ref_scale * u * p.2).max(5.0);
        let col = if v.direction == ProjectDepDir::Bidirectional {
            palette::SORRY
        } else if v.direction == ProjectDepDir::Incoming {
            palette::DEFN
        } else {
            palette::THM
        };
        let rim_p = project_ref(
            v.angle.cos() * layout.lib_ring_outer_r * ref_scale,
            v.angle.sin() * layout.lib_ring_outer_r * ref_scale,
            plane_z,
        );
        if !rim_p.4 {
            draw_arrow_f64(fb, rim_p.0, rim_p.1, p.0, p.1, col, 0xFFFF, 0);
        }
        draw_circle_f64(fb, p.0, p.1, vr, col, 0xFFFF, 0);
        if vr >= 14.0 {
            draw_text_centered(fb, p.0.round() as i32, p.1.round() as i32, &truncate_chars(&v.name, 10), col);
        }
    }

    struct PNode<'b> {
        np: &'b SigilNodePos,
        rx: f64,
        ry: f64,
        rz: f64,
        sx: f64,
        sy: f64,
        sr: f64,
        tz: f64,
        behind: bool,
    }

    let mut pnodes: Vec<PNode> = Vec::with_capacity(layout.nodes.len());
    let mut pmap: HashMap<&str, (f64, f64, f64, f64, f64, bool, usize)> = HashMap::with_capacity(layout.nodes.len());
    for np in &layout.nodes {
        let rx = np.x * ref_scale;
        let ry = np.y * ref_scale;
        let rz = node_z_ref(rx, ry, np.level);
        let (sx, sy, persp, tz, behind) = project_ref(rx, ry, rz);
        let sr = (np.r * ref_scale * u * persp).max(4.0);
        pmap.insert(np.id.as_str(), (rx, ry, rz, sx, sy, behind, np.level));
        pnodes.push(PNode { np, rx, ry, rz, sx, sy, sr, tz, behind });
    }

    let cone_3d = state
        .hovered_node
        .map(|t| (t, compute_sigil_cone(&project.edges, t)));

    if state.edge_mode != AtlasEdgeMode::Off {
        for (ei, e) in project.edges.iter().enumerate() {
            let Some(&(ax, ay, az, _, _, b0, _)) = pmap.get(e.from_node.as_str()) else { continue };
            let Some(&(bx, by, bz, _, _, b1, tl)) = pmap.get(e.to_node.as_str()) else { continue };
            if b0 || b1 {
                continue;
            }
            if let Some(gl) = state.genesis_layer {
                if (tl as f64) > gl {
                    continue;
                }
            }
            let is_err = err_edges.contains(e.id.as_str());
            let (in_up, in_down) = if let Some((tgt, (up, down))) = &cone_3d {
                let d_in = e.to_node == *tgt;
                let d_out = e.from_node == *tgt;
                (
                    (d_in || up.contains(e.to_node.as_str())) && up.contains(e.from_node.as_str()),
                    (d_out || down.contains(e.to_node.as_str())) && down.contains(e.from_node.as_str()),
                )
            } else {
                (false, false)
            };
            if state.edge_mode == AtlasEdgeMode::Cone && !in_up && !in_down && !is_err {
                continue;
            }
            let col = if is_err {
                palette::SORRY
            } else if in_up {
                palette::AXIOM
            } else if in_down {
                palette::DEFN
            } else {
                palette::THM
            };
            let lift = if state.proj_3d == Projection3D::GravityWell3D { 24.0 } else { 10.0 };
            let segs = 6usize;
            let mut prev = project_ref(ax, ay, az);
            for s in 1..=segs {
                let f = total_div_f64(s as f64, segs as f64, 0.0);
                let cur = project_ref(
                    ax + (bx - ax) * f,
                    ay + (by - ay) * f,
                    az + (bz - az) * f + (PI * f).sin() * lift,
                );
                if !prev.4 && !cur.4 {
                    if s == segs {
                        draw_arrow_f64(fb, prev.0, prev.1, cur.0, cur.1, col, 0xFFFF, 0);
                    } else {
                        draw_line_f64(fb, prev.0, prev.1, cur.0, cur.1, col, 0xFFFF, 0);
                    }
                }
                prev = cur;
            }
            let pt = (state.time * 0.36 + (ei as f64) * 0.19).fract();
            let pp = project_ref(
                ax + (bx - ax) * pt,
                ay + (by - ay) * pt,
                az + (bz - az) * pt + (PI * pt).sin() * lift,
            );
            if !pp.4 {
                draw_diamond_f64(fb, pp.0, pp.1, 2, palette::WHITE, true);
            }
        }
    }

    pnodes.sort_by(|a, b| b.tz.partial_cmp(&a.tz).unwrap_or(std::cmp::Ordering::Equal));

    for pn in &pnodes {
        if pn.behind {
            continue;
        }
        let Some(node) = project.node(&pn.np.id) else { continue };
        let is_col = state.collapsed_nodes.contains(&node.id);
        let ghost = !is_col && state.genesis_layer.map(|gl| (pn.np.level as f64) > gl).unwrap_or(false);
        let igniting = !is_col
            && state
                .genesis_layer
                .map(|gl| (pn.np.level as f64) <= gl && (pn.np.level as f64) > gl - 1.0)
                .unwrap_or(false);

        if !ghost && (pn.rz - plane_z).abs() > 3.0 {
            let base_p = project_ref(pn.rx, pn.ry, plane_z);
            if !base_p.4 {
                draw_line_f64(fb, base_p.0, base_p.1, pn.sx, pn.sy, if igniting { palette::THM } else { 0x0024_405C }, 0xAAAA, 0);
                draw_diamond_f64(fb, base_p.0, base_p.1, 2, palette::THM_DIM, false);
            }
        }

        let is_err = err_nodes.contains(node.id.as_str());
        let is_warn = warn_nodes.contains(node.id.as_str());
        let is_sel = state.selected_node == Some(node.id.as_str()) || state.hovered_node == Some(node.id.as_str());
        let (mc, dc) = if ghost {
            (0x0016_2024, 0x000D_1316)
        } else {
            sigil_lens_colors(node, state.lens, pn.np.downstream_load, is_err, is_warn, is_col)
        };
        let stroke = if is_sel || igniting { palette::WHITE } else { mc };

        if !ghost {
            if let Some(mini) = &pn.np.mini_polygon {
                draw_fractal_mini_ngon(fb, pn.sx, pn.sy, pn.sr, mini, dash_phase);
            }
        }

        draw_circle_f64(fb, pn.sx, pn.sy, pn.sr, stroke, if ghost { 0x8888 } else { 0xFFFF }, 0);
        if !ghost && pn.sr >= 14.0 {
            draw_circle_f64(fb, pn.sx, pn.sy, pn.sr - 3.0, dc, 0xCCCC, dash_phase);
            let max_c = total_div_f64(pn.sr * 1.6, 8.0, 2.0).floor().max(2.0) as usize;
            draw_text_centered(fb, pn.sx.round() as i32, pn.sy.round() as i32, &truncate_chars(&pn.np.label, max_c), stroke);
        }

        hits.push(HitTarget {
            kind: HitKind::Node {
                name: node.id.clone(),
                depth: 0,
            },
            cx: pn.sx,
            cy: pn.sy,
            r: pn.sr.max(8.0),
        });
    }
}

#[axiom_zero(no_unsafe)]
fn draw_fractal_mini_ngon(
    fb: &mut Framebuffer,
    cx: f64,
    cy: f64,
    node_r: f64,
    mini: &NodeMiniPolygon,
    dash_phase: u32,
) {
    let n = mini.total_projects;
    if n == 0 || node_r < 8.0 {
        return;
    }

    let poly_r = node_r * 1.56 + 6.0;

    if n == 1 {
        draw_circle_f64(fb, cx, cy, poly_r, palette::THM_DIM, 0xAAAA, 0);
    } else if n == 2 {
        let a0 = outer_vertex_angle(0, 2);
        let a1 = outer_vertex_angle(1, 2);
        draw_line_f64(
            fb,
            cx + a0.cos() * poly_r,
            cy + a0.sin() * poly_r,
            cx + a1.cos() * poly_r,
            cy + a1.sin() * poly_r,
            palette::THM_DIM,
            0xCCCC,
            0,
        );
    } else {
        for i in 0..n {
            let next_i = if i.saturating_add(1) < n { i.saturating_add(1) } else { 0 };
            let a0 = outer_vertex_angle(i, n);
            let a1 = outer_vertex_angle(next_i, n);
            draw_line_f64(
                fb,
                cx + a0.cos() * poly_r,
                cy + a0.sin() * poly_r,
                cx + a1.cos() * poly_r,
                cy + a1.sin() * poly_r,
                palette::THM_DIM,
                0xCCCC,
                dash_phase,
            );
        }
    }

    for &idx in &mini.touched_project_indices {
        let ang = outer_vertex_angle(idx, n);
        let vx = cx + ang.cos() * poly_r;
        let vy = cy + ang.sin() * poly_r;
        draw_medallion_f64(fb, vx, vy, total_clamp_f64(node_r * 0.14, 3.0, 6.0), palette::THM, palette::BG, palette::WHITE);
    }

    let rings = mini.ring_count.max(1).min(5);
    let inner_start = node_r + 4.5;
    let ring_span = (poly_r - inner_start - 3.0).max(4.0);
    let ring_step = total_div_f64(ring_span, rings as f64, 4.0);
    for k in 0..rings {
        let rr = inner_start + (k as f64 + 0.5) * ring_step;
        let rcol = if (k & 1) == 0 { palette::THM } else { palette::DEFN_DIM };
        draw_circle_f64(fb, cx, cy, rr, rcol, 0xFFFF, 0);
    }

    let d_cnt = mini.diamonds_ordered.len();
    let d_ring_r = inner_start + ring_span * 0.52;
    let d_size = total_clamp_f64(node_r * 0.11, 2.0, 4.0).round() as i32;
    for (di, xref) in mini.diamonds_ordered.iter().enumerate() {
        let ang = -PI * 0.5 + total_div_f64((2.0 * PI) * (di as f64), d_cnt.max(1) as f64, 0.0);
        let dx = cx + ang.cos() * d_ring_r;
        let dy = cy + ang.sin() * d_ring_r;
        draw_diamond_f64(fb, dx, dy, d_size, palette::DEFN, true);
        if node_r >= 52.0 {
            let lbl = format!("L{}:{}", xref.object_level, xref.object_name);
            draw_text_boxed(
                fb,
                (dx.round() as i32).saturating_add(6),
                (dy.round() as i32).saturating_sub(4),
                &truncate_chars(&lbl, 16),
                palette::DEFN,
                palette::HUD_BG,
                palette::THM_DIM,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
pub fn draw_sigil_lean_portals_pass(
    fb: &mut Framebuffer,
    state: &SigilRenderState,
    origin_x: f64,
    origin_y: f64,
    scale: f64,
    dt: f64,
    cursor_lx: f64,
    cursor_ly: f64,
    portal_phases: &mut HashMap<String, f64>,
    portal_hits: &mut Vec<PortalHit>,
) -> Option<(String, String, f64, f64)> {
    portal_hits.clear();
    let mut hovered_portal: Option<(String, String, f64, f64)> = Option::default();
    let w = fb.width as f64;
    let h = fb.height as f64;

    for np in &state.layout.nodes {
        let Some(node) = state.project.node(&np.id) else { continue };
        if node.lean_refs.is_empty() {
            continue;
        }
        if let Some(gl) = state.genesis_layer {
            if (np.level as f64) > gl {
                continue;
            }
        }
        let sx = origin_x + np.x * scale;
        let sy = origin_y + np.y * scale;
        let sr = (np.r * scale).max(4.0);
        let cull = sr * 2.8 + 60.0;
        if sx + cull < 0.0 || sx - cull > w || sy + cull < 0.0 || sy - cull > h {
            continue;
        }
        let hit = draw_node_lean_triangles_and_portals(
            fb,
            node,
            sx,
            sy,
            sr,
            np.mini_polygon.is_some(),
            state.time,
            dt,
            cursor_lx,
            cursor_ly,
            portal_phases,
            portal_hits,
        );
        if hit.is_some() {
            hovered_portal = hit;
        }
    }
    hovered_portal
}



