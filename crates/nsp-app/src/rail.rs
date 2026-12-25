//! The rail: the menu at the left edge that leads to the panels and the tools.
//!
//! Something shows where you are and leans towards what you point at. There are six ways to show
//! it, and one picks the one that is liked. They are painted along a [`Track`], which may stand
//! upright, as on the rail, or lie flat, as on the small pictures in the settings.

use crate::app::NspApp;
use crate::dialogs::SettingsTab;
use crate::icons;
use crate::motion::{self, Hop};
use crate::paint::{self, Glass};
use crate::sidebar::Panel;
use crate::style::{self, color, step};
use crate::widgets::{elided, focus_ring, line_at, tip_beside};
use eframe::egui::{
    self, Color32, Context, CursorIcon, Id, Mesh, Painter, Popup, Pos2, Rect, RectAlign, Role,
    Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use nsp_core::commands::CommandId;
use nsp_core::theme::Theme;

/// How the menu shows where you are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuStyle {
    Lens,
    Neon,
    Bounce,
    Wave,
    Spotlight,
    Button,
}

impl MenuStyle {
    pub const ALL: [Self; 6] = [
        Self::Lens,
        Self::Neon,
        Self::Bounce,
        Self::Wave,
        Self::Spotlight,
        Self::Button,
    ];

    /// The name in the settings file.
    pub fn id(self) -> &'static str {
        match self {
            Self::Lens => "lens",
            Self::Neon => "neon",
            Self::Bounce => "bounce",
            Self::Wave => "wave",
            Self::Spotlight => "spotlight",
            Self::Button => "button",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Lens => "Liquid lens",
            Self::Neon => "Neon lens",
            Self::Bounce => "Bounce",
            Self::Wave => "Neon wave",
            Self::Spotlight => "Spotlight",
            Self::Button => "Floating button",
        }
    }

    /// Anything unknown is the first one, so that a newer settings file does no harm.
    pub fn of(id: &str) -> Self {
        let known = Self::ALL.into_iter().find(|s| s.id() == id);
        known.unwrap_or(Self::Lens)
    }
}

/// What the marker runs along. Lengths are in points. `along` goes down on the rail and to the
/// right on a flat menu, `out` goes from the middle towards the window on the rail and up on a
/// flat menu.
#[derive(Clone, Copy)]
pub struct Track {
    pub bar: Rect,
    pub upright: bool,
    pub radius: f32,
    /// The size of one place, along the track and across it.
    pub cell: Vec2,
    /// How far the icon is from the middle of its place, because its name stands below it.
    pub icon: Vec2,
}

impl Track {
    fn at(&self, along: f32, out: f32) -> Pos2 {
        let c = self.bar.center();
        if self.upright {
            pos2(c.x + out, self.bar.top() + along)
        } else {
            pos2(self.bar.left() + along, c.y - out)
        }
    }

    fn size(&self, along: f32, across: f32) -> Vec2 {
        if self.upright {
            vec2(across, along)
        } else {
            vec2(along, across)
        }
    }

    fn thick(&self) -> f32 {
        if self.upright {
            self.bar.width()
        } else {
            self.bar.height()
        }
    }

    fn along(&self, p: Pos2) -> f32 {
        if self.upright {
            p.y - self.bar.top()
        } else {
            p.x - self.bar.left()
        }
    }

    /// Everything is drawn for a rail of 64 and grows with it.
    fn unit(&self) -> f32 {
        self.thick() / 64.0
    }
}

/// Where the marker is in this frame.
#[derive(Clone, Copy)]
pub struct Mark {
    at: f32,
    speed: f32,
    hop: Hop,
    /// 0 while there is nothing to mark.
    strength: f32,
}

impl Mark {
    /// How much of the marker is at a place, from 0 to 1.
    fn near(&self, track: &Track, place: f32) -> f32 {
        let far = (self.at - place).abs() / (track.cell.x * 0.62);
        (1.0 - far).clamp(0.0, 1.0) * self.strength
    }
}

