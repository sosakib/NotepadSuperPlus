//! Gradients, glass and the glowing backdrop.
//!
//! Glass comes in two kinds. What floats over text (menus, dialogs, and in the liquid themes
//! the bars as well) is real: [`nsp_glass`] blurs and bends what is behind it. A panel that
//! only covers the backdrop is painted as a tint: the backdrop is a smooth gradient, and
//! blurring a smooth gradient changes nothing. Without a graphics card everything is painted.

use crate::style::{self, color, mix};
use eframe::egui::{
    self, Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2,
    text::LayoutJob, vec2,
};
use nsp_core::theme::{Rgb, Theme};
use std::sync::Arc;

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

/// What this window can do. Kept with the toolkit's data, so that every widget finds it.
#[derive(Clone, Default)]
pub struct Stage {
    /// Draws real glass.
    pub engine: Option<nsp_glass::Glass>,
    /// The blurred desktop shows behind the window.
    pub desktop: bool,
}

pub fn stage(ctx: &egui::Context) -> Stage {
    ctx.data(|d| d.get_temp(egui::Id::NULL)).unwrap_or_default()
}

pub fn set_stage(ctx: &egui::Context, stage: Stage) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL, stage));
}

/// How much of the desktop the window keeps out where nothing else covers it. The panels add
/// their own share, so text never stands on more than a trace of it.
pub fn veil(t: &Theme) -> f32 {
    if t.dark { 0.58 } else { 0.72 }
}

/// Paints the light behind the whole window. `alpha` lets the desktop through.
pub fn backdrop(p: &Painter, rect: Rect, t: &Theme, alpha: f32) {
    light(p, rect, 0.0, t, alpha);
}

/// The same with round corners, for a small picture of a theme.
pub fn backdrop_rounded(p: &Painter, rect: Rect, radius: f32, t: &Theme) {
    light(p, rect, radius, t, 1.0);
}

/// How far a round corner cuts into a row that is `y` away from the edge.
fn corner(radius: f32, y: f32) -> f32 {
    let up = (radius - y).max(0.0);
    radius - (radius * radius - up * up).max(0.0).sqrt()
}

