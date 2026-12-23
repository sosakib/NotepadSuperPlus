//! The bundled themes as plain data. Colours carry over from version 1 unchanged; the tests
//! hold every one of them to the WCAG contrast floors a reader depends on: 4.5:1 for text,
//! 3:1 for the accent and status colours.

/// An opaque sRGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

const fn rgb(hex: u32) -> Rgb {
    Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Rgb {
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// WCAG relative luminance.
    pub fn luminance(self) -> f64 {
        let lin = |c: u8| {
            let s = f64::from(c) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.0) + 0.7152 * lin(self.1) + 0.0722 * lin(self.2)
    }

    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub dark: bool,
    pub bg_app: Rgb,
    pub bg_surface: Rgb,
    pub bg_raised: Rgb,
    pub bg_hover: Rgb,
    pub bg_active: Rgb,
    pub fg_primary: Rgb,
    pub fg_secondary: Rgb,
    pub fg_muted: Rgb,
    pub border_subtle: Rgb,
    pub border_strong: Rgb,
    pub accent: Rgb,
    pub accent_fg: Rgb,
    pub danger: Rgb,
    pub warning: Rgb,
    pub success: Rgb,
    pub selection: Rgb,
    pub syntax: Syntax,
}

/// Colours for highlighted text, each readable on the theme's `bg_app`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Syntax {
    pub keyword: Rgb,
    pub string: Rgb,
    pub number: Rgb,
    pub comment: Rgb,
    pub function: Rgb,
    pub variable: Rgb,
    pub ty: Rgb,
    pub property: Rgb,
    pub heading: Rgb,
    pub link: Rgb,
    pub meta: Rgb,
    pub invalid: Rgb,
}