/// Moves the marker to the place one points at, and back `home` when the pointer has gone.
pub fn follow(
    ctx: &Context,
    id: Id,
    s: MenuStyle,
    track: &Track,
    places: &[f32],
    pointer: Option<Pos2>,
    home: Option<usize>,
) -> Mark {
    let pointed = pointer.map(|p| track.along(p)).and_then(|a| {
        let half = track.cell.x / 2.0 + 3.0;
        places.iter().find(|c| (a - **c).abs() <= half).map(|c| {
            // The lens hangs on the pointer like a drop. The others go from place to place.
            let lean = if s == MenuStyle::Lens { 0.42 } else { 0.0 };
            c + (a - c) * lean
        })
    });
    let target = pointed.or(home.map(|i| places[i]));
    let shown = target.is_some();
    let strength = motion::toward(ctx, id.with("shown"), shown, motion::PANEL);
    let kept = id.with("last");
    let to = target
        .or_else(|| ctx.data(|d| d.get_temp(kept)))
        .unwrap_or_default();
    ctx.data_mut(|d| d.insert_temp(kept, to));
    let seen = strength > 0.0 && !(shown && strength < 0.02);
    let (at, speed) = motion::spring(ctx, id.with("at"), to, motion::LENS, seen);
    let hop = motion::hop(ctx, id.with("hop"), to, seen);
    let at = if s == MenuStyle::Bounce { hop.at } else { at };
    Mark {
        at,
        speed,
        hop,
        strength,
    }
}

impl MenuStyle {
    /// Paints the marker, below the icons.
    pub fn paint(self, p: &Painter, t: &Theme, track: &Track, m: &Mark) {
        let u = track.unit();
        let k = m.strength;
        // The wave is the edge of the bar itself, so it is there without a place to mark.
        if k <= 0.0 && self != Self::Wave {
            return;
        }
        match self {
            Self::Lens | Self::Neon => {
                // It grows longer and thinner on its way.
                let pull = (m.speed.abs() / 1500.0).min(0.34);
                let grown = 0.7 + 0.3 * k;
                let along = track.cell.x * (1.0 + pull) * grown;
                let across = track.cell.y * (1.0 - 0.32 * pull) * grown;
                let r = Rect::from_center_size(track.at(m.at, 0.0), track.size(along, across));
                let neon = f32::from(u8::from(self == Self::Neon));
                paint::lens(p, r, step::LENS * u, t, k, neon);
            }
            Self::Bounce => {
                let s = 33.0 * u * (0.6 + 0.4 * k);
                let size = track.size(s * (1.0 - 0.6 * m.hop.stretch), s * (1.0 + m.hop.stretch));
                let ball = track.at(m.at, m.hop.up * 13.0 * u) + track.icon;
                paint::lens(p, Rect::from_center_size(ball, size), s, t, k, 0.0);
                let dot = track.at(m.at, -track.thick() / 2.0 + 5.0 * u);
                p.circle_filled(dot, 2.0 * u.max(0.8), color(t.accent).gamma_multiply(k));
            }
            Self::Wave => wave(p, t, track, m),
            Self::Spotlight => spotlight(p, t, track, m),
            Self::Button => {
                let s = 34.0 * u * (0.6 + 0.4 * k);
                let c = track.at(m.at, 14.0 * u) + track.icon;
                // The socket it sits in.
                let dark = Color32::BLACK.gamma_multiply(if t.dark { 0.34 } else { 0.10 } * k);
                p.circle_filled(c, s / 2.0 + 3.5 * u, dark);
                paint::lens(p, Rect::from_center_size(c, Vec2::splat(s)), s, t, k, 0.6);
            }
        }
    }

    /// How far the marker carries the icon of a place along.
    fn carry(self, track: &Track, m: &Mark, near: f32) -> Vec2 {
        let u = track.unit();
        let out = match self {
            Self::Bounce => m.hop.up * 13.0 * u * near,
            Self::Wave => 4.0 * u * near,
            Self::Button => 14.0 * u * near,
            _ => 0.0,
        };
        track.at(0.0, out) - track.at(0.0, 0.0)
    }

    /// The colours of the icon and of the name of a place that is marked.
    fn ink(self, t: &Theme) -> (Color32, Color32) {
        let lens = paint::lens_colors(t).ink;
        let plain = color(t.fg_primary);
        match self {
            Self::Lens | Self::Neon => (lens, lens),
            Self::Bounce | Self::Button => (lens, plain),
            Self::Wave | Self::Spotlight => (plain, plain),
        }
    }
}

