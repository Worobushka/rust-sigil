use crate::layout::sigil_layout::SigilMacroLayout;
use sigil_viewer::render::font::{draw_text_boxed, draw_text_centered, truncate_chars};
use sigil_viewer::render::framebuffer::Framebuffer;
use sigil_viewer::render::palette;
use sigil_viewer::render::raster::{
    draw_arc_f64, draw_circle_f64, draw_diamond_f64,
    draw_line_f64, draw_polygon_f64, draw_quad_bezier_f64, draw_signal_pulse, draw_square_f64,
};
use axiom_zero::{axiom_zero, total_clamp_f64, total_div_f64};
use sigil_ir::{
    EdgeKind, EndpointRole, LinkContainer, Node, SigilProject, TestKind, TestStatus,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::PI;

/// Draws test attachment figures next to a code node (orthogonal to Lean Koch triangles).
/// Also draws a subtle dashed "bare ice" warning ring if a node has neither tests nor Lean proofs.
#[axiom_zero(no_unsafe)]
pub fn draw_node_test_figures(
    fb: &mut Framebuffer,
    node: &Node,
    cx: f64,
    cy: f64,
    node_r: f64,
    time: f64,
) {
    if node_r < 8.0 {
        return;
    }

    // Bare-ice indicator: neither Lean proof nor test attachment covers this node
    if node.tests.is_empty() && node.lean_refs.is_empty() && !node.is_level0() {
        draw_circle_f64(fb, cx, cy, node_r + 2.0, palette::OTHER_DIM, 0xAAAA, 0);
        return;
    }

    if node.tests.is_empty() {
        return;
    }

    let is_cluster = node.id.starts_with("__cluster__:");
    let count = if is_cluster { node.tests.len().min(3) } else { node.tests.len().min(6) };
    let sat_orbit = node_r + total_clamp_f64(node_r * 0.24, 6.0, 14.0);
    let sz = total_clamp_f64(node_r * 0.12, 2.5, 5.5);

    for (i, t) in node.tests.iter().take(count).enumerate() {
        // Place test figures neatly along the lower-right arc so they don't collide with top ports
        let span = if is_cluster { 0.42_f64 } else { 0.95_f64 };
        let frac = if count == 1 {
            0.0
        } else {
            -0.5 + total_div_f64(i as f64, count.saturating_sub(1) as f64, 0.0)
        };
        let ang = PI * 0.22 + frac * span;
        let tx = cx + ang.cos() * sat_orbit;
        let ty = cy + ang.sin() * sat_orbit;

        let col = match t.status {
            TestStatus::Pass => palette::THM,
            TestStatus::Fail => palette::SORRY,
            TestStatus::Stale => palette::AXIOM,
        };

        // Short tether from node rim to test figure
        let rx = cx + ang.cos() * (node_r + 1.0);
        let ry = cy + ang.sin() * (node_r + 1.0);
        draw_line_f64(fb, rx, ry, tx, ty, palette::HUD_BORDER, 0xFFFF, 0);

        match t.kind {
            TestKind::Unit => {
                draw_square_f64(fb, tx, ty, sz, col, false);
                draw_square_f64(fb, tx, ty, (sz * 0.45).max(1.0), col, true);
            }
            TestKind::TotalFuzz => {
                draw_square_f64(fb, tx, ty, sz, col, false);
                draw_diamond_f64(fb, tx, ty, sz.round().max(2.0) as i32, col, false);
            }
            TestKind::ShadowDiff => {
                draw_square_f64(fb, tx, ty, sz, col, false);
                draw_square_f64(fb, tx, ty, sz + 2.0, palette::DEFN_DIM, false);
            }
            TestKind::Deterministic => {
                draw_line_f64(fb, tx - sz, ty, tx + sz, ty, col, 0xFFFF, 0);
                draw_line_f64(fb, tx, ty - sz, tx, ty + sz, col, 0xFFFF, 0);
                draw_diamond_f64(fb, tx, ty, (sz * 0.65).round().max(2.0) as i32, col, true);
            }
        }

        if !is_cluster && node_r >= 48.0 {
            let st_tag = match t.status {
                TestStatus::Pass => "OK",
                TestStatus::Fail => "FAIL",
                TestStatus::Stale => "STALE",
            };
            let lbl = format!("T:{} [{}]", t.name, st_tag);
            draw_text_boxed(
                fb,
                (tx.round() as i32).saturating_add(7),
                (ty.round() as i32).saturating_sub(4),
                &truncate_chars(&lbl, 20),
                col,
                palette::HUD_BG,
                palette::HUD_BORDER,
            );
        }
        let _ = time;
    }
    if is_cluster && node_r >= 48.0 {
        let ang = PI * 0.22;
        let lx = cx + ang.cos() * sat_orbit;
        let ly = cy + ang.sin() * sat_orbit;
        let any_fail = node.tests.iter().any(|t| t.status == TestStatus::Fail);
        let lbl = format!("TESTS: {}", node.tests.len());
        draw_text_boxed(
            fb,
            (lx.round() as i32).saturating_add(8),
            (ly.round() as i32).saturating_sub(4),
            &lbl,
            if any_fail { palette::SORRY } else { palette::THM },
            palette::HUD_BG,
            palette::HUD_BORDER,
        );
    }
}

/// Draws clear EntryPoint (`>>`), PublicExport (`[PUB]` terminal beacon), or dead-code marker on a node.
#[axiom_zero(no_unsafe)]
pub fn draw_endpoint_badges(
    fb: &mut Framebuffer,
    node: &Node,
    cx: f64,
    cy: f64,
    node_r: f64,
    is_dead: bool,
) {
    if node_r < 10.0 {
        return;
    }
    match node.endpoint_role {
        EndpointRole::EntryPoint => {
            let ex = cx - node_r - 12.0;
            let ey = cy;
            // Incoming double chevron >>
            for off in [0.0_f64, 5.0] {
                let x = ex + off;
                draw_line_f64(fb, x - 4.0, ey - 4.0, x, ey, palette::AXIOM, 0xFFFF, 0);
                draw_line_f64(fb, x - 4.0, ey + 4.0, x, ey, palette::AXIOM, 0xFFFF, 0);
            }
            if node_r >= 22.0 {
                draw_text_centered(fb, (ex - 10.0).round() as i32, (ey - 10.0).round() as i32, "IN", palette::AXIOM);
            }
        }
        EndpointRole::PublicExport => {
            let ex = cx + node_r + 12.0;
            let ey = cy;
            draw_line_f64(fb, cx + node_r, cy, ex, ey, palette::DEFN, 0xFFFF, 0);
            draw_diamond_f64(fb, ex, ey, 4, palette::DEFN, true);
            draw_circle_f64(fb, ex, ey, 7.0, palette::DEFN_DIM, 0xCCCC, 0);
            if node_r >= 22.0 {
                draw_text_centered(fb, (ex + 16.0).round() as i32, (ey - 10.0).round() as i32, "PUB", palette::DEFN);
            }
        }
        EndpointRole::Internal => {
            if is_dead && node_r >= 18.0 {
                draw_text_centered(fb, cx.round() as i32, (cy + node_r + 9.0).round() as i32, "[DEAD]", palette::OTHER_DIM);
            }
        }
    }
}

/// Draws a semantic wire ("different blood in pipes"):
/// - PureData: crisp cyan single line
/// - TypeConversion: double glacier rails (Law-1 TypeAdapter boundary)
/// - BranchOrError: dashed periwinkle line + mid switch diamond
/// - StatefulTick: line with 3 rhythmic data beads
/// - UnsafeEffect: dashed brass line
/// - Error / Law Violation: straight crimson chord with center X
#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
pub fn draw_semantic_edge(
    fb: &mut Framebuffer,
    sx: f64,
    sy: f64,
    mx: f64,
    my: f64,
    ex: f64,
    ey: f64,
    kind: EdgeKind,
    is_err: bool,
    is_up: bool,
    is_down: bool,
    bright: bool,
    time: f64,
    edge_idx: usize,
) {
    let dash = (time * 10.0) as u32;
    if is_err {
        // Straight crimson chord slicing across the circle + center X
        draw_line_f64(fb, sx, sy, ex, ey, palette::SORRY, 0xFFFF, 0);
        let cx = 0.5 * (sx + ex);
        let cy = 0.5 * (sy + ey);
        draw_line_f64(fb, cx - 5.0, cy - 5.0, cx + 5.0, cy + 5.0, palette::SORRY, 0xFFFF, 0);
        draw_line_f64(fb, cx + 5.0, cy - 5.0, cx - 5.0, cy + 5.0, palette::SORRY, 0xFFFF, 0);
        let t = (time * 0.55 + (edge_idx as f64) * 0.17).fract();
        draw_signal_pulse(fb, sx, sy, ex, ey, t, palette::WHITE, true);
        return;
    }

    let (base_col, pat, double_rail) = match kind {
        EdgeKind::PureData => (palette::THM_DIM, 0xFFFF, false),
        EdgeKind::TypeConversion => (palette::DEFN, 0xFFFF, true),
        EdgeKind::BranchOrError => (palette::INDUCT, 0xCCCC, false),
        EdgeKind::StatefulTick => (palette::THM, 0xFFFF, false),
        EdgeKind::UnsafeEffect => (palette::AXIOM, 0xAAAA, false),
    };

    let line_col = if is_up {
        palette::AXIOM
    } else if is_down {
        palette::THM
    } else {
        base_col
    };
    let pulse_col = if bright { palette::WHITE } else { line_col };
    let t0 = (time * (if bright { 0.44 } else { 0.28 }) + (edge_idx as f64) * 0.17).fract();

    draw_quad_bezier_f64(
        fb,
        sx,
        sy,
        mx,
        my,
        ex,
        ey,
        line_col,
        pat,
        if pat == 0xFFFF { 0 } else { dash },
        true,
        double_rail || bright,
        Some((t0, pulse_col, bright)),
    );

    if kind == EdgeKind::BranchOrError {
        let qx = 0.25 * sx + 0.5 * mx + 0.25 * ex;
        let qy = 0.25 * sy + 0.5 * my + 0.25 * ey;
        draw_diamond_f64(fb, qx, qy, 3, palette::INDUCT, true);
    } else if kind == EdgeKind::StatefulTick {
        for b in 1..=2 {
            let tb = (t0 + (b as f64) * 0.33).fract();
            let u = 1.0 - tb;
            let bx = u * u * sx + 2.0 * u * tb * mx + tb * tb * ex;
            let by = u * u * sy + 2.0 * u * tb * my + tb * tb * ey;
            draw_diamond_f64(fb, bx, by, 2, palette::DEFN, true);
        }
    }
}

/// Draws radial region sectors (`#Backbone`, `#Head`, `#Verifier`, etc.) around the active project circle.
#[axiom_zero(no_unsafe)]
pub fn draw_region_sectors(
    fb: &mut Framebuffer,
    project: &SigilProject,
    layout: &SigilMacroLayout,
    origin_x: f64,
    origin_y: f64,
    scale: f64,
) {
    let mut regions: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for np in &layout.nodes {
        if let Some(n) = project.node(&np.id) {
            if let Some(reg) = n.region_name() {
                regions.entry(reg).or_default().push(np.angle);
            }
        }
    }
    if regions.len() < 2 {
        return;
    }

    let r_in = 36.0 * scale;
    let r_out = layout.inner_rim_r * scale;
    if r_out < 55.0 {
        return;
    }
    let total = regions.len();
    let step = total_div_f64(2.0 * PI, total as f64, PI);
    for (i, (reg_name, _)) in regions.iter().enumerate() {
        let a0 = -PI * 0.5 + (i as f64) * step;
        let amid = a0 + step * 0.5;
        draw_line_f64(
            fb,
            origin_x + a0.cos() * r_in,
            origin_y + a0.sin() * r_in,
            origin_x + a0.cos() * r_out,
            origin_y + a0.sin() * r_out,
            0x0018_2B3E,
            0xAAAA,
            0,
        );
        if step * r_out >= 84.0 {
            let lx = origin_x + amid.cos() * (r_out - 12.0);
            let ly = origin_y + amid.sin() * (r_out - 12.0);
            if lx > 20.0 && lx < (fb.width as f64 - 20.0) && ly > 26.0 && ly < (fb.height as f64 - 26.0) {
                draw_text_centered(fb, lx.round() as i32, ly.round() as i32, &format!("#{reg_name}"), 0x0037_5B78);
            }
        }
    }
}

/// Draws a collapsed health-passport badge for a LinkContainer when folded (`K` in Macro Astrolabe).
#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
pub fn draw_container_health_passport(
    fb: &mut Framebuffer,
    project: &SigilProject,
    c: &LinkContainer,
    pos_map: &HashMap<&str, (f64, f64, f64)>,
    has_err: bool,
    dash_phase: u32,
) {
    let mut sx = 0.0_f64;
    let mut sy = 0.0_f64;
    let mut cnt = 0usize;
    let mut proved = 0usize;
    let mut tested = 0usize;
    let mut has_sorry = false;
    let mut ext_projects: HashSet<&str> = HashSet::new();

    for mid in &c.members {
        if let Some(&(x, y, _)) = pos_map.get(mid.as_str()) {
            sx += x;
            sy += y;
            cnt = cnt.saturating_add(1);
        }
        if let Some(n) = project.node(mid) {
            if !n.lean_refs.is_empty() {
                proved = proved.saturating_add(1);
                if n.lean_refs.iter().any(|l| l.has_sorry) {
                    has_sorry = true;
                }
            }
            if !n.tests.is_empty() {
                tested = tested.saturating_add(1);
            }
            for xr in &n.cross_project_refs {
                ext_projects.insert(xr.project_id.as_str());
            }
        }
    }
    if cnt == 0 {
        return;
    }
    let cx = total_div_f64(sx, cnt as f64, 0.0);
    let cy = total_div_f64(sy, cnt as f64, 0.0);
    let pr = 36.0_f64;

    let col = if has_err || has_sorry { palette::SORRY } else { palette::INDUCT };
    draw_polygon_f64(fb, cx, cy, pr, 6, -PI * 0.5, col, 0xFFFF, 0);
    draw_circle_f64(fb, cx, cy, pr + 4.0, palette::HUD_BORDER, 0xCCCC, dash_phase);

    // Proof/Test coverage arc around container passport
    let cov = total_clamp_f64(total_div_f64((proved.max(tested)) as f64, cnt as f64, 0.0), 0.0, 1.0);
    if cov > 0.01 {
        draw_arc_f64(fb, cx, cy, pr + 6.0, -PI * 0.5, -PI * 0.5 + cov * 2.0 * PI, if has_sorry { palette::SORRY } else { palette::THM }, 0xFFFF, 0, true);
    }

    let hdr = format!("{} [{}]", c.form.label(), cnt);
    let stats = format!("L:{proved} T:{tested} P:{}", ext_projects.len());
    draw_text_boxed(fb, (cx.round() as i32).saturating_sub(48), (cy.round() as i32).saturating_sub(11), &truncate_chars(&hdr, 14), col, palette::HUD_BG, col);
    draw_text_centered(fb, cx.round() as i32, (cy.round() as i32).saturating_add(8), &stats, palette::TEXT_MAIN);
}



