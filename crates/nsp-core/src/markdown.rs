//! Markdown to HTML, and the only place that decides what HTML is allowed.
//!
//! Documents are untrusted: a file from the internet must not be able to run code, load
//! anything remote or imitate the app. The parser's output is therefore always passed
//! through an allow list before anything else sees it. The preview draws a tree built from
//! that clean HTML and the export writes it out, so both are equally safe.

use crate::highlight::{Token, highlight_code};
use crate::{blocks, frontmatter};
use ammonia::Builder;
use comrak::adapters::{
    HeadingAdapter, HeadingMeta, SyntaxHighlightMeta, SyntaxHighlighterAdapter,
};
use comrak::options::Plugins;
use comrak::{Options, markdown_to_html_with_plugins};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fmt::{self, Write};
use std::sync::{LazyLock, Mutex, PoisonError};

/// Put before every id from a document, so none can collide with one of ours.
pub const ID_PREFIX: &str = "user-content-";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    /// Starts at 1.
    pub line: usize,
    /// Without [`ID_PREFIX`].
    pub id: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    pub words: usize,
    pub chars: usize,
}

impl Stats {
    pub fn of(text: &str) -> Self {
        Self {
            words: text.split_whitespace().count(),
            chars: text.chars().count(),
        }
    }

    /// At 200 words a minute, and never zero for a document with text in it.
    pub fn reading_minutes(self) -> usize {
        self.words.div_ceil(200)
    }
}

/// Everything the interface shows about a document.
#[derive(Debug, Clone, Default)]
pub struct Rendered {
    pub blocks: Vec<blocks::Node>,
    pub outline: Vec<Heading>,
    pub stats: Stats,
    pub frontmatter: Option<Vec<frontmatter::Entry>>,
}

/// Renders a document for the preview.
pub fn render(text: &str, cache: &mut blocks::CodeCache) -> Rendered {
    let (frontmatter, body) = frontmatter::split(text);
    let (html, outline) = to_html(&body, true);
    Rendered {
        blocks: blocks::from_html(&html, cache),
        outline,
        stats: Stats::of(&body),
        frontmatter,
    }
}

/// Renders to clean HTML. With `positions` each block carries the source lines it came
/// from; without, code blocks are coloured with classes instead.
pub fn to_html(markdown: &str, positions: bool) -> (String, Vec<Heading>) {
    let mut options = Options::default();
    let ext = &mut options.extension;
    ext.table = true;
    ext.strikethrough = true;
    ext.autolink = true;
    ext.tasklist = true;
    ext.footnotes = true;
    ext.alerts = true;
    options.render.r#unsafe = true;
    options.render.sourcepos = positions;
    options.render.github_pre_lang = true;
    options.render.tasklist_classes = true;

    let headings = Headings::default();
    let mut plugins = Plugins::default();
    plugins.render.heading_adapter = Some(&headings);
    if !positions {
        plugins.render.codefence_syntax_highlighter = Some(&CodeClasses);
    }
    let raw = markdown_to_html_with_plugins(markdown, &options, &plugins);
    let found = headings
        .0
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .found;
    let clean = if nesting(&raw) > MAX_NESTING {
        format!("<pre>{}</pre>", escape(markdown))
    } else {
        sanitize(&raw)
    };
    (clean, found)
}

/// No written document nests this deep. HTML parsing takes time that grows with the
/// square of the depth, so a small hostile file could keep the preview busy for minutes.
/// Such a file is shown as plain text instead.
const MAX_NESTING: usize = 400;

fn nesting(html: &str) -> usize {
    let (mut depth, mut deepest) = (0usize, 0);
    for tag in html.split('<').skip(1) {
        let closing = tag.starts_with('/');
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| !c.is_ascii_alphanumeric())
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        // Tags that never have content, and tags that close themselves.
        let flat = matches!(
            name.as_str(),
            "" | "br"
                | "img"
                | "input"
                | "hr"
                | "wbr"
                | "col"
                | "meta"
                | "link"
                | "source"
                | "p"
                | "li"
                | "td"
                | "th"
                | "tr"
                | "dt"
                | "dd"
                | "option"
        );
        if flat {
            continue;
        }
        if closing {
            depth = depth.saturating_sub(1);
        } else {
            depth += 1;
            deepest = deepest.max(depth);
        }
    }
    deepest
}

