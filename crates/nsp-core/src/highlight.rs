//! Syntax highlighting with the Sublime Text grammars that `bat` ships, about 200
//! languages. Colours are not decided here: each span gets a [`Token`], and the theme maps
//! tokens to colours when drawing. Switching theme therefore costs nothing.

use crate::buffer::line_len;
use crate::folds::{self, Fold};
use crate::language;
use crate::worker::{Interrupt, Worker};
use ropey::Rope;
use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, LazyLock};
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Token {
    #[default]
    Plain,
    Keyword,
    String,
    Number,
    Comment,
    Function,
    Type,
    Property,
    Heading,
    Link,
    Meta,
    Invalid,
}

impl Token {
    /// The class used in exported HTML.
    pub const fn class(self) -> &'static str {
        match self {
            Self::Plain => "tok-plain",
            Self::Keyword => "tok-keyword",
            Self::String => "tok-string",
            Self::Number => "tok-number",
            Self::Comment => "tok-comment",
            Self::Function => "tok-function",
            Self::Type => "tok-type",
            Self::Property => "tok-property",
            Self::Heading => "tok-heading",
            Self::Link => "tok-link",
            Self::Meta => "tok-meta",
            Self::Invalid => "tok-invalid",
        }
    }

    pub const ALL: [Self; 12] = [
        Self::Plain,
        Self::Keyword,
        Self::String,
        Self::Number,
        Self::Comment,
        Self::Function,
        Self::Type,
        Self::Property,
        Self::Heading,
        Self::Link,
        Self::Meta,
        Self::Invalid,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Style {
    pub token: Token,
    pub bold: bool,
    pub italic: bool,
}

/// A styled run inside one line. Spans cover the line from the start; anything after the
/// last one is plain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// Length in bytes.
    pub len: u32,
    pub style: Style,
}

pub type LineSpans = Arc<[Span]>;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);
static POWERSHELL: LazyLock<SyntaxSet> = LazyLock::new(crate::powershell::syntax_set);

/// A grammar together with the set its rules refer to.
#[derive(Clone, Copy)]
struct Grammar {
    set: &'static SyntaxSet,
    syntax: &'static SyntaxReference,
}

fn powershell() -> Option<Grammar> {
    let set = &*POWERSHELL;
    let syntax = set.syntaxes().first()?;
    Some(Grammar { set, syntax })
}

/// Scope prefixes, most specific first within a family. The innermost scope that matches
/// anything decides.
static RULES: LazyLock<Vec<(Scope, Token)>> = LazyLock::new(|| {
    use Token::*;
    [
        ("source", Plain),
        ("meta.interpolation", Plain),
        ("meta.embedded", Plain),
        ("comment", Comment),
        ("entity.name.tag.yaml", Property),
        ("entity.name.tag.toml", Property),
        ("entity.name.tag", Keyword),
        ("entity.name.section", Heading),
        ("markup.heading", Heading),
        ("entity.name.function", Function),
        ("entity.name.macro", Function),
        ("support.function", Function),
        ("support.macro", Function),
        ("variable.function", Function),
        ("entity.name.label", Property),
        ("entity.other.attribute-name", Property),
        ("entity.other.inherited-class", Type),
        ("entity.name", Type),
        ("support.type.property-name", Property),
        ("support.type", Type),
        ("support.class", Type),
        ("support.constant", Number),
        ("variable.other.member", Property),
        ("variable.other.property", Property),
        ("variable.other.object.property", Property),
        ("variable.parameter", Property),
        ("variable.annotation", Meta),
        ("variable.language", Keyword),
        ("constant.numeric", Number),
        ("constant.language", Number),
        ("constant.character", Number),
        ("constant.other.color", Number),
        ("string.other.link", Link),
        ("string", String),
        ("keyword.operator.word", Keyword),
        ("keyword.operator.logical.python", Keyword),
        ("keyword.operator", Plain),
        ("keyword.other.unit", Number),
        ("keyword", Keyword),
        ("storage", Keyword),
        ("meta.preprocessor", Meta),
        ("meta.annotation", Meta),
        ("meta.diff", Meta),
        ("markup.underline.link", Link),
        ("meta.link.inline.description", Link),
        ("meta.link.reference.description", Link),
        ("meta.image.inline.description", Link),
        ("markup.inserted", String),
        ("markup.deleted", Invalid),
        ("markup.changed", Number),
        ("markup.raw", String),
        ("markup.quote", Comment),
        ("punctuation.definition.heading", Meta),
        ("punctuation.definition.list_item", Meta),
        ("punctuation.definition.bold", Meta),
        ("punctuation.definition.italic", Meta),
        ("punctuation.definition.raw", Meta),
        ("punctuation.definition.blockquote", Meta),
        ("punctuation.definition.link", Meta),
        ("punctuation.definition.image", Meta),
        ("punctuation.definition.metadata", Meta),
        ("punctuation.definition.thematic-break", Meta),
        ("punctuation.separator.table-cell", Meta),
        ("punctuation.section.table-header", Meta),
        ("invalid", Invalid),
    ]
    .into_iter()
    .filter_map(|(s, t)| Some((Scope::new(s).ok()?, t)))
    .collect()
});