/// The edge of the bar as a line of light, with a bulge at the marker.
fn wave(p: &Painter, t: &Theme, track: &Track, m: &Mark) {
    let u = track.unit();
    let (high, wide) = (8.0 * u * m.strength, 34.0 * u);
    let middle = track.at(0.0, 0.0);
    let line = color(t.accent);
    // Points close enough to bend the straight parts as well.
    let ring = paint::outline(track.bar.shrink(0.8), track.radius);
    let mut points = Vec::with_capacity(220);
    for (i, (a, na)) in ring.iter().enumerate() {
        let (b, nb) = ring[(i + 1) % ring.len()];
        let n = ((b - *a).length() / 3.0).ceil().max(1.0);
        for s in 0..n as usize {
            let f = s as f32 / n;
            let (q, face) = (*a + (b - *a) * f, *na * (1.0 - f) + nb * f);
            let out = if track.upright {
                q.x - middle.x
            } else {
                middle.y - q.y
            };
            let d = ((track.along(q) - m.at) / wide).abs();
            let lift = if out > 0.0 && d < 1.0 {
                high * (d * std::f32::consts::FRAC_PI_2).cos().powi(2)
            } else {
                0.0
            };
            points.push((q, q + face.normalized() * lift));
        }
    }
    // The bar grows into the bulge.
    let c = paint::rail(t);
    let body = c.body.lerp_to_gamma(c.top, 0.45).gamma_multiply(0.85);
    let mut fill = Mesh::default();
    for (from, to) in &points {
        fill.colored_vertex(*from, body);
        fill.colored_vertex(*to, body);
    }
    let n = points.len() as u32;
    for i in 0..n {
        let (a, b) = (2 * i, 2 * ((i + 1) % n));
        fill.add_triangle(a, a + 1, b);
        fill.add_triangle(a + 1, b, b + 1);
    }
    p.add(Shape::mesh(fill));
    // A docked rail has no edge of its own except the one it shares with the panel beside it.
    let docked = track.radius <= 0.0;
    let outer = |q: &Pos2| !docked || q.x >= track.bar.right() - 1.0;
    let path: Vec<Pos2> = points.into_iter().map(|q| q.1).filter(outer).collect();
    let glow = if t.glass { 1.0 } else { 0.0 };
    for (width, alpha) in [(9.0, 0.06 * glow), (5.0, 0.13 * glow), (1.5, 1.0)] {
        if alpha > 0.0 {
            let s = Stroke::new(width * u.max(0.7), line.gamma_multiply(alpha));
            p.add(if docked {
                Shape::line(path.clone(), s)
            } else {
                Shape::closed_line(path.clone(), s)
            });
        }
    }
}

/// A lamp on the far edge that shines on the marked place.
fn spotlight(p: &Painter, t: &Theme, track: &Track, m: &Mark) {
    let u = track.unit();
    let k = m.strength;
    // Upright, the lamp hangs at the left, away from the panel it leads to.
    let side = if track.upright { -1.0 } else { 1.0 };
    let edge = side * track.thick() / 2.0;
    let light = color(t.accent);
    const ACROSS: [(f32, f32); 5] = [
        (-1.0, 0.0),
        (-0.72, 0.8),
        (0.0, 1.0),
        (0.72, 0.8),
        (1.0, 0.0),
    ];
    const DEEP: usize = 8;
    let mut beam = Mesh::default();
    for i in 0..=DEEP {
        let d = i as f32 / DEEP as f32;
        let half = (13.0 + 18.0 * d) * u;
        let strength = 0.80 * (1.0 - d).powf(1.15) * k;
        for (x, soft) in ACROSS {
            let at = track.at(m.at + x * half, edge - side * d * track.thick() * 0.94);
            beam.colored_vertex(at, light.gamma_multiply(strength * soft));
        }
    }
    let n = ACROSS.len() as u32;
    for i in 0..DEEP as u32 {
        for j in 0..n - 1 {
            let a = i * n + j;
            beam.add_triangle(a, a + 1, a + n);
            beam.add_triangle(a + 1, a + n, a + n + 1);
        }
    }
    p.add(Shape::mesh(beam));
    let lamp = Rect::from_center_size(
        track.at(m.at, edge - side * 2.0 * u),
        track.size(26.0 * u, 4.0 * u),
    );
    if t.glass {
        let glow = egui::Shadow {
            offset: [0, 0],
            blur: 12,
            spread: 0,
            color: light.gamma_multiply(0.6 * k),
        };
        p.add(glow.as_shape(lamp, 2.0));
    }
    let bright = light.lerp_to_gamma(Color32::WHITE, if t.dark { 0.35 } else { 0.0 });
    p.rect_filled(lamp, 2.0 * u, bright.gamma_multiply(k));
}

/// What a place on the rail does.
#[derive(Clone, Copy, PartialEq)]
enum Goes {
    To(Panel, CommandId),
    Settings,
    Themes,
    Help,
}

struct Place {
    icon: char,
    /// What stands below the icon, and what it is called in full.
    short: &'static str,
    name: &'static str,
    goes: Goes,
}

