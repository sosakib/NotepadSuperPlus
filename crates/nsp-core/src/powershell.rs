//! A PowerShell grammar. The one in the bundled set needs a C regex engine, which this
//! project avoids, so this small one stands in for it.

use std::collections::HashMap;
use syntect::parsing::syntax_definition::{
    Context, ContextReference, MatchOperation, MatchPattern, Pattern, SyntaxDefinition,
};
use syntect::parsing::{Scope, SyntaxSet, SyntaxSetBuilder};

const KEYWORDS: &str = "begin|break|catch|class|clean|continue|data|do|dynamicparam|else|elseif|end|enum|exit|filter|finally|for|foreach|from|function|hidden|if|in|param|process|return|static|switch|throw|trap|try|until|using|while";
const OPERATORS: &str = "[ic]?(?:eq|ne|gt|ge|lt|le|like|notlike|match|notmatch|contains|notcontains|in|notin|replace|split)|and|or|xor|not|band|bor|bxor|bnot|shl|shr|is|isnot|as|join|f";

/// Pattern, scope, and the context to enter (`"<"` leaves the current one).
type Rule<'a> = (&'a str, &'a str, &'a str);

pub(crate) fn syntax_set() -> SyntaxSet {
    let keywords = format!(r"(?i)(?<![-\w$.])(?:{KEYWORDS})\b(?!-)");
    let operators = format!(r"(?i)(?<!\w)-(?:{OPERATORS})\b");
    let variable = r"\$(?:\{[^}\n]*\}|(?:\w+:)?\w+|[$?^])";
    let contexts: [(&str, &str, &[Rule<'_>]); 7] = [
        ("__start", "", &[("", "", "__main")]),
        ("__main", "source.powershell", &[("", "", "main")]),
        (
            "main",
            "",
            &[
                ("<#", "comment.block", "block"),
                ("#.*$", "comment.line", ""),
                (r#"@"$"#, "string.quoted", "here-double"),
                (r"@'$", "string.quoted", "here-single"),
                ("\"", "string.quoted", "double"),
                ("'(?:[^'\n]|'')*'?", "string.quoted", ""),
                (r"(?i)\$(?:true|false|null)\b", "constant.language", ""),
                (variable, "variable.parameter", ""),
                (r"(?i)(?<=function )\s*[\w:-]+", "entity.name.function", ""),
                (keywords.as_str(), "keyword.control", ""),
                (operators.as_str(), "keyword.operator.word", ""),
                (r"\[[\w.]+(?:\[\])?\]", "support.type", ""),
                (
                    r"(?i)\b(?:0x[0-9a-f]+|\d+(?:\.\d+)?(?:[kmgtp]b)?)\b",
                    "constant.numeric",
                    "",
                ),
                (r"\b[A-Za-z]+-[A-Za-z]\w*", "support.function", ""),
                (r"(?<![\w-])-[A-Za-z]\w*", "entity.other.attribute-name", ""),
            ],
        ),
        ("block", "comment.block", &[("#>", "", "<")]),
        (
            "double",
            "string.quoted",
            &[
                ("`.|\"\"", "constant.character.escape", ""),
                (variable, "variable.parameter", ""),
                ("\"|$", "", "<"),
            ],
        ),
        (
            "here-double",
            "string.quoted",
            &[(variable, "variable.parameter", ""), ("^\"@", "", "<")],
        ),
        ("here-single", "string.quoted", &[("^'@", "", "<")]),
    ];
    let scopes = |s: &str| -> Vec<Scope> {
        Scope::new(s)
            .ok()
            .filter(|_| !s.is_empty())
            .into_iter()
            .collect()
    };
    let contexts: HashMap<String, Context> = contexts
        .into_iter()
        .map(|(name, scope, rules)| {
            let mut c = Context::new(false);
            c.meta_content_scope = scopes(scope);
            c.patterns = rules
                .iter()
                .map(|&(regex, scope, to)| {
                    let operation = match to {
                        "" => MatchOperation::None,
                        "<" => MatchOperation::Pop,
                        name => MatchOperation::Push(named(name)),
                    };
                    Pattern::Match(MatchPattern::new(
                        false,
                        // Lines arrive with their line break; `$` has to match before it.
                        format!("(?m){regex}"),
                        scopes(scope),
                        None,
                        operation,
                        None,
                    ))
                })
                .collect();
            (name.to_owned(), c)
        })
        .collect();
    let mut builder = SyntaxSetBuilder::new();
    builder.add(SyntaxDefinition {
        name: "PowerShell".into(),
        file_extensions: ["ps1", "psm1", "psd1", "powershell"]
            .map(String::from)
            .to_vec(),
        scope: scopes("source.powershell").pop().unwrap_or_default(),
        first_line_match: None,
        hidden: false,
        variables: HashMap::new(),
        contexts,
    });
    builder.build()
}

/// The variants can't be built directly outside `syntect`, but they can be deserialised.
fn named(context: &str) -> Vec<ContextReference> {
    serde_json::from_value(serde_json::json!([{ "Named": context }])).unwrap_or_default()
}