static MAPPING_KEY: LazyLock<Scope> =
    LazyLock::new(|| Scope::new("meta.mapping.key").unwrap_or_default());
static BOLD: LazyLock<Scope> = LazyLock::new(|| Scope::new("markup.bold").unwrap_or_default());
static ITALIC: LazyLock<Scope> = LazyLock::new(|| Scope::new("markup.italic").unwrap_or_default());

/// Lines longer than this stay plain. Minified bundles are not read line by line.
const MAX_LINE_BYTES: usize = 10_000;

#[derive(Clone)]
struct LineState {
    set: &'static SyntaxSet,
    parse: ParseState,
    scopes: ScopeStack,
}

#[derive(Default)]
struct Tokenizer {
    /// Scopes repeat endlessly, so each is matched against the rules once.
    seen: HashMap<Scope, Option<Token>>,
}

impl Tokenizer {
    fn token(&mut self, scope: Scope) -> Option<Token> {
        *self.seen.entry(scope).or_insert_with(|| {
            RULES
                .iter()
                .find(|(prefix, _)| prefix.is_prefix_of(scope))
                .map(|r| r.1)
        })
    }

    fn style(&mut self, stack: &ScopeStack) -> Style {
        let scopes = stack.as_slice();
        let mut style = Style::default();
        for &s in scopes {
            style.bold |= BOLD.is_prefix_of(s);
            style.italic |= ITALIC.is_prefix_of(s);
        }
        style.token = scopes
            .iter()
            .rev()
            .find_map(|&s| self.token(s))
            .unwrap_or_default();
        // A key in JSON is a string to its grammar; showing it as one hides the structure.
        if style.token == Token::String && scopes.iter().any(|&s| MAPPING_KEY.is_prefix_of(s)) {
            style.token = Token::Property;
        }
        style.bold |= style.token == Token::Heading;
        style
    }

    /// Tokenises one line, without its line break, and advances the state past it.
    fn line(&mut self, state: &mut LineState, text: &str) -> Vec<Span> {
        if text.len() > MAX_LINE_BYTES {
            return Vec::new();
        }
        // The grammars expect every line to end in a line break.
        let with_break = format!("{text}\n");
        let Ok(ops) = state.parse.parse_line(&with_break, state.set) else {
            return Vec::new();
        };
        let mut spans: Vec<Span> = Vec::new();
        let mut at = 0;
        let mut push = |from: usize, to: usize, style: Style| {
            let (from, to) = (from.min(text.len()), to.min(text.len()));
            if from == to {
                return;
            }
            let len = (to - from) as u32;
            match spans.last_mut() {
                Some(s) if s.style == style => s.len += len,
                _ => spans.push(Span { len, style }),
            }
        };
        for (i, op) in &ops {
            if *i > at {
                push(at, *i, self.style(&state.scopes));
                at = *i;
            }
            if state.scopes.apply(op).is_err() {
                return Vec::new();
            }
        }
        push(at, with_break.len(), self.style(&state.scopes));
        if spans.last().is_some_and(|s| s.style == Style::default()) {
            spans.pop();
        }
        spans
    }
}