fn light(p: &Painter, rect: Rect, radius: f32, t: &Theme, alpha: f32) {
    if !t.glass {
        p.rect_filled(rect, radius, color(t.bg_app));
        return;
    }
    const X: u32 = 40;
    // More rows where the corners need them.
    const ROWS: usize = 26;
    let bend: Vec<f32> = (0..if radius > 0.0 { 10 } else { 0 })
        .map(|i| radius * (1.0 - (i as f32 * std::f32::consts::PI / 20.0).cos()))
        .collect();
    let mut rows = bend.clone();
    let inner = rect.height() - 2.0 * radius;
    rows.extend((0..=ROWS).map(|i| radius + inner * i as f32 / ROWS as f32));
    rows.extend(bend.iter().rev().map(|y| rect.height() - y));
    let mut mesh = Mesh::default();
    mesh.reserve_vertices((X as usize + 1) * rows.len());
    let aspect = rect.height() / rect.width().max(1.0);
    for row in &rows {
        for x in 0..=X {
            let (u, v) = (x as f32 / X as f32, row / rect.height().max(1.0));
            let mut c = [
                f32::from(t.bg_app.0),
                f32::from(t.bg_app.1),
                f32::from(t.bg_app.2),
            ];
            for g in &t.glows {
                let d = vec2(u - g.x, (v - g.y) * aspect).length() / g.radius.max(0.01);
                let k = (1.0 - d).clamp(0.0, 1.0);
                // Eases in and out, so no edge of the light can be seen.
                let k = k * k * (3.0 - 2.0 * k) * g.strength;
                for (c, g) in c.iter_mut().zip([g.color.0, g.color.1, g.color.2]) {
                    *c += (f32::from(g) - *c) * k;
                }
            }
            let cut = corner(radius, row.min(rect.height() - row));
            let x = egui::lerp(rect.x_range().shrink(cut), u);
            let at = pos2(x, rect.top() + row);
            let c = c.map(|c| c.round() as u8);
            mesh.colored_vertex(
                at,
                Color32::from_rgb(c[0], c[1], c[2]).gamma_multiply(alpha),
            );
        }
    }
    for y in 0..rows.len() as u32 - 1 {
        for x in 0..X {
            let i = y * (X + 1) + x;
            mesh.add_triangle(i, i + 1, i + X + 1);
            mesh.add_triangle(i + 1, i + X + 1, i + X + 2);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// The kinds of surface. Each lets through as much as its text can bear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glass {
    /// Title bar, tabs, rail and status bar.
    Bar,
    /// The side panel.
    Side,
    /// The source editor, the most solid one, so that code stays easy to read.
    Editor,
    Preview,
    /// Cards and chips on top of a panel.
    Card,
    /// Small things that float over the text: the find card and messages.
    Float,
    Menu,
    Dialog,
}

/// The tint of a painted surface.
pub fn fill(t: &Theme, g: Glass) -> Color32 {
    if !t.glass {
        return color(match g {
            Glass::Bar | Glass::Side => t.bg_surface,
            Glass::Editor | Glass::Preview => t.bg_app,
            Glass::Card | Glass::Float | Glass::Menu | Glass::Dialog => t.bg_raised,
        });
    }
    if t.liquid && g == Glass::Card {
        return if t.dark {
            Color32::from_white_alpha(14)
        } else {
            Color32::from_white_alpha(150)
        };
    }
    let (base, alpha) = match g {
        Glass::Bar if t.liquid => (t.bg_surface, 0.62),
        Glass::Side if t.liquid => (t.bg_surface, 0.62),
        Glass::Editor if t.liquid => (t.bg_app, 0.86),
        Glass::Preview if t.liquid => (t.bg_app, 0.83),
        Glass::Bar => (t.bg_app, 0.45),
        Glass::Side => (t.bg_surface, 0.42),
        Glass::Editor => (t.bg_app, 0.72),
        Glass::Preview => (t.bg_app, 0.30),
        Glass::Card => (t.bg_raised, 0.60),
        Glass::Float | Glass::Menu | Glass::Dialog => (t.bg_raised, 0.97),
    };
    color(base).gamma_multiply(alpha)
}

/// The recipe for real glass, if this surface is made of it in this theme.
pub fn recipe(t: &Theme, g: Glass) -> Option<nsp_glass::Look> {
    if !t.glass || !(t.liquid || matches!(g, Glass::Float | Glass::Menu | Glass::Dialog)) {
        return None;
    }
    struct Mix {
        blur: f32,
        tint: f32,
        rim: (f32, f32),
        clear: f32,
        shine: f32,
        shadow: (f32, f32, f32),
    }
    // Thin and clear where little text stands on it, thick and frosted where more does.
    let m = match g {
        Glass::Bar => Mix {
            blur: 10.0,
            tint: 0.60,
            rim: (11.0, 13.0),
            clear: 0.65,
            shine: 0.85,
            shadow: (0.20, 18.0, 4.0),
        },
        Glass::Side => Mix {
            blur: 26.0,
            tint: 0.60,
            rim: (14.0, 16.0),
            clear: 0.30,
            shine: 0.65,
            shadow: (0.24, 26.0, 8.0),
        },
        Glass::Float => Mix {
            blur: 16.0,
            tint: 0.76,
            rim: (12.0, 14.0),
            clear: 0.45,
            shine: 0.90,
            shadow: (0.42, 34.0, 10.0),
        },
        Glass::Menu => Mix {
            blur: 24.0,
            tint: 0.80,
            rim: (12.0, 14.0),
            clear: 0.35,
            shine: 0.80,
            shadow: (0.46, 40.0, 12.0),
        },
        Glass::Dialog => Mix {
            blur: 38.0,
            tint: 0.84,
            rim: (20.0, 18.0),
            clear: 0.30,
            shine: 1.0,
            shadow: (0.56, 64.0, 22.0),
        },
        Glass::Editor | Glass::Preview | Glass::Card => return None,
    };
    let base = match g {
        Glass::Bar | Glass::Side => t.bg_surface,
        _ => t.bg_raised,
    };
    let part = |c: u8| f32::from(c) / 255.0;
    // The other themes keep their calmer look: the same frost with less of a lens.
    let (tint, lens) = if t.liquid {
        (m.tint, 1.0)
    } else {
        (m.tint + 0.08, 0.55)
    };
    let edge = if t.dark { 1.0 } else { 0.0 };
    Some(nsp_glass::Look {
        blur: m.blur,
        tint: [part(base.0), part(base.1), part(base.2), tint],
        bend: m.rim.0 * lens,
        band: m.rim.1,
        split: 0.14 * lens,
        clear: m.clear * lens,
        saturation: 1.35,
        shine: m.shine * lens * if t.dark { 1.0 } else { 1.3 },
        edge: [edge, edge, edge, if t.dark { 0.13 } else { 0.11 }],
        shadow: m.shadow.0 * if t.dark { 1.0 } else { 0.42 },
        reach: m.shadow.1,
        drop: m.shadow.2,
    })
}

/// A pane of glass as a shape: real if possible, painted if not.
pub fn pane(p: &Painter, rect: Rect, radius: f32, t: &Theme, g: Glass) -> Shape {
    panes(p, &[(rect, radius)], t, g)
}

/// Several panes of the same kind that don't cover each other. Cheaper than one by one.
pub fn panes(p: &Painter, list: &[(Rect, f32)], t: &Theme, g: Glass) -> Shape {
    if let (Some(engine), Some(look)) = (stage(p.ctx()).engine, recipe(t, g)) {
        let lit = t.liquid && matches!(g, Glass::Bar | Glass::Side);
        let pointer = p.ctx().pointer_hover_pos().filter(|_| lit);
        let make = |&(rect, radius): &(Rect, f32)| nsp_glass::Pane {
            rect,
            radius,
            look,
            opacity: p.opacity(),
            pointer: pointer.filter(|q| rect.expand(40.0).contains(*q)),
        };
        return engine.shape(list.iter().map(make).collect());
    }
    let line = Stroke::new(1.0, edge(t));
    let mut out = Vec::new();
    for &(rect, radius) in list {
        let (alpha, blur, y) = match g {
            Glass::Bar | Glass::Side => (0.16, 18, 4),
            Glass::Float | Glass::Menu => (0.45, 32, 10),
            _ => (0.50, 48, 16),
        };
        let shadow = egui::Shadow {
            offset: [0, y],
            blur,
            spread: 0,
            color: Color32::BLACK.gamma_multiply(alpha * if t.dark { 1.0 } else { 0.4 }),
        };
        out.push(shadow.as_shape(rect, radius).into());
        let body = egui::epaint::RectShape::new(rect, radius, fill(t, g), line, StrokeKind::Inside);
        out.push(body.into());
    }
    Shape::Vec(out)
}

/// Lets the text of a page fade away towards the bars that float over its top and bottom, so
/// that it is only a hint below them and never competes with what stands on them.
pub fn scroll_edges(p: &Painter, page: Rect, radius: f32, bars: [f32; 2], t: &Theme) {
    const ROWS: u32 = 14;
    let base = color(t.bg_app);
    for (height, top) in [(bars[0], true), (bars[1], false)] {
        if height <= 0.0 {
            continue;
        }
        let mut mesh = Mesh::default();
        for i in 0..=ROWS {
            let k = i as f32 / ROWS as f32;
            let y = k * height;
            // Follows the round corners of the page.
            let inset = corner(radius, y);
            let alpha = 0.94 * (1.0 - k * k * (3.0 - 2.0 * k));
            let y = if top {
                page.top() + y
            } else {
                page.bottom() - y
            };
            for x in [page.left() + inset, page.right() - inset] {
                mesh.colored_vertex(pos2(x, y), base.gamma_multiply(alpha));
            }
            if i < ROWS {
                let v = i * 2;
                mesh.add_triangle(v, v + 1, v + 2);
                mesh.add_triangle(v + 1, v + 2, v + 3);
            }
        }
        p.add(Shape::mesh(mesh));
    }
}

/// The colour that lifts a hovered or chosen row off its panel.
pub fn lift(t: &Theme, strength: f32) -> Color32 {
    if !t.liquid {
        color(t.bg_active).gamma_multiply(strength)
    } else if t.dark {
        Color32::WHITE.gamma_multiply(0.17 * strength)
    } else {
        color(t.fg_primary).gamma_multiply(0.11 * strength)
    }
}

/// The hairline that catches the light along the edge of a glass pane.
pub fn edge(t: &Theme) -> Color32 {
    if t.glass {
        color(t.fg_primary).gamma_multiply(if t.dark { 0.11 } else { 0.13 })
    } else {
        color(t.border_strong)
    }
}

pub fn card(p: &Painter, rect: Rect, radius: f32, t: &Theme, g: Glass) {
    p.rect(
        rect,
        radius,
        fill(t, g),
        Stroke::new(1.0, edge(t)),
        StrokeKind::Inside,
    );
}

/// The outline of a rounded rectangle, clockwise from the top left corner.
fn outline(rect: Rect, radius: f32) -> Vec<(Pos2, Vec2)> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let steps = ((r / 1.5) as usize).clamp(4, 24);
    let mut out = Vec::with_capacity(4 * (steps + 1));
    for (i, (cx, cy)) in [
        (rect.left() + r, rect.top() + r),
        (rect.right() - r, rect.top() + r),
        (rect.right() - r, rect.bottom() - r),
        (rect.left() + r, rect.bottom() - r),
    ]
    .into_iter()
    .enumerate()
    {
        for s in 0..=steps {
            let quarter = std::f32::consts::FRAC_PI_2;
            let a = std::f32::consts::PI + quarter * (i as f32 + s as f32 / steps as f32);
            let n = vec2(a.cos(), a.sin());
            out.push((pos2(cx, cy) + n * r, n));
        }
    }
    out
}

/// The outline of a convex shape given clockwise, with its corners rounded.
pub fn rounded_polygon(points: &[Pos2], radius: f32) -> Vec<(Pos2, Vec2)> {
    let n = points.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (before, at, after) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
        let (a, b) = ((at - before).normalized(), (after - at).normalized());
        // Outward normals of the two sides that meet here.
        let (from, to) = (vec2(a.y, -a.x), vec2(b.y, -b.x));
        let half = from.dot(to).clamp(-1.0, 1.0).acos() / 2.0;
        let center = at - (from + to).normalized() * (radius / half.cos().max(0.1));
        for s in 0..=8 {
            let k = s as f32 / 8.0;
            let m = (from * (1.0 - k) + to * k).normalized();
            out.push((center + m * radius, m));
        }
    }
    out
}

