//! Gradients, glass and the glowing backdrop.
//!
//! Glass comes in two kinds. What floats over text (menus, dialogs, and in the liquid themes
//! the bars as well) is real: [`nsp_glass`] blurs and bends what is behind it. A panel that
//! only covers the backdrop is painted as a tint: the backdrop is a smooth gradient, and
//! blurring a smooth gradient changes nothing. Without a graphics card everything is painted.
//!
//! Everything round has the corners of [`nsp_glass::Corner`], which bend gradually. The toolkit
//! would draw quarters of a circle, so shapes of a visible size are drawn by [`round`] and
//! [`ring`] here.

use crate::motion;
use crate::style::{self, color, mix};
use eframe::egui::{
    self, Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, text::LayoutJob,
    vec2,
};
use nsp_core::theme::{Rgb, Theme};
use nsp_glass::Corner;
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
    /// The dark icons are worn.
    pub night: bool,
}

pub fn stage(ctx: &egui::Context) -> Stage {
    ctx.data(|d| d.get_temp(egui::Id::NULL)).unwrap_or_default()
}

pub fn set_stage(ctx: &egui::Context, stage: Stage) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL, stage));
}

/// Where the light in the window comes from.
#[derive(Clone, Copy)]
struct Lamp {
    at: Pos2,
    /// When it began to go round the window once.
    turned: f64,
}

fn lamp_id() -> egui::Id {
    egui::Id::unique("lamp")
}

/// Sends the lamp round the window once, at the start and when the theme changes.
pub fn turn_lamp(ctx: &egui::Context) {
    let turned = ctx.input(|i| i.time);
    let at = lamp(ctx);
    ctx.data_mut(|d| d.insert_temp(lamp_id(), Lamp { at, turned }));
}