fn start_state(grammar: Grammar) -> LineState {
    LineState {
        set: grammar.set,
        parse: ParseState::new(grammar.syntax),
        scopes: ScopeStack::new(),
    }
}

fn syntax_for_file(filename: &str, first_line: &str) -> Option<Grammar> {
    let set = &*SYNTAXES;
    let grammar = |syntax| Grammar { set, syntax };
    if language::is_markdown(filename) {
        return set.find_syntax_by_name("Markdown").map(grammar);
    }
    let label = language::label(filename);
    if label == "PowerShell" {
        return powershell();
    }
    let ext = filename.rsplit_once('.').map_or("", |(_, e)| e);
    let found = set
        .find_syntax_by_extension(filename)
        .or_else(|| set.find_syntax_by_extension(ext))
        .or_else(|| set.find_syntax_by_extension(&ext.to_lowercase()))
        .or_else(|| (label != language::PLAIN_TEXT).then(|| set.find_syntax_by_token(label))?)
        .or_else(|| set.find_syntax_by_first_line(first_line))?;
    (found.name != "Plain Text").then_some(grammar(found))
}

fn syntax_for_fence(info: &str) -> Option<Grammar> {
    let name = info
        .trim()
        .split(|c: char| c.is_whitespace() || c == ',' || c == '{')
        .next()?
        .to_lowercase();
    let name = match name.as_str() {
        "" | "text" | "txt" | "plain" | "plaintext" => return None,
        "shell" | "zsh" | "console" => "bash",
        "mjs" | "cjs" | "jsx" | "node" => "js",
        "mts" | "cts" => "ts",
        "powershell" | "pwsh" | "ps1" | "ps" => return powershell(),
        "c++" => "cpp",
        "c#" | "csharp" => "cs",
        "f#" => "fs",
        "golang" => "go",
        "htm" => "html",
        "patch" => "diff",
        "docker" => "dockerfile",
        "jsonc" | "json5" => "json",
        other => other,
    };
    let set = &*SYNTAXES;
    let syntax = set.find_syntax_by_token(name)?;
    Some(Grammar { set, syntax })
}

/// Tokenises a fenced code block. `None` when the language is unknown.
pub fn highlight_code(info: &str, code: &str) -> Option<Vec<LineSpans>> {
    /// Past this a code block is a data dump; colouring it would hold up the preview.
    const MAX_CODE: usize = 256 * 1024;
    if code.len() > MAX_CODE {
        return None;
    }
    let mut state = start_state(syntax_for_fence(info)?);
    let mut tokenizer = Tokenizer::default();
    Some(
        code.split('\n')
            .map(|l| tokenizer.line(&mut state, l).into())
            .collect(),
    )
}

/// Asks for the lines on screen to be coloured.
#[derive(Clone)]
pub struct Request {
    pub doc: u64,
    pub revision: u64,
    pub rope: Rope,
    pub filename: String,
    /// Lines before this one are the same as in the last answer the caller received.
    pub dirty_from: usize,
    pub visible: Range<usize>,
}

pub enum Output {
    Lines {
        doc: u64,
        revision: u64,
        first: usize,
        lines: Vec<LineSpans>,
    },
    Folds {
        doc: u64,
        revision: u64,
        folds: Arc<[Fold]>,
    },
}

/// Saved states, one every this many lines, from which highlighting can resume.
const CHECKPOINT: usize = 64;
/// Lines coloured beyond the visible ones, so scrolling rarely shows plain text.
const MARGIN: usize = 80;
/// A jump further than this shows a quick guess first and the exact colours after.
const FAR: usize = 1_500;
/// Above this the exact pass from the top is skipped and the guess stands.
const MAX_EXACT_BYTES: usize = 24 * 1024 * 1024;

struct Doc {
    id: u64,
    filename: String,
    syntax: Option<Grammar>,
    /// `states[i]` is the state before line `i * CHECKPOINT`.
    states: Vec<LineState>,
    folds_for: Option<u64>,
}

