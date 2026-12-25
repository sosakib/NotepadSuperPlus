//! The drawings themselves, as SVG.

use crate::curve::{pill, plus, rect, scribble, smooth};
use crate::motifs::motif;
use crate::{Kind, Look};
use std::fmt::Write;
use ttf_parser::{Face, OutlineBuilder, Tag};

const FONT: &[u8] = include_bytes!("../../../crates/nsp-app/assets/fonts/Inter.ttf");

struct Outline {
    d: String,
    x: f32,
    y: f32,
    k: f32,
}

impl Outline {
    fn at(&self, x: f32, y: f32) -> String {
        format!("{:.2} {:.2}", self.x + x * self.k, self.y - y * self.k)
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.d, "M{}", self.at(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.d, "L{}", self.at(x, y));
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        let _ = write!(self.d, "Q{} {}", self.at(a, b), self.at(x, y));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let (p, q, r) = (self.at(a, b), self.at(c, d), self.at(x, y));
        let _ = write!(self.d, "C{p} {q} {r}");
    }
    fn close(&mut self) {
        self.d.push('Z');
    }
}

/// Text as a path, centred on `(cx, cy)` and no wider than `max`. Paths look the same
/// everywhere, whatever fonts a computer has.
fn label(text: &str, cx: f32, cy: f32, size: f32, max: f32, weight: f32) -> String {
    let mut face = Face::parse(FONT, 0).expect("the bundled font is valid");
    face.set_variation(Tag::from_bytes(b"wght"), weight);
    face.set_variation(Tag::from_bytes(b"opsz"), 32.0);
    let em = f32::from(face.units_per_em());
    let track = -0.02 * em;
    let glyphs: Vec<_> = text.chars().filter_map(|c| face.glyph_index(c)).collect();
    let advance = |g| f32::from(face.glyph_hor_advance(g).unwrap_or(0)) + track;
    let width: f32 = glyphs.iter().map(|&g| advance(g)).sum::<f32>() - track;
    let k = (size / em).min(max / width);
    // Centred on the height of a small x, which is where the weight of these words is.
    let x_height = f32::from(face.x_height().unwrap_or(1000));
    let mut o = Outline {
        d: String::new(),
        x: cx - width * k / 2.0,
        y: cy + x_height * k * 0.56,
        k,
    };
    for g in glyphs {
        face.outline_glyph(g, &mut o);
        o.x += advance(g) * k;
    }
    o.d
}

