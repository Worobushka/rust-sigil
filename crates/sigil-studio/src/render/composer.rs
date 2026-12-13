use crate::editor::commands::{active_scope_ref, preview_wire_compatibility};
use crate::editor::state::{PortHit, SigilStudioSession, StudioView, ToolbarAction, ToolbarHit};
use sigil_viewer::render::circle_draw::{HitKind, HitTarget};
use sigil_viewer::render::font::{draw_text, draw_text_boxed, draw_text_centered, truncate_chars};
use sigil_viewer::render::framebuffer::Framebuffer;
use sigil_viewer::render::hud::{BOT_BAR_H, LEFT_PANEL_W, RIGHT_PANEL_W, TOP_BAR_H};
use sigil_viewer::render::palette;
use sigil_viewer::render::raster::{
    draw_diamond_f64, draw_line_f64, draw_pcb_trace_f64, draw_triangle_down_f64,
};
use axiom_zero::{axiom_zero, total_div_f64, total_div_i32};
use sigil_ir::{MarkCategory, Node, NodeKind, Severity, StrictnessMode, analyze_scope};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const TOOLBAR_H: i32 = 24;

#[axiom_zero(no_unsafe)]
fn node_kind_accent(node: &Node, is_err: bool, is_warn: bool) -> (u32, u32, u32) {
    if is_err {
        return (palette::SORRY, 0x002A_0B16, palette::SORRY_DIM);
    }
    if is_warn {
        return (palette::AXIOM, 0x0021_1B10, palette::AXIOM_DIM);
    }
    match node.kind {
        NodeKind::Level0 { .. } => (palette::AXIOM, 0x001D_1A12, palette::AXIOM_DIM),
        NodeKind::TypeAdapter { .. } => (palette::DEFN, 0x0012_2232, palette::DEFN_DIM),
        NodeKind::Composite { .. } => (palette::INDUCT, 0x0017_1B33, palette::INDUCT_DIM),
        NodeKind::Atom { .. } => (palette::THM, 0x0010_2234, palette::THM_DIM),
    }
}

