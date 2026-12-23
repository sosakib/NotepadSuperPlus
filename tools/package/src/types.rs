//! What each file type is called.

use nsp_core::language;

/// The kind of a file, as file managers show it.
pub fn description(ext: &str) -> String {
    match ext {
        "txt" => "Text document".into(),
        "csv" => "Comma separated values".into(),
        "ini" | "cfg" | "conf" | "properties" | "env" => "Configuration file".into(),
        "gitignore" => "Git ignore list".into(),
        "gitattributes" => "Git attributes".into(),
        "editorconfig" => "EditorConfig settings".into(),
        "bat" | "cmd" => "Windows batch file".into(),
        _ if language::is_markdown(&format!("x.{ext}")) => "Markdown document".into(),
        _ => match language::label(&format!("x.{ext}")) {
            language::PLAIN_TEXT => format!("{} file", ext.to_uppercase()),
            name => format!("{name} file"),
        },
    }
}

/// The freedesktop.org name of a type. Existing names are used where shared-mime-info has
/// one, so the icons also apply where other programs decide the type.
pub fn mime(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "md" | "markdown" | "mdown" | "mkd" => "text/markdown",
        "mdx" => "text/x-mdx",
        "txt" => "text/plain",
        "log" => "text/x-log",
        "rst" => "text/x-rst",
        "tex" => "text/x-tex",
        "diff" | "patch" => "text/x-patch",
        "json" => "application/json",
        "jsonc" => "application/x-jsonc",
        "csv" => "text/csv",
        "yaml" | "yml" => "application/yaml",
        "toml" => "application/toml",
        "xml" => "application/xml",
        "ini" => "text/x-ini",
        "cfg" => "text/x-cfg",
        "conf" => "text/x-conf",
        "properties" => "text/x-java-properties",
        "env" => "text/x-dotenv",
        "gitignore" => "text/x-gitignore",
        "gitattributes" => "text/x-gitattributes",
        "editorconfig" => "text/x-editorconfig",
        "dockerfile" => "text/x-dockerfile",
        "html" | "htm" => "text/html",
        "vue" => "text/x-vue",
        "svelte" => "text/x-svelte",
        "svg" => "image/svg+xml",
        "css" => "text/css",
        "scss" => "text/x-scss",
        "sass" => "text/x-sass",
        "less" => "text/x-less",
        "js" | "mjs" | "cjs" => "text/javascript",
        "jsx" => "text/x-jsx",
        "ts" => "text/x-typescript",
        "tsx" => "text/x-tsx",
        "rs" => "text/rust",
        "go" => "text/x-go",
        "zig" => "text/x-zig",
        "c" => "text/x-csrc",
        "h" => "text/x-chdr",
        "cpp" | "cc" | "cxx" => "text/x-c++src",
        "hpp" => "text/x-c++hdr",
        "cs" => "text/x-csharp",
        "m" => "text/x-objcsrc",
        "mm" => "text/x-objc++src",
        "swift" => "text/x-swift",
        "java" => "text/x-java",
        "kt" | "kts" => "text/x-kotlin",
        "dart" => "application/vnd.dart",
        "scala" => "text/x-scala",
        "groovy" => "text/x-groovy",
        "gradle" => "text/x-gradle",
        "py" => "text/x-python",
        "rb" => "application/x-ruby",
        "php" => "application/x-php",
        "lua" => "text/x-lua",
        "pl" => "application/x-perl",
        "r" => "text/x-r",
        "jl" => "text/julia",
        "ex" | "exs" => "text/x-elixir",
        "erl" => "text/x-erlang",
        "hs" => "text/x-haskell",
        "clj" => "text/x-clojure",
        "elm" => "text/x-elm",
        "sql" => "application/sql",
        "graphql" => "application/graphql",
        "proto" => "text/x-protobuf",
        "sh" | "bash" | "zsh" => "application/x-shellscript",
        "ps1" | "psm1" | "psd1" => "application/x-powershell",
        "bat" | "cmd" => "application/x-bat",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_is_named() {
        for k in nsp_icons::kinds() {
            assert!(mime(k.extension).is_some(), "{}", k.extension);
            let d = description(k.extension);
            assert!(d.is_ascii() && d.len() > 5 && !d.contains('"'), "{d}");
        }
    }
}
