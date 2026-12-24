//! The document tree the preview draws, built from sanitised HTML.
//!
//! Going through HTML rather than straight from the Markdown parser means raw HTML in a
//! document, such as `<details>` or a centred logo, is understood by the same rules as
//! everything else, after the sanitiser has had its say.

use crate::highlight::{LineSpans, highlight_code};
use crate::markdown::ID_PREFIX;
use scraper::node::Element;
use scraper::{ElementRef, Html, Node as DomNode};
use std::collections::HashMap;
use std::mem;
use std::sync::Arc;

/// Deeper nesting than this is flattened. No real document gets close; a hostile one
/// could otherwise exhaust the stack.
const MAX_DEPTH: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// First and last source line, starting at 1. Zero when unknown.
    pub line: usize,
    pub end_line: usize,
    pub center: bool,
    /// Link targets inside this block, without the prefix.
    pub anchors: Vec<String>,
    pub block: Block,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading {
        level: u8,
        content: Vec<Inline>,
    },
    Paragraph(Vec<Inline>),
    Code(Arc<Code>),
    Quote(Vec<Node>),
    Alert {
        kind: AlertKind,
        title: String,
        body: Vec<Node>,
    },
    List {
        start: Option<u64>,
        items: Vec<Item>,
    },
    Table {
        align: Vec<Align>,
        rows: Vec<Row>,
    },
    Details {
        summary: Vec<Inline>,
        open: bool,
        body: Vec<Node>,
    },
    /// A plain container such as `<div>`.
    Group(Vec<Node>),
    Footnotes(Vec<Node>),
    Rule,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Code {
    pub language: String,
    pub text: String,
    /// One entry per line, or none when the language is unknown.
    pub lines: Option<Vec<LineSpans>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub line: usize,
    /// `Some` for a task, with its state.
    pub task: Option<bool>,
    pub body: Vec<Node>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub header: bool,
    pub cells: Vec<Vec<Inline>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub underline: bool,
    pub code: bool,
    pub key: bool,
    pub mark: bool,
    pub small: bool,
    pub raised: bool,
    pub lowered: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text {
        text: String,
        style: TextStyle,
        link: Option<Arc<str>>,
    },
    Break,
    Image {
        src: String,
        alt: String,
        width: Option<f32>,
        link: Option<Arc<str>>,
    },
    Check(bool),
}

/// Coloured code from the last render. Most key presses don't touch most code blocks.
#[derive(Default)]
pub struct CodeCache(HashMap<(String, String), Arc<Code>>);

struct Builder<'a> {
    old: HashMap<(String, String), Arc<Code>>,
    new: &'a mut HashMap<(String, String), Arc<Code>>,
}

/// Builds the tree. `html` must already be sanitised.
pub fn from_html(html: &str, cache: &mut CodeCache) -> Vec<Node> {
    let dom = Html::parse_fragment(html);
    let mut b = Builder {
        old: mem::take(&mut cache.0),
        new: &mut cache.0,
    };
    b.flow(dom.root_element(), 0)
}

#[derive(Clone, Default)]
struct Context {
    style: TextStyle,
    link: Option<Arc<str>>,
}

/// Collects the children of one container, turning loose text into paragraphs.
#[derive(Default)]
struct Flow {
    nodes: Vec<Node>,
    inlines: Vec<Inline>,
    anchors: Vec<String>,
}

impl Flow {
    fn flush(&mut self, line: (usize, usize)) {
        let content = trim(mem::take(&mut self.inlines));
        if content.is_empty() {
            return;
        }
        self.nodes.push(Node {
            line: line.0,
            end_line: line.1,
            center: false,
            anchors: mem::take(&mut self.anchors),
            block: Block::Paragraph(content),
        });
    }
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "pre"
            | "blockquote"
            | "ul"
            | "ol"
            | "li"
            | "table"
            | "hr"
            | "div"
            | "section"
            | "article"
            | "aside"
            | "header"
            | "footer"
            | "nav"
            | "details"
            | "figure"
            | "figcaption"
            | "center"
            | "dl"
            | "dt"
            | "dd"
            | "hgroup"
            | "summary"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "td"
            | "th"
            | "caption"
    )
}

/// The lines a block came from, written by the parser as `1:1-3:4`.
fn lines(e: &Element) -> (usize, usize) {
    let parse = || {
        let (a, b) = e.attr("data-sourcepos")?.split_once('-')?;
        let line = |p: &str| p.split_once(':')?.0.parse().ok();
        Some((line(a)?, line(b)?))
    };
    parse().unwrap_or((0, 0))
}