/// In the order the picker shows them.
pub static THEMES: &[Theme] = &[
    Theme {
        id: "apple-dark",
        name: "Apple Dark",
        description: "Refined navy and slate dark mode",
        dark: true,
        bg_app: rgb(0x0f172a),
        bg_surface: rgb(0x1e293b),
        bg_raised: rgb(0x334155),
        bg_hover: rgb(0x3b4f6b),
        bg_active: rgb(0x475569),
        fg_primary: rgb(0xf8fafc),
        fg_secondary: rgb(0xcbd5e1),
        fg_muted: rgb(0x8390a2),
        border_subtle: rgb(0x1e293b),
        border_strong: rgb(0x334155),
        accent: rgb(0x3473da),
        accent_fg: rgb(0xffffff),
        danger: rgb(0xef4444),
        warning: rgb(0xf59e0b),
        success: rgb(0x10b981),
        selection: rgb(0x1d4ed8),
        syntax: Syntax {
            keyword: rgb(0xc07be0),
            string: rgb(0x8bc98b),
            number: rgb(0xd99a5b),
            comment: rgb(0x9d9da6),
            function: rgb(0x7fb0ff),
            variable: rgb(0xe6e6ea),
            ty: rgb(0x59b3c9),
            property: rgb(0x9db8ff),
            heading: rgb(0xf0a35e),
            link: rgb(0x6f9aff),
            meta: rgb(0xa0a0ab),
            invalid: rgb(0xf7766d),
        },
    },
    Theme {
        id: "apple-light",
        name: "Apple Light",
        description: "Clean, crisp light aesthetic",
        dark: false,
        bg_app: rgb(0xffffff),
        bg_surface: rgb(0xf8fafc),
        bg_raised: rgb(0xffffff),
        bg_hover: rgb(0xf1f5f9),
        bg_active: rgb(0xe2e8f0),
        fg_primary: rgb(0x0f172a),
        fg_secondary: rgb(0x475569),
        fg_muted: rgb(0x697483),
        border_subtle: rgb(0xe2e8f0),
        border_strong: rgb(0xcbd5e1),
        accent: rgb(0x2563eb),
        accent_fg: rgb(0xffffff),
        danger: rgb(0xdc2626),
        warning: rgb(0xd97706),
        success: rgb(0x16a34a),
        selection: rgb(0xbfdbfe),
        syntax: Syntax {
            keyword: rgb(0x9333ea),
            string: rgb(0x197d3f),
            number: rgb(0x986d0d),
            comment: rgb(0x74747e),
            function: rgb(0x1d4ed8),
            variable: rgb(0x1a1a1e),
            ty: rgb(0x0e7490),
            property: rgb(0x2f4fb0),
            heading: rgb(0xb45309),
            link: rgb(0x2e69fb),
            meta: rgb(0x55555f),
            invalid: rgb(0xd93a30),
        },
    },
    Theme {
        id: "midnight-blue",
        name: "Midnight Blue",
        description: "Deep blue developer theme",
        dark: true,
        bg_app: rgb(0x0a0f1d),
        bg_surface: rgb(0x131c31),
        bg_raised: rgb(0x1e2942),
        bg_hover: rgb(0x283756),
        bg_active: rgb(0x32446a),
        fg_primary: rgb(0xe2e8f0),
        fg_secondary: rgb(0x94a3b8),
        fg_muted: rgb(0x778599),
        border_subtle: rgb(0x1e293b),
        border_strong: rgb(0x334155),
        accent: rgb(0x38bdf8),
        accent_fg: rgb(0x0f172a),
        danger: rgb(0xf87171),
        warning: rgb(0xfbbf24),
        success: rgb(0x34d399),
        selection: rgb(0x0369a1),
        syntax: Syntax {
            keyword: rgb(0xc07be0),
            string: rgb(0x8bc98b),
            number: rgb(0xd99a5b),
            comment: rgb(0x9d9da6),
            function: rgb(0x38bdf8),
            variable: rgb(0xe6e6ea),
            ty: rgb(0x59b3c9),
            property: rgb(0x9db8ff),
            heading: rgb(0xf0a35e),
            link: rgb(0x38bdf8),
            meta: rgb(0xa0a0ab),
            invalid: rgb(0xf7766d),
        },
    },
    Theme {
        id: "github",
        name: "GitHub Inspired",
        description: "Professional documentation palette",
        dark: true,
        bg_app: rgb(0x0d1117),
        bg_surface: rgb(0x161b22),
        bg_raised: rgb(0x21262d),
        bg_hover: rgb(0x30363d),
        bg_active: rgb(0x3d444d),
        fg_primary: rgb(0xf0f6fc),
        fg_secondary: rgb(0x8b949e),
        fg_muted: rgb(0x7c838d),
        border_subtle: rgb(0x21262d),
        border_strong: rgb(0x30363d),
        accent: rgb(0x2a74de),
        accent_fg: rgb(0xffffff),
        danger: rgb(0xf85149),
        warning: rgb(0xd29922),
        success: rgb(0x3fb950),
        selection: rgb(0x1e68e3),
        syntax: Syntax {
            keyword: rgb(0xff7b72),
            string: rgb(0xa5d6ff),
            number: rgb(0xd99a5b),
            comment: rgb(0x9d9da6),
            function: rgb(0xd2a8ff),
            variable: rgb(0xe6e6ea),
            ty: rgb(0x59b3c9),
            property: rgb(0x9db8ff),
            heading: rgb(0xf0a35e),
            link: rgb(0x6f9aff),
            meta: rgb(0xa0a0ab),
            invalid: rgb(0xf7766d),
        },
    },
    Theme {
        id: "nord",
        name: "Nord Inspired",
        description: "Cool arctic dark mode",
        dark: true,
        bg_app: rgb(0x2e3440),
        bg_surface: rgb(0x3b4252),
        bg_raised: rgb(0x434c5e),
        bg_hover: rgb(0x4c566a),
        bg_active: rgb(0x506e93),
        fg_primary: rgb(0xeceff4),
        fg_secondary: rgb(0xc3c8d1),
        fg_muted: rgb(0xa9afba),
        border_subtle: rgb(0x3b4252),
        border_strong: rgb(0x4c566a),
        accent: rgb(0x88c0d0),
        accent_fg: rgb(0x2e3440),
        danger: rgb(0xbf616a),
        warning: rgb(0xebcb8b),
        success: rgb(0xa3be8c),
        selection: rgb(0x434c5e),
        syntax: Syntax {
            keyword: rgb(0x81a1c1),
            string: rgb(0xa3be8c),
            number: rgb(0xd99a5b),
            comment: rgb(0x9d9da6),
            function: rgb(0x88c0d0),
            variable: rgb(0xe6e6ea),
            ty: rgb(0x59b3c9),
            property: rgb(0x9db8ff),
            heading: rgb(0xf0a35e),
            link: rgb(0x6f9aff),
            meta: rgb(0xa0a0ab),
            invalid: rgb(0xf7766d),
        },
    },
    Theme {
        id: "catppuccin",
        name: "Catppuccin Inspired",
        description: "Soft pastel aesthetic",
        dark: true,
        bg_app: rgb(0x1e1e2e),
        bg_surface: rgb(0x181825),
        bg_raised: rgb(0x313244),
        bg_hover: rgb(0x45475a),
        bg_active: rgb(0x585b70),
        fg_primary: rgb(0xcdd6f4),
        fg_secondary: rgb(0xa6adc8),
        fg_muted: rgb(0x81869d),
        border_subtle: rgb(0x313244),
        border_strong: rgb(0x45475a),
        accent: rgb(0x89b4fa),
        accent_fg: rgb(0x1e1e2e),
        danger: rgb(0xf38ba8),
        warning: rgb(0xf9e2af),
        success: rgb(0xa6e3a1),
        selection: rgb(0x45475a),
        syntax: Syntax {
            keyword: rgb(0xcba6f7),
            string: rgb(0xa6e3a1),
            number: rgb(0xd99a5b),
            comment: rgb(0x9d9da6),
            function: rgb(0x89b4fa),
            variable: rgb(0xe6e6ea),
            ty: rgb(0x59b3c9),
            property: rgb(0x9db8ff),
            heading: rgb(0xf0a35e),
            link: rgb(0x6f9aff),
            meta: rgb(0xa0a0ab),
            invalid: rgb(0xf7766d),
        },
    },
    Theme {
        id: "everforest",
        name: "Everforest",
        description: "Warm forest greens, easy at night",
        dark: true,
        bg_app: rgb(0x2d353b),
        bg_surface: rgb(0x343f44),
        bg_raised: rgb(0x3d484d),
        bg_hover: rgb(0x475258),
        bg_active: rgb(0x4a5358),
        fg_primary: rgb(0xd3c6aa),
        fg_secondary: rgb(0xb3bcae),
        fg_muted: rgb(0xa4ad9f),
        border_subtle: rgb(0x343f44),
        border_strong: rgb(0x475258),
        accent: rgb(0xa7c080),
        accent_fg: rgb(0x2d353b),
        danger: rgb(0xe67e80),
        warning: rgb(0xdbbc7f),
        success: rgb(0x83c092),
        selection: rgb(0x46554c),
        syntax: Syntax {
            keyword: rgb(0xe68082),
            string: rgb(0xa7c080),
            number: rgb(0xd699b6),
            comment: rgb(0x95a098),
            function: rgb(0x83c092),
            variable: rgb(0xd3c6aa),
            ty: rgb(0xdbbc7f),
            property: rgb(0x7fbbb3),
            heading: rgb(0xe69875),
            link: rgb(0x7fbbb3),
            meta: rgb(0x9da9a0),
            invalid: rgb(0xe68082),
        },
    },
    Theme {
        id: "solarized-light",
        name: "Solarized Light",
        description: "Warm paper tones for bright rooms",
        dark: false,
        bg_app: rgb(0xfdf6e3),
        bg_surface: rgb(0xf4ecd8),
        bg_raised: rgb(0xfffdf5),
        bg_hover: rgb(0xeee8d5),
        bg_active: rgb(0xe3dcc6),
        fg_primary: rgb(0x073642),
        fg_secondary: rgb(0x4a5f66),
        fg_muted: rgb(0x5a6c72),
        border_subtle: rgb(0xe3dcc6),
        border_strong: rgb(0xc8c0a8),
        accent: rgb(0x1f6f9f),
        accent_fg: rgb(0xffffff),
        danger: rgb(0xb62422),
        warning: rgb(0x8a6800),
        success: rgb(0x5c6d00),
        selection: rgb(0xd7e7f0),
        syntax: Syntax {
            keyword: rgb(0x6468b5),
            string: rgb(0x687700),
            number: rgb(0xc24815),
            comment: rgb(0x5f737b),
            function: rgb(0x2074b0),
            variable: rgb(0x073642),
            ty: rgb(0x207c75),
            property: rgb(0x6468b5),
            heading: rgb(0xc24815),
            link: rgb(0x2074b0),
            meta: rgb(0x586e75),
            invalid: rgb(0xd3302d),
        },
    },
    Theme {
        id: "monochrome",
        name: "Minimal Monochrome",
        description: "Zero-chroma chrome, prose is the only colour",
        dark: true,
        bg_app: rgb(0x121212),
        bg_surface: rgb(0x1a1a1a),
        bg_raised: rgb(0x232323),
        bg_hover: rgb(0x2c2c2c),
        bg_active: rgb(0x383838),
        fg_primary: rgb(0xf2f2f2),
        fg_secondary: rgb(0xc0c0c0),
        fg_muted: rgb(0x8e8e8e),
        border_subtle: rgb(0x232323),
        border_strong: rgb(0x3a3a3a),
        accent: rgb(0xd4d4d4),
        accent_fg: rgb(0x121212),
        danger: rgb(0xe0796f),
        warning: rgb(0xd3ac63),
        success: rgb(0x7fb98a),
        selection: rgb(0x3a3a3a),
        syntax: Syntax {
            keyword: rgb(0xf2f2f2),
            string: rgb(0xb8b8b8),
            number: rgb(0xcfcfcf),
            comment: rgb(0x7e7e7e),
            function: rgb(0xe6e6e6),
            variable: rgb(0xd4d4d4),
            ty: rgb(0xc2c2c2),
            property: rgb(0xadadad),
            heading: rgb(0xffffff),
            link: rgb(0xdcdcdc),
            meta: rgb(0x9a9a9a),
            invalid: rgb(0xe0796f),
        },
    },
    Theme {
        id: "high-contrast",
        name: "High Contrast",
        description: "Accessibility-first maximum contrast",
        dark: true,
        bg_app: rgb(0x000000),
        bg_surface: rgb(0x0a0a0a),
        bg_raised: rgb(0x111111),
        bg_hover: rgb(0x1f1f1f),
        bg_active: rgb(0x2b2b2b),
        fg_primary: rgb(0xffffff),
        fg_secondary: rgb(0xe0e0e0),
        fg_muted: rgb(0xbdbdbd),
        border_subtle: rgb(0x6a6a6a),
        border_strong: rgb(0xffffff),
        accent: rgb(0x4cc2ff),
        accent_fg: rgb(0x000000),
        danger: rgb(0xff6a5e),
        warning: rgb(0xffd166),
        success: rgb(0x6ee7a0),
        selection: rgb(0x2777c4),
        syntax: Syntax {
            keyword: rgb(0xe5a3ff),
            string: rgb(0x7dff9e),
            number: rgb(0xffcf70),
            comment: rgb(0xbdbdbd),
            function: rgb(0x7db8ff),
            variable: rgb(0xffffff),
            ty: rgb(0x6fe0ef),
            property: rgb(0xa9c8ff),
            heading: rgb(0xffd166),
            link: rgb(0x7db8ff),
            meta: rgb(0xe0e0e0),
            invalid: rgb(0xff6a5e),
        },
    },
];