const PLACES: [Place; 6] = [
    Place {
        icon: icons::FILES,
        short: "Files",
        name: "Explorer",
        goes: Goes::To(Panel::Explorer, CommandId::ShowExplorer),
    },
    Place {
        icon: icons::LIST,
        short: "Outline",
        name: "Outline",
        goes: Goes::To(Panel::Outline, CommandId::ShowOutline),
    },
    Place {
        icon: icons::SEARCH,
        short: "Search",
        name: "Search in workspace",
        goes: Goes::To(Panel::Search, CommandId::ShowSearch),
    },
    // The tools stand apart at the foot.
    Place {
        icon: icons::SETTINGS,
        short: "Settings",
        name: "Settings",
        goes: Goes::Settings,
    },
    Place {
        icon: icons::PALETTE,
        short: "Theme",
        name: "Theme",
        goes: Goes::Themes,
    },
    Place {
        icon: icons::CIRCLE_HELP,
        short: "Help",
        name: "Shortcuts and help",
        goes: Goes::Help,
    },
];

/// How wide the rail is with names below its icons, and without.
pub const WIDE: f32 = 64.0;
pub const SLIM: f32 = 48.0;

impl NspApp {
    pub fn rail(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.theme;
        let named = r.width() > SLIM;
        let cell = if named {
            vec2(52.0, 50.0)
        } else {
            Vec2::splat(36.0)
        };
        let gap = if named { 3.0 } else { 6.0 };
        let track = Track {
            bar: r,
            upright: true,
            // The lens leaves 6 free, so the two corners run side by side.
            radius: if !t.liquid {
                0.0
            } else if named {
                step::LENS + 6.0
            } else {
                r.width() / 2.0
            },
            cell: vec2(cell.y, cell.x),
            icon: vec2(0.0, if named { -9.0 } else { 0.0 }),
        };
        let edge = if t.liquid {
            (r.width() - cell.x) / 2.0
        } else {
            8.0
        };
        let place = |i: usize| {
            let y = if i < 3 {
                r.top() + edge + i as f32 * (cell.y + gap)
            } else {
                r.bottom() - edge - cell.y - (5 - i) as f32 * (cell.y + gap)
            };
            Rect::from_min_size(pos2(r.center().x - cell.x / 2.0, y), cell)
        };
        let places: [Rect; 6] = std::array::from_fn(place);

        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        if t.liquid {
            p.add(paint::pane(&p, r, track.radius, t, Glass::Rail));
            // The light comes from above and fades on its way down.
            let top = paint::rail(t).top;
            let top = top.gamma_multiply(if t.dark { 0.55 } else { 0.30 });
            let down = [top, Color32::TRANSPARENT];
            paint::gradient(&p, r, track.radius, down, vec2(0.0, 1.0));
        }
        let pointer = ctx
            .pointer_hover_pos()
            .filter(|_| ui.rect_contains_pointer(r));
        let lit = ctx.animate_bool(Id::unique("rail light"), pointer.is_some());
        paint::glow(&p, r, track.radius, t, lit);

        let shown = self.side.is_shown();
        let panel = self.side.panel;
        let here = |x: &Place| matches!(x.goes, Goes::To(p, _) if p == panel) && shown;
        let home = PLACES.iter().position(here);
        let look = MenuStyle::of(&self.config.menu_style);
        let along = places.map(|b| track.along(b.center()));
        let mark = follow(
            &ctx,
            Id::unique("rail mark"),
            look,
            &track,
            &along,
            pointer,
            home,
        );
        look.paint(&p, t, &track, &mark);

        for (i, x) in PLACES.iter().enumerate() {
            let b = places[i];
            let on = home == Some(i);
            let near = mark.near(&track, along[i]);
            let resp = self.rail_place(ui, x, b, &track, look, &mark, near, on, named);
            // An open menu says enough, and so does an open panel.
            if !on && !(x.goes == Goes::Themes && Popup::is_any_open(&ctx)) {
                let chord = match x.goes {
                    Goes::To(_, id) => id.info().chord,
                    Goes::Settings => CommandId::Settings.info().chord,
                    _ => None,
                };
                if !named || chord.is_some() {
                    tip_beside(ui, &resp, t, x.name, chord, named);
                }
            }
            if x.goes == Goes::Themes {
                self.theme_menu(&resp, RectAlign::RIGHT_END);
            }
            if !resp.clicked() {
                continue;
            }
            match x.goes {
                Goes::To(..) if on => self.side.set_shown(false),
                Goes::To(panel, _) => self.side.show(panel),
                Goes::Settings => self.run(CommandId::Settings),
                Goes::Help => self.show_settings(SettingsTab::Shortcuts),
                Goes::Themes => {}
            }
        }
    }