#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
pub fn draw_composer_2d(
    fb: &mut Framebuffer,
    sess: &SigilStudioSession,
    origin_x: f64,
    origin_y: f64,
    zoom: f64,
    cursor_lx: f64,
    cursor_ly: f64,
    hovered_node: Option<&str>,
    time: f64,
    hits: &mut Vec<HitTarget>,
    port_hits: &mut Vec<PortHit>,
) {
    port_hits.clear();
    let (nodes, edges, containers) = active_scope_ref(&sess.project, &sess.scope_path);
    let analysis = analyze_scope(nodes, edges, &[]);
    let dash_phase = (time * 8.0) as u32;

    let mut err_nodes: HashSet<&str> = HashSet::new();
    let mut warn_nodes: HashSet<&str> = HashSet::new();
    let mut err_edges: HashSet<&str> = HashSet::new();
    let mut err_containers: HashSet<&str> = HashSet::new();
    for d in &sess.tier0.diagnostics {
        let is_err = d.severity == Severity::Error;
        if let Some(nid) = &d.node_id {
            if is_err { err_nodes.insert(nid.as_str()); } else { warn_nodes.insert(nid.as_str()); }
        }
        if let Some(eid) = &d.edge_id { if is_err { err_edges.insert(eid.as_str()); } }
        if let Some(cid) = &d.container_id { if is_err { err_containers.insert(cid.as_str()); } }
    }
    if let Some(comp) = &sess.last_compile {
        if let Some(t1) = &comp.tier1 {
            for d in &t1.diagnostics {
                if d.level == "error" {
                    if let Some(nid) = &d.node_id { err_nodes.insert(nid.as_str()); }
                }
            }
        }
    }

    let mut by_level: BTreeMap<usize, Vec<&Node>> = BTreeMap::new();
    for n in nodes {
        let l = *analysis.levels.get(&n.id).unwrap_or(&0);
        by_level.entry(l).or_default().push(n);
    }

    let col_step = 235.0 * zoom;
    let row_step = 136.0 * zoom;
    let box_w = 176.0 * zoom;
    let box_h = 86.0 * zoom;
    let num_cols = by_level.len().max(1);
    let total_w = (num_cols.saturating_sub(1) as f64) * col_step;
    let start_x = origin_x - total_w * 0.5;

    for (ci, (&lvl, _)) in by_level.iter().enumerate() {
        let cx = start_x + (ci as f64) * col_step;
        let top_y = (TOP_BAR_H + TOOLBAR_H + 6) as f64;
        let bot_y = (fb.height as i32).saturating_sub(BOT_BAR_H + 6) as f64;
        let col = if lvl == 0 { palette::AXIOM_DIM } else { 0x0018_2D42 };
        draw_line_f64(fb, cx, top_y, cx, bot_y, col, 0xAAAA, 0);
        let hdr = if lvl == 0 { "L00 AXIOM-0".into() } else { format!("LEVEL {:02}", lvl) };
        draw_text_centered(fb, cx.round() as i32, TOP_BAR_H + TOOLBAR_H + 14, &hdr, if lvl == 0 { palette::AXIOM } else { palette::TEXT_DIM });
    }

    struct BoxLayout<'a> { node: &'a Node, level: usize, x0: f64, y0: f64, w: f64, h: f64 }
    let mut boxes: Vec<BoxLayout> = Vec::with_capacity(nodes.len());
    let mut box_map: HashMap<&str, (f64, f64, f64, f64)> = HashMap::with_capacity(nodes.len());
    let mut out_port_pos: HashMap<(&str, &str), (f64, f64)> = HashMap::new();
    let mut in_port_pos: HashMap<(&str, &str), (f64, f64)> = HashMap::new();

    for (ci, (&lvl, group)) in by_level.iter().enumerate() {
        let cx = start_x + (ci as f64) * col_step;
        let total_h = (group.len().saturating_sub(1) as f64) * row_step;
        let start_y = origin_y - total_h * 0.5;
        for (ri, &node) in group.iter().enumerate() {
            let cy = start_y + (ri as f64) * row_step;
            let x0 = cx - box_w * 0.5;
            let y0 = cy - box_h * 0.5;
            box_map.insert(node.id.as_str(), (x0, y0, box_w, box_h));
            boxes.push(BoxLayout { node, level: lvl, x0, y0, w: box_w, h: box_h });

            let in_n = node.inputs.len().max(1);
            for (pi, inp) in node.inputs.iter().enumerate() {
                let frac = total_div_f64((pi as f64) + 1.0, (in_n as f64) + 1.0, 0.5);
                let py = y0 + 20.0 * zoom + frac * (box_h - 28.0 * zoom);
                in_port_pos.insert((node.id.as_str(), inp.id.as_str()), (x0, py));
                port_hits.push(PortHit {
                    node_id: node.id.clone(),
                    port_id: inp.id.clone(),
                    is_output: false,
                    cx: x0,
                    cy: py,
                    r: (11.0 * zoom).max(9.0),
                });
            }
            let out_n = node.outputs.len().max(1);
            for (pi, outp) in node.outputs.iter().enumerate() {
                let frac = total_div_f64((pi as f64) + 1.0, (out_n as f64) + 1.0, 0.5);
                let py = y0 + 20.0 * zoom + frac * (box_h - 28.0 * zoom);
                out_port_pos.insert((node.id.as_str(), outp.id.as_str()), (x0 + box_w, py));
                port_hits.push(PortHit {
                    node_id: node.id.clone(),
                    port_id: outp.id.clone(),
                    is_output: true,
                    cx: x0 + box_w,
                    cy: py,
                    r: (11.0 * zoom).max(9.0),
                });
            }
        }
    }

    if !sess.hide_containers_overlay {
        for c in containers {
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for mid in &c.members {
                if let Some(&(bx, by, bw, bh)) = box_map.get(mid.as_str()) {
                    min_x = min_x.min(bx);
                    min_y = min_y.min(by);
                    max_x = max_x.max(bx + bw);
                    max_y = max_y.max(by + bh);
                }
            }
            if !min_x.is_finite() { continue; }
            let pad = 16.0 * zoom;
            let (fx0, fy0, fx1, fy1) = (min_x - pad, min_y - pad - 12.0, max_x + pad, max_y + pad);
            let is_c_err = err_containers.contains(c.id.as_str());
            let col = if is_c_err { palette::SORRY } else { palette::INDUCT };
            draw_line_f64(fb, fx0, fy0, fx1, fy0, col, 0xCCCC, dash_phase);
            draw_line_f64(fb, fx1, fy0, fx1, fy1, col, 0xCCCC, dash_phase);
            draw_line_f64(fb, fx1, fy1, fx0, fy1, col, 0xCCCC, dash_phase);
            draw_line_f64(fb, fx0, fy1, fx0, fy0, col, 0xCCCC, dash_phase);
            let tag = format!("{} // {} [{} rules]", c.form.label(), c.label, c.rules.len());
            draw_text_boxed(fb, (fx0.round() as i32).saturating_add(6), (fy0.round() as i32).saturating_sub(5), &truncate_chars(&tag, 34), col, palette::HUD_BG, if is_c_err { palette::SORRY } else { palette::INDUCT_DIM });
        }
    }

    for (ei, e) in edges.iter().enumerate() {
        let Some(&(sx, sy)) = out_port_pos.get(&(e.from_node.as_str(), e.from_port.as_str())) else { continue };
        let Some(&(ex, ey)) = in_port_pos.get(&(e.to_node.as_str(), e.to_port.as_str())) else { continue };
        let is_e_err = err_edges.contains(e.id.as_str());
        let is_hi = sess.selected_node.as_deref() == Some(e.from_node.as_str())
            || sess.selected_node.as_deref() == Some(e.to_node.as_str())
            || hovered_node == Some(e.from_node.as_str())
            || hovered_node == Some(e.to_node.as_str());
        let col = if is_e_err { palette::SORRY } else if is_hi { palette::WHITE } else { palette::THM };
        let pulse_t = (time * 0.42 + (ei as f64) * 0.17).fract();
        draw_pcb_trace_f64(fb, sx + 3.0, sy, ex - 3.0, ey, col, if is_e_err { 0xCCCC } else { 0xFFFF }, if is_e_err { dash_phase } else { 0 }, is_hi, Some((pulse_t, if is_e_err { palette::SORRY } else { palette::WHITE }, is_hi || is_e_err)));
    }

    for b in &boxes {
        let (ix, iy, iw, ih) = (b.x0.round() as i32, b.y0.round() as i32, b.w.round() as i32, b.h.round() as i32);
        let is_err = err_nodes.contains(b.node.id.as_str());
        let is_warn = warn_nodes.contains(b.node.id.as_str());
        let is_sel = sess.selected_node.as_deref() == Some(b.node.id.as_str());
        let is_hov = hovered_node == Some(b.node.id.as_str());
        let (accent, fill, dim) = node_kind_accent(b.node, is_err, is_warn);
        let stroke = if is_sel || is_hov { palette::WHITE } else { accent };

        fb.fill_rect(ix, iy, iw, ih, fill);
        fb.draw_rect_outline(ix, iy, iw, ih, stroke);
        if matches!(b.node.kind, NodeKind::Composite { .. }) {
            fb.draw_rect_outline(ix - 2, iy - 2, iw + 4, ih + 4, dim);
        }

        let hh = (18.0 * zoom).round().max(14.0) as i32;
        fb.fill_rect(ix + 1, iy + 1, iw.saturating_sub(2), hh, palette::HUD_BG);
        fb.fill_rect(ix + 1, iy + hh, iw.saturating_sub(2), 1, dim);

        let max_ch = total_div_i32(iw.saturating_sub(12), 8, 6).max(6) as usize;
        let lock_s = if b.node.locked_spec { "*" } else { "" };
        let has_pin = sess.pin_board.pins.iter().any(|p| p.target_node.as_deref() == Some(b.node.id.as_str()) && p.status == sigil_ir::PinStatus::Open);
        let pin_s = if has_pin { " [PIN]" } else if sess.stale_doc_nodes.contains(&b.node.id) { " [STALE]" } else { "" };
        let title = format!("[{}]{} {}{}", b.node.kind_tag(), lock_s, b.node.label, pin_s);
        draw_text(fb, ix + 5, iy + 5, &truncate_chars(&title, max_ch), stroke);

        if ih >= 46 && iw >= 80 {
            let marks: String = b.node.marks.iter().take(3).map(|m| m.tag()).collect::<Vec<_>>().join(" ");
            draw_text(fb, ix + 6, iy + hh + 5, &truncate_chars(&marks, max_ch), palette::AXIOM);
            let sub = match &b.node.kind {
                NodeKind::Level0 { const_expr, .. } => format!("= {const_expr}"),
                NodeKind::Composite { inner_nodes, .. } => format!("DBL-CLICK ({} inner)", inner_nodes.len()),
                _ => format!("L{:02} | {}", b.level, b.node.id),
            };
            let foot = if sess.show_probes { sess.probes.get(&b.node.id).map(|v| format!("= {v}")).unwrap_or(sub) } else { sub };
            let fcol = if sess.show_probes && sess.probes.contains_key(&b.node.id) { palette::DEFN } else { palette::TEXT_DIM };
            draw_text(fb, ix + 6, iy + ih - 14, &truncate_chars(&foot, max_ch), fcol);
        }

        for inp in &b.node.inputs {
            if let Some(&(px, py)) = in_port_pos.get(&(b.node.id.as_str(), inp.id.as_str())) {
                let p_hov = (cursor_lx - px).hypot(cursor_ly - py) <= (11.0 * zoom).max(9.0);
                draw_triangle_down_f64(fb, px, py, 4.0, if p_hov { palette::WHITE } else { palette::DEFN }, true);
                if iw >= 110 {
                    let dm = inp.marks.iter().find(|m| m.category == MarkCategory::Domain).map(|m| m.tag()).unwrap_or_else(|| inp.type_name.clone());
                    draw_text(fb, (px.round() as i32).saturating_add(7), (py.round() as i32).saturating_sub(4), &truncate_chars(&format!("{}:{dm}", inp.name), 11), palette::TEXT_MAIN);
                }
            }
        }
        for outp in &b.node.outputs {
            if let Some(&(px, py)) = out_port_pos.get(&(b.node.id.as_str(), outp.id.as_str())) {
                let is_src = sess.wiring_from.as_ref().map(|(n, p)| n == &b.node.id && p == &outp.id).unwrap_or(false);
                let p_hov = (cursor_lx - px).hypot(cursor_ly - py) <= (11.0 * zoom).max(9.0);
                draw_diamond_f64(fb, px, py, 4, if is_src || p_hov { palette::WHITE } else { palette::THM }, true);
                if iw >= 110 {
                    let dm = outp.marks.iter().find(|m| m.category == MarkCategory::Domain).map(|m| m.tag()).unwrap_or_else(|| outp.type_name.clone());
                    let lbl = truncate_chars(&format!("{}:{dm}", outp.name), 11);
                    let lw = (lbl.chars().count() as i32).saturating_mul(8);
                    draw_text(fb, (px.round() as i32).saturating_sub(lw).saturating_sub(7), (py.round() as i32).saturating_sub(4), &lbl, palette::THM);
                }
            }
        }

        hits.push(HitTarget {
            kind: HitKind::Node { name: b.node.id.clone(), depth: 0 },
            cx: b.x0 + b.w * 0.5,
            cy: b.y0 + b.h * 0.5,
            r: (b.w.max(b.h) * 0.5).max(16.0),
        });
    }

    if let Some((ref fn_id, ref fp_id)) = sess.wiring_from {
        if let Some(&(sx, sy)) = out_port_pos.get(&(fn_id.as_str(), fp_id.as_str())) {
            let hov_in = port_hits.iter().find(|ph| !ph.is_output && (cursor_lx - ph.cx).hypot(cursor_ly - ph.cy) <= ph.r);
            let (tx, ty, wcol, preview_txt) = if let Some(ph) = hov_in {
                match preview_wire_compatibility(&sess.project, &sess.scope_path, fn_id, fp_id, &ph.node_id, &ph.port_id) {
                    Ok(ok) => (ph.cx, ph.cy, palette::THM, Some((ok, palette::THM))),
                    Err(err) => (ph.cx, ph.cy, palette::SORRY, Some((err, palette::SORRY))),
                }
            } else {
                (cursor_lx, cursor_ly, palette::WHITE, Option::default())
            };
            draw_pcb_trace_f64(fb, sx, sy, tx, ty, wcol, 0xCCCC, dash_phase, true, Option::default());
            if let Some((msg, col)) = preview_txt {
                draw_text_boxed(fb, (tx.round() as i32).saturating_sub(60), (ty.round() as i32).saturating_sub(20), &truncate_chars(&msg, 46), col, palette::HUD_BG, col);
            }
        }
    }

    if nodes.is_empty() {
        draw_text_centered(fb, origin_x.round() as i32, origin_y.round() as i32, "EMPTY COMPOSITE // Click [+L0] [+ATOM] [+ADPT] in toolbar", palette::TEXT_DIM);
    }
}

