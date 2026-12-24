//! Gradients, glass and the glowing backdrop.
//!
//! Glass comes in two kinds. What floats over text (menus, dialogs, and in the liquid themes
//! the bars as well) is real: [`nsp_glass`] blurs and bends what is behind it. A panel that
//! only covers the backdrop is painted as a tint: the backdrop is a smooth gradient, and
//! blurring a smooth gradient changes nothing. Without a graphics card everything is painted.

use crate::style::{self, color, mix};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind,
    Vec2, pos2, text::LayoutJob, vec2,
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
    /// Someone asked for less transparency.
    pub solid: bool,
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
    p.add(light(
        t,
        Part {
            alpha,
            ..Part::of(rect, rect)
        },
    ));
}

/// Paints the light and the sheets in it around a page that covers the rest.
pub fn scene(p: &Painter, window: Rect, page: Rect, radius: f32, t: &Theme) {
    let light = light(t, Part::of(window, window));
    // What the round corners of the page leave free is still painted.
    let hole = page.shrink(radius).intersect(window);
    for r in [
        window.with_max_y(hole.top()),
        window.with_min_y(hole.bottom()),
        hole.with_min_x(window.left()).with_max_x(hole.left()),
        hole.with_min_x(hole.right()).with_max_x(window.right()),
    ] {
        if r.is_positive() {
            let p = p.with_clip_rect(r.intersect(p.clip_rect()));
            p.add(light.clone());
            sheets(&p, window, t);
        }
    }
}

/// The same with round corners, for a small picture of a theme.
pub fn backdrop_rounded(p: &Painter, rect: Rect, radius: f32, t: &Theme) {
    p.add(light(
        t,
        Part {
            corners: CornerRadius::same(radius as u8),
            soft: t.liquid.then_some(0.03),
            ..Part::of(rect, rect)
        },
    ));
}

/// A large sheet of paper that lies behind the glass of the liquid themes. Glass over a
/// smooth gradient looks flat: it needs a few big shapes with clear edges to melt.
struct Sheet {
    /// The middle and half of the size, as parts of the window.
    at: Vec2,
    half: Vec2,
    /// How far it is turned, in radians.
    turn: f32,
    strength: f32,
}

/// One for each of the theme's lights, from back to front.
const SHEETS: [Sheet; 4] = [
    Sheet {
        at: vec2(0.80, 0.24),
        half: vec2(0.27, 0.46),
        turn: 0.13,
        strength: 0.80,
    },
    Sheet {
        at: vec2(0.24, 0.22),
        half: vec2(0.25, 0.42),
        turn: -0.16,
        strength: 0.85,
    },
    Sheet {
        at: vec2(0.95, 0.90),
        half: vec2(0.24, 0.30),
        turn: -0.24,
        strength: 0.80,
    },
    Sheet {
        at: vec2(0.08, 0.96),
        half: vec2(0.22, 0.30),
        turn: 0.20,
        strength: 0.85,
    },
];

const WALL: f32 = 0.35;

/// The light each sheet takes its colour from.
const LIT_BY: [usize; 4] = [1, 0, 2, 3];

impl Sheet {
    /// How much of a point it covers, with an edge as soft as `soft` parts of the height.
    fn covers(&self, q: Vec2, aspect: f32, soft: f32) -> f32 {
        let d = vec2(q.x - self.at.x, (q.y - self.at.y) * aspect);
        let (s, c) = self.turn.sin_cos();
        let d = vec2(d.x * c + d.y * s, d.y * c - d.x * s);
        let out = vec2(d.x.abs() - self.half.x, d.y.abs() - self.half.y * aspect);
        let away = out.max(Vec2::ZERO).length() + out.x.max(out.y).min(0.0);
        let k = (0.5 - away / (2.0 * soft * aspect).max(1e-4)).clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k) * self.strength
    }
}

