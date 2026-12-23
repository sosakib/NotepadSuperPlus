//! Metadata between `---` lines at the top of a document.
//!
//! Only shown, never acted on, so flat `key: value` pairs and simple lists are parsed and
//! anything nested is kept word for word rather than lost.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub value: String,
    /// A nested block shown as written.
    pub raw: bool,
}

/// Splits off the metadata. The returned body has a blank line for each line removed, so
/// line numbers still match the file.
pub fn split(text: &str) -> (Option<Vec<Entry>>, std::borrow::Cow<'_, str>) {
    let whole = || (None, text.into());
    let fence = |l: &str| l.trim_end_matches(['\r', ' ', '\t']) == "---";
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return whole();
    };
    if !first.ends_with('\n') || !fence(first.trim_end_matches('\n')) {
        return whole();
    }
    let mut block = Vec::new();
    let mut end = first.len();
    let mut closed = false;
    for l in lines {
        end += l.len();
        let l = l.strip_suffix('\n').unwrap_or(l);
        if fence(l) {
            closed = true;
            break;
        }
        block.push(l.strip_suffix('\r').unwrap_or(l));
    }
    // `---` twice with nothing between is a divider, not metadata.
    if !closed || block.iter().all(|l| l.trim().is_empty()) {
        return whole();
    }
    let breaks = text[..end].matches('\n').count();
    let body = format!("{}{}", "\n".repeat(breaks), &text[end..]);
    (Some(entries(&block)), body.into())
}

fn unquote(v: &str) -> &str {
    let t = v.trim();
    for q in ['"', '\''] {
        if t.len() >= 2 && t.starts_with(q) && t.ends_with(q) {
            return &t[1..t.len() - 1];
        }
    }
    t
}

fn entries(block: &[&str]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let mut i = 0;
    while i < block.len() {
        let line = block[i];
        i += 1;
        if line.trim().is_empty() || line.starts_with(['#', ' ', '\t']) {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.is_empty() {
            continue;
        }
        let mut push = |value: String, raw| {
            out.push(Entry {
                key: key.trim().to_owned(),
                value,
                raw,
            });
        };
        let value = value.trim();
        if let Some(items) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
            let items: Vec<_> = items
                .split(',')
                .map(unquote)
                .filter(|s| !s.is_empty())
                .collect();
            push(items.join(", "), false);
        } else if !value.is_empty() && !matches!(value, "|" | ">" | "|-" | ">-") {
            push(unquote(value).to_owned(), false);
        } else {
            let start = i;
            while i < block.len()
                && (block[i].starts_with([' ', '\t']) || block[i].starts_with("- "))
            {
                i += 1;
            }
            let children: Vec<_> = block[start..i]
                .iter()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .collect();
            let list: Option<Vec<_>> = children
                .iter()
                .map(|l| l.strip_prefix("- ").map(unquote))
                .collect();
            match list {
                Some(items) => push(items.join(", "), false),
                None => push(children.join("\n"), true),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Vec<(String, String, bool)> {
        split(text)
            .0
            .unwrap()
            .into_iter()
            .map(|e| (e.key, e.value, e.raw))
            .collect()
    }

    #[test]
    fn reads_flat_metadata() {
        let doc = "---\n# note\n\ntitle: \"Hello\"\nurl: https://example.com/x\ntags: [a, 'b']\nlist:\n  - one\n  - two\nflush:\n- x\nempty:\nauthor:\n  name: Ada\n  city: London\n---\n# H\n";
        let want = [
            ("title", "Hello", false),
            ("url", "https://example.com/x", false),
            ("tags", "a, b", false),
            ("list", "one, two", false),
            ("flush", "x", false),
            ("empty", "", false),
            ("author", "name: Ada\ncity: London", true),
        ];
        assert_eq!(parsed(doc), want.map(|(k, v, r)| (k.into(), v.into(), r)));
    }

    #[test]
    fn keeps_line_numbers() {
        for nl in ["\n", "\r\n"] {
            let text = ["---", "title: T", "---", "# Heading", ""].join(nl);
            let (meta, body) = split(&text);
            assert_eq!(meta.unwrap()[0].value, "T");
            assert_eq!(body.lines().position(|l| l == "# Heading"), Some(3));
        }
    }

    #[test]
    fn leaves_other_documents_alone() {
        for text in [
            "",
            "# Just text\n",
            "# H\n\n---\na: b\n---\n",
            "---\n---\n",
            "---\na: b\n",
            "---",
        ] {
            let (meta, body) = split(text);
            assert!(meta.is_none(), "{text:?}");
            assert_eq!(body, text);
        }
    }
}