fn anchor(e: &Element) -> Option<String> {
    e.id()
        .and_then(|i| i.strip_prefix(ID_PREFIX))
        .map(str::to_owned)
}

fn has_class(e: &Element, class: &str) -> bool {
    e.classes().any(|c| c == class)
}

fn align(e: &Element) -> Align {
    match e.attr("align") {
        Some("center") => Align::Center,
        Some("right") => Align::Right,
        _ => Align::Left,
    }
}

impl Builder<'_> {
    fn flow(&mut self, parent: ElementRef<'_>, depth: usize) -> Vec<Node> {
        let mut flow = Flow::default();
        let own = lines(parent.value());
        self.flow_into(parent, depth, own, &mut flow);
        flow.flush(own);
        flow.nodes
    }

    fn flow_into(
        &mut self,
        parent: ElementRef<'_>,
        depth: usize,
        own: (usize, usize),
        flow: &mut Flow,
    ) {
        let context = Context::default();
        for child in parent.children() {
            match ElementRef::wrap(child) {
                Some(e) if is_block(e.value().name()) => {
                    flow.flush(own);
                    if depth >= MAX_DEPTH {
                        let text: String = e.text().collect();
                        push_text(&mut flow.inlines, &text, &context);
                        flow.flush(own);
                    } else {
                        self.block(e, depth + 1, flow);
                    }
                }
                Some(e) => self.inline(e, depth + 1, &context, flow),
                None => {
                    if let DomNode::Text(t) = child.value() {
                        push_text(&mut flow.inlines, t, &context);
                    }
                }
            }
        }
    }

    fn block(&mut self, e: ElementRef<'_>, depth: usize, flow: &mut Flow) {
        let v = e.value();
        let (line, end_line) = lines(v);
        let mut anchors: Vec<String> = anchor(v).into_iter().collect();
        let mut center = align(v) == Align::Center || v.name() == "center";
        let block = match v.name() {
            "p" => {
                let (content, found) = self.inlines(e, depth);
                anchors.extend(found);
                if content.is_empty() {
                    return;
                }
                Block::Paragraph(content)
            }
            name @ ("h1" | "h2" | "h3" | "h4" | "h5" | "h6") => {
                let (content, found) = self.inlines(e, depth);
                anchors.extend(found);
                Block::Heading {
                    level: name.as_bytes()[1] - b'0',
                    content,
                }
            }
            "pre" => Block::Code(self.code(e)),
            "hr" => Block::Rule,
            "blockquote" => Block::Quote(self.flow(e, depth)),
            "ul" => Block::List {
                start: None,
                items: self.items(e, depth),
            },
            "ol" => Block::List {
                start: Some(v.attr("start").and_then(|s| s.parse().ok()).unwrap_or(1)),
                items: self.items(e, depth),
            },
            "table" => {
                let (table, found) = self.table(e, depth);
                anchors.extend(found);
                table
            }
            "details" => self.details(e, depth),
            "section" if has_class(v, "footnotes") => {
                let mut nodes = self.flow(e, depth);
                // The list is numbered by the notes themselves; keep it as is.
                nodes.retain(|n| !matches!(n.block, Block::Rule));
                Block::Footnotes(nodes)
            }
            "div" if has_class(v, "markdown-alert") => self.alert(e, depth),
            _ => {
                let body = self.flow(e, depth);
                if body.is_empty() {
                    return;
                }
                // `<div align="center">` centres everything in it.
                if center {
                    let body = body.into_iter().map(centered).collect();
                    center = false;
                    Block::Group(body)
                } else {
                    Block::Group(body)
                }
            }
        };
        flow.nodes.push(Node {
            line,
            end_line,
            center,
            anchors,
            block,
        });
    }

    fn inlines(&mut self, e: ElementRef<'_>, depth: usize) -> (Vec<Inline>, Vec<String>) {
        let mut flow = Flow::default();
        self.inline_children(e, depth, &Context::default(), &mut flow);
        (trim(flow.inlines), flow.anchors)
    }

    fn inline_children(&mut self, e: ElementRef<'_>, depth: usize, cx: &Context, flow: &mut Flow) {
        for child in e.children() {
            if let Some(e) = ElementRef::wrap(child) {
                self.inline(e, depth + 1, cx, flow);
            } else if let DomNode::Text(t) = child.value() {
                push_text(&mut flow.inlines, t, cx);
            }
        }
    }

    fn inline(&mut self, e: ElementRef<'_>, depth: usize, cx: &Context, flow: &mut Flow) {
        let v = e.value();
        flow.anchors.extend(anchor(v));
        if depth >= MAX_DEPTH {
            let text: String = e.text().collect();
            return push_text(&mut flow.inlines, &text, cx);
        }
        let mut cx = cx.clone();
        let s = &mut cx.style;
        match v.name() {
            "strong" | "b" => s.bold = true,
            "em" | "i" | "cite" | "dfn" | "var" => s.italic = true,
            "del" | "s" | "strike" => s.strike = true,
            "ins" | "u" => s.underline = true,
            "code" | "tt" | "samp" => s.code = true,
            "kbd" => s.key = true,
            "mark" => s.mark = true,
            "small" => s.small = true,
            "sup" => s.raised = true,
            "sub" => s.lowered = true,
            "q" => {
                push_text(&mut flow.inlines, "“", &cx);
                self.inline_children(e, depth, &cx, flow);
                return push_text(&mut flow.inlines, "”", &cx);
            }
            "a" => {
                if let Some(href) = v.attr("href") {
                    cx.link = Some(href.into());
                }
            }
            "br" => return flow.inlines.push(Inline::Break),
            "img" => {
                return flow.inlines.push(Inline::Image {
                    src: v.attr("src").unwrap_or_default().to_owned(),
                    alt: v.attr("alt").unwrap_or_default().to_owned(),
                    width: v
                        .attr("width")
                        .and_then(|w| w.trim_end_matches("px").parse().ok())
                        .filter(|w: &f32| w.is_finite() && *w > 0.0),
                    link: cx.link,
                });
            }
            "input" => {
                return flow
                    .inlines
                    .push(Inline::Check(v.attr("checked").is_some()));
            }
            _ => {}
        }
        self.inline_children(e, depth, &cx, flow);
    }

    fn items(&mut self, list: ElementRef<'_>, depth: usize) -> Vec<Item> {
        list.child_elements()
            .map(|li| {
                let mut flow = Flow::default();
                let own = lines(li.value());
                self.flow_into(li, depth, own, &mut flow);
                flow.flush(own);
                let mut body = flow.nodes;
                let mut task = None;
                if let Some(Node {
                    block: Block::Paragraph(content),
                    ..
                }) = body.first_mut()
                    && let Some(Inline::Check(on)) = content.first()
                {
                    task = Some(*on);
                    content.remove(0);
                    *content = trim(mem::take(content));
                    if content.is_empty() && body.len() > 1 {
                        body.remove(0);
                    }
                }
                if let (Some(id), Some(first)) = (anchor(li.value()), body.first_mut()) {
                    first.anchors.push(id);
                }
                Item {
                    line: own.0,
                    task,
                    body,
                }
            })
            .collect()
    }

    fn table(&mut self, table: ElementRef<'_>, depth: usize) -> (Block, Vec<String>) {
        let mut rows = Vec::new();
        let mut aligns = Vec::new();
        let mut anchors = Vec::new();
        for tr in table
            .descendent_elements()
            .filter(|e| e.value().name() == "tr")
        {
            let cells: Vec<_> = tr
                .child_elements()
                .filter(|c| matches!(c.value().name(), "td" | "th"))
                .collect();
            if aligns.len() < cells.len() {
                aligns = cells.iter().map(|c| align(c.value())).collect();
            }
            rows.push(Row {
                header: cells.first().is_some_and(|c| c.value().name() == "th"),
                cells: cells
                    .into_iter()
                    .map(|c| {
                        let (content, found) = self.inlines(c, depth);
                        anchors.extend(found);
                        content
                    })
                    .collect(),
            });
        }
        let table = Block::Table {
            align: aligns,
            rows,
        };
        (table, anchors)
    }

    fn details(&mut self, e: ElementRef<'_>, depth: usize) -> Block {
        let mut summary = Vec::new();
        let mut flow = Flow::default();
        for child in e.children() {
            let Some(c) = ElementRef::wrap(child) else {
                if let DomNode::Text(t) = child.value() {
                    push_text(&mut flow.inlines, t, &Context::default());
                }
                continue;
            };
            match c.value().name() {
                "summary" => summary = self.inlines(c, depth).0,
                name if is_block(name) => {
                    flow.flush((0, 0));
                    self.block(c, depth + 1, &mut flow);
                }
                _ => self.inline(c, depth + 1, &Context::default(), &mut flow),
            }
        }
        flow.flush((0, 0));
        if summary.is_empty() {
            push_text(&mut summary, "Details", &Context::default());
        }
        Block::Details {
            summary,
            open: e.value().attr("open").is_some(),
            body: flow.nodes,
        }
    }

    fn alert(&mut self, e: ElementRef<'_>, depth: usize) -> Block {
        let is = |k: &str| has_class(e.value(), &format!("markdown-alert-{k}"));
        let kind = if is("tip") {
            AlertKind::Tip
        } else if is("important") {
            AlertKind::Important
        } else if is("warning") {
            AlertKind::Warning
        } else if is("caution") {
            AlertKind::Caution
        } else {
            AlertKind::Note
        };
        let mut title = String::new();
        let mut flow = Flow::default();
        for c in e.child_elements() {
            if has_class(c.value(), "markdown-alert-title") {
                title = c.text().collect();
            } else {
                self.block(c, depth + 1, &mut flow);
            }
        }
        Block::Alert {
            kind,
            title,
            body: flow.nodes,
        }
    }

    fn code(&mut self, e: ElementRef<'_>) -> Arc<Code> {
        let language = e.value().attr("lang").unwrap_or_default().to_owned();
        let mut text: String = e.text().collect();
        if text.ends_with('\n') {
            text.pop();
        }
        let key = (language, text);
        let code = self.old.remove(&key).unwrap_or_else(|| {
            Arc::new(Code {
                lines: highlight_code(&key.0, &key.1),
                language: key.0.clone(),
                text: key.1.clone(),
            })
        });
        self.new.insert(key, Arc::clone(&code));
        code
    }
}