#[derive(Default)]
struct Headings(Mutex<HeadingState>);

#[derive(Default)]
struct HeadingState {
    seen: HashMap<String, usize>,
    found: Vec<Heading>,
}

impl HeadingAdapter for Headings {
    fn enter(&self, out: &mut dyn Write, h: &HeadingMeta) -> fmt::Result {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let id = slug(&h.content, &mut state.seen);
        write!(out, "<h{} id=\"{ID_PREFIX}{id}\"", h.level)?;
        let line = h.sourcepos.map_or(1, |p| p.start.line);
        if let Some(p) = &h.sourcepos {
            write!(out, " data-sourcepos=\"{p}\"")?;
        }
        state.found.push(Heading {
            level: h.level,
            text: h.content.trim().to_owned(),
            line,
            id,
        });
        out.write_str(">")
    }

    fn exit(&self, out: &mut dyn Write, h: &HeadingMeta) -> fmt::Result {
        writeln!(out, "</h{}>", h.level)
    }
}

/// GitHub's rule: lowercase, drop punctuation, spaces to hyphens, count repeats.
fn slug(text: &str, seen: &mut HashMap<String, usize>) -> String {
    let mut base: String = text
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' | '\t' | '\n' => Some('-'),
            '-' | '_' => Some(c),
            // Vowel signs are marks, not letters. Version 1 dropped them, which mangled
            // every Bangla or Hindi heading.
            c if c.is_alphanumeric() || crate::buffer::is_word_char(c) => Some(c),
            _ => None,
        })
        .collect();
    if base.is_empty() {
        base.push_str("section");
    }
    let n = seen.entry(base.clone()).or_default();
    *n += 1;
    if *n > 1 {
        let numbered = format!("{base}-{}", *n - 1);
        seen.entry(numbered.clone()).or_insert(1);
        return numbered;
    }
    base
}

pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Colours exported code with classes. Inline styles stay forbidden everywhere.
struct CodeClasses;

impl SyntaxHighlighterAdapter for CodeClasses {
    fn write_highlighted(&self, out: &mut dyn Write, h: &SyntaxHighlightMeta<'_>) -> fmt::Result {
        let code = h.code.strip_suffix('\n').unwrap_or(h.code);
        let Some(lines) = highlight_code(h.lang, code) else {
            return out.write_str(&escape(h.code));
        };
        for (text, spans) in code.split('\n').zip(lines.iter()) {
            let mut at = 0;
            for s in spans.iter() {
                let end = at + s.len as usize;
                let piece = escape(&text[at..end]);
                if s.style.token == Token::Plain {
                    out.write_str(&piece)?;
                } else {
                    write!(
                        out,
                        "<span class=\"{}\">{piece}</span>",
                        s.style.token.class()
                    )?;
                }
                at = end;
            }
            writeln!(out, "{}", escape(&text[at..]))?;
        }
        Ok(())
    }

    fn write_pre_tag(
        &self,
        out: &mut dyn Write,
        h: &SyntaxHighlightMeta<'_>,
        _: BTreeMap<&str, Cow<'_, str>>,
    ) -> fmt::Result {
        write!(out, "<pre lang=\"{}\">", escape(h.lang))
    }

    fn write_code_tag(
        &self,
        out: &mut dyn Write,
        _: &SyntaxHighlightMeta<'_>,
        _: BTreeMap<&str, Cow<'_, str>>,
    ) -> fmt::Result {
        out.write_str("<code>")
    }
}