/// Paints the sheets with sharp edges, lit from above.
fn sheets(p: &Painter, window: Rect, t: &Theme) {
    for (s, g) in SHEETS.iter().zip(LIT_BY) {
        let (sin, cos) = s.turn.sin_cos();
        let (w, h) = (s.half.x * window.width(), s.half.y * window.height());
        let middle = window.min + s.at * window.size();
        let ring = [(-w, -h), (w, -h), (w, h), (-w, h)]
            .map(|(x, y)| middle + vec2(x * cos - y * sin, x * sin + y * cos));
        let ring = rounded_polygon(&ring, 14.0);
        let body = color(t.glows[g].color);
        let light = lerp(body, Color32::WHITE, if t.dark { 0.10 } else { 0.35 });
        let c = [light, body].map(|c| c.gamma_multiply(s.strength));
        gradient_shape(p, &ring, c, vec2(0.0, 1.0));
    }
}

/// The same scene out of focus with paper on top, for a page that text stands on. It lies
/// still, so it can be worked out from the shapes instead of blurring a picture of them. The
/// paper is mixed in at once, which saves a layer of this size.
pub fn page(
    p: &Painter,
    area: Rect,
    window: Rect,
    corners: CornerRadius,
    paper: Color32,
    t: &Theme,
) {
    p.add(light(
        t,
        Part {
            corners,
            soft: Some(0.14),
            paper,
            ..Part::of(area, window)
        },
    ));
}

/// How far a [`page`] stops before its edge. Its corners end in steps of whole pixels, so a
/// smooth line fills the rest.
pub const PAGE_EDGE: f32 = 0.75;

pub fn page_edge(p: &Painter, area: Rect, radius: f32, t: &Theme) {
    let line = Stroke::new(PAGE_EDGE * 2.0, color(t.bg_app));
    p.rect_stroke(area, radius, line, StrokeKind::Inside);
}

/// A part of the light in a window.
struct Part {
    rect: Rect,
    window: Rect,
    corners: CornerRadius,
    alpha: f32,
    /// How soft the edges of the sheets in it are. There are none without it.
    soft: Option<f32>,
    /// What lies on top.
    paper: Color32,
}

impl Part {
    fn of(rect: Rect, window: Rect) -> Self {
        Self {
            rect,
            window,
            corners: CornerRadius::ZERO,
            alpha: 1.0,
            soft: None,
            paper: Color32::TRANSPARENT,
        }
    }
}

fn blend(c: &mut [f32; 3], with: Rgb, k: f32) {
    for (c, w) in c.iter_mut().zip([with.0, with.1, with.2]) {
        *c += (f32::from(w) - *c) * k;
    }
}

/// How far a round corner cuts into a row that is `y` away from the edge.
fn corner(radius: f32, y: f32) -> f32 {
    let up = (radius - y).max(0.0);
    radius - (radius * radius - up * up).max(0.0).sqrt()
}