    #[expect(clippy::too_many_arguments, reason = "one row of a table")]
    fn rail_place(
        &self,
        ui: &Ui,
        x: &Place,
        b: Rect,
        track: &Track,
        look: MenuStyle,
        mark: &Mark,
        near: f32,
        on: bool,
        named: bool,
    ) -> egui::Response {
        let t = self.theme;
        let id = Id::unique(("rail", x.name));
        let resp = ui.interact(b, id, Sense::click());
        resp.widget_info(|| {
            if on {
                WidgetInfo::selected(Role::Button, true, true, x.name)
            } else {
                WidgetInfo::labeled(Role::Button, true, x.name)
            }
        });
        let hot = ui.ctx().animate_bool(id, resp.hovered());
        let down = resp.is_pointer_button_down_on();
        let press = ui.ctx().animate_bool(id.with("press"), down);
        let p = ui.painter();
        // The open panel keeps its colour while the marker is away.
        let idle = if on {
            color(t.accent)
        } else {
            let c = paint::rail(t).icon;
            c.lerp_to_gamma(color(t.fg_primary), hot)
        };
        let (icon, name) = look.ink(t);
        let at = b.center() + track.icon + look.carry(track, mark, near);
        let size = 19.0 * (1.0 + 0.08 * hot.max(near) - 0.10 * press);
        paint::icon(p, at, x.icon, size, idle.lerp_to_gamma(icon, near));
        if named {
            let weight = if on { 650.0 } else { 550.0 };
            let c = idle.lerp_to_gamma(name, near);
            let g = elided(p, x.short, step::TINY, weight, c, b.width());
            line_at(p, b.center().x - g.size().x / 2.0, b.center().y + 14.0, g);
        }
        focus_ring(ui, &resp, b.shrink(1.0), 17.0, t);
        resp.on_hover_cursor(CursorIcon::PointingHand)
    }
}

/// A choice in the settings: a small menu that does what the rail would do.
pub fn style_card(ui: &mut Ui, t: &Theme, s: MenuStyle, on: bool, width: f32) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(width, 104.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, s.name()));
    let hot = ui.ctx().animate_bool(resp.id, resp.hovered());
    let p = ui.painter();
    paint::card(p, r, step::CARD, t, Glass::Card);
    paint::glow(p, r, step::CARD, t, 0.6 * hot);

    let bar = Rect::from_center_size(
        pos2(r.center().x, r.top() + 41.0),
        vec2((width - 28.0).min(156.0), 36.0),
    );
    let track = Track {
        bar,
        upright: false,
        radius: bar.height() / 2.0,
        cell: vec2(bar.width() / 4.0 - 3.0, bar.height() - 6.0),
        icon: Vec2::ZERO,
    };
    paint::round(
        p,
        bar,
        track.radius,
        paint::rail(t).body.gamma_multiply(0.9),
    );
    paint::ring(p, bar, track.radius, Stroke::new(1.0, paint::edge(t)));
    let icons = [icons::FILES, icons::LIST, icons::SEARCH, icons::SETTINGS];
    let places: [f32; 4] =
        std::array::from_fn(|i| 1.5 + track.cell.x / 2.0 + i as f32 * (bar.width() / 4.0));
    let pointer = ui.ctx().pointer_hover_pos().filter(|_| resp.hovered());
    let id = resp.id.with("mark");
    let mark = follow(ui.ctx(), id, s, &track, &places, pointer, Some(1));
    s.paint(p, t, &track, &mark);
    for (c, at) in icons.into_iter().zip(places) {
        let near = mark.near(&track, at);
        let fg = color(t.fg_secondary).lerp_to_gamma(s.ink(t).0, near);
        let at = track.at(at, 0.0) + s.carry(&track, &mark, near);
        paint::icon(p, at, c, 14.0, fg);
    }

    let line = if on {
        Stroke::new(2.0, color(t.accent))
    } else {
        Stroke::new(1.0, paint::edge(t))
    };
    paint::ring(p, r, step::CARD, line);
    let y = r.bottom() - 18.0;
    let room = width - if on { 44.0 } else { 24.0 };
    let name = elided(p, s.name(), step::BODY, 580.0, color(t.fg_primary), room);
    line_at(p, r.left() + 14.0, y, name);
    if on {
        let at = pos2(r.right() - 19.0, y);
        paint::icon(p, at, icons::CHECK, 15.0, style::color(t.accent));
    }
    focus_ring(ui, &resp, r, step::CARD, t);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_has_a_name_of_its_own() {
        for s in MenuStyle::ALL {
            assert_eq!(MenuStyle::of(s.id()), s);
        }
        assert_eq!(MenuStyle::of("from the future"), MenuStyle::Lens);
        let start = nsp_core::config::Config::default().menu_style;
        assert_eq!(MenuStyle::of(&start).id(), start);
    }
}