static SANITIZER: LazyLock<Builder<'static>> = LazyLock::new(|| {
    let mut b = Builder::default();
    b.add_tags(["input", "section"])
        // Nothing loads image maps, and they are an easy way to hide a link.
        .rm_tags(["area", "map"])
        .add_generic_attributes(["id", "data-sourcepos", "align"])
        .add_tag_attributes("input", ["checked"])
        .add_tag_attributes("details", ["open"])
        // Whatever an input claims to be, it leaves here as a check box nobody can use.
        .set_tag_attribute_value("input", "type", "checkbox")
        .set_tag_attribute_value("input", "disabled", "")
        .url_schemes(["http", "https", "mailto"].into())
        .id_prefix(Some(ID_PREFIX))
        .link_rel(Some("noopener noreferrer"))
        .add_allowed_classes(
            "div",
            [
                "markdown-alert",
                "markdown-alert-note",
                "markdown-alert-tip",
                "markdown-alert-important",
                "markdown-alert-warning",
                "markdown-alert-caution",
            ],
        )
        .add_allowed_classes("p", ["markdown-alert-title"])
        .add_allowed_classes("li", ["task-list-item"])
        .add_allowed_classes("section", ["footnotes"])
        .add_allowed_classes("sup", ["footnote-ref"])
        .add_allowed_classes("a", ["footnote-backref"])
        .add_allowed_classes("span", Token::ALL.map(Token::class))
        .attribute_filter(|tag, attr, value| {
            if (tag, attr) == ("a", "href")
                && let Some(id) = value.strip_prefix('#')
                && !id.starts_with(ID_PREFIX)
            {
                return Some(format!("#{ID_PREFIX}{id}").into());
            }
            Some(value.into())
        });
    b
});

