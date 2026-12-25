//! What each kind of file looks like. The same table drives the icon files that
//! installers register, so a file has the same colours everywhere.

use crate::paint;
use crate::style;
use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use nsp_core::theme::Rgb;
use std::collections::HashMap;
use std::sync::LazyLock;

/// `family | first colour | second colour | extensions`, one family per line.
const TABLE: &str = include_str!("../assets/filetypes.txt");

static KINDS: LazyLock<HashMap<&'static str, [Color32; 2]>> = LazyLock::new(|| {
    let mut out = HashMap::new();
    for line in TABLE.lines().filter(|l| !l.starts_with('#')) {
        let mut parts = line.split('|').map(str::trim);
        let (Some(_), Some(a), Some(b), Some(exts)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let hex = |s: &str| {
            let n = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0x80_80_80);
            Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
        };
        for e in exts.split_whitespace() {
            out.insert(e, [hex(a), hex(b)]);
        }
    }
    out
});

/// The label on the icon: the extension, or a short form of a well known name.
fn tag(name: &str) -> String {
    let lower = name.to_lowercase();
    match lower.as_str() {
        "dockerfile" | "containerfile" => return "dockerfile".into(),
        "makefile" | "license" | "readme" => return "txt".into(),
        _ => {}
    }
    match lower.rsplit_once('.') {
        Some((_, ext)) if !ext.is_empty() => ext.to_owned(),
        _ => "txt".to_owned(),
    }
}

/// Smoked glass, for the pages of the dark icons.
const SMOKE: [Color32; 2] = [
    Color32::from_rgb(0x34, 0x38, 0x43),
    Color32::from_rgb(0x14, 0x16, 0x1c),
];

/// Paints a page with a turned corner and a label, like the small sizes of the icon files.
/// The light ones have a coloured page and a white label, the dark ones the other way round.
pub fn paint(p: &Painter, center: Pos2, height: f32, name: &str) {
    let ext = tag(name);
    let night = paint::stage(p.ctx()).night;
    let [a, b] = KINDS.get(ext.as_str()).copied().unwrap_or([
        Color32::from_rgb(0x9a, 0xa4, 0xb8),
        Color32::from_rgb(0x6b, 0x75, 0x8a),
    ]);
    let u = height / 24.0;
    let r = Rect::from_center_size(center, vec2(18.0, 24.0) * u);
    let lit = bright(a);
    let page = if night {
        [
            SMOKE[0].lerp_to_gamma(a, 0.16),
            SMOKE[1].lerp_to_gamma(b, 0.10),
        ]
    } else {
        [a, b]
    };
    // Everything but the corner, which is left out and drawn as a lighter fold.
    let fold = 6.0 * u;
    let whole = p.clip_rect();
    let left = p.with_clip_rect(
        r.with_max_x(r.right() - fold)
            .expand2(vec2(1.0, 1.0))
            .with_max_x(r.right() - fold)
            .intersect(whole),
    );
    paint::gradient(&left, r, 3.5 * u, page, vec2(0.6, 1.0));
    let right = Rect::from_min_max(
        pos2(r.right() - fold, r.top() + fold),
        r.max + vec2(1.0, 1.0),
    );
    paint::gradient(
        &p.with_clip_rect(right.intersect(whole)),
        r,
        3.5 * u,
        page,
        vec2(0.6, 1.0),
    );
    if night {
        // A line of light, or the page is lost on a dark panel.
        let corners = [
            r.left_top(),
            pos2(r.right() - fold, r.top()),
            pos2(r.right(), r.top() + fold),
            r.right_bottom(),
            r.left_bottom(),
        ];
        let line = 1.0 / p.pixels_per_point();
        let edge = paint::rounded_polygon(&corners, 2.4 * u);
        let edge = edge.into_iter().map(|(at, out)| at - out * line / 2.0);
        p.add(Shape::closed_line(
            edge.collect(),
            Stroke::new(line, lit.gamma_multiply(0.75)),
        ));
    }
    let mut turn = Mesh::default();
    let light = a.lerp_to_gamma(Color32::WHITE, if night { 0.35 } else { 0.72 });
    turn.colored_vertex(pos2(r.right() - fold, r.top()), light);
    turn.colored_vertex(
        pos2(r.right(), r.top() + fold),
        a.lerp_to_gamma(Color32::WHITE, if night { 0.1 } else { 0.45 }),
    );
    turn.colored_vertex(pos2(r.right() - fold, r.top() + fold), light);
    turn.add_triangle(0, 1, 2);
    p.add(Shape::mesh(turn));

    let text: String = match ext.as_str() {
        "markdown" => "md".into(),
        "dockerfile" => "dock".into(),
        "editorconfig" | "gitignore" | "gitattributes" => "git".into(),
        e => e.chars().take(5).collect(),
    };
    let label = Rect::from_center_size(pos2(center.x, r.top() + 15.0 * u), vec2(24.0, 12.0) * u);
    let (fill, ink) = if night {
        (lit, NIGHT_INK)
    } else {
        (Color32::WHITE, readable(b))
    };
    p.rect_filled(label, 3.0 * u, fill);
    let size = 11.5 * u;
    let mut g = p.layout_job(style::rich(text.as_str(), size, 800.0, ink));
    let room = label.width() - 3.6 * u;
    if g.size().x > room {
        g = p.layout_job(style::rich(
            text.as_str(),
            size * room / g.size().x,
            800.0,
            ink,
        ));
    }
    let at = label.center() - g.size() / 2.0 - vec2(0.0, 0.7 * u);
    p.galley(at, g, ink);
}

