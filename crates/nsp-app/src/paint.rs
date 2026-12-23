//! Gradients, glass and the glowing backdrop.
//!
//! The toolkit cannot blur what is behind a panel. It does not have to: the backdrop is a
//! smooth gradient, and a blurred smooth gradient looks the same as a plain one. A tinted
//! translucent panel over it is indistinguishable from frosted glass, and costs nothing.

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

/// Paints the light behind the whole window.
pub fn backdrop(p: &Painter, rect: Rect, t: &Theme) {
    if !t.glass || crate::probe("nobackdrop") {
        p.rect_filled(rect, 0.0, color(t.bg_app));
        return;
    }
    const X: u32 = 40;
    const Y: u32 = 26;
    let mut mesh = Mesh::default();
    mesh.reserve_vertices(((X + 1) * (Y + 1)) as usize);
    let aspect = rect.height() / rect.width().max(1.0);
    for y in 0..=Y {
        for x in 0..=X {
            let (u, v) = (x as f32 / X as f32, y as f32 / Y as f32);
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
            let at = pos2(egui::lerp(rect.x_range(), u), egui::lerp(rect.y_range(), v));
            let c = c.map(|c| c.round() as u8);
            mesh.colored_vertex(at, Color32::from_rgb(c[0], c[1], c[2]));
        }
    }
    for y in 0..Y {
        for x in 0..X {
            let i = y * (X + 1) + x;
            mesh.add_triangle(i, i + 1, i + X + 1);
            mesh.add_triangle(i + 1, i + X + 1, i + X + 2);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// How much of the backdrop a panel lets through.
#[derive(Clone, Copy, PartialEq)]
pub enum Glass {
    /// Title bar, rail and status bar.
    Bar,
    /// The side panel.
    Side,
    /// The source editor, darkest so that code stays easy to read.
    Editor,
    Preview,
    /// Cards and chips on top of a panel.
    Card,
    /// Menus and dialogs, which cover text and so must be nearly solid.
    Popup,
}

pub fn fill(t: &Theme, g: Glass) -> Color32 {
    let (base, alpha) = match g {
        Glass::Bar => (t.bg_app, 0.45),
        Glass::Side => (t.bg_surface, 0.42),
        Glass::Editor => (t.bg_app, 0.72),
        Glass::Preview => (t.bg_app, 0.30),
        Glass::Card => (t.bg_raised, 0.60),
        Glass::Popup => (t.bg_raised, 0.97),
    };
    if t.glass {
        color(base).gamma_multiply(alpha)
    } else {
        color(match g {
            Glass::Bar | Glass::Side => t.bg_surface,
            Glass::Editor | Glass::Preview => t.bg_app,
            Glass::Card | Glass::Popup => t.bg_raised,
        })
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

/// A glow under an important control.
pub fn halo(p: &Painter, rect: Rect, radius: f32, t: &Theme, strength: f32) {
    if !t.glass {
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