fn light(t: &Theme, part: Part) -> Shape {
    let Part { rect, window, .. } = part;
    if !t.glass {
        return Shape::rect_filled(rect, part.corners, color(t.bg_app));
    }
    let [nw, ne, sw, se] = [
        part.corners.nw,
        part.corners.ne,
        part.corners.sw,
        part.corners.se,
    ]
    .map(f32::from);
    let radius = nw.max(ne).max(sw).max(se);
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
    let aspect = window.height() / window.width().max(1.0);
    for row in &rows {
        let up = rect.height() - row;
        let left = rect.left() + corner(nw, *row).max(corner(sw, up));
        let right = rect.right() - corner(ne, *row).max(corner(se, up));
        for x in 0..=X {
            let at = pos2(
                egui::lerp(left..=right, x as f32 / X as f32),
                rect.top() + row,
            );
            let u = (at.x - window.left()) / window.width().max(1.0);
            let v = (at.y - window.top()) / window.height().max(1.0);
            let mut c = [t.bg_app.0, t.bg_app.1, t.bg_app.2].map(f32::from);
            if t.liquid && part.alpha >= 1.0 {
                // The wall the sheets lie against.
                blend(&mut c, t.glows[1].color, WALL);
            }
            for g in &t.glows {
                let d = vec2(u - g.x, (v - g.y) * aspect).length() / g.radius.max(0.01);
                let k = (1.0 - d).clamp(0.0, 1.0);
                // Eases in and out, so no edge of the light can be seen.
                blend(&mut c, g.color, k * k * (3.0 - 2.0 * k) * g.strength);
            }
            if let Some(soft) = part.soft {
                for (s, g) in SHEETS.iter().zip(LIT_BY) {
                    blend(&mut c, t.glows[g].color, s.covers(vec2(u, v), aspect, soft));
                }
            }
            let through = 1.0 - f32::from(part.paper.a()) / 255.0;
            let paper = [part.paper.r(), part.paper.g(), part.paper.b()];
            for (c, over) in c.iter_mut().zip(paper) {
                *c = *c * through + f32::from(over);
            }
            let c = c.map(|c| c.round() as u8);
            mesh.colored_vertex(
                at,
                Color32::from_rgb(c[0], c[1], c[2]).gamma_multiply(part.alpha),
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
    Shape::mesh(mesh)
}

/// The kinds of surface. Each lets through as much as its text can bear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glass {
    /// The bars around the page.
    Bar,
    /// A bar that floats over the page. Each layer is brighter than the one below it.
    Strip,
    /// The side panel.
    Side,
    /// The dark capsule of the liquid themes that leads to the panels.
    Rail,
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
            Glass::Bar | Glass::Strip | Glass::Side | Glass::Rail => t.bg_surface,
            Glass::Editor | Glass::Preview => t.bg_app,
            Glass::Card | Glass::Float | Glass::Menu | Glass::Dialog => t.bg_raised,
        });
    }
    if t.liquid && g == Glass::Card {
        return Color32::from_white_alpha(if t.dark { 20 } else { 153 });
    }
    if g == Glass::Rail {
        return rail(t).body.gamma_multiply(0.94);
    }
    let (base, alpha) = match g {
        Glass::Bar if t.liquid => (t.bg_surface, 0.62),
        Glass::Strip if t.liquid && !t.dark => (t.bg_raised, 0.70),
        Glass::Strip if t.liquid => (t.bg_surface, 0.62),
        Glass::Side if t.liquid => (t.bg_surface, 0.62),
        Glass::Editor if t.liquid => (t.bg_app, 0.86),
        Glass::Preview if t.liquid => (t.bg_app, 0.83),
        Glass::Bar | Glass::Strip => (t.bg_app, 0.45),
        Glass::Side => (t.bg_surface, 0.42),
        Glass::Editor => (t.bg_app, 0.72),
        Glass::Preview => (t.bg_app, 0.30),
        Glass::Card => (t.bg_raised, 0.60),
        Glass::Float | Glass::Menu | Glass::Dialog | Glass::Rail => (t.bg_raised, 0.99),
    };
    color(base).gamma_multiply(alpha)
}