/// What differs between the app icon by day and by night.
struct Mark {
    /// The tile, from the upper left to the lower right.
    tile: [&'static str; 4],
    /// Light on the tile: its colour, and how strong it is. Upper left, then lower right.
    glow: [(&'static str, f32); 2],
    /// The light that runs around the edge, from the upper left to the lower right.
    rim: [(&'static str, f32); 5],
    /// How far that light reaches into the glass.
    bloom: f32,
    /// How much of it is left where the icon is small.
    small_rim: f32,
    page: [&'static str; 2],
    /// The page where the icon is small, and has to stand out by itself.
    small_page: [&'static str; 2],
    /// The line around the page.
    edge: [f32; 2],
    behind: f32,
    ring: [&'static str; 2],
    hole: &'static str,
    ink: [&'static str; 3],
    cross: [&'static str; 2],
    /// Printed lines, and how much they show.
    lines: (&'static str, f32),
    /// Ink that shines.
    shine: f32,
    shadow: (&'static str, f32),
}

const DAY: Mark = Mark {
    tile: ["#ffb54a", "#ff6f4b", "#ee3d7c", "#9a2bb8"],
    glow: [("#fff0c4", 0.70), ("#4a1bb0", 0.55)],
    rim: [
        ("#ffffff", 0.95),
        ("#fff3d6", 0.55),
        ("#ffd9ec", 0.30),
        ("#e3c6ff", 0.55),
        ("#d8f3ff", 0.85),
    ],
    bloom: 0.42,
    small_rim: 0.35,
    page: ["#ffffff", "#ffeee9"],
    small_page: ["#ffffff", "#fff3ef"],
    edge: [1.0, 0.55],
    behind: 0.30,
    ring: ["#ffffff", "#ffe9e2"],
    hole: "#d8405f",
    ink: ["#ff8a3a", "#f6466f", "#c22fa6"],
    cross: ["#f0407c", "#8a2bd0"],
    lines: ("#ef4a72", 0.26),
    shine: 0.0,
    shadow: ("#7a1048", 0.46),
};

const NIGHT: Mark = Mark {
    tile: ["#343842", "#1d2028", "#12141a", "#0b0c11"],
    glow: [("#aeb9d2", 0.30), ("#ff4f7d", 0.30)],
    rim: [
        ("#a6f1ff", 1.0),
        ("#ffffff", 0.75),
        ("#cdb4ff", 0.45),
        ("#ffb0d8", 0.75),
        ("#ffe2b0", 0.95),
    ],
    bloom: 0.72,
    small_rim: 0.62,
    page: ["#3f4452", "#1f212a"],
    small_page: ["#555b6d", "#3a3e4c"],
    edge: [0.80, 0.16],
    behind: 0.07,
    ring: ["#ffffff", "#b4bacb"],
    hole: "#0a0b10",
    ink: ["#ffb65c", "#ff5f78", "#d76bff"],
    cross: ["#ff6a7a", "#c45cff"],
    lines: ("#dfe4f5", 0.26),
    shine: 0.55,
    shadow: ("#000000", 0.62),
};

/// A gradient with evenly spread colours.
fn stops<'a>(colors: impl ExactSizeIterator<Item = (&'a str, f32)>) -> String {
    let last = (colors.len() - 1).max(1) as f32;
    colors
        .enumerate()
        .fold(String::new(), |mut s, (i, (c, a))| {
            let at = i as f32 / last;
            let _ = write!(
                s,
                "<stop offset='{at:.3}' stop-color='{c}' stop-opacity='{a}'/>"
            );
            s
        })
}

fn solid(colors: &[&str]) -> String {
    stops(colors.iter().map(|c| (*c, 1.0)))
}

/// The app icon: a pad with a handwritten line and a plus, on a tile of glass. By day the
/// evening sky is behind the glass, by night the glass is smoked and the ink shines.
pub fn app(size: u32, margin: bool, look: Look) -> String {
    let m = match look {
        Look::Light => &DAY,
        Look::Dark => &NIGHT,
    };
    let small = size <= 48;
    let pixel = 1024.0 / size as f32;
    let x = match (margin, small) {
        (true, false) => 100.0,
        (false, false) => 24.0,
        // An edge between two pixels is a smudge.
        (true, true) => (100.0 / pixel).floor() * pixel,
        (false, true) => 0.0,
    };
    let s = 1024.0 - 2.0 * x;
    let k = s / 976.0;
    let tile = rect(x, x, s, s, s * 0.216);
    let things = if small {
        small_pad(m, x, size)
    } else {
        let pad = pad(m);
        format!("<g transform='translate(512 512) scale({k}) translate(-512 -512)'>{pad}</g>")
    };
    // It lies on the edge and only its inner half is seen. One pixel is left of it.
    let line = if small {
        pixel * 2.0
    } else {
        pixel.max(5.5) * 2.0
    };
    let light = if small {
        String::new()
    } else {
        format!(
            "<path d='{tile}' stroke-width='130' opacity='{}' filter='url(#wide)'/>
             <path d='{tile}' stroke-width='46' opacity='{}' filter='url(#near)'/>",
            m.bloom * 0.55,
            m.bloom
        )
    };
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}' viewBox='0 0 1024 1024'>
<defs>
  <linearGradient id='tile' x1='.1' y1='0' x2='.86' y2='1'>{sky}</linearGradient>
  <radialGradient id='first' cx='.18' cy='.04' r='.78'><stop offset='0' stop-color='{g0}' stop-opacity='{a0}'/><stop offset='1' stop-color='{g0}' stop-opacity='0'/></radialGradient>
  <radialGradient id='last' cx='.94' cy='1.02' r='.74'><stop offset='0' stop-color='{g1}' stop-opacity='{a1}'/><stop offset='1' stop-color='{g1}' stop-opacity='0'/></radialGradient>
  <linearGradient id='rim' gradientUnits='userSpaceOnUse' x1='{x}' y1='{x}' x2='{e}' y2='{e}'>{rim}</linearGradient>
  <linearGradient id='page' x1='.15' y1='0' x2='.8' y2='1'>{page}</linearGradient>
  <linearGradient id='edge' x1='.1' y1='0' x2='.8' y2='1'><stop offset='0' stop-color='#fff' stop-opacity='{e0}'/><stop offset='.5' stop-color='#fff' stop-opacity='{e1}'/><stop offset='1' stop-color='#fff' stop-opacity='{e1}'/></linearGradient>
  <linearGradient id='ring' x1='0' y1='0' x2='0' y2='1'>{ring}</linearGradient>
  <linearGradient id='ink' gradientUnits='userSpaceOnUse' x1='330' y1='380' x2='700' y2='500'>{ink}</linearGradient>
  <linearGradient id='cross' x1='.1' y1='0' x2='.85' y2='1'>{cross}</linearGradient>
  <filter color-interpolation-filters='sRGB' id='wide' x='-.3' y='-.3' width='1.6' height='1.6'><feGaussianBlur stdDeviation='34'/></filter>
  <filter color-interpolation-filters='sRGB' id='near' x='-.3' y='-.3' width='1.6' height='1.6'><feGaussianBlur stdDeviation='10'/></filter>
  <filter color-interpolation-filters='sRGB' id='glow' x='-.5' y='-.5' width='2' height='2'><feGaussianBlur stdDeviation='22'/></filter>
  <clipPath id='all'><path d='{tile}'/></clipPath>
</defs>
<path d='{tile}' fill='url(#tile)'/>
<path d='{tile}' fill='url(#first)'/>
<path d='{tile}' fill='url(#last)'/>
{things}
<g clip-path='url(#all)' fill='none' stroke='url(#rim)'>
  {light}
  <path d='{tile}' stroke-width='{line}' stroke-opacity='{sharp}'/>
</g>
</svg>",
        sharp = if small { m.small_rim } else { 1.0 },
        sky = solid(&m.tile),
        g0 = m.glow[0].0,
        a0 = m.glow[0].1,
        g1 = m.glow[1].0,
        a1 = m.glow[1].1,
        e = x + s,
        rim = stops(m.rim.into_iter()),
        page = solid(&m.page),
        e0 = m.edge[0],
        e1 = m.edge[1],
        ring = solid(&m.ring),
        ink = solid(&m.ink),
        cross = solid(&m.cross),
    )
}

fn pad(m: &Mark) -> String {
    let (x, y, w, h, r) = (246.0, 236.0, 532.0, 612.0, 84.0);
    let page = rect(x, y, w, h, r);
    let (mut holes, mut rings) = (String::new(), String::new());
    for i in 0..4 {
        let at = x + w * (i as f32 + 1.0) / 5.0;
        let _ = write!(holes, "<circle cx='{at}' cy='294' r='24'/>");
        rings += &pill(at - 13.0, 182.0, 26.0, 122.0);
    }
    let line = scribble(346.0, 446.0, 336.0, 122.0);
    let lines = pill(330.0, 584.0, 252.0, 30.0) + &pill(330.0, 654.0, 148.0, 30.0);
    let cross = plus(646.0, 716.0, 96.0, 56.0);
    let (dark, shade) = m.shadow;
    let ink = "fill='none' stroke='url(#ink)' stroke-linecap='round' stroke-linejoin='round'";
    let shine = if m.shine > 0.0 {
        format!(
            "<g opacity='{}' filter='url(#glow)'><path d='{line}' {ink} stroke-width='34'/><path d='{cross}' fill='url(#cross)'/></g>",
            m.shine
        )
    } else {
        String::new()
    };
    format!(
        "<clipPath id='sheet'><path d='{page}'/></clipPath>
         <g transform='rotate(-9 512 560)'>
           <path d='{page}' fill='#fff' fill-opacity='{behind}'/>
           <path d='{page}' fill='none' stroke='url(#edge)' stroke-opacity='.75' stroke-width='10' clip-path='url(#sheet)'/>
         </g>
         <path d='{page}' fill='{dark}' opacity='{shade}' filter='url(#wide)' transform='translate(0 34)'/>
         <path d='{page}' fill='{dark}' opacity='{close}' filter='url(#near)' transform='translate(0 8)'/>
         <path d='{page}' fill='url(#page)'/>
         <g clip-path='url(#sheet)' fill='none' stroke='url(#edge)'>
           <path d='{page}' stroke-width='36' opacity='.34' filter='url(#near)'/>
           <path d='{page}' stroke-width='10'/>
         </g>
         <g fill='{hole}'>{holes}</g>
         <path d='{rings}' fill='{dark}' opacity='{close}' filter='url(#near)' transform='translate(0 8)'/>
         <path d='{rings}' fill='url(#ring)'/>
         {shine}
         <path d='{lines}' fill='{lc}' fill-opacity='{la}'/>
         <path d='{line}' {ink} stroke-width='25'/>
         <path d='{cross}' fill='url(#cross)'/>",
        behind = m.behind,
        close = shade * 0.6,
        hole = m.hole,
        lc = m.lines.0,
        la = m.lines.1,
    )
}

/// 48 pixels and less: bigger shapes, nothing that would blur, and every edge on a pixel.
fn small_pad(m: &Mark, inset: f32, size: u32) -> String {
    let pixel = 1024.0 / size as f32;
    let s = 1024.0 - 2.0 * inset;
    // Parts of the tile, moved to the next pixel.
    let at = |k: f32| ((inset + s * k) / pixel).round() * pixel;
    let long = |k: f32| (s * k / pixel).round().max(1.0) * pixel;
    let (x, y, w, h) = (at(0.19), at(0.14), long(0.62), long(0.72));
    let page = rect(x, y, w, h, s * 0.10);
    let gap = long(0.11);
    let thick = long(0.075);
    let first = y + long(0.14);
    let bars = [
        pill(x + gap, first, w - 2.0 * gap, thick),
        pill(x + gap, first + thick + long(0.06), long(0.2), thick),
    ];
    // Its arms are an even number of pixels longer than it is thick, so it sits on the grid,
    // and it stays on the page: on the tile it would be lost.
    let bold = long(0.1);
    let side = bold + 2.0 * long(0.115);
    let (right, low) = (x + w - long(0.055), y + h - long(0.055));
    let cross = plus(right - side / 2.0, low - side / 2.0, side / 2.0, bold);
    format!(
        "<linearGradient id='small' x1='0' y1='0' x2='0' y2='1'>{fill}</linearGradient>
         <path d='{page}' fill='url(#small)'/>
         <path d='{}' fill='url(#ink)'/>
         <path d='{}' fill='{}' fill-opacity='{}'/>
         <path d='{cross}' fill='url(#cross)'/>",
        bars[0],
        bars[1],
        m.lines.0,
        m.lines.1 * 1.9,
        fill = solid(&m.small_page),
    )
}

fn channels(hex: &str) -> [f32; 3] {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).expect("a colour");
    [(n >> 16) & 255, (n >> 8) & 255, n & 255].map(|c| c as f32)
}

fn blend(a: &str, b: &str, t: f32) -> String {
    let (a, b) = (channels(a), channels(b));
    let c: Vec<_> = a
        .iter()
        .zip(b)
        .map(|(a, b)| (a + (b - a) * t).round() as u8)
        .collect();
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn luminance(hex: &str) -> f32 {
    let f = |c: f32| {
        let c = c / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = channels(hex).map(f);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// The colour, darkened until it can be read on white.
fn readable(hex: &str) -> String {
    (0..100)
        .map(|i| blend(hex, "#120818", i as f32 / 100.0))
        .find(|c| 1.05 / (luminance(c) + 0.05) >= 5.0)
        .unwrap_or_else(|| "#120818".into())
}

/// The colour, lightened until it can be read on smoked glass.
fn bright(hex: &str) -> String {
    (0..100)
        .map(|i| blend(hex, "#ffffff", i as f32 / 100.0))
        .find(|c| (luminance(c) + 0.05) / (luminance(SMOKE[0]) + 0.05) >= 6.0)
        .unwrap_or_else(|| "#ffffff".into())
}

/// Smoked glass, from the lit corner to the far one.
const SMOKE: [&str; 2] = ["#343843", "#14161c"];

/// What stands on the label.
fn caption(ext: &str) -> String {
    match ext {
        "dockerfile" => "docker".into(),
        "gitignore" | "gitattributes" => ".git".into(),
        "editorconfig" => ".editor".into(),
        "properties" => ".props".into(),
        "markdown" => ".mark".into(),
        e => format!(".{e}"),
    }
}

/// The colours of one file icon.
struct Page {
    fill: [String; 2],
    /// The light on the upper left, and how strong it is.
    sheen: (String, f32),
    rim: [(String, f32); 3],
    fold: [String; 2],
    /// The symbol, and the handwriting with its strength.
    motif: String,
    hand: (String, f32),
    label: [String; 2],
    /// The line around the label.
    line: (String, f32),
    word: [String; 2],
    shadow: (String, f32),
}

impl Page {
    fn new(k: &Kind, look: Look) -> Self {
        let [a, b] = k.colors;
        let white = || "#ffffff".to_owned();
        match look {
            Look::Light => Self {
                fill: [a.into(), b.into()],
                sheen: (white(), 0.55),
                rim: [(white(), 0.95), (white(), 0.12), (white(), 0.45)],
                fold: [white(), blend("#ffffff", a, 0.5)],
                motif: white(),
                hand: (white(), 0.5),
                label: [white(), blend("#ffffff", a, 0.14)],
                line: (white(), 0.0),
                word: [readable(&blend(a, b, 0.6)), readable(b)],
                shadow: (blend(b, "#120818", 0.55), 0.38),
            },
            Look::Dark => {
                let (lit, deep) = (bright(a), bright(&blend(a, b, 0.55)));
                Self {
                    fill: [blend(SMOKE[0], a, 0.16), blend(SMOKE[1], b, 0.10)],
                    sheen: (a.into(), 0.34),
                    rim: [
                        (blend(&lit, "#ffffff", 0.45), 1.0),
                        (deep.clone(), 0.35),
                        (lit.clone(), 0.85),
                    ],
                    fold: [blend(a, "#ffffff", 0.35), b.into()],
                    motif: lit.clone(),
                    hand: (lit.clone(), 0.42),
                    label: [blend("#23262f", a, 0.06), blend("#0d0e13", b, 0.06)],
                    line: (lit.clone(), 0.7),
                    word: [blend(&lit, "#ffffff", 0.25), deep],
                    shadow: ("#000000".into(), 0.5),
                }
            }
        }
    }
}

/// A file: a page with a turned corner, and a label that says which kind. By day the page
/// has the colours of its family, by night it is smoked glass and the colours are light.
pub fn file(k: &Kind, size: u32, look: Look) -> String {
    let text = caption(k.extension);
    if size <= 24 {
        return small_file(&text, k, size, look);
    }
    let c = Page::new(k, look);
    let compact = size <= 48;
    // The page, with the corner cut off for the fold.
    let (l, t, r, bt, f) = (46.0, 10.0, 210.0, 232.0, 54.0);
    let page = smooth(&[
        (l, t, 25.0),
        (r - f, t, 14.0),
        (r, t + f, 14.0),
        (r, bt, 25.0),
        (l, bt, 25.0),
    ]);
    let fold = smooth(&[(r - f, t, 7.0), (r, t + f, 7.0), (r - f, t + f, 17.0)]);
    let (ph, py, fs) = if compact {
        (88.0, 138.0, 68.0)
    } else {
        (70.0, 146.0, 52.0)
    };
    let wide = text.chars().count() as f32;
    let pw = if compact {
        228.0
    } else {
        (wide * 30.0 + 44.0).clamp(188.0, 228.0)
    };
    let (px, pr) = (128.0 - pw / 2.0, ph * 0.32);
    let word = label(&text, 128.0, py + ph / 2.0, fs, pw - 28.0, 780.0);
    let marks = if compact {
        String::new()
    } else {
        format!(
            "<g transform='translate(68 34) scale(1.9)' fill='none' stroke='{}' color='{}' stroke-width='2.1' stroke-linecap='round' stroke-linejoin='round'>{}</g>
             <path d='{}' fill='none' stroke='{}' stroke-opacity='{}' stroke-width='5.4' stroke-linecap='round' stroke-linejoin='round'/>",
            c.motif,
            c.motif,
            motif(k.family),
            scribble(76.0, 113.0, 100.0, 30.0),
            c.hand.0,
            c.hand.1,
        )
    };
    let pill = rect(px, py, pw, ph, pr);
    let pixel = 256.0 / size as f32;
    let rim = stops(c.rim.iter().map(|(c, a)| (c.as_str(), *a)));
    let (dark, shade) = &c.shadow;
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}' viewBox='0 0 256 256'>
<defs>
  <linearGradient id='g' x1='.1' y1='0' x2='.8' y2='1'>{fill}</linearGradient>
  <radialGradient id='s' cx='.08' cy='0' r='.85'><stop offset='0' stop-color='{sc}' stop-opacity='{sa}'/><stop offset='1' stop-color='{sc}' stop-opacity='0'/></radialGradient>
  <linearGradient id='e' gradientUnits='userSpaceOnUse' x1='{l}' y1='{t}' x2='{r}' y2='{bt}'>{rim}</linearGradient>
  <linearGradient id='f' x1='0' y1='1' x2='.8' y2='.2'>{turn}</linearGradient>
  <linearGradient id='p' x1='0' y1='0' x2='0' y2='1'>{pill_fill}</linearGradient>
  <linearGradient id='t' x1='0' y1='0' x2='1' y2='.6'>{word_fill}</linearGradient>
  <filter color-interpolation-filters='sRGB' id='b' x='-.3' y='-.3' width='1.6' height='1.7'><feGaussianBlur stdDeviation='6'/></filter>
  <filter color-interpolation-filters='sRGB' id='c' x='-.3' y='-.5' width='1.6' height='2.2'><feGaussianBlur stdDeviation='4.5'/></filter>
  <clipPath id='k'><path d='{page}'/></clipPath>
  <clipPath id='l'><path d='{pill}'/></clipPath>
</defs>
<path d='{page}' fill='{dark}' opacity='{shade}' filter='url(#b)' transform='translate(0 8)'/>
<path d='{page}' fill='url(#g)'/>
<path d='{page}' fill='url(#s)'/>
<g clip-path='url(#k)'>
  <path d='{fold}' fill='{dark}' opacity='.45' filter='url(#c)' transform='translate(-5 7)'/>
  <g fill='none' stroke='url(#e)'>
    <path d='{page}' stroke-width='16' opacity='.45' filter='url(#c)'/>
    <path d='{page}' stroke-width='{line}'/>
  </g>
</g>
<path d='{fold}' fill='url(#f)'/>
{marks}
<path d='{pill}' fill='{dark}' opacity='.5' filter='url(#c)' transform='translate(0 6)'/>
<path d='{pill}' fill='url(#p)'/>
<path d='{pill}' fill='none' stroke='{lc}' stroke-opacity='{la}' stroke-width='{line}' clip-path='url(#l)'/>
<path d='{word}' fill='url(#t)'/>
</svg>",
        fill = solid(&[&c.fill[0], &c.fill[1]]),
        sc = c.sheen.0,
        sa = c.sheen.1,
        turn = solid(&[&c.fold[0], &c.fold[1]]),
        pill_fill = solid(&[&c.label[0], &c.label[1]]),
        word_fill = solid(&[&c.word[0], &c.word[1]]),
        line = (pixel * 1.8).max(3.6),
        lc = c.line.0,
        la = c.line.1,
    )
}

/// 16 to 24 pixels: a page and a word, on the pixel grid.
fn small_file(text: &str, k: &Kind, size: u32, look: Look) -> String {
    let c = Page::new(k, look);
    let word: String = text.trim_start_matches('.').chars().take(5).collect();
    let page = smooth(&[
        (2.0, 0.0, 2.6),
        (14.5, 0.0, 0.6),
        (20.0, 5.5, 0.6),
        (20.0, 24.0, 2.6),
        (2.0, 24.0, 2.6),
    ]);
    let tall = if word.chars().count() <= 2 {
        13.0
    } else {
        12.0
    };
    let path = label(&word, 12.0, 15.4, tall, 21.6, 800.0);
    let pill = rect(0.0, 9.0, 24.0, 12.0, 3.2);
    // By night the page and the label need a line, or they are lost on a dark window.
    let lines = match look {
        Look::Light => String::new(),
        Look::Dark => format!(
            "<path d='{page}' fill='none' stroke='{0}' stroke-opacity='.75' stroke-width='{1}' clip-path='url(#k)'/>",
            c.rim[2].0,
            48.0 / size as f32,
        ),
    };
    let (label_fill, ink) = match look {
        Look::Light => ("#ffffff".to_owned(), c.word[1].clone()),
        // The word is too small to shine. The label shines instead.
        Look::Dark => (c.motif.clone(), "#0d0e13".to_owned()),
    };
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}' viewBox='0 0 24 24'>
<defs>
  <linearGradient id='g' x1='.1' y1='0' x2='.8' y2='1'>{fill}</linearGradient>
  <clipPath id='k'><path d='{page}'/></clipPath>
</defs>
<path d='{page}' fill='url(#g)'/>
{lines}
<path d='M14.5 0L20 5.5H16a1.5 1.5 0 0 1 -1.5 -1.5Z' fill='{fold}' fill-opacity='.8'/>
<path d='{pill}' fill='{label_fill}'/>
<path d='{path}' fill='{ink}'/>
</svg>",
        fill = solid(&[&c.fill[0], &c.fill[1]]),
        fold = match look {
            Look::Light => "#ffffff",
            Look::Dark => &c.motif,
        },
    )
}