/// Starts the highlighting thread. `emit` is called from it.
pub fn spawn(emit: impl Fn(Output) + Send + 'static) -> std::io::Result<Worker<Request>> {
    let mut tokenizer = Tokenizer::default();
    // Switching between a few tabs shouldn't start over each time.
    let mut docs: Vec<Doc> = Vec::new();
    Worker::spawn("highlight", move |req: Request, interrupt| {
        let known = docs
            .iter()
            .position(|d| d.id == req.doc && d.filename == req.filename);
        let mut doc = if let Some(i) = known {
            docs.remove(i)
        } else {
            docs.retain(|d| d.id != req.doc);
            let first = Cow::from(req.rope.line(0)).into_owned();
            Doc {
                id: req.doc,
                syntax: syntax_for_file(&req.filename, &first),
                filename: req.filename.clone(),
                states: Vec::new(),
                folds_for: None,
            }
        };
        doc.states.truncate(req.dirty_from / CHECKPOINT + 1);
        if let Some(syntax) = doc.syntax {
            highlight(
                &mut tokenizer,
                syntax,
                &mut doc.states,
                &req,
                interrupt,
                &emit,
            );
        }
        if doc.folds_for != Some(req.revision) && !interrupt.raised() {
            let markdown = language::is_markdown(&req.filename);
            emit(Output::Folds {
                doc: req.doc,
                revision: req.revision,
                folds: folds::compute(&req.rope, markdown).into(),
            });
            doc.folds_for = Some(req.revision);
        }
        docs.push(doc);
        if docs.len() > 8 {
            docs.remove(0);
        }
    })
}

fn highlight(
    tokenizer: &mut Tokenizer,
    syntax: Grammar,
    states: &mut Vec<LineState>,
    req: &Request,
    interrupt: &Interrupt<'_, Request>,
    emit: &impl Fn(Output),
) {
    let rope = &req.rope;
    let total = rope.len_lines();
    let from = req.visible.start.saturating_sub(MARGIN).min(total);
    let to = (req.visible.end + MARGIN).min(total);
    let send = |first, lines| {
        emit(Output::Lines {
            doc: req.doc,
            revision: req.revision,
            first,
            lines,
        });
    };
    if states.is_empty() {
        states.push(start_state(syntax));
    }
    let known = (states.len() - 1) * CHECKPOINT;
    if from > known + FAR {
        let mut state = start_state(syntax);
        // A short run up gives the grammar a chance to find its feet.
        let lead = from.saturating_sub(MARGIN);
        for l in lead..from {
            tokenizer.line(&mut state, &line_text(rope, l));
        }
        let lines = (from..to)
            .map(|l| tokenizer.line(&mut state, &line_text(rope, l)).into())
            .collect();
        send(from, lines);
        if rope.len_bytes() > MAX_EXACT_BYTES {
            return;
        }
    }
    let start = known.min(from / CHECKPOINT * CHECKPOINT);
    let mut state = states[start / CHECKPOINT].clone();
    let mut lines: Vec<LineSpans> = Vec::with_capacity(to - from);
    for l in start..to {
        if l % CHECKPOINT == 0 {
            if l / CHECKPOINT == states.len() {
                states.push(state.clone());
            }
            if interrupt.raised() {
                // What is finished is still right for this revision.
                break;
            }
        }
        let spans = tokenizer.line(&mut state, &line_text(rope, l));
        if l >= from {
            lines.push(spans.into());
        }
    }
    if !lines.is_empty() {
        send(from, lines);
    }
}