fn centered(mut n: Node) -> Node {
    n.center = true;
    if let Block::Group(body) = n.block {
        n.block = Block::Group(body.into_iter().map(centered).collect());
    }
    n
}

/// Adds text the way a browser would: runs of white space become one space.
fn push_text(out: &mut Vec<Inline>, raw: &str, cx: &Context) {
    let after_space = match out.last() {
        None | Some(Inline::Break) => true,
        Some(Inline::Text { text, .. }) => text.ends_with(' '),
        Some(_) => false,
    };
    let mut text = String::with_capacity(raw.len());
    let mut space = after_space;
    for c in raw.chars() {
        if matches!(c, ' ' | '\n' | '\t' | '\r' | '\u{c}') {
            if !space {
                text.push(' ');
            }
            space = true;
        } else {
            text.push(c);
            space = false;
        }
    }
    if text.is_empty() {
        return;
    }
    if let Some(Inline::Text {
        text: last,
        style,
        link,
    }) = out.last_mut()
        && *style == cx.style
        && *link == cx.link
    {
        return last.push_str(&text);
    }
    out.push(Inline::Text {
        text,
        style: cx.style,
        link: cx.link.clone(),
    });
}

/// Drops white space at both ends of a paragraph.
fn trim(mut v: Vec<Inline>) -> Vec<Inline> {
    while let Some(last) = v.last_mut() {
        match last {
            Inline::Break => {}
            Inline::Text { text, .. } => {
                text.truncate(text.trim_end_matches(' ').len());
                if !text.is_empty() {
                    break;
                }
            }
            _ => break,
        }
        v.pop();
    }
    if let Some(Inline::Text { text, .. }) = v.first_mut() {
        let n = text.len() - text.trim_start_matches(' ').len();
        text.drain(..n);
        if text.is_empty() {
            v.remove(0);
        }
    }
    v
}

