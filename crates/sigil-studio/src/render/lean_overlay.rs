use crate::editor::state::PortalHit;
use sigil_viewer::layout::atlas::AtlasLayout;
use sigil_viewer::model::GraphIndex;
use sigil_viewer::render::circle_draw::Cam3D;
use sigil_viewer::render::font::{draw_text_boxed, draw_text_centered, truncate_chars};
use sigil_viewer::render::framebuffer::Framebuffer;
use sigil_viewer::render::palette;
use sigil_viewer::render::raster::{
    build_koch_triangle, draw_arrow_f64, draw_circle_f64, draw_closed_polyline_f64,
    draw_diamond_f64, draw_line_f64, draw_polygon_f64, draw_signal_pulse, sample_closed_polyline,
};
use axiom_zero::{axiom_zero, total_clamp_f64, total_div_f64};
use sigil_ir::{LeanProofRef, Node};
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

pub const LEAN_3D_Z_OFFSET: f64 = -148.0;

#[axiom_zero(no_unsafe)]
pub fn find_lean_node_pos<'a>(
    atlas: &'a AtlasLayout,
    decl_name: &str,
) -> Option<&'a sigil_viewer::layout::atlas::AtlasNode> {
    let short = decl_name.rsplit('.').next().unwrap_or(decl_name);
    atlas
        .nodes
        .iter()
        .find(|n| n.name == decl_name || n.name.ends_with(&format!(".{short}")) || n.label == short)
}

#[axiom_zero(no_unsafe)]
pub fn compute_lean_underlay_ratio(lean_atlas: &AtlasLayout, code_inner_rim_r: f64) -> f64 {
    let lean_radius = (lean_atlas.bounds_w.max(lean_atlas.bounds_h) * 0.5).max(120.0);
    let target_r = (code_inner_rim_r * 0.94).max(120.0);
    total_clamp_f64(total_div_f64(target_r, lean_radius, 0.75), 0.08, 1.35)
}