pub const SYSTEM: &str = "system";

/// Resolves a setting to a theme. `system`, the old aliases `dark` and `light`, and
/// anything unknown all land on the matching default.
pub fn resolve(setting: &str, system_dark: bool) -> &'static Theme {
    let id = match setting {
        "dark" => "apple-dark",
        "light" => "apple-light",
        other => other,
    };
    THEMES
        .iter()
        .find(|t| t.id == id)
        .unwrap_or(&THEMES[usize::from(!system_dark)])
}

/// The theme after this one in the picker.
pub fn next(current: &Theme) -> &'static Theme {
    let i = THEMES.iter().position(|t| t.id == current.id).unwrap_or(0);
    &THEMES[(i + 1) % THEMES.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_status_colours_are_readable() {
        for t in THEMES {
            let floor = |name: &str, fg: Rgb, bg: Rgb, min: f64| {
                let c = fg.contrast(bg);
                assert!(c >= min, "{}: {name} is {c:.2}:1, needs {min}:1", t.name);
            };
            for bg in [t.bg_app, t.bg_surface, t.bg_raised, t.bg_hover, t.bg_active] {
                floor("fg_primary", t.fg_primary, bg, 4.5);
            }
            for bg in [t.bg_app, t.bg_surface, t.bg_raised] {
                floor("fg_secondary", t.fg_secondary, bg, 4.5);
            }
            for bg in [t.bg_app, t.bg_surface] {
                floor("fg_muted", t.fg_muted, bg, 4.5);
                floor("accent", t.accent, bg, 3.0);
            }
            floor("accent_fg", t.accent_fg, t.accent, 4.5);
            floor("fg_primary on selection", t.fg_primary, t.selection, 4.5);
            for c in [t.danger, t.warning, t.success] {
                floor("status", c, t.bg_app, 3.0);
            }
            let s = &t.syntax;
            for c in [
                s.keyword, s.string, s.number, s.comment, s.function, s.variable, s.ty, s.property,
                s.heading, s.link, s.meta, s.invalid,
            ] {
                floor("syntax", c, t.bg_app, 4.5);
            }
        }
    }

    #[test]
    fn the_three_text_tiers_stay_distinct() {
        for t in THEMES {
            let on = |c: Rgb| c.contrast(t.bg_app);
            assert!(on(t.fg_primary) / on(t.fg_secondary) >= 1.15, "{}", t.name);
            assert!(on(t.fg_secondary) / on(t.fg_muted) >= 1.15, "{}", t.name);
            assert_eq!(t.dark, t.bg_app.luminance() < 0.18, "{}", t.name);
        }
    }

    #[test]
    fn settings_resolve() {
        assert_eq!(resolve("nord", true).id, "nord");
        assert_eq!(resolve(SYSTEM, true).id, "apple-dark");
        assert_eq!(resolve(SYSTEM, false).id, "apple-light");
        assert_eq!(resolve("light", true).id, "apple-light");
        assert_eq!(resolve("no such theme", false).id, "apple-light");
        assert_eq!(next(resolve("high-contrast", true)).id, "apple-dark");
    }
}