fn line_text(rope: &Rope, line: usize) -> Cow<'_, str> {
    let n = line_len(rope, line);
    rope.line(line).slice(..n).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn tokens(info: &str, code: &str) -> Vec<(String, Token)> {
        let lines = highlight_code(info, code).unwrap();
        let mut out = Vec::new();
        for (text, spans) in code.split('\n').zip(lines) {
            let mut at = 0;
            for s in spans.iter() {
                let end = at + s.len as usize;
                out.push((text[at..end].trim().to_owned(), s.style.token));
                at = end;
            }
        }
        out
    }

    #[test]
    fn colours_common_languages() {
        let has = |info, code, text: &str, token| {
            let t = tokens(info, code);
            assert!(t.contains(&(text.into(), token)), "{info}: {text} in {t:?}");
        };
        has("rust", "fn go() { \"s\"; 1 } // c", "fn", Token::Keyword);
        has("rs", "fn go() { \"s\"; 1 } // c", "go", Token::Function);
        has("rs", "fn go() { \"s\"; 1 } // c", "\"s\"", Token::String);
        has("rs", "fn go() { \"s\"; 1 } // c", "// c", Token::Comment);
        has("ts", "const x = 1;", "const", Token::Keyword);
        has("json", "{\"a\": \"b\"}", "\"a\"", Token::Property);
        has("json", "{\"a\": \"b\"}", "\"b\"", Token::String);
        has("yaml", "key: 1", "key", Token::Property);
        has("py", "def f(): return None", "def", Token::Keyword);
        has("diff", "+a\n-b", "+a", Token::String);
        let ps = "function Get-It { $x = 'a'; if ($x -eq 1) { Write-Host \"v $x\" } } # c";
        has("ps1", ps, "Get-It", Token::Function);
        has("ps1", ps, "if", Token::Keyword);
        has("ps1", ps, "-eq", Token::Keyword);
        has("ps1", ps, "'a'", Token::String);
        has("ps1", ps, "$x", Token::Property);
        has("ps1", ps, "# c", Token::Comment);
        has(
            "ps1",
            "<# a\nb #>\nWrite-Host",
            "Write-Host",
            Token::Function,
        );
        has("md", "# Title", "Title", Token::Heading);
    }

    #[test]
    fn every_language_of_version_1_still_works() {
        for name in "bash c cpp csharp css diff go html java javascript json kotlin lua \
                     markdown php powershell python ruby rust sql swift toml tsx typescript xml \
                     yaml sh shell zsh js jsx mjs cjs ts py rb rs yml c++ cs ps1 pwsh md htm patch"
            .split_whitespace()
        {
            assert!(syntax_for_fence(name).is_some(), "{name}");
        }
        assert!(syntax_for_fence("  TypeScript ").is_some());
        assert!(syntax_for_fence("js title=example.js").is_some());
        assert!(syntax_for_fence("ts{1,3}").is_some());
        for bad in ["", "nosuchlang", "../../etc/passwd", "text"] {
            assert!(syntax_for_fence(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn finds_grammars_for_files() {
        let name = |f: &str, first: &str| syntax_for_file(f, first).map(|g| g.syntax.name.as_str());
        assert_eq!(name("a.md", ""), Some("Markdown"));
        assert_eq!(name("a.mdx", ""), Some("Markdown"));
        assert_eq!(name("MAIN.RS", ""), Some("Rust"));
        assert_eq!(name("Makefile", ""), Some("Makefile"));
        assert_eq!(name("script", "#!/usr/bin/env python3\n"), Some("Python"));
        assert_eq!(name("a.txt", ""), None);
        assert_eq!(name("LICENSE", "MIT"), None);
    }

    #[test]
    fn worker_colours_the_visible_part_and_follows_edits() {
        let (tx, rx) = mpsc::channel();
        let w = spawn(move |o| drop(tx.send(o))).unwrap();
        let mut text = "let a = 1;\n".repeat(5000);
        let ask = |revision, text: &str, dirty_from, visible: Range<usize>| {
            w.submit(Request {
                doc: 1,
                revision,
                rope: Rope::from_str(text),
                filename: "a.rs".into(),
                dirty_from,
                visible: visible.clone(),
            });
            // The last answer for a request is the exact one, right before the folds.
            let mut last = None;
            while let Ok(o) = rx.recv_timeout(Duration::from_secs(20)) {
                match o {
                    Output::Lines {
                        revision: r,
                        first,
                        lines,
                        ..
                    } if r == revision => {
                        last = Some(lines[visible.start - first][0].style.token);
                    }
                    Output::Folds { .. } => break,
                    Output::Lines { .. } => {}
                }
            }
            last.unwrap()
        };
        assert_eq!(ask(1, &text, 0, 4000..4040), Token::Keyword);
        // Opening a comment at the top changes every line below it.
        text.insert_str(0, "/*\n");
        assert_eq!(ask(2, &text, 0, 4000..4040), Token::Comment);
        text.insert_str(3, "*/\n");
        assert_eq!(ask(3, &text, 1, 4000..4040), Token::Keyword);
    }
}