/// Moves the lamp. It glides after the pointer, and goes home to the upper left when there is
/// none. The rims of all panes are lit by it, so their light runs round with it.
pub fn move_lamp(ctx: &egui::Context, window: Rect) {
    let home = window.min + vec2(0.14, -0.12) * window.size();
    let was: Lamp = ctx.data(|d| d.get_temp(lamp_id())).unwrap_or(Lamp {
        at: home,
        turned: f64::MIN,
    });
    let since = (ctx.input(|i| i.time) - was.turned) as f32;
    let calm = motion::calm(ctx);
    let goal = ctx.pointer_hover_pos().filter(|_| !calm).unwrap_or(home);
    let part =
        |name: &str, v: f32| motion::spring(ctx, lamp_id().with(name), v, motion::LAMP, true).0;
    let mut at = pos2(part("x", goal.x), part("y", goal.y));
    if since < motion::TURN && !calm {
        let k = (since / motion::TURN).clamp(0.0, 1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let from = at - window.center();
        // On a circle outside the window, so that it passes every edge.
        let out = from.normalized() * window.size().length() * 0.6;
        let wide = 1.0 - (2.0 * k - 1.0).powi(4);
        let turn = egui::emath::Rot2::from_angle(k * std::f32::consts::TAU);
        at = window.center() + turn * (from + (out - from) * wide);
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(lamp_id(), Lamp { at, ..was }));
}

pub fn lamp(ctx: &egui::Context) -> Pos2 {
    ctx.data(|d| d.get_temp::<Lamp>(lamp_id()))
        .map_or(Pos2::ZERO, |l| l.at)
}

/// The colours of the light along a rim: at its strongest, and further away. By day the glass
/// is brighter than any light, so there it is the hue that shows.
fn rim_colors(t: &Theme) -> [Color32; 2] {
    let hot = if t.dark {
        mix(t.rim, Rgb(255, 255, 255), 0.62)
    } else {
        mix(t.rim, t.accent, 0.35)
    };
    [hot, color(t.rim)]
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
    let corner = Corner::new(page.size(), radius);
    let hole = page.shrink2(vec2(corner.x, corner.y)).intersect(window);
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
            corners: [radius; 4],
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
pub fn page(p: &Painter, area: Rect, window: Rect, corners: Corners, paper: Color32, t: &Theme) {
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
    ring(
        p,
        area,
        radius,
        Stroke::new(PAGE_EDGE * 2.0, color(t.bg_app)),
    );
}

/// The radius of each corner, clockwise from the top left.
pub type Corners = [f32; 4];

/// A part of the light in a window.
struct Part {
    rect: Rect,
    window: Rect,
    corners: Corners,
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
            corners: [0.0; 4],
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

fn light(t: &Theme, part: Part) -> Shape {
    let Part { rect, window, .. } = part;
    let corners = part.corners.map(|r| Corner::new(rect.size(), r));
    let reach = corners.iter().map(|c| c.y).fold(0.0, f32::max);
    const X: u32 = 40;
    // More rows where the corners need them.
    const ROWS: usize = 26;
    const BEND: usize = 14;
    let bend: Vec<f32> = (0..if reach > 0.0 { BEND } else { 0 })
        .map(|i| reach * (1.0 - (i as f32 / BEND as f32 * std::f32::consts::FRAC_PI_2).cos()))
        .collect();
    let mut rows = bend.clone();
    let inner = rect.height() - 2.0 * reach;
    rows.extend((0..=ROWS).map(|i| reach + inner * i as f32 / ROWS as f32));
    rows.extend(bend.iter().rev().map(|y| rect.height() - y));
    let mut mesh = Mesh::default();
    mesh.reserve_vertices((X as usize + 1) * rows.len());
    let aspect = window.height() / window.width().max(1.0);
    for row in &rows {
        let up = rect.height() - row;
        let [nw, ne, se, sw] = corners;
        let left = rect.left() + nw.inset(*row).max(sw.inset(up));
        let right = rect.right() - ne.inset(*row).max(se.inset(up));
        for x in 0..=X {
            let at = pos2(
                egui::lerp(left..=right, x as f32 / X as f32),
                rect.top() + row,
            );
            let u = (at.x - window.left()) / window.width().max(1.0);
            let v = (at.y - window.top()) / window.height().max(1.0);
            let mut c = [t.bg_app.0, t.bg_app.1, t.bg_app.2].map(f32::from);
            if !t.glass {
                mesh.colored_vertex(at, color(t.bg_app));
                continue;
            }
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
    /// The capsule that leads to the panels.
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
            tint: if t.dark { 0.72 } else { 0.62 },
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
    let [hot, rim] = rim_colors(t).map(|c| [c.r(), c.g(), c.b()]);
    Some(nsp_glass::Look {
        blur: m.blur,
        tint: [part(base.r()), part(base.g()), part(base.b()), tint],
        bend: m.rim.0 * lens,
        band: m.rim.1,
        // The colours stay together: the rim has the hue of the theme and no other.
        split: 0.0,
        clear: m.clear * lens,
        saturation: 1.35,
        shine: m.shine * lens * if t.dark { 1.0 } else { 1.3 },
        rim: rim.map(part),
        hot: hot.map(part),
        glow: if t.dark { 1.0 } else { 0.8 } * lens,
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
            Some(nsp_glass::Pane {
                rect,
                radius,
                look: recipe(t, g)?,
                opacity: p.opacity(),
                lamp: lamp(p.ctx()),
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
        out.push(rounded(p, rect, radius, painted(t, g, solid)));
        out.push(ringed(p, rect, radius, line));
        if t.glass {
            out.push(rimmed(p, rect, radius, t, 1.0));
        }
    }
    Shape::Vec(out)
}

/// Lets the text of a page fade away towards the bars that float over its top and bottom, so
/// that it is only a hint below them and never competes with what stands on them.
pub fn scroll_edges(p: &Painter, page: Rect, radius: f32, bars: [f32; 2], t: &Theme) {
    const ROWS: u32 = 14;
    let base = color(t.bg_app);
    let corner = Corner::new(page.size(), radius);
    for (height, top) in [(bars[0], true), (bars[1], false)] {
        if height <= 0.0 {
            continue;
        }
        let mut mesh = Mesh::default();
        for i in 0..=ROWS {
            let k = i as f32 / ROWS as f32;
            let y = k * height;
            // Follows the round corners of the page.
            let inset = corner.inset(y);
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

/// The lit edge of a clear pane: bright where the lamp is, with an answer on the other side and
/// a trace of ink or light between them. An even line all round would turn the pane into a box.
pub fn rim(p: &Painter, rect: Rect, radius: f32, t: &Theme, strength: f32) {
    p.add(rimmed(p, rect, radius, t, strength));
}

fn rimmed(p: &Painter, rect: Rect, radius: f32, t: &Theme, strength: f32) -> Shape {
    let lamp = lamp(p.ctx());
    let [hot, rim] = rim_colors(t);
    let quiet = if t.dark {
        rim.gamma_multiply(0.14)
    } else {
        color(t.fg_primary).gamma_multiply(0.11)
    };
    let full = if t.dark { 0.80 } else { 0.62 };
    band(p, &outline(rect, radius), 1.0, |q| {
        let [near, far] = nsp_glass::lit(rect, q, lamp).map(|k| k * k);
        let light = lerp(rim, hot, near).gamma_multiply(full);
        lerp(quiet, light, (near + 0.42 * far).min(1.0)).gamma_multiply(strength.min(1.0))
    })
}

/// A clear control: a glass button, a field, the frame of a switch. `hot` lights it up, most
/// of all where the pointer is.
pub fn control(p: &Painter, rect: Rect, radius: f32, t: &Theme, hot: f32) {
    if t.liquid {
        let white = if t.dark {
            0.10 + 0.05 * hot
        } else {
            0.62 + 0.30 * hot
        };
        round(p, rect, radius, Color32::WHITE.gamma_multiply(white));
        glow(p, rect, radius, t, hot);
        rim(p, rect, radius, t, 1.0);
    } else {
        card(p, rect, radius, t, Glass::Card);
        round(p, rect, radius, lift(t, 0.7 * hot));
    }
}

/// The clear lens that marks what is chosen in a bar, as one shape.
pub fn clear(p: &Painter, rect: Rect, radius: f32, t: &Theme) -> Shape {
    let (top, foot) = if t.dark { (0.24, 0.13) } else { (0.96, 0.72) };
    let ring = outline(rect, radius);
    let shadow = egui::Shadow {
        offset: [0, 2],
        blur: 8,
        spread: 0,
        color: Color32::BLACK.gamma_multiply(if t.dark { 0.22 } else { 0.10 }),
    };
    let body = fanned(p, &ring, rect.center(), |q| {
        let y = (q.y - rect.top()) / rect.height().max(1.0);
        Color32::WHITE.gamma_multiply(egui::lerp(top..=foot, y.clamp(0.0, 1.0)))
    });
    Shape::Vec(vec![
        shadow.as_shape(rect.shrink(1.0), radius).into(),
        body,
        rimmed(p, rect, radius, t, 1.2),
    ])
}

/// The light a hand brings along: soft, and brightest below the pointer. Glass takes it, paper
/// doesn't.
pub fn glow(p: &Painter, rect: Rect, radius: f32, t: &Theme, strength: f32) {
    let Some(at) = p.ctx().pointer_latest_pos().filter(|_| strength > 0.0) else {
        return;
    };
    let light = if t.dark {
        Color32::WHITE.gamma_multiply(0.17 * strength)
    } else if t.liquid {
        Color32::WHITE.gamma_multiply(0.75 * strength)
    } else {
        color(t.accent).gamma_multiply(0.10 * strength)
    };
    let reach = rect.size().min_elem().clamp(40.0, 120.0) * 1.1;
    let at = rect.shrink(1.0).clamp(at);
    let ring = outline(rect, radius);
    let fall = |d: f32| {
        let k = (1.0 - d / reach).clamp(0.0, 1.0);
        light.gamma_multiply(k * k * (3.0 - 2.0 * k))
    };
    // From the pointer to every point of the outline, with a few steps on the way.
    const STEPS: u32 = 6;
    let n = ring.len() as u32;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(at, light);
    for (q, normal) in &ring {
        let way = *q - *normal * 0.5 - at;
        let far = way.length();
        let lit = far.min(reach);
        for s in 1..=STEPS {
            let d = lit * s as f32 / STEPS as f32;
            mesh.colored_vertex(at + way * (d / far.max(0.01)), fall(d));
        }
    }
    for i in 0..n {
        let (a, b) = (1 + i * STEPS, 1 + (i + 1) % n * STEPS);
        mesh.add_triangle(0, a, b);
        for s in 0..STEPS - 1 {
            mesh.add_triangle(a + s, a + s + 1, b + s);
            mesh.add_triangle(a + s + 1, b + s, b + s + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// The one strong button of a view, or what is chosen. The liquid themes make it of solid ink,
/// so the accent stays free for where you are; the others use their gradient.
pub fn solid(p: &Painter, rect: Rect, radius: f32, t: &Theme, hot: f32) {
    if t.liquid {
        let shade = if t.dark { 0.10 } else { 0.16 };
        round(p, rect, radius, mix(t.fg_primary, t.accent, shade * hot));
    } else {
        accent(p, rect, radius, t, hot * 0.10);
    }
}

/// The colours of the lens: the piece of lit glass that marks where you are.
pub struct Lens {
    pub top: Color32,
    pub body: Color32,
    pub foot: Color32,
    /// For what stands on it.
    pub ink: Color32,
}

pub fn lens_colors(t: &Theme) -> Lens {
    let ink = if t.glass { t.gradient_fg } else { t.accent_fg };
    let [a, b] = if t.glass {
        t.gradient
    } else {
        [t.accent, t.accent]
    };
    // Away from the ink until small text can be read.
    let far = if ink.luminance() > 0.5 {
        Rgb(0, 0, 0)
    } else {
        Rgb(255, 255, 255)
    };
    let rgb = |c: Color32| Rgb(c.r(), c.g(), c.b());
    let clear = |c: Rgb, floor: f64| {
        (0..=20)
            .map(|i| mix(c, far, i as f32 * 0.04))
            .find(|c| ink.contrast(rgb(*c)) >= floor)
            .unwrap_or_else(|| color(far))
    };
    let body = clear(rgb(mix(a, b, 0.55)), 4.0);
    Lens {
        top: clear(
            rgb(mix(rgb(mix(a, b, 0.12)), Rgb(255, 255, 255), 0.08)),
            3.0,
        ),
        body,
        foot: clear(b, 5.2),
        ink: color(ink),
    }
}

impl Lens {
    /// Its colour at a height, from 0 at the top to 1. The light from above ends early, the
    /// rest gets slowly deeper.
    fn at(&self, y: f32) -> Color32 {
        if y < 0.45 {
            lerp(self.top, self.body, y / 0.45)
        } else {
            lerp(self.body, self.foot, (y - 0.45) / 0.55)
        }
    }
}

/// Paints the lens: glass in the colour of the theme that glows a little and is lit from above.
pub fn lens(p: &Painter, rect: Rect, radius: f32, t: &Theme, strength: f32, neon: f32) {
    if strength <= 0.0 {
        return;
    }
    let c = lens_colors(t);
    if t.glass {
        let shadow = egui::Shadow {
            offset: [0, 0],
            blur: 18,
            spread: 0,
            color: color(t.gradient[0]).gamma_multiply((0.42 + 0.30 * neon) * strength),
        };
        p.add(shadow.as_shape(rect, radius));
    }
    let fade = |c: Color32| c.gamma_multiply(strength);
    let ring_ = outline(rect, radius);
    fan(p, &ring_, rect.center(), |q| {
        fade(c.at((q.y - rect.top()) / rect.height().max(1.0)))
    });
    if t.glass {
        let bright = lerp(Color32::WHITE, color(t.accent), 0.25 + 0.45 * neon);
        let low = color(t.accent).gamma_multiply(0.45 + 0.4 * neon);
        p.add(band(p, &ring_, 1.0, |q| {
            let up = 1.0 - ((q.y - rect.top()) / (rect.height() * 0.7)).clamp(0.0, 1.0);
            let c = lerp(low, bright.gamma_multiply(0.85), up);
            fade(c)
        }));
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

/// The colours of the capsule that leads to the panels.
pub struct Rail {
    pub top: Color32,
    pub body: Color32,
    pub icon: Color32,
    /// The ground of a name tag.
    pub deep: Color32,
}

pub fn rail(t: &Theme) -> Rail {
    let black = Rgb(0, 0, 0);
    if t.dark {
        // A trace of the accent keeps it in the hue of the theme.
        let warm = |c: Color32| lerp(c, color(t.gradient[1]), 0.12);
        Rail {
            top: warm(mix(t.bg_app, t.fg_primary, 0.20)),
            body: warm(mix(t.bg_app, black, 0.25)),
            icon: color(t.fg_secondary),
            deep: mix(t.bg_app, black, 0.35),
        }
    } else {
        Rail {
            top: Color32::WHITE,
            body: color(t.bg_raised),
            icon: color(t.fg_secondary),
            deep: color(t.fg_primary),
        }
    }
}

pub fn card(p: &Painter, rect: Rect, radius: f32, t: &Theme, g: Glass) {
    round(p, rect, radius, fill(t, g));
    if t.glass {
        rim(p, rect, radius, t, 0.7);
    } else {
        ring(p, rect, radius, Stroke::new(1.0, edge(t)));
    }
}

/// The outline of a rounded rectangle with the direction it faces, clockwise from the top left
/// corner.
pub fn outline(rect: Rect, radius: f32) -> Vec<(Pos2, Vec2)> {
    outline_of(rect, [radius; 4])
}

fn outline_of(rect: Rect, corners: Corners) -> Vec<(Pos2, Vec2)> {
    let ends = [
        (rect.left_top(), vec2(-1.0, -1.0)),
        (rect.right_top(), vec2(1.0, -1.0)),
        (rect.right_bottom(), vec2(1.0, 1.0)),
        (rect.left_bottom(), vec2(-1.0, 1.0)),
    ];
    let mut out = Vec::with_capacity(80);
    for (i, ((tip, to), radius)) in ends.into_iter().zip(corners).enumerate() {
        let c = Corner::new(rect.size(), radius);
        let middle = tip - to * vec2(c.x, c.y);
        let steps = if radius > 0.0 {
            ((c.x + c.y) / 3.6) as usize
        } else {
            0
        };
        let steps = steps.clamp(usize::from(radius > 0.0) * 6, 24);
        for s in 0..=steps {
            let k = s as f32 / steps.max(1) as f32;
            // Every second corner runs the other way round.
            let (q, n) = c.at(if i % 2 == 0 { k } else { 1.0 - k });
            out.push((middle + q * to, n * to));
        }
    }
    out
}

/// Fills an outline with colours that depend on the place. `heart` has to see all of it.
fn fan(p: &Painter, ring: &[(Pos2, Vec2)], heart: Pos2, at: impl Fn(Pos2) -> Color32) {
    p.add(fanned(p, ring, heart, at));
}

fn fanned(p: &Painter, ring: &[(Pos2, Vec2)], heart: Pos2, at: impl Fn(Pos2) -> Color32) -> Shape {
    let soft = 0.5 / p.pixels_per_point();
    let n = ring.len() as u32;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(heart, at(heart));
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
    Shape::mesh(mesh)
}

/// A line of this width along the inside of an outline.
fn band(p: &Painter, ring: &[(Pos2, Vec2)], width: f32, at: impl Fn(Pos2) -> Color32) -> Shape {
    let soft = 0.5 / p.pixels_per_point();
    let n = ring.len() as u32;
    let mut mesh = Mesh::default();
    for (q, normal) in ring {
        let c = at(*q);
        for (depth, c) in [
            (-soft, Color32::TRANSPARENT),
            (soft, c),
            (width - soft, c),
            (width + soft, Color32::TRANSPARENT),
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
    Shape::mesh(mesh)
}

/// Below this the eye can't tell one kind of corner from another.
const TINY: f32 = 3.5;

/// Fills a rectangle with round corners.
pub fn round(p: &Painter, rect: Rect, radius: f32, c: Color32) {
    if c != Color32::TRANSPARENT {
        p.add(rounded(p, rect, radius, c));
    }
}

/// The same as a shape, for a place that was kept free.
pub fn rounded(p: &Painter, rect: Rect, radius: f32, c: Color32) -> Shape {
    if radius < TINY {
        return Shape::rect_filled(rect, radius, c);
    }
    fanned(p, &outline(rect, radius), rect.center(), |_| c)
}

/// The same with its own radius for each corner.
pub fn round_each(p: &Painter, rect: Rect, corners: Corners, c: Color32) {
    p.add(rounded_each(p, rect, corners, c));
}

pub fn rounded_each(p: &Painter, rect: Rect, corners: Corners, c: Color32) -> Shape {
    if corners.iter().all(|r| *r < TINY) {
        return Shape::rect_filled(rect, 0.0, c);
    }
    fanned(p, &outline_of(rect, corners), rect.center(), |_| c)
}

/// Draws a line along the inside of a rectangle with round corners.
pub fn ring(p: &Painter, rect: Rect, radius: f32, line: Stroke) {
    p.add(ringed(p, rect, radius, line));
}

/// The same with its own radius for each corner.
pub fn ring_each(p: &Painter, rect: Rect, corners: Corners, line: Stroke) {
    p.add(band(p, &outline_of(rect, corners), line.width, |_| {
        line.color
    }));
}

pub fn ringed(p: &Painter, rect: Rect, radius: f32, line: Stroke) -> Shape {
    if radius < TINY {
        return Shape::rect_stroke(rect, radius, line, egui::StrokeKind::Inside);
    }
    band(p, &outline(rect, radius), line.width, |_| line.color)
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
    fan(p, ring, rect.center(), at);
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
                assert!(t.fg_muted.contrast(below) >= 3.0, "{} {g:?}", t.name);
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

    /// The names on the rail are small, and it may lie on anything.
    #[test]
    fn the_rail_and_the_lens_show_their_names() {
        let rgb = |c: Color32| Rgb(c.r(), c.g(), c.b());
        for t in THEMES.iter().filter(|t| t.liquid) {
            let r = rail(t);
            let tint = recipe(t, Glass::Rail).unwrap().tint[3];
            for below in [BLACK, WHITE] {
                let room = over(t.bg_app, veil(t), below);
                let k = rgb(r.icon).contrast(over(rgb(r.body), tint, room));
                assert!(k >= 4.5, "{} over {below:?}: {k:.2}", t.name);
            }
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
        for t in THEMES {
            let l = lens_colors(t);
            // The icon stands in the upper half of the lens, its name in the lower one.
            for (y, floor) in [
                (0.12, 3.0),
                (0.34, 3.0),
                (0.50, 4.0),
                (0.74, 4.5),
                (0.90, 4.5),
            ] {
                let k = rgb(l.ink).contrast(rgb(l.at(y)));
                assert!(k >= floor, "{} lens at {y}: {k:.2}", t.name);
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