#[axiom_zero(no_unsafe)]
pub fn draw_studio_toolbar(
    fb: &mut Framebuffer,
    sess: &SigilStudioSession,
    show_left: bool,
    show_right: bool,
) -> Vec<ToolbarHit> {
    let w = fb.width as i32;
    let x_start = if show_left && w > 520 { LEFT_PANEL_W } else { 0 };
    let x_end = if show_right && w > 640 { w.saturating_sub(RIGHT_PANEL_W) } else { w };
    let y0 = TOP_BAR_H;
    fb.fill_rect(x_start, y0, x_end.saturating_sub(x_start), TOOLBAR_H, 0x0015_2334);
    fb.fill_rect(x_start, y0 + TOOLBAR_H - 1, x_end.saturating_sub(x_start), 1, palette::AXIOM_DIM);

    let mode_lbl = if sess.view == StudioView::MacroAstrolabe { "M:2D-EDIT" } else { "M:MACRO" };
    let strict_lbl = if sess.project.strictness == StrictnessMode::ContractLock { "F6:LOCK" } else { "F6:DRFT" };
    let save_lbl = if sess.dirty { "SAVE*" } else { "SAVE" };

    let mut buttons: Vec<(&str, ToolbarAction, u32)> = vec![
        (mode_lbl, ToolbarAction::ToggleView, palette::THM),
        ("+L0", ToolbarAction::AddLevel0, palette::AXIOM),
        ("+ATM", ToolbarAction::AddAtom, palette::THM),
        ("+ADP", ToolbarAction::AddAdapter, palette::DEFN),
        ("+CMP", ToolbarAction::AddComposite, palette::INDUCT),
        ("+PIP", ToolbarAction::WrapPipeline, palette::INDUCT),
        ("+REC", ToolbarAction::WrapBoundedRec, palette::INDUCT),
        ("#PUR", ToolbarAction::TogglePure, palette::THM),
        ("#VER", ToolbarAction::ToggleVerifier, palette::AXIOM),
        ("SPEC", ToolbarAction::ToggleLockSpec, palette::AXIOM),
        ("P:PIN", ToolbarAction::PinSelected, palette::SORRY),
        ("DEL", ToolbarAction::DeleteSelected, palette::SORRY),
        ("UNDO", ToolbarAction::Undo, if sess.history.can_undo() { palette::TEXT_MAIN } else { palette::OTHER_DIM }),
        (save_lbl, ToolbarAction::Save, if sess.dirty { palette::AXIOM } else { palette::TEXT_MAIN }),
        ("F4:T2", ToolbarAction::RunTier2, palette::DEFN),
        ("PRB", ToolbarAction::ToggleProbes, if sess.show_probes { palette::THM } else { palette::TEXT_DIM }),
        ("DIFF", ToolbarAction::ToggleAiDiff, if sess.ai_diff_only { palette::AXIOM } else { palette::TEXT_DIM }),
        ("F5:RUN", ToolbarAction::Compile, palette::THM),
        (strict_lbl, ToolbarAction::ToggleStrictness, if sess.project.strictness == StrictnessMode::ContractLock { palette::THM } else { palette::AXIOM }),
    ];
    if sess.breaker.tripped {
        buttons.push(("F8:BRK!", ToolbarAction::ResetBreaker, palette::SORRY));
    }

    let mut hits = Vec::with_capacity(buttons.len());
    let mut cx = x_start.saturating_add(5);
    for (lbl, act, col) in buttons {
        let bw = (lbl.chars().count() as i32).saturating_mul(8).saturating_add(8);
        if cx.saturating_add(bw) > x_end.saturating_sub(4) { break; }
        let by = y0.saturating_add(3);
        let bh = TOOLBAR_H.saturating_sub(6);
        fb.fill_rect(cx, by, bw, bh, palette::HUD_BG);
        fb.draw_rect_outline(cx, by, bw, bh, palette::HUD_BORDER);
        draw_text(fb, cx.saturating_add(4), by.saturating_add(5), lbl, col);
        hits.push(ToolbarHit { x0: cx, y0: by, x1: cx.saturating_add(bw), y1: by.saturating_add(bh), action: act });
        cx = cx.saturating_add(bw).saturating_add(3);
    }

    if !sess.scope_path.is_empty() {
        let crumb = format!("SCOPE: {} > {}  [ESC:UP]", sess.project.name, sess.scope_path.join(" > "));
        draw_text_boxed(fb, x_start.saturating_add(8), y0.saturating_add(TOOLBAR_H).saturating_add(6), &truncate_chars(&crumb, 52), palette::INDUCT, palette::HUD_BG, palette::INDUCT_DIM);
    }
    hits
}

