//! Standalone HTML export. The page holds its own styles, follows the reader's light or
//! dark setting and refers to nothing on the network.

use crate::frontmatter;
use crate::highlight::Token;
use crate::markdown::{escape, to_html};
use crate::theme::{self, Syntax};

const CSS: &str = r#"
:root { color-scheme: light dark; }
body { font-family: system-ui, -apple-system, "Segoe UI", sans-serif; line-height: 1.7;
  max-width: 820px; margin: 2.5rem auto; padding: 0 1.25rem; overflow-wrap: break-word; }
h1, h2 { border-bottom: 1px solid rgba(128,128,128,.3); padding-bottom: .3em; }
code { font-family: ui-monospace, "Cascadia Code", Consolas, monospace; font-size: .9em;
  background: rgba(128,128,128,.15); padding: .15em .4em; border-radius: 4px; }
pre { background: rgba(128,128,128,.1); padding: 1rem; border-radius: 6px; overflow-x: auto; }
pre code { background: none; padding: 0; }
blockquote { margin: 0 0 1em; padding: .2em 1em; border-left: 3px solid rgba(128,128,128,.5);
  opacity: .8; }
table { border-collapse: collapse; }
th, td { border: 1px solid rgba(128,128,128,.4); padding: .4em .85em; }
img { max-width: 100%; }
.task-list-item { list-style: none; margin-left: -1.5em; }
.markdown-alert { padding: .5em 1em; margin: 0 0 1em; border-left: 4px solid #2563eb; }
.markdown-alert-title { font-weight: 600; margin: 0; }
.markdown-alert-tip { border-color: #16a34a; }
.markdown-alert-important { border-color: #a855f7; }
.markdown-alert-warning { border-color: #d97706; }
.markdown-alert-caution { border-color: #dc2626; }
.footnotes { font-size: .9em; border-top: 1px solid rgba(128,128,128,.3); }
"#;

fn token_css(s: &Syntax) -> String {
    [
        (Token::Keyword, s.keyword),
        (Token::String, s.string),
        (Token::Number, s.number),
        (Token::Comment, s.comment),
        (Token::Function, s.function),
        (Token::Type, s.ty),
        (Token::Property, s.property),
        (Token::Heading, s.heading),
        (Token::Link, s.link),
        (Token::Meta, s.meta),
        (Token::Invalid, s.invalid),
    ]
    .iter()
    .map(|(t, c)| format!(".{} {{ color: {}; }}\n", t.class(), c.hex()))
    .collect()
}

/// A complete HTML page for a Markdown document.
pub fn html(markdown: &str, title: &str) -> String {
    let (_, body) = frontmatter::split(markdown);
    let (content, _) = to_html(&body, false);
    let light = token_css(&theme::resolve("light", false).syntax);
    let dark = token_css(&theme::resolve("dark", true).syntax);
    format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{}</title>\n<style>{CSS}{light}@media (prefers-color-scheme: dark) {{\n{dark}}}\n</style>\n\
         </head>\n<body>\n{content}\n</body>\n</html>\n",
        escape(title)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_standalone_page() {
        let page = html(
            "---\na: b\n---\n# Hi\n\n**bold**\n\n```js\nlet a = '<';\n```\n",
            "doc.md",
        );
        assert!(page.starts_with("<!doctype html>"));
        for part in [
            "<h1",
            "<strong>bold</strong>",
            "tok-keyword",
            "&lt;",
            "<title>doc.md</title>",
        ] {
            assert!(page.contains(part), "{part}");
        }
        for part in [
            "**bold**",
            "a: b",
            "http://",
            "https://",
            "style=",
            "sourcepos",
        ] {
            assert!(!page.contains(part), "{part}");
        }
    }

    #[test]
    fn the_title_cannot_break_out() {
        let page = html("x", "</title><script>alert(1)</script>");
        assert!(!page.contains("<script>") && page.contains("&lt;script&gt;"));
    }
}