#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
pub fn draw_lean_underlay_2d(
    fb: &mut Framebuffer,
    lean_index: &GraphIndex,
    lean_atlas: &AtlasLayout,
    origin_x: f64,
    origin_y: f64,
    lean_pan_x: f64,
    lean_pan_y: f64,
    code_scale: f64,
    code_inner_rim_r: f64,
    focused_lean_decl: Option<&str>,
    time: f64,
) -> Option<(f64, f64)> {
    let ratio = compute_lean_underlay_ratio(lean_atlas, code_inner_rim_r);
    let l_scale = code_scale * ratio;
    let ox = origin_x + lean_pan_x * code_scale;
    let oy = origin_y + lean_pan_y * code_scale;
    let dash = (time * 6.0) as u32;
    let w = fb.width as f64;
    let h = fb.height as f64;

    for orb in &lean_atlas.orbits {
        let sr = orb.r * l_scale;
        if sr < 4.0 {
            continue;
        }
        let col = if orb.is_outer_rim { 0x001B_3046 } else { 0x0011_2030 };
        draw_circle_f64(fb, ox, oy, sr, col, if orb.is_outer_rim { 0xFFFF } else { 0x8888 }, 0);
        if orb.is_outer_rim && sr >= 70.0 {
            let ty = (oy + sr + 12.0).round() as i32;
            if ty > 28 && ty < (fb.height as i32).saturating_sub(28) {
                let lbl = format!("LEAN 4 UNDERLAY // {}", lean_index.graph.module_name);
                draw_text_centered(fb, ox.round() as i32, ty, &lbl, 0x002B_4B66);
            }
        }
    }

    let mut pos_map: HashMap<&str, (f64, f64, f64)> = HashMap::with_capacity(lean_atlas.nodes.len());
    for an in &lean_atlas.nodes {
        pos_map.insert(
            an.name.as_str(),
            (ox + an.x * l_scale, oy + an.y * l_scale, (an.r * l_scale).max(3.0)),
        );
    }

    for e in &lean_atlas.edges {
        let Some(&(fx, fy, fr)) = pos_map.get(e.from_name.as_str()) else { continue };
        let Some(&(tx, ty, tr)) = pos_map.get(e.to_name.as_str()) else { continue };
        let dx = tx - fx;
        let dy = ty - fy;
        let d = dx.hypot(dy);
        if d <= fr + tr + 2.0 {
            continue;
        }
        let ux = total_div_f64(dx, d, 0.0);
        let uy = total_div_f64(dy, d, 0.0);
        draw_arrow_f64(fb, fx + ux * fr, fy + uy * fr, tx - ux * tr, ty - uy * tr, 0x0015_2738, 0xFFFF, 0);
    }

    let mut focused_screen: Option<(f64, f64)> = Option::default();
    for an in &lean_atlas.nodes {
        let Some(&(sx, sy, sr)) = pos_map.get(an.name.as_str()) else { continue };
        if sx + sr + 40.0 < 0.0 || sx - sr - 40.0 > w || sy + sr + 40.0 < 0.0 || sy - sr - 40.0 > h {
            continue;
        }
        let has_sorry = lean_index.get(&an.name).map(|n| n.has_sorry).unwrap_or(false);
        let is_focused = focused_lean_decl
            .map(|fd| {
                let sh = fd.rsplit('.').next().unwrap_or(fd);
                an.name == fd || an.name.ends_with(&format!(".{sh}")) || an.label == sh
            })
            .unwrap_or(false);

        if is_focused {
            focused_screen = Some((sx, sy));
        }

        let col = if is_focused {
            if has_sorry { palette::SORRY } else { palette::WHITE }
        } else if has_sorry {
            0x004F_1424
        } else {
            0x001D_384F
        };

        if is_focused {
            draw_circle_f64(
                fb,
                sx,
                sy,
                sr + 7.0,
                if has_sorry { palette::SORRY } else { palette::THM },
                0xCCCC,
                dash,
            );
        }
        draw_circle_f64(
            fb,
            sx,
            sy,
            sr,
            col,
            if has_sorry { 0xE38E } else { 0xFFFF },
            if has_sorry { dash } else { 0 },
        );

        if is_focused {
            let tag = if has_sorry { format!("{} [SORRY!]", an.label) } else { an.label.clone() };
            let tw = (tag.chars().count() as i32).saturating_mul(8);
            draw_text_boxed(
                fb,
                (sx.round() as i32).saturating_sub(tw >> 1),
                (sy + sr + 8.0).round() as i32,
                &truncate_chars(&tag, 26),
                if has_sorry { palette::SORRY } else { palette::WHITE },
                palette::HUD_BG,
                if has_sorry { palette::SORRY } else { palette::THM },
            );
        }
    }

    focused_screen
}