/// The words of a piece of content, for accessibility and copying.
pub fn plain_text(content: &[Inline]) -> String {
    content
        .iter()
        .map(|i| match i {
            Inline::Text { text, .. } => text.as_str(),
            Inline::Break => "\n",
            Inline::Image { alt, .. } => alt.as_str(),
            Inline::Check(true) => "[x] ",
            Inline::Check(false) => "[ ] ",
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::render;

    fn tree(md: &str) -> Vec<Node> {
        render(md, &mut CodeCache::default()).blocks
    }

    fn text(n: &Node) -> String {
        match &n.block {
            Block::Paragraph(c) | Block::Heading { content: c, .. } => plain_text(c),
            other => panic!("no text in {other:?}"),
        }
    }

    #[test]
    fn paragraphs_styles_and_links() {
        let t = tree("Hi **b *bi*** `c`\nnext [l](https://x.y) ~~d~~  \nend\n\n# T");
        assert_eq!(text(&t[0]), "Hi b bi c next l d\nend");
        assert_eq!((t[0].line, t[0].end_line, t[1].line), (1, 3, 5));
        assert_eq!(t[1].anchors, ["t"]);
        let Block::Paragraph(c) = &t[0].block else {
            panic!()
        };
        let styled = |want: &str| {
            c.iter()
                .find_map(|i| match i {
                    Inline::Text { text, style, link } if text == want => {
                        Some((*style, link.clone()))
                    }
                    _ => None,
                })
                .unwrap()
        };
        assert!(styled("bi").0.bold && styled("bi").0.italic);
        assert!(styled("c").0.code && styled("d").0.strike);
        assert_eq!(styled("l").1.as_deref(), Some("https://x.y"));
    }

    #[test]
    fn lists_and_tasks() {
        let t = tree("3. a\n4. b\n\n- [x] done\n- [ ] todo\n  - inner\n\n+ [ ] loose\n\n+ two");
        let Block::List {
            start: Some(3),
            items,
        } = &t[0].block
        else {
            panic!("{t:?}")
        };
        assert_eq!(items.len(), 2);
        let Block::List { start: None, items } = &t[1].block else {
            panic!()
        };
        assert_eq!((items[0].task, items[1].task), (Some(true), Some(false)));
        assert_eq!(text(&items[0].body[0]), "done");
        assert!(matches!(items[1].body[1].block, Block::List { .. }));
        let Block::List { items, .. } = &t[2].block else {
            panic!()
        };
        assert_eq!((items[0].task, items[1].task), (Some(false), None));
        assert_eq!(text(&items[0].body[0]), "loose");
    }

    #[test]
    fn tables_alerts_code_and_html() {
        let t = tree(
            "| a | b |\n|:-:|--:|\n| 1 | **2** |\n\n> [!WARNING]\n> careful\n\n```rs\nfn a() {}\n\n```\n\n<details open><summary>More</summary>\n\ninside\n\n</details>\n\n<div align=\"center\"><img src=\"a.png\" width=\"120\" alt=\"Logo\"></div>\n",
        );
        let Block::Table { align, rows } = &t[0].block else {
            panic!()
        };
        assert_eq!(align, &[Align::Center, Align::Right]);
        assert!(rows[0].header && !rows[1].header);
        assert_eq!(plain_text(&rows[1].cells[1]), "2");
        let Block::Alert { kind, title, body } = &t[1].block else {
            panic!()
        };
        assert_eq!(
            (*kind, title.as_str(), text(&body[0])),
            (AlertKind::Warning, "Warning", "careful".into())
        );
        let Block::Code(c) = &t[2].block else {
            panic!()
        };
        assert_eq!(
            (c.language.as_str(), c.text.as_str()),
            ("rs", "fn a() {}\n")
        );
        assert_eq!(c.lines.as_ref().unwrap().len(), 2);
        let Block::Details {
            summary,
            open: true,
            body,
        } = &t[3].block
        else {
            panic!("{:?}", t[3])
        };
        assert_eq!(
            (plain_text(summary), text(&body[0])),
            ("More".into(), "inside".into())
        );
        let Block::Group(g) = &t[4].block else {
            panic!()
        };
        assert!(g[0].center);
        assert!(matches!(&g[0].block, Block::Paragraph(c)
            if matches!(&c[0], Inline::Image { width: Some(120.0), alt, .. } if alt == "Logo")));
    }

    #[test]
    fn footnotes_link_both_ways() {
        let t = tree("a[^n]\n\n[^n]: note");
        assert_eq!(t[0].anchors, ["fnref-n"]);
        let Block::Footnotes(f) = &t[1].block else {
            panic!("{t:?}")
        };
        let Block::List { items, .. } = &f[0].block else {
            panic!()
        };
        assert_eq!(items[0].body[0].anchors, ["fn-n"]);
        assert!(text(&items[0].body[0]).starts_with("note"));
    }

    #[test]
    fn unchanged_code_is_not_coloured_again() {
        let mut cache = CodeCache::default();
        let code = |r: &crate::markdown::Rendered| match &r.blocks[0].block {
            Block::Code(c) => Arc::clone(c),
            _ => panic!(),
        };
        let a = render("```rs\nlet a = 1;\n```\n", &mut cache);
        let b = render("```rs\nlet a = 1;\n```\nmore\n", &mut cache);
        assert!(Arc::ptr_eq(&code(&a), &code(&b)));
        render("nothing", &mut cache);
        assert!(cache.0.is_empty());
    }

    #[test]
    fn hostile_nesting_is_survived() {
        for md in [
            ">".repeat(20_000) + " x",
            "<div>".repeat(20_000) + "x",
            "<b>".repeat(20_000) + "x",
            "*a ".repeat(20_000),
            "[".repeat(20_000),
            "- ".repeat(3_000) + "x",
        ] {
            let _ = tree(&md);
        }
    }
}