/// Words on the bright labels of the dark icons.
const NIGHT_INK: Color32 = Color32::from_rgb(0x0d, 0x0e, 0x13);

fn as_rgb(c: Color32) -> Rgb {
    Rgb(c.r(), c.g(), c.b())
}

/// The colour, lightened until it can be read on smoked glass.
fn bright(c: Color32) -> Color32 {
    (0_u8..20)
        .map(|i| c.lerp_to_gamma(Color32::WHITE, f32::from(i) / 20.0))
        .find(|c| as_rgb(*c).contrast(as_rgb(SMOKE[0])) >= 6.0)
        .unwrap_or(Color32::WHITE)
}

/// The colour, darkened until it can be read on white.
fn readable(c: Color32) -> Color32 {
    let dark = Color32::from_rgb(0x12, 0x08, 0x18);
    (0_u8..20)
        .map(|i| c.lerp_to_gamma(dark, f32::from(i) / 20.0))
        .find(|c| as_rgb(*c).contrast(Rgb(255, 255, 255)) >= 5.0)
        .unwrap_or(dark)
}

/// A folder in the theme's gradient.
pub fn folder(p: &Painter, center: Pos2, height: f32, open: bool, colors: [Color32; 2]) {
    let w = height * 1.22;
    let r = Rect::from_center_size(center, vec2(w, height));
    let round = height * 0.13;
    let dir = vec2(1.0, 0.6);
    let dim = colors.map(|c| c.lerp_to_gamma(Color32::from_rgb(0x40, 0x10, 0x30), 0.35));
    let tab = Rect::from_min_size(r.min, vec2(w * 0.46, height * 0.5));
    paint::gradient(p, tab, round, dim, dir);
    let back = r.with_min_y(r.top() + height * 0.15);
    let back = if open {
        back.with_max_x(r.right() - w * 0.06)
    } else {
        back
    };
    paint::gradient(p, back, round, dim, dir);
    // The front leaf leans out when the folder is open.
    let top = r.top() + height * if open { 0.4 } else { 0.3 };
    let (lean, out) = if open {
        (w * 0.15, w * 0.1)
    } else {
        (0.0, 0.0)
    };
    let leaf = [
        pos2(r.left() + lean, top),
        pos2(r.right() + out, top),
        pos2(r.right() - lean + out, r.bottom()),
        r.left_bottom(),
    ];
    let bright = [colors[0].lerp_to_gamma(Color32::WHITE, 0.12), colors[1]];
    paint::gradient_shape(p, &paint::rounded_polygon(&leaf, round), bright, dir);
    let light = Stroke::new((height * 0.03).max(0.6), Color32::from_white_alpha(90));
    let (from, to) = (leaf[0] + vec2(round, 0.4), leaf[1] + vec2(-round, 0.4));
    p.line_segment([from, to], light);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_well_formed() {
        assert!(KINDS.len() > 80, "{}", KINDS.len());
        for e in ["md", "txt", "rs", "json", "ts", "py", "dockerfile"] {
            assert!(KINDS.contains_key(e), "{e}");
        }
        for line in TABLE.lines().filter(|l| !l.starts_with('#')) {
            assert_eq!(line.split('|').count(), 4, "{line}");
        }
    }

    #[test]
    fn labels_can_be_read_by_day_and_by_night() {
        for (e, [a, b]) in KINDS.iter() {
            let day = as_rgb(readable(*b)).contrast(Rgb(255, 255, 255));
            let night = as_rgb(NIGHT_INK).contrast(as_rgb(bright(*a)));
            assert!(day >= 4.5 && night >= 4.5, "{e}: {day} {night}");
        }
    }

    #[test]
    fn tags_come_from_the_name() {
        assert_eq!(tag("a.tar.GZ"), "gz");
        assert_eq!(tag(".gitignore"), "gitignore");
        assert_eq!(tag("Dockerfile"), "dockerfile");
        assert_eq!(tag("noext"), "txt");
    }
}