/// A smooth edged rounded rectangle blending between two colours along `dir`.
pub fn gradient(p: &Painter, rect: Rect, radius: f32, colors: [Color32; 2], dir: Vec2) {
    gradient_shape(p, &outline(rect, radius), colors, dir);
}

/// The same for any convex outline.
pub fn gradient_shape(p: &Painter, ring: &[(Pos2, Vec2)], colors: [Color32; 2], dir: Vec2) {
    let rect = Rect::from_points(&ring.iter().map(|r| r.0).collect::<Vec<_>>());
    let dir = dir.normalized();
    let reach = (rect.width() * dir.x.abs() + rect.height() * dir.y.abs()) / 2.0;
    let at = |q: Pos2| {
        let d = (q - rect.center()).dot(dir) / reach.max(0.1);
        lerp(colors[0], colors[1], (d + 1.0) / 2.0)
    };
    let soft = 0.5 / p.pixels_per_point();
    let n = ring.len() as u32;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), at(rect.center()));
    for (q, normal) in ring {
        mesh.colored_vertex(*q - *normal * soft, at(*q));
        mesh.colored_vertex(*q + *normal * soft, Color32::TRANSPARENT);
    }
    for i in 0..n {
        let (a, b) = (1 + 2 * i, 1 + 2 * ((i + 1) % n));
        mesh.add_triangle(0, a, b);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(a + 1, b, b + 1);
    }
    p.add(Shape::mesh(mesh));
}