/// What a pane is painted with where there is no real glass. A thin tint only works with the
/// blur below it: without one, text would show behind the text on a bar.
fn painted(t: &Theme, g: Glass, solid: bool) -> Color32 {
    let tint = fill(t, g);
    if solid || g == Glass::Strip {
        tint.to_opaque()
    } else {
        tint
    }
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
        Glass::Bar | Glass::Strip => Mix {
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
        Glass::Rail => Mix {
            blur: 18.0,
            tint: 0.80,
            rim: (12.0, 14.0),
            clear: 0.35,
            shine: 0.80,
            shadow: (0.34, 22.0, 8.0),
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
        Glass::Strip if !t.dark => color(t.bg_raised),
        Glass::Bar | Glass::Strip | Glass::Side => color(t.bg_surface),
        Glass::Rail => rail(t).body,
        _ => color(t.bg_raised),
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
        tint: [part(base.r()), part(base.g()), part(base.b()), tint],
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
    panes(p, &[(rect, radius, g)], t)
}

/// Several panes that don't cover each other. Cheaper than one by one.
pub fn panes(p: &Painter, list: &[(Rect, f32, Glass)], t: &Theme) -> Shape {
    let real = list.iter().all(|x| recipe(t, x.2).is_some());
    let Stage { engine, solid, .. } = stage(p.ctx());
    if let Some(engine) = engine.filter(|_| real) {
        let make = |&(rect, radius, g): &(Rect, f32, Glass)| {
            let lit = t.liquid && matches!(g, Glass::Bar | Glass::Strip | Glass::Side);
            let pointer = p.ctx().pointer_hover_pos().filter(|_| lit);
            Some(nsp_glass::Pane {
                rect,
                radius,
                look: recipe(t, g)?,
                opacity: p.opacity(),
                pointer: pointer.filter(|q| rect.expand(40.0).contains(*q)),
            })
        };
        return engine.shape(list.iter().filter_map(make).collect());
    }
    let line = Stroke::new(1.0, edge(t));
    let mut out = Vec::new();
    for &(rect, radius, g) in list {
        let (alpha, blur, y) = match g {
            Glass::Bar | Glass::Strip | Glass::Side | Glass::Rail => (0.16, 18, 4),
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
        let body = painted(t, g, solid);
        out.push(Shape::Rect(egui::epaint::RectShape::new(
            rect,
            radius,
            body,
            line,
            StrokeKind::Inside,
        )));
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

/// The lit edge of a clear pane: bright along the top, where the light comes from, and a
/// third as strong on the other sides. An even line all round would turn the pane into a box.
pub fn rim(p: &Painter, rect: Rect, radius: f32, t: &Theme, strength: f32) {
    let (top, side) = if t.dark {
        (
            Color32::WHITE.gamma_multiply(0.34),
            Color32::WHITE.gamma_multiply(0.10),
        )
    } else {
        // White cannot be seen on a bright pane, so the sides are drawn in ink.
        (Color32::WHITE, color(t.fg_primary).gamma_multiply(0.11))
    };
    let soft = 0.5 / p.pixels_per_point();
    let reach = (rect.height() * 0.3).clamp(4.0, 18.0);
    let ring = outline(rect, radius);
    let n = ring.len() as u32;
    let mut mesh = Mesh::default();
    for (q, normal) in &ring {
        let c = lerp(top, side, (q.y - rect.top()) / reach).gamma_multiply(strength);
        for (depth, c) in [
            (-soft, Color32::TRANSPARENT),
            (soft, c),
            (1.0 - soft, c),
            (1.0 + soft, Color32::TRANSPARENT),
        ] {
            mesh.colored_vertex(*q - *normal * depth, c);
        }
    }
    for i in 0..n {
        for k in 0..3 {
            let (a, b) = (4 * i + k, 4 * ((i + 1) % n) + k);
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(a + 1, b, b + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// A clear control: a glass button, a field, the frame of a switch. `hot` lights it up.
pub fn control(p: &Painter, rect: Rect, radius: f32, t: &Theme, hot: f32) {
    if t.liquid {
        let white = if t.dark {
            0.10 + 0.09 * hot
        } else {
            0.62 + 0.34 * hot
        };
        p.rect_filled(rect, radius, Color32::WHITE.gamma_multiply(white));
        rim(p, rect, radius, t, 1.0);
    } else {
        card(p, rect, radius, t, Glass::Card);
        p.rect_filled(rect, radius, lift(t, 0.7 * hot));
    }
}

/// The one strong button of a view, or what is chosen. The liquid themes make it of solid ink,
/// so the accent stays free for where you are; the others use their gradient.
pub fn solid(p: &Painter, rect: Rect, radius: f32, t: &Theme, hot: f32) {
    if t.liquid {
        let shade = if t.dark { 0.10 } else { 0.16 };
        p.rect_filled(rect, radius, mix(t.fg_primary, t.accent, shade * hot));
    } else {
        accent(p, rect, radius, t, hot * 0.10);
    }
}

/// Text on [`solid`].
pub fn on_solid(t: &Theme) -> Color32 {
    color(if t.liquid { t.bg_app } else { t.gradient_fg })
}

/// The shadow below something solid that floats: soft, narrow and in the ink of the theme.
pub fn float_shadow(p: &Painter, rect: Rect, radius: f32, t: &Theme, strength: f32) {
    let ink = if t.dark {
        Color32::BLACK
    } else {
        color(t.fg_primary)
    };
    let shadow = egui::Shadow {
        offset: [0, 5],
        blur: 14,
        spread: 0,
        color: ink.gamma_multiply(strength),
    };
    let from = rect.shrink2(vec2((radius * 0.4).min(8.0), 3.0));
    p.add(shadow.as_shape(from, radius));
}

/// The colours of the dark capsule. It is dark by day too, so the way around the window is
/// always the first thing one finds.
pub struct Rail {
    pub top: Color32,
    pub body: Color32,
    pub icon: Color32,
    /// Dark enough for an icon on the orb and for the ground of a name tag.
    pub deep: Color32,
}

pub fn rail(t: &Theme) -> Rail {
    let black = Rgb(0, 0, 0);
    // A trace of the accent keeps it in the hue of the theme.
    let warm = |c: Color32| lerp(c, color(t.gradient[1]), 0.12);
    if t.dark {
        Rail {
            top: warm(mix(t.bg_app, t.fg_primary, 0.20)),
            body: warm(mix(t.bg_app, black, 0.25)),
            icon: color(t.fg_secondary),
            deep: mix(t.bg_app, black, 0.35),
        }
    } else {
        Rail {
            top: warm(mix(t.fg_primary, t.bg_surface, 0.26)),
            body: warm(mix(t.fg_primary, t.bg_surface, 0.10)),
            icon: color(t.bg_app),
            deep: color(t.fg_primary),
        }
    }
}

/// The light, middle and dark of the orb.
fn orb_colors(t: &Theme) -> [Color32; 3] {
    let (white, black) = (Rgb(255, 255, 255), Rgb(0, 0, 0));
    [
        mix(t.gradient[0], white, 0.76),
        mix(t.gradient[0], white, 0.24),
        mix(t.gradient[1], black, 0.14),
    ]
}

/// A small glowing ball, lit from above. It marks where you are, and is the only thing in the
/// window that glows.
pub fn orb(p: &Painter, rect: Rect, t: &Theme, strength: f32) {
    const RINGS: u32 = 9;
    const AROUND: u32 = 40;
    let [hi, mid, lo] = orb_colors(t);
    let glow = egui::Shadow {
        offset: [0, 0],
        blur: 16,
        spread: 1,
        color: mid.gamma_multiply(if t.dark { 0.55 } else { 0.62 } * strength),
    };
    p.add(glow.as_shape(rect, rect.width().min(rect.height()) / 2.0));
    let (middle, half) = (rect.center(), rect.size() / 2.0);
    let soft = 0.5 / p.pixels_per_point();
    // Where the light falls, as seen from the middle.
    let lamp = vec2(0.0, -0.68);
    let shade = |q: Vec2| {
        let d = (q - lamp).length() / 1.96;
        let c = if d < 0.54 {
            lerp(hi, mid, d / 0.54)
        } else {
            lerp(mid, lo, (d - 0.54) / 0.46)
        };
        // A bright line along the top and a dark one along the bottom make it round.
        let edge = ((q.length() - 0.78) / 0.22).clamp(0.0, 1.0);
        let up = -q.y / q.length().max(0.01);
        let c = lerp(c, Color32::WHITE, 0.55 * edge * up.max(0.0).powi(2));
        lerp(c, lo, 0.75 * edge * (-up).max(0.0)).gamma_multiply(strength)
    };
    let mut mesh = Mesh::default();
    mesh.colored_vertex(middle, shade(Vec2::ZERO));
    for ring in 1..=RINGS + 1 {
        for i in 0..AROUND {
            let a = std::f32::consts::TAU * i as f32 / AROUND as f32;
            let n = vec2(a.cos(), a.sin());
            let (k, c) = if ring > RINGS {
                (1.0, Color32::TRANSPARENT)
            } else {
                let k = ring as f32 / RINGS as f32;
                (k, shade(n * k))
            };
            let out = if ring > RINGS {
                soft
            } else if ring == RINGS {
                -soft
            } else {
                0.0
            };
            mesh.colored_vertex(middle + n * k * half + n * out, c);
        }
    }
    for i in 0..AROUND {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % AROUND);
        for ring in 0..RINGS {
            let (a, b) = (1 + ring * AROUND + i, 1 + ring * AROUND + (i + 1) % AROUND);
            mesh.add_triangle(a, b, a + AROUND);
            mesh.add_triangle(b, a + AROUND, b + AROUND);
        }
    }
    p.add(Shape::mesh(mesh));
}

pub fn card(p: &Painter, rect: Rect, radius: f32, t: &Theme, g: Glass) {
    if t.liquid {
        p.rect_filled(rect, radius, fill(t, g));
        rim(p, rect, radius, t, 0.8);
        return;
    }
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

/// The gradient for thin things such as an icon or a line of text. On dark glass the deep end
/// of the theme's own one would be lost.
pub fn thin_colors(t: &Theme) -> [Color32; 2] {
    if t.liquid && t.dark {
        [color(t.accent), mix(t.gradient[0], t.accent, 0.55)]
    } else {
        accent_colors(t)
    }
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
    let [a, b] = thin_colors(t);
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

    /// What real glass looks like over one colour.
    fn tinted(t: &Theme, g: Glass, below: Rgb) -> Rgb {
        let [r, g, b, a] = recipe(t, g).unwrap().tint;
        let byte = |c: f32| (c * 255.0).round() as u8;
        over(Rgb(byte(r), byte(g), byte(b)), a, below)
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
                for g in [Glass::Bar, Glass::Strip, Glass::Side] {
                    let base = tinted(t, g, room);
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

    /// Without blur, whatever scrolls below a bar must not show between its words.
    #[test]
    fn painted_bars_hide_the_text_below_them() {
        for t in THEMES.iter().filter(|t| t.liquid) {
            assert_eq!(painted(t, Glass::Strip, false).a(), 255, "{}", t.name);
            for g in [Glass::Bar, Glass::Strip, Glass::Side, Glass::Rail] {
                let solid = painted(t, g, true);
                assert_eq!(solid.a(), 255, "{} {g:?}", t.name);
                let below = Rgb(solid.r(), solid.g(), solid.b());
                let fg = if g == Glass::Rail {
                    continue;
                } else {
                    t.fg_muted
                };
                assert!(fg.contrast(below) >= 3.0, "{} {g:?}", t.name);
            }
        }
    }

    /// The painted scene has darker sheets by day and brighter ones by night than its text
    /// could stand on alone.
    #[test]
    fn text_is_readable_over_the_scene() {
        for t in THEMES.iter().filter(|t| t.liquid) {
            let wall = over(t.glows[1].color, WALL, t.bg_app);
            for (s, g) in SHEETS.iter().zip(LIT_BY) {
                let g = &t.glows[g];
                let bright = over(g.color, g.strength, wall);
                for room in [wall, bright, over(g.color, s.strength, bright)] {
                    for g in [Glass::Editor, Glass::Preview] {
                        let page = over(t.bg_app, f32::from(fill(t, g).a()) / 255.0, room);
                        let y = &t.syntax;
                        for c in [
                            t.fg_primary,
                            t.fg_secondary,
                            t.fg_muted,
                            y.comment,
                            y.string,
                            y.keyword,
                            y.function,
                        ] {
                            let k = c.contrast(page);
                            assert!(k >= 4.5, "{} {g:?} over {room:?}: {k:.2}", t.name);
                        }
                    }
                    for g in [Glass::Bar, Glass::Strip, Glass::Side] {
                        let base = tinted(t, g, room);
                        for (c, floor) in [(t.fg_primary, 4.5), (t.fg_secondary, 4.5)] {
                            let k = c.contrast(base);
                            assert!(k >= floor, "{} {g:?} over {room:?}: {k:.2}", t.name);
                        }
                        let k = t.fg_muted.contrast(base);
                        assert!(k >= 3.0, "{} {g:?} muted over {room:?}: {k:.2}", t.name);
                    }
                }
            }
        }
    }

    /// The rail is dark in every theme and may lie on anything.
    #[test]
    fn the_rail_and_the_orb_show_their_icons() {
        let rgb = |c: Color32| Rgb(c.r(), c.g(), c.b());
        for t in THEMES.iter().filter(|t| t.liquid) {
            let r = rail(t);
            let tint = recipe(t, Glass::Rail).unwrap().tint[3];
            for below in [BLACK, WHITE] {
                let room = over(t.bg_app, veil(t), below);
                let k = rgb(r.icon).contrast(over(rgb(r.body), tint, room));
                assert!(k >= 4.5, "{} over {below:?}: {k:.2}", t.name);
            }
            let k = rgb(r.deep).contrast(rgb(orb_colors(t)[1]));
            assert!(k >= 3.0, "{} orb: {k:.2}", t.name);
            for c in thin_colors(t) {
                for g in [Glass::Side, Glass::Dialog] {
                    let base = tinted(t, g, over(t.glows[1].color, WALL, t.bg_app));
                    let k = rgb(c).contrast(base);
                    assert!(k >= 3.0, "{} icon on {g:?}: {k:.2}", t.name);
                }
            }
            let k = rgb(on_solid(t)).contrast(t.fg_primary);
            assert!(k >= 7.0, "{} solid: {k:.2}", t.name);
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
