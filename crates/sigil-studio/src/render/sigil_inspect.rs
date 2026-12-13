use crate::layout::sigil_layout::SigilMacroLayout;
use crate::render::alphabet::{draw_endpoint_badges, draw_node_test_figures, draw_semantic_edge};
use crate::rust_parser::{RustFnAnatomy, RustOpKind};
use sigil_viewer::render::circle_draw::{AnalysisLens, HitKind, HitTarget};
use sigil_viewer::render::font::{draw_text, draw_text_boxed, draw_text_centered, truncate_chars};
use sigil_viewer::render::framebuffer::Framebuffer;
use sigil_viewer::render::hud::{BOT_BAR_H, TOP_BAR_H};
use crate::render::multi_project::sigil_lens_colors;
use sigil_viewer::render::palette;
use sigil_viewer::render::raster::{
    build_koch_triangle, draw_arrow_f64, draw_circle_f64, draw_closed_polyline_f64,
    draw_diamond_f64, draw_line_f64, draw_polygon_f64, draw_signal_pulse,
    draw_triangle_down_f64,
};
use axiom_zero::{axiom_zero, total_clamp_f64, total_div_f32, total_div_f64, total_div_i32};
use sigil_ir::{Node, NodeKind, Severity, SigilProject, Tier0Report, analyze_scope};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::PI;

#[derive(Debug, Clone)]
pub struct SigilTwinPair {
    pub a: String,
    pub b: String,
    pub similarity: f32,
}

#[axiom_zero(no_unsafe)]
pub fn compute_sigil_twins(project: &SigilProject) -> Vec<SigilTwinPair> {
    type SigKey<'a> = (&'a str, Vec<&'a str>, Vec<&'a str>);
    let mut buckets: HashMap<SigKey<'_>, Vec<&Node>> = HashMap::new();
    for na in &project.nodes {
        if na.is_level0()
            || na.label == "main"
            || na.label.ends_with("::main")
            || na.marks.iter().any(|m| m.name == "benches")
        {
            continue;
        }
        let in_t: Vec<&str> = na.inputs.iter().map(|p| p.type_name.as_str()).collect();
        let out_t: Vec<&str> = na.outputs.iter().map(|p| p.type_name.as_str()).collect();
        buckets.entry((na.kind_tag(), in_t, out_t)).or_default().push(na);
    }

    let mut pairs = Vec::new();
    for (_, group) in buckets {
        if group.len() < 2 {
            continue;
        }
        let m = group.len().min(48);
        for i in 0..m {
            let Some(&na) = group.get(i) else { continue };
            let ma: HashSet<&str> = na.marks.iter().map(|mk| mk.name.as_str()).collect();
            for j in i.saturating_add(1)..m {
                let Some(&nb) = group.get(j) else { continue };
                if na.inputs.is_empty() && na.outputs.is_empty() && na.body_hash != nb.body_hash {
                    continue;
                }
                let mb: HashSet<&str> = nb.marks.iter().map(|mk| mk.name.as_str()).collect();
                let inter = ma.intersection(&mb).count() as f32;
                let uni = ma.union(&mb).count().max(1) as f32;
                let sim = 0.70 + 0.30 * total_div_f32(inter, uni, 0.0);
                if sim >= 0.80 {
                    pairs.push(SigilTwinPair {
                        a: na.id.clone(),
                        b: nb.id.clone(),
                        similarity: sim,
                    });
                }
            }
        }
    }
    pairs.sort_by(|x, y| y.similarity.partial_cmp(&x.similarity).unwrap_or(std::cmp::Ordering::Equal));
    pairs.truncate(60);
    pairs
}