pub fn accent_colors(t: &Theme) -> [Color32; 2] {
    t.gradient.map(color)
}

/// The theme's own gradient, for buttons and markers.
pub fn accent(p: &Painter, rect: Rect, radius: f32, t: &Theme, lift: f32) {
    let c = t
        .gradient
        .map(|c| mix(c, Rgb(255, 255, 255), lift.clamp(0.0, 1.0)));
    gradient(p, rect, radius, c, vec2(1.0, 0.45));
}

/// A glow under an important control. The liquid themes have none: depth comes from the glass
/// there, and a coloured glow would show through it.
pub fn halo(p: &Painter, rect: Rect, radius: f32, t: &Theme, strength: f32) {
    if !t.glass || t.liquid {
        return;
    }
    let shadow = egui::Shadow {
        offset: [0, 4],
        blur: 18,
        spread: 0,
        color: mix(t.gradient[0], t.gradient[1], 0.5).gamma_multiply(strength),
    };
    p.add(shadow.as_shape(rect, radius));
}

/// Text or an icon in the theme's gradient.
pub fn gradient_text(p: &Painter, at: Pos2, anchor: Align2, job: LayoutJob, t: &Theme) {
    let galley = p.layout_job(job);
    let rect = anchor.anchor_size(at, galley.size());
    let [a, b] = accent_colors(t);
    let mut galley = galley;
    let size = galley.size();
    let g = Arc::make_mut(&mut galley);
    for row in &mut g.rows {
        let offset = row.pos;
        for v in &mut Arc::make_mut(&mut row.row).visuals.mesh.vertices {
            let q = offset + v.pos.to_vec2();
            v.color = lerp(a, b, (q.x / size.x.max(1.0) + q.y / size.y.max(1.0)) / 2.0);
        }
    }
    p.galley(rect.min, galley, Color32::WHITE);
}