fn sanitize(html: &str) -> String {
    SANITIZER.clean(html).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export;
    use scraper::{Html, Selector};

    fn html(md: &str) -> String {
        to_html(md, true).0
    }

    #[track_caller]
    fn contains(md: &str, wanted: &[&str]) {
        let h = html(md);
        for w in wanted {
            assert!(h.contains(w), "{w} missing from {h}");
        }
    }

    #[test]
    fn renders_github_markdown() {
        contains(
            "# Hello World",
            &[
                "<h1",
                "id=\"user-content-hello-world\"",
                "data-sourcepos=\"1:1-1:13\"",
            ],
        );
        contains(
            "| a | b |\n| - | -: |\n| 1 | 2 |",
            &["<table", ">a</th>", "align=\"right\""],
        );
        contains("~~gone~~", &["gone</del>"]);
        contains("- [x] done\n- [ ] todo", &["type=\"checkbox\"", "checked"]);
        contains("> [!TIP]\n> text", &["markdown-alert-tip"]);
        contains(
            "a[^1]\n\n[^1]: note",
            &["footnotes", "href=\"#user-content-fn-1\""],
        );
        contains("www.example.com", &["href=\"http://www.example.com\""]);
        contains("# Intro\n\n[go](#intro)", &["href=\"#user-content-intro\""]);
        contains("```ts\nx\n```", &["lang=\"ts\""]);
    }

    #[test]
    fn collects_the_outline() {
        let (_, o) = to_html(
            "# A *b*\n\ntext\n\n## Notes\n\n## Notes\n\n# প্রথম কিস্তি!",
            true,
        );
        let got: Vec<_> = o
            .iter()
            .map(|h| (h.level, h.text.as_str(), h.line, h.id.as_str()))
            .collect();
        let want = [
            (1, "A b", 1, "a-b"),
            (2, "Notes", 5, "notes"),
            (2, "Notes", 7, "notes-1"),
            (1, "প্রথম কিস্তি!", 9, "প্রথম-কিস্তি"),
        ];
        assert_eq!(got, want);
        // The outline is needed without positions too.
        assert_eq!(to_html("# A", false).1.len(), 1);
    }

    #[test]
    fn frontmatter_stays_out_of_the_body() {
        let r = render("---\ntitle: T\n---\n# H\nword\n", &mut Default::default());
        assert_eq!(r.outline[0].line, 4);
        assert_eq!(
            r.stats,
            Stats {
                words: 3,
                chars: 12
            }
        );
        assert_eq!(r.frontmatter.unwrap()[0].key, "title");
        assert_eq!(
            Stats {
                words: 201,
                chars: 0
            }
            .reading_minutes(),
            2
        );
    }

    const PAYLOADS: &[&str] = &[
        "<script>alert(1)</script>",
        "<img src=x onerror=alert(1)>",
        "<svg><script>alert(1)</script></svg>",
        "<svg onload=alert(1)>",
        "<iframe src=\"javascript:alert(1)\"></iframe>",
        "<a href=\"javascript:alert(1)\">x</a>",
        "[x](javascript:alert(1))",
        "[x](JaVaScRiPt:alert(1))",
        "[x](&#106;avascript:alert(1))",
        "<a href=\"data:text/html,<script>alert(1)</script>\">x</a>",
        "<math><mtext><table><mglyph><style><img src=x onerror=alert(1)>",
        "<form action=\"javascript:alert(1)\"><button>x</button></form>",
        "<object data=\"javascript:alert(1)\"></object>",
        "<embed src=\"javascript:alert(1)\">",
        "<meta http-equiv=\"refresh\" content=\"0;url=https://evil.example\">",
        "<base href=\"https://evil.example/\">",
        "<link rel=\"stylesheet\" href=\"https://evil.example/x.css\">",
        "<div style=\"background:url(https://evil.example/p)\">x</div>",
        "<input autofocus onfocus=alert(1)>",
        "<input type=\"text\" value=\"x\">",
        "<details open ontoggle=alert(1)>",
        "```js\n</code></pre><img src=x onerror=alert(1)>\n```",
        "```html\n<script>alert(1)</script>\n```",
        "```\"><script>alert(1)</script>\nx\n```",
        "# <img src=x onerror=alert(1)>",
        "<noscript><p title=\"</noscript><img src=x onerror=alert(1)>\">",
        "<img src=\"file:///etc/passwd\">",
        "<div class=\"titlebar\" id=\"root\" data-sourcepos=\"x\">x</div>",
    ];

    fn threats(html: &str) -> Vec<String> {
        const TAGS: &[&str] = &[
            "script", "iframe", "object", "embed", "meta", "base", "link", "form", "style", "svg",
            "math", "noscript", "button", "textarea", "select",
        ];
        let mut found = Vec::new();
        for e in Html::parse_fragment(html).select(&Selector::parse("*").unwrap()) {
            let v = e.value();
            if TAGS.contains(&v.name()) {
                found.push(format!("<{}>", v.name()));
            }
            if v.name() == "input" && v.attr("type") != Some("checkbox") {
                found.push("live input".into());
            }
            for (name, value) in v.attrs() {
                let scheme = value.split(':').next().unwrap_or("").trim().to_lowercase();
                let url = matches!(name, "href" | "src" | "action" | "data" | "formaction");
                if name.starts_with("on")
                    || name == "style"
                    || (name == "id" && !value.starts_with(ID_PREFIX))
                    || (url
                        && matches!(scheme.as_str(), "javascript" | "data" | "vbscript" | "file"))
                {
                    found.push(format!("{}[{name}={value}]", v.name()));
                }
            }
        }
        found
    }

    #[test]
    fn no_payload_survives() {
        for p in PAYLOADS {
            assert_eq!(threats(&html(p)), Vec::<String>::new(), "preview of {p}");
            let page = export::html(p, "t");
            let body = page.split("<body>").nth(1).unwrap();
            assert_eq!(threats(body), Vec::<String>::new(), "export of {p}");
        }
        let bad = "<img src=x onerror=alert(1)><a href=\"javascript:x\">a</a><script></script>";
        assert_eq!(threats(bad).len(), 3, "the detector works");
        assert!(!html("<div class=\"titlebar\">x</div>").contains("titlebar"));
    }
}