#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
pub fn draw_node_lean_triangles_and_portals(
    fb: &mut Framebuffer,
    node: &Node,
    cx: f64,
    cy: f64,
    node_r: f64,
    has_mini_ngon: bool,
    time: f64,
    dt: f64,
    cursor_lx: f64,
    cursor_ly: f64,
    portal_phases: &mut HashMap<String, f64>,
    portal_hits: &mut Vec<PortalHit>,
) -> Option<(String, String, f64, f64)> {
    let total_proofs = node.lean_refs.len();
    if total_proofs == 0 || node_r < 8.0 {
        return Option::default();
    }

    let is_cluster = node.id.starts_with("__cluster__:");
    let base_r = if has_mini_ngon {
        (node_r * 1.56 + 6.0) * 1.24 + 8.0
    } else {
        node_r * 1.48 + 7.0
    };
    let dash = (time * 12.0) as u32;
    let draw_cnt = if is_cluster { 1 } else { total_proofs.min(4) };
    let mut hovered_portal: Option<(String, String, f64, f64)> = Option::default();

    for (ti, lref) in node.lean_refs.iter().take(draw_cnt).enumerate() {
        let tri_r = base_r + (ti as f64) * 5.0;
        let dir = if (ti & 1) == 0 { 1.0 } else { -1.0 };
        let rot = -PI * 0.5
            + time * 0.13 * dir
            + total_div_f64(PI * (ti as f64), draw_cnt.max(1) as f64, 0.0);

        let raw_depth = if lref.lean_layer >= 4 { 2 } else if lref.lean_layer >= 2 { 1 } else { 0 };
        let depth = if is_cluster || tri_r < 44.0 { raw_depth.min(1) } else { raw_depth };
        let depth = if tri_r < 24.0 { 0 } else { depth };

        let col = if lref.has_sorry {
            palette::SORRY
        } else if !lref.is_constructive {
            palette::AXIOM
        } else if (ti & 1) == 0 {
            palette::THM
        } else {
            palette::DEFN_DIM
        };
        let pat = if lref.has_sorry { 0xE38E } else { 0xFFFF };

        let poly = build_koch_triangle(cx, cy, tri_r, rot, depth);
        draw_closed_polyline_f64(fb, &poly, col, pat, if lref.has_sorry { dash } else { 0 });

        if tri_r >= 22.0 {
            let pkey = format!("{}::{}", node.id, lref.decl_name);
            let cur_phase = *portal_phases
                .entry(pkey.clone())
                .or_insert_with(|| total_div_f64(ti as f64, draw_cnt.max(1) as f64, 0.0));
            let (hx, hy) = sample_closed_polyline(&poly, cur_phase);
            let hex_r = total_clamp_f64(node_r * 0.17, 4.5, 9.0);
            let slow_r = (hex_r * 3.8).max(26.0);
            let dist = (cursor_lx - hx).hypot(cursor_ly - hy);

            let brake = if dist <= hex_r + 3.0 {
                0.0
            } else if dist < slow_r {
                total_clamp_f64(total_div_f64(dist - hex_r, slow_r - hex_r, 0.0), 0.0, 1.0)
            } else {
                1.0
            };
            let next_phase = (cur_phase + dt * 0.095 * dir * brake).rem_euclid(1.0);
            portal_phases.insert(pkey, next_phase);

            let is_hov = dist <= hex_r + 4.0;
            let h_col = if is_hov {
                palette::WHITE
            } else if lref.has_sorry {
                palette::SORRY
            } else {
                palette::DEFN
            };

            draw_polygon_f64(fb, hx, hy, hex_r, 6, rot, h_col, 0xFFFF, 0);
            draw_diamond_f64(fb, hx, hy, 2, if is_hov { palette::THM } else { col }, true);

            if is_hov {
                hovered_portal = Some((node.id.clone(), lref.decl_name.clone(), hx, hy));
                let short = lref.decl_name.rsplit('.').next().unwrap_or(&lref.decl_name);
                let tag = if lref.has_sorry {
                    format!("LEAN [SORRY]: {short}")
                } else {
                    format!("LEAN L{:02}: {short}", lref.lean_layer)
                };
                draw_text_boxed(
                    fb,
                    (hx.round() as i32).saturating_add(10),
                    (hy.round() as i32).saturating_sub(6),
                    &truncate_chars(&tag, 28),
                    if lref.has_sorry { palette::SORRY } else { palette::WHITE },
                    palette::HUD_BG,
                    h_col,
                );
            }

            portal_hits.push(PortalHit {
                code_node_id: node.id.clone(),
                lean_decl: lref.decl_name.clone(),
                cx: hx,
                cy: hy,
                r: hex_r + 4.0,
            });
        }
    }

    if total_proofs > 4 && base_r >= 24.0 {
        let badge = format!("[^{total_proofs}]");
        draw_text_centered(fb, cx.round() as i32, (cy - base_r - 12.0).round() as i32, &badge, palette::THM);
    }

    hovered_portal
}