#[axiom_zero(no_unsafe)]
pub fn sigil_xray_step_info<'a>(
    project: &'a SigilProject,
    layout: &'a SigilMacroLayout,
    xray_index: usize,
    probes: &'a BTreeMap<String, String>,
) -> Option<(usize, usize, &'a str, String)> {
    let total = layout.analysis.topo_order.len();
    if total == 0 {
        return Option::default();
    }
    let idx = xray_index.min(total.saturating_sub(1));
    let nid = layout.analysis.topo_order.get(idx)?.as_str();
    let node = project.node(nid)?;
    let lvl = *layout.analysis.levels.get(nid).unwrap_or(&0);
    let probe_s = probes
        .get(nid)
        .map(|v| format!("= {}", truncate_chars(v, 28)))
        .unwrap_or_else(|| truncate_chars(&node.doc, 32));
    let msg = format!(
        "DATAFLOW {}/{}: L{:02} [{}] {} | {}",
        idx.saturating_add(1),
        total,
        lvl,
        node.kind_tag(),
        node.label,
        probe_s
    );
    Some((idx, total, nid, msg))
}

#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
pub fn draw_sigil_blueprint(
    fb: &mut Framebuffer,
    project: &SigilProject,
    layout: &SigilMacroLayout,
    tier0: &Tier0Report,
    origin_x: f64,
    origin_y: f64,
    zoom: f64,
    lens: AnalysisLens,
    selected_node: Option<&str>,
    hovered_node: Option<&str>,
    collapsed_nodes: &HashSet<String>,
    xray_node: Option<&str>,
    show_twins: bool,
    twins: &[SigilTwinPair],
    probes: &BTreeMap<String, String>,
    time: f64,
    hits: &mut Vec<HitTarget>,
) {
    let dash_phase = (time * 8.0) as u32;
    let mut err_nodes: HashSet<&str> = HashSet::new();
    let mut warn_nodes: HashSet<&str> = HashSet::new();
    let mut err_edges: HashSet<&str> = HashSet::new();
    for d in &tier0.diagnostics {
        let is_e = d.severity == Severity::Error;
        if let Some(nid) = &d.node_id {
            if is_e { err_nodes.insert(nid.as_str()); } else { warn_nodes.insert(nid.as_str()); }
        }
        if let Some(eid) = &d.edge_id {
            if is_e { err_edges.insert(eid.as_str()); }
        }
    }

    let mut by_level: BTreeMap<usize, Vec<&Node>> = BTreeMap::new();
    for np in &layout.nodes {
        if let Some(n) = project.node(&np.id) {
            by_level.entry(np.level).or_default().push(n);
        }
    }

    let col_step = 225.0 * zoom;
    let row_step = 118.0 * zoom;
    let box_w = 166.0 * zoom;
    let box_h = 74.0 * zoom;
    let num_cols = by_level.len().max(1);
    let total_w = (num_cols.saturating_sub(1) as f64) * col_step;
    let start_x = origin_x - total_w * 0.5;

    let mut pos_map: HashMap<&str, (f64, f64)> = HashMap::with_capacity(project.nodes.len());
    for (ci, (&lvl, group)) in by_level.iter().enumerate() {
        let cx = start_x + (ci as f64) * col_step;
        let top_y = (TOP_BAR_H + 8) as f64;
        let bot_y = (fb.height as i32).saturating_sub(BOT_BAR_H + 8) as f64;
        draw_line_f64(fb, cx, top_y, cx, bot_y, if lvl == 0 { palette::AXIOM_DIM } else { 0x0018_2D42 }, 0xAAAA, 0);
        let hdr = if lvl == 0 { "L00 AXIOM-0".into() } else { format!("LEVEL {:02}", lvl) };
        draw_text_centered(fb, cx.round() as i32, TOP_BAR_H + 14, &hdr, if lvl == 0 { palette::AXIOM } else { palette::TEXT_DIM });

        let total_h = (group.len().saturating_sub(1) as f64) * row_step;
        let start_y = origin_y - total_h * 0.5;
        for (ri, &n) in group.iter().enumerate() {
            pos_map.insert(n.id.as_str(), (cx, start_y + (ri as f64) * row_step));
        }
    }

    for c in &project.containers {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for mid in &c.members {
            if let Some(&(cx, cy)) = pos_map.get(mid.as_str()) {
                min_x = min_x.min(cx - box_w * 0.5);
                min_y = min_y.min(cy - box_h * 0.5);
                max_x = max_x.max(cx + box_w * 0.5);
                max_y = max_y.max(cy + box_h * 0.5);
            }
        }
        if !min_x.is_finite() { continue; }
        let pad = 12.0 * zoom;
        let (x0, y0, x1, y1) = (min_x - pad, min_y - pad - 10.0, max_x + pad, max_y + pad);
        draw_line_f64(fb, x0, y0, x1, y0, palette::INDUCT_DIM, 0xCCCC, dash_phase);
        draw_line_f64(fb, x1, y0, x1, y1, palette::INDUCT_DIM, 0xCCCC, dash_phase);
        draw_line_f64(fb, x1, y1, x0, y1, palette::INDUCT_DIM, 0xCCCC, dash_phase);
        draw_line_f64(fb, x0, y1, x0, y0, palette::INDUCT_DIM, 0xCCCC, dash_phase);
        draw_text(fb, (x0 + 4.0).round() as i32, (y0 - 9.0).round() as i32, &truncate_chars(&format!("[{}] {}", c.form.label(), c.label), 24), palette::INDUCT);
    }

    for (ei, e) in project.edges.iter().enumerate() {
        let Some(&(fx, fy)) = pos_map.get(e.from_node.as_str()) else { continue };
        let Some(&(tx, ty)) = pos_map.get(e.to_node.as_str()) else { continue };
        let sx = fx + box_w * 0.5;
        let ex = tx - box_w * 0.5;
        let mx = 0.5 * (sx + ex);
        let my = 0.5 * (fy + ty);
        let is_err = err_edges.contains(e.id.as_str())
            || (collapsed_nodes.contains(&e.from_node) && collapsed_nodes.contains(&e.to_node));
        let hi = hovered_node == Some(e.from_node.as_str())
            || hovered_node == Some(e.to_node.as_str())
            || xray_node == Some(e.to_node.as_str());
        draw_semantic_edge(fb, sx, fy, mx, my, ex, ty, e.edge_kind, is_err, false, hi, hi, time, ei);
    }

    if show_twins {
        for tp in twins {
            let Some(&(ax, ay)) = pos_map.get(tp.a.as_str()) else { continue };
            let Some(&(bx, by)) = pos_map.get(tp.b.as_str()) else { continue };
            let hi = hovered_node == Some(tp.a.as_str()) || hovered_node == Some(tp.b.as_str());
            draw_line_f64(fb, ax, ay, bx, by, if hi { palette::WHITE } else { 0x00CC_44FF }, 0xCCCC, dash_phase);
        }
    }

    for np in &layout.nodes {
        let Some(node) = project.node(&np.id) else { continue };
        let Some(&(cx, cy)) = pos_map.get(np.id.as_str()) else { continue };
        let x0 = cx - box_w * 0.5;
        let y0 = cy - box_h * 0.5;
        let (ix, iy, iw, ih) = (x0.round() as i32, y0.round() as i32, box_w.round() as i32, box_h.round() as i32);
        let is_col = collapsed_nodes.contains(&node.id);
        let is_err = err_nodes.contains(node.id.as_str());
        let is_warn = warn_nodes.contains(node.id.as_str());
        let (mc, dc) = sigil_lens_colors(node, lens, np.downstream_load, is_err, is_warn, is_col);
        let is_hi = hovered_node == Some(node.id.as_str())
            || selected_node == Some(node.id.as_str())
            || xray_node == Some(node.id.as_str());
        let stroke = if is_hi { palette::WHITE } else { mc };

        fb.fill_rect(ix, iy, iw, ih, if is_col { 0x002A_0B16 } else { palette::HUD_BG });
        fb.draw_rect_outline(ix, iy, iw, ih, stroke);
        if xray_node == Some(node.id.as_str()) {
            fb.draw_rect_outline(ix - 3, iy - 3, iw + 6, ih + 6, palette::DEFN);
        }
        let max_c = total_div_i32(iw.saturating_sub(12), 8, 6).max(6) as usize;
        draw_text(fb, ix + 5, iy + 6, &truncate_chars(&format!("[{}] {}", node.kind_tag(), node.label), max_c), stroke);
        if ih >= 42 {
            let sub = probes
                .get(&node.id)
                .map(|v| format!("= {v}"))
                .unwrap_or_else(|| format!("L{:02} | BLAST:{} | {} tests", np.level, np.downstream_load, node.tests.len()));
            draw_text(fb, ix + 5, iy + ih - 16, &truncate_chars(&sub, max_c), dc);
        }
        hits.push(HitTarget {
            kind: HitKind::Node { name: node.id.clone(), depth: 0 },
            cx,
            cy,
            r: (box_w.max(box_h) * 0.45).max(16.0),
        });
    }
}

