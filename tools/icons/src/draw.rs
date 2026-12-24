//! The drawings themselves, as SVG.

use crate::Kind;
use crate::motifs::motif;
use std::fmt::Write;
use ttf_parser::{Face, OutlineBuilder, Tag};

const FONT: &[u8] = include_bytes!("../../../crates/nsp-app/assets/fonts/Inter.ttf");

/// Handwriting: what is on the page of the app icon, and faintly on every file.
const SCRIBBLE: &str = "M0 14 C8 -4 20 -6 22 8 C24 22 10 26 12 12 C14 -2 34 -8 38 6 C41 18 30 24 32 12 \
     C34 0 52 -6 57 6 C61 16 52 22 54 12 C57 0 72 -2 78 8 C82 15 90 14 98 8";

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

/// A rounded square whose corners start gently, as on phones, not with a plain arc.
fn squircle(x: f32, y: f32, s: f32) -> String {
    const REACH: f32 = 0.295;
    const POWER: f32 = 2.0 / 2.75;
    let (e, mut d) = (s * REACH, String::new());
    let corners = [
        (x + s - e, y + e, 1.0, -1.0),
        (x + s - e, y + s - e, 1.0, 1.0),
        (x + e, y + s - e, -1.0, 1.0),
        (x + e, y + e, -1.0, -1.0),
    ];
    for (i, (cx, cy, sx, sy)) in corners.into_iter().enumerate() {
        for j in 0..=40 {
            let a = j as f32 / 40.0 * std::f32::consts::FRAC_PI_2;
            // Every second corner runs the other way round.
            let (u, v) = if i % 2 == 0 {
                (a.sin(), a.cos())
            } else {
                (a.cos(), a.sin())
            };
            let at = (
                cx + sx * e * u.max(0.0).powf(POWER),
                cy + sy * e * v.max(0.0).powf(POWER),
            );
            let _ = write!(
                d,
                "{}{:.2} {:.2}",
                if d.is_empty() { 'M' } else { 'L' },
                at.0,
                at.1
            );
        }
    }
    d + "Z"
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> String {
    format!(
        "M{} {y}h{}a{r} {r} 0 0 1 {r} {r}v{}a{r} {r} 0 0 1 -{r} {r}h-{}a{r} {r} 0 0 1 -{r} -{r}v-{}a{r} {r} 0 0 1 {r} -{r}Z",
        x + r,
        w - 2.0 * r,
        h - 2.0 * r,
        w - 2.0 * r,
        h - 2.0 * r
    )
}

/// A plus with round ends.
fn plus(cx: f32, cy: f32, arm: f32, thick: f32) -> String {
    let (a, r) = (arm, thick / 2.0);
    format!(
        "M{} {}a{r} {r} 0 0 1 {thick} 0V{}H{}a{r} {r} 0 0 1 0 {thick}H{}V{}a{r} {r} 0 0 1 -{thick} 0V{}H{}a{r} {r} 0 0 1 0 -{thick}H{}Z",
        cx - r,
        cy - a + r,
        cy - r,
        cx + a - r,
        cx + r,
        cy + a - r,
        cy + r,
        cx - a + r,
        cx - r,
    )
}

/// The app icon: a page with a handwritten line, and a plus cut out of it, with the
/// evening light behind showing through.
pub fn app(size: u32, margin: bool) -> String {
    let small = size <= 48;
    let (x, s) = if margin {
        (100.0, 824.0)
    } else {
        (24.0, 976.0)
    };
    let k = s / 976.0;
    let tile = squircle(x, x, s);
    let (paper, cross, back, marks) = if small {
        // Bigger shapes and nothing that would blur.
        let paper = rounded(236.0, 196.0, 552.0, 648.0, 104.0) + &plus(630.0, 672.0, 128.0, 84.0);
        let marks = format!(
            "<path d='{}' fill='url(#ink)'/>",
            rounded(336.0, 336.0, 352.0, 80.0, 40.0) + &rounded(336.0, 476.0, 208.0, 80.0, 40.0)
        );
        (paper, plus(630.0, 672.0, 128.0, 84.0), String::new(), marks)
    } else {
        let mut paper = rounded(256.0, 232.0, 512.0, 612.0, 92.0) + &plus(634.0, 706.0, 90.0, 50.0);
        // The rings of the pad, each in a slot of its own.
        let mut rings = String::new();
        for i in 0..4 {
            let x = 256.0 + 512.0 * (i as f32 + 1.0) / 5.0;
            let _ = write!(paper, "M{} 232v37a25 25 0 0 0 50 0v-37Z", x - 25.0);
            rings += &rounded(x - 13.0, 184.0, 26.0, 98.0, 13.0);
        }
        let sheet = rounded(256.0, 232.0, 512.0, 612.0, 92.0);
        let back = format!(
            "<g transform='rotate(-10 512 560)'>
               <path d='{sheet}' fill='#fff' fill-opacity='.30'/>
               <path d='{}' fill='none' stroke='url(#rim)' stroke-width='5'/>
             </g>",
            rounded(258.5, 234.5, 507.0, 607.0, 90.0),
        );
        let marks = format!(
            "<path d='{rings}' fill='#8a1450' fill-opacity='.4' filter='url(#near)' transform='translate(0 6)'/>
             <path d='{rings}' fill='url(#page)'/>
             <path d='{SCRIBBLE}' transform='translate(340 402) scale(3.45 4.1)' fill='none' stroke='url(#ink)' stroke-width='6.6' stroke-linecap='round' stroke-linejoin='round'/>
             <path d='{}' fill='url(#ink)' fill-opacity='.30'/>",
            rounded(340.0, 556.0, 236.0, 28.0, 14.0) + &rounded(340.0, 624.0, 136.0, 28.0, 14.0)
        );
        (paper, plus(634.0, 706.0, 90.0, 50.0), back, marks)
    };
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}' viewBox='0 0 1024 1024'>
<defs>
  <linearGradient id='tile' x1='.12' y1='0' x2='.82' y2='1'>
    <stop offset='0' stop-color='#ffb347'/><stop offset='.42' stop-color='#ff6b4a'/><stop offset='.78' stop-color='#ec3a7d'/><stop offset='1' stop-color='#a42bb0'/>
  </linearGradient>
  <radialGradient id='sun' cx='.2' cy='.06' r='.75'><stop offset='0' stop-color='#fff1c9' stop-opacity='.75'/><stop offset='1' stop-color='#ffd08a' stop-opacity='0'/></radialGradient>
  <radialGradient id='dusk' cx='.95' cy='1.02' r='.7'><stop offset='0' stop-color='#5a1fb0' stop-opacity='.55'/><stop offset='1' stop-color='#5a1fb0' stop-opacity='0'/></radialGradient>
  <linearGradient id='edge' x1='0' y1='0' x2='0' y2='1'><stop offset='0' stop-color='#fff' stop-opacity='.65'/><stop offset='.35' stop-color='#fff' stop-opacity='.08'/><stop offset='1' stop-color='#fff' stop-opacity='.18'/></linearGradient>
  <linearGradient id='page' x1='.2' y1='0' x2='.75' y2='1'><stop offset='0' stop-color='#fff'/><stop offset='1' stop-color='#fff0ea'/></linearGradient>
  <linearGradient id='ink' x1='0' y1='0' x2='1' y2='.6'><stop offset='0' stop-color='#ff7a3d'/><stop offset='1' stop-color='#e0317f'/></linearGradient>
  <linearGradient id='cross' x1='.1' y1='0' x2='.8' y2='1'><stop offset='0' stop-color='#f0407c'/><stop offset='1' stop-color='#8f2bc4'/></linearGradient>
  <linearGradient id='rim' x1='0' y1='0' x2='1' y2='1'><stop offset='0' stop-color='#fff' stop-opacity='.85'/><stop offset='.6' stop-color='#fff' stop-opacity='.12'/></linearGradient>
  <filter id='shadow' x='-.3' y='-.2' width='1.6' height='1.6'><feGaussianBlur stdDeviation='30'/></filter>
  <filter id='near' x='-.2' y='-.2' width='1.4' height='1.4'><feGaussianBlur stdDeviation='7'/></filter>
  <clipPath id='all'><path d='{tile}'/></clipPath>
</defs>
<path d='{tile}' fill='url(#tile)'/>
<path d='{tile}' fill='url(#sun)'/>
<path d='{tile}' fill='url(#dusk)'/>
<g clip-path='url(#all)'>
  <path d='{tile}' fill='none' stroke='url(#edge)' stroke-width='{rim}'/>
</g>
<g transform='translate(512 512) scale({k}) translate(-512 -512)'>
  {back}
  <path d='{paper}' fill-rule='evenodd' fill='#8a1450' fill-opacity='.42' filter='url(#shadow)' transform='translate(0 30)'/>
  <path d='{paper}' fill-rule='evenodd' fill='#8a1450' fill-opacity='.25' filter='url(#near)' transform='translate(0 7)'/>
  <path d='{cross}' fill='url(#cross)'/>
  <path d='{paper}' fill-rule='evenodd' fill='url(#page)'/>
  {marks}
</g>
</svg>",
        rim = if small { 0 } else { 10 },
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

/// A file: a coloured page with a turned corner, and a white label that says which kind.
pub fn file(k: &Kind, size: u32) -> String {
    let [a, b] = k.colors;
    let text = caption(k.extension);
    let ink = [readable(&blend(a, b, 0.6)), readable(b)];
    let deep = blend(b, "#120818", 0.55);
    if size <= 24 {
        return small_file(&text, a, b, &ink, size);
    }
    let compact = size <= 48;
    // The page, with the corner cut off for the fold.
    let (l, t, r, bt, rad, f) = (46.0, 10.0, 210.0, 232.0, 28.0, 56.0);
    let page = format!(
        "M{} {t}H{}Q{} {t} {} {}L{} {}Q{r} {} {r} {}V{}a{rad} {rad} 0 0 1 -{rad} {rad}H{}a{rad} {rad} 0 0 1 -{rad} -{rad}V{}a{rad} {rad} 0 0 1 {rad} -{rad}Z",
        l + rad,
        r - f - 8.0,
        r - f + 1.0,
        r - f + 8.0,
        t + 6.0,
        r - 6.0,
        t + f - 8.0,
        t + f - 1.0,
        t + f + 8.0,
        bt - rad,
        l + rad,
        t + rad,
    );
    let fold = format!(
        "M{0} {1}V{2}a20 20 0 0 0 20 20H{3}Q{4} {5} {6} {7}L{8} {9}Q{0} {t} {0} {1}Z",
        r - f - 2.0,
        t + 6.0,
        t + f - 18.0,
        r - 6.0,
        r - 1.0,
        t + f + 1.0,
        r - 6.0,
        t + f - 6.0,
        r - f + 6.0,
        t + 4.0,
    );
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
    let (px, pr) = (128.0 - pw / 2.0, ph * 0.34);
    let word = label(&text, 128.0, py + ph / 2.0, fs, pw - 26.0, 780.0);
    let marks = if compact {
        String::new()
    } else {
        format!(
            "<g transform='translate(68 34) scale(1.9)' fill='none' stroke='#fff' stroke-width='2.1' stroke-linecap='round' stroke-linejoin='round'>{}</g>
             <path d='{SCRIBBLE}' transform='translate(70 104) scale(1.02 .95)' fill='none' stroke='#fff' stroke-opacity='.5' stroke-width='6' stroke-linecap='round' stroke-linejoin='round'/>",
            motif(k.family)
        )
    };
    let pill = rounded(px, py, pw, ph, pr);
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}' viewBox='0 0 256 256'>
<defs>
  <linearGradient id='g' x1='.1' y1='0' x2='.8' y2='1'><stop offset='0' stop-color='{a}'/><stop offset='1' stop-color='{b}'/></linearGradient>
  <radialGradient id='s' cx='.1' cy='0' r='.8'><stop offset='0' stop-color='#fff' stop-opacity='.55'/><stop offset='1' stop-color='#fff' stop-opacity='0'/></radialGradient>
  <linearGradient id='e' x1='0' y1='0' x2='0' y2='1'><stop offset='0' stop-color='#fff' stop-opacity='.7'/><stop offset='.5' stop-color='#fff' stop-opacity='.1'/></linearGradient>
  <linearGradient id='f' x1='0' y1='1' x2='.8' y2='.2'><stop offset='0' stop-color='#fff'/><stop offset='1' stop-color='{turn}'/></linearGradient>
  <linearGradient id='p' x1='0' y1='0' x2='0' y2='1'><stop offset='0' stop-color='#fff'/><stop offset='1' stop-color='{tint}'/></linearGradient>
  <linearGradient id='t' x1='0' y1='0' x2='1' y2='.6'><stop offset='0' stop-color='{i0}'/><stop offset='1' stop-color='{i1}'/></linearGradient>
  <filter id='b' x='-.3' y='-.3' width='1.6' height='1.7'><feGaussianBlur stdDeviation='6'/></filter>
  <filter id='c' x='-.3' y='-.5' width='1.6' height='2.2'><feGaussianBlur stdDeviation='4.5'/></filter>
  <clipPath id='k'><path d='{page}'/></clipPath>
</defs>
<path d='{page}' fill='{deep}' fill-opacity='.35' filter='url(#b)' transform='translate(0 8)'/>
<path d='{page}' fill='url(#g)'/>
<path d='{page}' fill='url(#s)'/>
<g clip-path='url(#k)'>
  <path d='{fold}' fill='{deep}' fill-opacity='.45' filter='url(#c)' transform='translate(-5 7)'/>
  <path d='{page}' fill='none' stroke='url(#e)' stroke-width='4'/>
</g>
<path d='{fold}' fill='url(#f)'/>
{marks}
<path d='{pill}' fill='{deep}' fill-opacity='.5' filter='url(#c)' transform='translate(0 6)'/>
<path d='{pill}' fill='url(#p)'/>
<path d='{word}' fill='url(#t)'/>
</svg>",
        tint = blend("#ffffff", a, 0.14),
        turn = blend("#ffffff", a, 0.5),
        i0 = ink[0],
        i1 = ink[1],
    )
}