#[allow(clippy::too_many_arguments)]
#[axiom_zero(no_unsafe)]
pub fn draw_lean_foundation_3d(
    fb: &mut Framebuffer,
    lean_index: &GraphIndex,
    lean_atlas: &AtlasLayout,
    screen_cx: f64,
    screen_cy: f64,
    ref_scale: f64,
    code_inner_rim_r: f64,
    zoom: f64,
    cam: Cam3D,
    lean_pan_x: f64,
    lean_pan_y: f64,
    focused_lean_decl: Option<&str>,
    code_links: &[(f64, f64, f64, &LeanProofRef)],
    time: f64,
) {
    let u = zoom * 2.0;
    let fov = 1150.0_f64;
    let cos_y = cam.yaw.cos();
    let sin_y = cam.yaw.sin();
    let cos_p = cam.pitch.cos();
    let sin_p = cam.pitch.sin();
    let z_lean = LEAN_3D_Z_OFFSET;
    let ratio = compute_lean_underlay_ratio(lean_atlas, code_inner_rim_r);
    let l_scale = ref_scale * ratio;
    let dash = (time * 8.0) as u32;

    let proj = |rx: f64, ry: f64, rz: f64| -> (f64, f64, f64, bool) {
        let wx = rx * u;
        let wy = ry * u;
        let wz = rz * u;
        let x1 = wx * cos_y - wy * sin_y;
        let y1 = wx * sin_y + wy * cos_y;
        let ty = y1 * cos_p - wz * sin_p;
        let tz = y1 * sin_p + wz * cos_p;
        let behind = tz < -fov + 150.0;
        let persp = total_div_f64(fov, (fov + tz).max(150.0), 1.0);
        (screen_cx + x1 * persp, screen_cy + ty * persp, persp, behind)
    };

    let pan_rx = lean_pan_x * ref_scale;
    let pan_ry = lean_pan_y * ref_scale;

    for orb in &lean_atlas.orbits {
        let rr = orb.r * l_scale;
        if rr * u < 6.0 {
            continue;
        }
        let segs = 48usize;
        let col = if orb.is_outer_rim { palette::THM_DIM } else { 0x0016_2A3E };
        let mut prev = proj(pan_rx + rr, pan_ry, z_lean);
        for s in 1..=segs {
            let a = total_div_f64((2.0 * PI) * (s as f64), segs as f64, 0.0);
            let cur = proj(pan_rx + a.cos() * rr, pan_ry + a.sin() * rr, z_lean);
            if !prev.3 && !cur.3 {
                draw_line_f64(fb, prev.0, prev.1, cur.0, cur.1, col, if orb.is_outer_rim { 0xFFFF } else { 0xAAAA }, 0);
            }
            prev = cur;
        }
    }

    let mut lean_3d_pos: HashMap<&str, (f64, f64, f64, f64, bool)> = HashMap::new();
    for an in &lean_atlas.nodes {
        let rx = pan_rx + an.x * l_scale;
        let ry = pan_ry + an.y * l_scale;
        let p = proj(rx, ry, z_lean);
        lean_3d_pos.insert(an.name.as_str(), (rx, ry, p.0, p.1, p.3));
        if p.3 {
            continue;
        }
        let has_sorry = lean_index.get(&an.name).map(|n| n.has_sorry).unwrap_or(false);
        let is_foc = focused_lean_decl
            .map(|fd| {
                let sh = fd.rsplit('.').next().unwrap_or(fd);
                an.name == fd || an.name.ends_with(&format!(".{sh}")) || an.label == sh
            })
            .unwrap_or(false);
        let sr = (an.r * l_scale * u * p.2).max(3.5);
        let col = if is_foc {
            if has_sorry { palette::SORRY } else { palette::WHITE }
        } else if has_sorry {
            palette::SORRY
        } else {
            palette::THM_DIM
        };
        draw_circle_f64(fb, p.0, p.1, sr, col, if has_sorry { 0xE38E } else { 0xFFFF }, if has_sorry { dash } else { 0 });
        if is_foc || sr >= 14.0 {
            draw_text_centered(fb, p.0.round() as i32, (p.1 + sr + 7.0).round() as i32, &truncate_chars(&an.label, 18), col);
        }
    }

    let mut seen_beams: HashSet<(&str, &str)> = HashSet::new();
    for &(crx, cry, crz, lref) in code_links {
        let short = lref.decl_name.rsplit('.').next().unwrap_or(&lref.decl_name);
        let target = lean_atlas
            .nodes
            .iter()
            .find(|n| n.name == lref.decl_name || n.name.ends_with(&format!(".{short}")) || n.label == short);
        let Some(ln) = target else { continue };
        if !seen_beams.insert((ln.name.as_str(), lref.decl_name.as_str())) {
            continue;
        }
        let Some(&(_, _, lx, ly, lb)) = lean_3d_pos.get(ln.name.as_str()) else { continue };
        let up = proj(crx, cry, crz);
        if up.3 || lb {
            continue;
        }
        let is_foc = focused_lean_decl == Some(lref.decl_name.as_str());
        let col = if lref.has_sorry { palette::SORRY } else if is_foc { palette::WHITE } else { palette::THM_DIM };
        draw_line_f64(fb, up.0, up.1, lx, ly, col, if is_foc { 0xFFFF } else { 0xCCCC }, dash);
        let t = (time * 0.45).fract();
        draw_signal_pulse(fb, up.0, up.1, lx, ly, t, if lref.has_sorry { palette::SORRY } else { palette::THM }, is_foc);
    }
}