/// An icon on its own, for [`gradient_text`].
pub fn icon_job(c: char, size: f32) -> LayoutJob {
    LayoutJob::simple_singleline(c.to_string(), style::icon_font(size), Color32::WHITE)
}

/// Paints an icon. A space leaves its place empty.
pub fn icon(p: &Painter, at: Pos2, c: char, size: f32, col: Color32) {
    if c == ' ' {
        return;
    }
    p.text(at, Align2::CENTER_CENTER, c, style::icon_font(size), col);
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsp_core::theme::THEMES;

    fn over(top: Rgb, alpha: f32, below: Rgb) -> Rgb {
        let m = |a: u8, b: u8| (f32::from(a) * alpha + f32::from(b) * (1.0 - alpha)).round() as u8;
        Rgb(m(top.0, below.0), m(top.1, below.1), m(top.2, below.2))
    }

    const BLACK: Rgb = Rgb(0, 0, 0);
    const WHITE: Rgb = Rgb(255, 255, 255);

    /// The desktop can be anything. The brightest and the darkest one are the worst cases.
    #[test]
    fn text_is_readable_over_any_desktop() {
        for t in THEMES.iter().filter(|t| t.liquid) {
            for desktop in [BLACK, WHITE] {
                let room = over(t.bg_app, veil(t), desktop);
                let page = |g| {
                    let f = fill(t, g);
                    over(t.bg_app, f32::from(f.a()) / 255.0, room)
                };
                for g in [Glass::Editor, Glass::Preview] {
                    let s = &t.syntax;
                    for c in [
                        t.fg_primary,
                        t.fg_secondary,
                        t.fg_muted,
                        s.comment,
                        s.string,
                    ] {
                        let k = c.contrast(page(g));
                        assert!(k >= 4.5, "{} {g:?} over {desktop:?}: {k:.2}", t.name);
                    }
                }
                for g in [Glass::Bar, Glass::Side] {
                    let l = recipe(t, g).unwrap();
                    let base = over(t.bg_surface, l.tint[3], room);
                    let most = [
                        (t.fg_primary, 4.5),
                        (t.fg_secondary, 4.5),
                        (t.fg_muted, 3.0),
                    ];
                    for (c, floor) in most {
                        let k = c.contrast(base);
                        assert!(k >= floor, "{} {g:?} over {desktop:?}: {k:.2}", t.name);
                    }
                }
            }
        }
    }

    /// Menus and dialogs can open over a white picture or a black one.
    #[test]
    fn text_is_readable_over_any_picture() {
        for t in THEMES {
            for g in [Glass::Float, Glass::Menu, Glass::Dialog] {
                let Some(l) = recipe(t, g) else { continue };
                for picture in [BLACK, WHITE] {
                    let base = over(t.bg_raised, l.tint[3], picture);
                    for (c, floor) in [
                        (t.fg_primary, 4.5),
                        (t.fg_secondary, 4.5),
                        (t.fg_muted, 2.5),
                    ] {
                        let k = c.contrast(base);
                        assert!(k >= floor, "{} {g:?} over {picture:?}: {k:.2}", t.name);
                    }
                }
            }
        }
    }
}