/// 16 to 24 pixels: a page and a word, on the pixel grid.
fn small_file(text: &str, a: &str, b: &str, ink: &[String; 2], size: u32) -> String {
    let word: String = text.trim_start_matches('.').chars().take(5).collect();
    let page = "M5 0H14.5L20 5.5V21a3 3 0 0 1 -3 3H5a3 3 0 0 1 -3 -3V3a3 3 0 0 1 3 -3Z";
    let tall = if word.chars().count() <= 2 {
        13.0
    } else {
        12.0
    };
    let path = label(&word, 12.0, 15.4, tall, 21.6, 800.0);
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}' viewBox='0 0 24 24'>
<defs>
  <linearGradient id='g' x1='.1' y1='0' x2='.8' y2='1'><stop offset='0' stop-color='{a}'/><stop offset='1' stop-color='{b}'/></linearGradient>
</defs>
<path d='{page}' fill='url(#g)'/>
<path d='M14.5 0L20 5.5H16a1.5 1.5 0 0 1 -1.5 -1.5Z' fill='#fff' fill-opacity='.8'/>
<path d='{pill}' fill='#fff'/>
<path d='{path}' fill='{ink}'/>
</svg>",
        pill = rounded(0.0, 9.0, 24.0, 12.0, 3.0),
        ink = ink[1],
    )
}