#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
pub fn draw_sigil_single_node(
    fb: &mut Framebuffer,
    project: &SigilProject,
    layout: &SigilMacroLayout,
    tier0: &Tier0Report,
    node_id: &str,
    anatomy: Option<&RustFnAnatomy>,
    cx: f64,
    cy: f64,
    r: f64,
    lens: AnalysisLens,
    hovered_node: Option<&str>,
    collapsed_nodes: &HashSet<String>,
    probes: &BTreeMap<String, String>,
    time: f64,
    hits: &mut Vec<HitTarget>,
) {
    let Some(node) = project.node(node_id) else {
        draw_text_centered(fb, cx.round() as i32, cy.round() as i32, "SELECT A RUST NODE", palette::TEXT_DIM);
        return;
    };
    let np = layout.nodes.iter().find(|n| n.id == node_id);
    let lvl = np.map(|x| x.level).unwrap_or(0);
    let load = np.map(|x| x.downstream_load).unwrap_or(0);
    let is_col = collapsed_nodes.contains(&node.id);
    let has_err = tier0.diagnostics.iter().any(|d| d.severity == Severity::Error && d.node_id.as_deref() == Some(node_id));
    let has_warn = tier0.diagnostics.iter().any(|d| d.severity == Severity::Warning && d.node_id.as_deref() == Some(node_id));
    let (mc, dc) = sigil_lens_colors(node, lens, load, has_err, has_warn, is_col);
    let dash = (time * 8.0) as u32;

    // Outer node frame
    match node.kind {
        NodeKind::Level0 { .. } => draw_polygon_f64(fb, cx, cy, r, 8, PI * 0.125, mc, 0xFFFF, 0),
        NodeKind::TypeAdapter { .. } => draw_diamond_f64(fb, cx, cy, r.round() as i32, mc, false),
        NodeKind::Composite { .. } => {
            draw_circle_f64(fb, cx, cy, r, mc, 0xFFFF, 0);
            draw_polygon_f64(fb, cx, cy, r * 0.94, 6, -PI * 0.5 + time * 0.04, dc, 0xCCCC, dash);
        }
        NodeKind::Atom { .. } => {
            draw_circle_f64(fb, cx, cy, r, mc, 0xFFFF, 0);
            draw_circle_f64(fb, cx, cy, r - 4.0, dc, 0xFFFF, 0);
        }
    }

    draw_node_test_figures(fb, node, cx, cy, r, time);
    draw_endpoint_badges(fb, node, cx, cy, r, false);
    for (ti, lr) in node.lean_refs.iter().take(2).enumerate() {
        let poly = build_koch_triangle(cx, cy, r * 1.12 + (ti as f64) * 8.0, -PI * 0.5 + time * 0.06, 1);
        draw_closed_polyline_f64(fb, &poly, if lr.has_sorry { palette::SORRY } else { palette::THM_DIM }, 0xCCCC, dash);
    }

    // Input ports along top rim & output ports along bottom rim
    let mut in_pos = Vec::new();
    let mut out_pos = Vec::new();
    let icnt = node.inputs.len().max(1);
    for (i, inp) in node.inputs.iter().enumerate() {
        let frac = if node.inputs.len() <= 1 { 0.0 } else { -0.5 + total_div_f64(i as f64, icnt.saturating_sub(1) as f64, 0.0) };
        let a = -PI * 0.5 + frac * 1.05;
        let px = cx + a.cos() * (r * 0.86);
        let py = cy + a.sin() * (r * 0.86);
        draw_triangle_down_f64(fb, px, py, 5.0, palette::DEFN, true);
        draw_text_boxed(fb, (px.round() as i32).saturating_sub(42), (py - 18.0).round() as i32, &truncate_chars(&format!("{}: {}", inp.name, inp.type_name), 16), palette::DEFN, palette::HUD_BG, palette::DEFN_DIM);
        in_pos.push((px, py));
    }
    let ocnt = node.outputs.len().max(1);
    for (i, outp) in node.outputs.iter().enumerate() {
        let frac = if node.outputs.len() <= 1 { 0.0 } else { -0.5 + total_div_f64(i as f64, ocnt.saturating_sub(1) as f64, 0.0) };
        let a = PI * 0.5 + frac * 1.05;
        let px = cx + a.cos() * (r * 0.86);
        let py = cy + a.sin() * (r * 0.86);
        draw_diamond_f64(fb, px, py, 5, palette::THM, true);
        draw_text_boxed(fb, (px.round() as i32).saturating_sub(42), (py + 10.0).round() as i32, &truncate_chars(&format!("{} -> {}", outp.name, outp.type_name), 18), palette::THM, palette::HUD_BG, palette::THM_DIM);
        out_pos.push((px, py));
    }

    // Center content: either Composite inner circuit OR Atom/Level0 core + calls
    if let NodeKind::Composite { inner_nodes, inner_edges, .. } = &node.kind {
        let ia = analyze_scope(inner_nodes, inner_edges, &[]);
        let inner_r = total_clamp_f64(r * 0.16, 18.0, 44.0);
        let ring_r = if inner_nodes.len() <= 1 { 0.0 } else { r * 0.42 };
        let mut ipos: HashMap<&str, (f64, f64)> = HashMap::new();
        for (si, sn) in inner_nodes.iter().enumerate() {
            let a = -PI * 0.5 + total_div_f64((2.0 * PI) * (si as f64), inner_nodes.len().max(1) as f64, 0.0);
            ipos.insert(sn.id.as_str(), (cx + a.cos() * ring_r, cy + a.sin() * ring_r));
        }
        for ie in inner_edges {
            if let (Some(&(ax, ay)), Some(&(bx, by))) = (ipos.get(ie.from_node.as_str()), ipos.get(ie.to_node.as_str())) {
                draw_arrow_f64(fb, ax, ay, bx, by, palette::INDUCT, 0xFFFF, 0);
            }
        }
        for sn in inner_nodes {
            if let Some(&(sx, sy)) = ipos.get(sn.id.as_str()) {
                let sl = *ia.levels.get(&sn.id).unwrap_or(&0);
                let (sc, _) = sigil_lens_colors(sn, lens, 0, false, false, false);
                draw_circle_f64(fb, sx, sy, inner_r, sc, 0xFFFF, 0);
                draw_text_centered(fb, sx.round() as i32, (sy.round() as i32).saturating_sub(4), &truncate_chars(&sn.label, 10), sc);
                draw_text_centered(fb, sx.round() as i32, (sy.round() as i32).saturating_add(7), &format!("L{:02}", sl), palette::TEXT_DIM);
            }
        }
    } else if let Some(an) = anatomy.filter(|a| !a.ops.is_empty() || !a.self_fields.is_empty()) {
        let has_fields = !an.self_fields.is_empty();
        let spine_x = if has_fields { cx + r * 0.14 } else { cx };
        let hdr_y = (cy - r * 0.62).round() as i32;
        let hdr_txt = format!(
            "[{}] {} | L{:02} {}L BR:{} LP:{}{}",
            node.kind_tag(),
            truncate_chars(&node.label, 22),
            lvl,
            an.loc,
            an.branches,
            an.loops,
            if an.unsafe_ops > 0 { " !UNSAFE" } else { "" }
        );
        let hdr_col = if an.unsafe_ops > 0 { palette::SORRY } else { mc };
        let hdr_w = ((hdr_txt.chars().count().min(42) as i32).saturating_mul(8)).saturating_add(12);
        let hx0 = (cx.round() as i32).saturating_sub(total_div_i32(hdr_w, 2, 0));
        draw_text_boxed(fb, hx0, hdr_y, &truncate_chars(&hdr_txt, 42), hdr_col, palette::HUD_BG, dc);

        if has_fields {
            let fcnt = an.self_fields.len().min(6);
            let fy_top = cy - r * 0.36;
            let fy_bot = cy + r * 0.42;
            let fx = cx - r * 0.56;
            for (fi, fld) in an.self_fields.iter().take(fcnt).enumerate() {
                let fy = if fcnt <= 1 {
                    0.5 * (fy_top + fy_bot)
                } else {
                    fy_top + total_div_f64((fy_bot - fy_top) * (fi as f64), fcnt.saturating_sub(1) as f64, 0.0)
                };
                let fcol = if fld.is_write { palette::AXIOM } else { palette::DEFN };
                let fbg = if fld.is_write { 0x0024_1C0E } else { palette::HUD_BG };
                let chip = format!("{} {}", if fld.is_write { "[W]" } else { "[R]" }, truncate_chars(&fld.name, 10));
                let cw = (chip.chars().count() as i32).saturating_mul(8).saturating_add(8);
                let cx0 = (fx.round() as i32).saturating_sub(total_div_i32(cw, 2, 0));
                let cy0 = (fy.round() as i32).saturating_sub(6);
                draw_line_f64(fb, (cx0 + cw) as f64, fy, spine_x - 24.0, fy, if fld.is_write { palette::AXIOM_DIM } else { palette::DEFN_DIM }, 0xAAAA, dash);
                draw_text_boxed(fb, cx0, cy0, &chip, fcol, fbg, fcol);
            }
        }

        let gcnt = an.ops.len().min(7);
        let (top_y, bot_y) = if gcnt == 0 {
            let bw = total_clamp_f64(r * 0.72, 130.0, 210.0) as i32;
            let bh = 36i32;
            let bx0 = (spine_x.round() as i32).saturating_sub(total_div_i32(bw, 2, 0));
            let by0 = (cy.round() as i32).saturating_sub(total_div_i32(bh, 2, 0));
            fb.fill_rect(bx0, by0, bw, bh, palette::HUD_BG);
            fb.draw_rect_outline(bx0, by0, bw, bh, mc);
            draw_text_centered(fb, spine_x.round() as i32, by0.saturating_add(8), "STATE ACCESSOR", palette::TEXT_MAIN);
            draw_text_centered(fb, spine_x.round() as i32, by0.saturating_add(21), &format!("{} fields | BLAST:{}", an.self_fields.len(), load), palette::DEFN);
            (by0 as f64, (by0 + bh) as f64)
        } else {
            let y0 = cy - r * 0.40;
            let y1 = cy + r * 0.48;
            let gw = total_clamp_f64(if has_fields { r * 0.64 } else { r * 0.80 }, 124.0, 224.0) as i32;
            let gh = if gcnt >= 6 { 18i32 } else { 22i32 };
            let half_gh = (gh as f64) * 0.5;
            let max_gc = total_div_i32(gw.saturating_sub(10), 8, 12).max(12) as usize;
            let mut prev_bottom = 0.0_f64;
            let mut first_top = y0 - half_gh;
            let mut last_bot = y1 + half_gh;

            for (gi, gate) in an.ops.iter().take(gcnt).enumerate() {
                let gy = if gcnt == 1 {
                    0.5 * (y0 + y1)
                } else {
                    y0 + total_div_f64((y1 - y0) * (gi as f64), gcnt.saturating_sub(1) as f64, 0.0)
                };
                if gi == 0 {
                    first_top = gy - half_gh;
                }
                if gi.saturating_add(1) == gcnt {
                    last_bot = gy + half_gh;
                }
                let (pfx, gcol, gbg) = match gate.kind {
                    RustOpKind::Unsafe => ("[!UNSAFE]", palette::SORRY, 0x002E_0A18),
                    RustOpKind::Clamp => ("[CLAMP]", palette::AXIOM, 0x0024_1C0E),
                    RustOpKind::Guard => ("[GUARD]", palette::AXIOM, palette::HUD_BG),
                    RustOpKind::Branch => ("[BR]", palette::AXIOM, palette::HUD_BG),
                    RustOpKind::Loop => ("[LOOP]", palette::INDUCT, palette::HUD_BG),
                    RustOpKind::Mut => ("[MUT]", palette::INDUCT, 0x001E_1632),
                    RustOpKind::Call => ("[CALL]", palette::THM, palette::HUD_BG),
                };
                let is_gate_hov = gate.target_node_id.as_deref().is_some() && gate.target_node_id.as_deref() == hovered_node;
                let border = if is_gate_hov { palette::WHITE } else { gcol };

                if gi > 0 && gy - half_gh > prev_bottom + 2.0 {
                    draw_arrow_f64(fb, spine_x, prev_bottom, spine_x, gy - half_gh, palette::THM_DIM, 0xFFFF, 0);
                    let pt = (time * 0.6 + (gi as f64) * 0.2).fract();
                    draw_signal_pulse(fb, spine_x, prev_bottom, spine_x, gy - half_gh, pt, gcol, is_gate_hov);
                }

                let gx0 = (spine_x.round() as i32).saturating_sub(total_div_i32(gw, 2, 0));
                let gy0 = (gy.round() as i32).saturating_sub(gh >> 1);
                fb.fill_rect(gx0, gy0, gw, gh, gbg);
                fb.draw_rect_outline(gx0, gy0, gw, gh, border);
                if matches!(gate.kind, RustOpKind::Unsafe | RustOpKind::Loop) {
                    fb.draw_rect_outline(gx0.saturating_sub(2), gy0.saturating_sub(2), gw.saturating_add(4), gh.saturating_add(4), gcol);
                }
                let txt = format!("{pfx} {}", gate.label);
                draw_text_centered(fb, spine_x.round() as i32, gy0.saturating_add(if gh >= 20 { 6 } else { 5 }), &truncate_chars(&txt, max_gc), if is_gate_hov { palette::WHITE } else { gcol });

                if let Some(ref tid) = gate.target_node_id {
                    hits.push(HitTarget {
                        kind: HitKind::Node { name: tid.clone(), depth: 1 },
                        cx: spine_x,
                        cy: gy,
                        r: ((gh as f64) * 0.85).max(14.0),
                    });
                }
                prev_bottom = gy + half_gh;
            }
            (first_top, last_bot)
        };

        for &(px, py) in &in_pos {
            draw_arrow_f64(fb, px, py + 5.0, spine_x, top_y, palette::DEFN_DIM, 0xFFFF, 0);
        }
        for &(px, py) in &out_pos {
            draw_arrow_f64(fb, spine_x, bot_y, px, py - 5.0, palette::THM_DIM, 0xFFFF, 0);
        }
    } else {
        let core_w = total_clamp_f64(r * 0.96, 130.0, 260.0) as i32;
        let core_h = 64i32;
        let bx = (cx.round() as i32).saturating_sub(core_w >> 1);
        let by = (cy.round() as i32).saturating_sub(core_h >> 1);
        fb.fill_rect(bx, by, core_w, core_h, palette::HUD_BG);
        fb.draw_rect_outline(bx, by, core_w, core_h, mc);
        let max_c = total_div_i32(core_w.saturating_sub(12), 8, 12).max(12) as usize;
        draw_text_centered(fb, cx.round() as i32, by + 13, &truncate_chars(&format!("[{}] {}", node.kind_tag(), node.label), max_c), mc);
        let mid_txt = match &node.kind {
            NodeKind::Level0 { const_expr, .. } => format!("CONST = {const_expr}"),
            NodeKind::Atom { atom_file, fn_name } => format!("{atom_file} :: {fn_name}()"),
            NodeKind::TypeAdapter { fn_name, .. } => format!("ADAPTER :: {fn_name}()"),
            NodeKind::Composite { .. } => String::new(),
        };
        draw_text_centered(fb, cx.round() as i32, by + 30, &truncate_chars(&mid_txt, max_c), palette::TEXT_MAIN);
        let probe_line = probes
            .get(&node.id)
            .map(|v| format!("PROBE = {v}"))
            .unwrap_or_else(|| format!("L{:02} | BLAST:{} | {} deps", lvl, load, project.edges.iter().filter(|e| e.to_node == node.id).count()));
        draw_text_centered(fb, cx.round() as i32, by + 48, &truncate_chars(&probe_line, max_c), palette::DEFN);

        for &(px, py) in &in_pos {
            draw_arrow_f64(fb, px, py + 5.0, cx, by as f64, palette::DEFN_DIM, 0xFFFF, 0);
        }
        for &(px, py) in &out_pos {
            draw_arrow_f64(fb, cx, (by + core_h) as f64, px, py - 5.0, palette::THM_DIM, 0xFFFF, 0);
        }
    }

    // Neighbor satellites (left = upstream inputs, right = downstream users) — clickable to jump!
    let ups: Vec<&str> = project.edges.iter().filter(|e| e.to_node == node.id).map(|e| e.from_node.as_str()).collect();
    let downs: Vec<&str> = project.edges.iter().filter(|e| e.from_node == node.id).map(|e| e.to_node.as_str()).collect();
    let sat_r = total_clamp_f64(r * 0.14, 16.0, 32.0);
    for (ui, uid) in ups.iter().take(6).enumerate() {
        if let Some(un) = project.node(uid) {
            let frac = if ups.len() <= 1 { 0.0 } else { -0.5 + total_div_f64(ui as f64, ups.len().min(6).saturating_sub(1) as f64, 0.0) };
            let sx = cx - r - 64.0;
            let sy = cy + frac * r * 1.1;
            let hov = hovered_node == Some(*uid);
            draw_circle_f64(fb, sx, sy, sat_r, if hov { palette::WHITE } else { palette::AXIOM }, 0xFFFF, 0);
            draw_arrow_f64(fb, sx + sat_r, sy, cx - r, cy, palette::AXIOM_DIM, 0xCCCC, dash);
            draw_signal_pulse(fb, sx + sat_r, sy, cx - r, cy, (time * 0.5).fract(), palette::AXIOM, hov);
            draw_text_centered(fb, sx.round() as i32, sy.round() as i32, &truncate_chars(&un.label, 8), if hov { palette::WHITE } else { palette::AXIOM });
            hits.push(HitTarget { kind: HitKind::Node { name: (*uid).to_string(), depth: 1 }, cx: sx, cy: sy, r: sat_r });
        }
    }
    for (di, did) in downs.iter().take(6).enumerate() {
        if let Some(dn) = project.node(did) {
            let frac = if downs.len() <= 1 { 0.0 } else { -0.5 + total_div_f64(di as f64, downs.len().min(6).saturating_sub(1) as f64, 0.0) };
            let sx = cx + r + 64.0;
            let sy = cy + frac * r * 1.1;
            let hov = hovered_node == Some(*did);
            draw_circle_f64(fb, sx, sy, sat_r, if hov { palette::WHITE } else { palette::THM }, 0xFFFF, 0);
            draw_arrow_f64(fb, cx + r, cy, sx - sat_r, sy, palette::THM_DIM, 0xCCCC, dash);
            draw_signal_pulse(fb, cx + r, cy, sx - sat_r, sy, (time * 0.5).fract(), palette::THM, hov);
            draw_text_centered(fb, sx.round() as i32, sy.round() as i32, &truncate_chars(&dn.label, 8), if hov { palette::WHITE } else { palette::THM });
            hits.push(HitTarget { kind: HitKind::Node { name: (*did).to_string(), depth: 1 }, cx: sx, cy: sy, r: sat_r });
        }
    }

    draw_text_centered(fb, cx.round() as i32, (cy + r * 1.24).round() as i32, &format!("{}  (L{:02} | BLAST:{} | [M/ESC: Astrolabe | J: VSCode])", node.label, lvl, load), mc);
}


