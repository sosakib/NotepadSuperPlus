//! What a file is called in the status bar, and how its language comments out a line.

/// Extension, lowercase and sorted, to language name.
#[rustfmt::skip]
static LABELS: &[(&str, &str)] = &[
    ("1", "Troff"),
    ("2", "Troff"),
    ("3", "Troff"),
    ("4", "Troff"),
    ("4th", "Forth"),
    ("5", "Troff"),
    ("6", "Troff"),
    ("7", "Troff"),
    ("8", "Troff"),
    ("9", "Troff"),
    ("apl", "APL"),
    ("asc", "PGP"),
    ("asn", "ASN.1"),
    ("asn1", "ASN.1"),
    ("b", "Brainfuck"),
    ("bash", "Shell"),
    ("bat", "Batch"),
    ("bf", "Brainfuck"),
    ("build", "Python"),
    ("bzl", "Python"),
    ("c", "C"),
    ("c++", "C++"),
    ("cc", "C++"),
    ("cfg", "TTCN_CFG"),
    ("cjs", "JavaScript"),
    ("cl", "Common Lisp"),
    ("clj", "Clojure"),
    ("cljc", "Clojure"),
    ("cljs", "ClojureScript"),
    ("cljx", "Clojure"),
    ("cmake", "CMake"),
    ("cmake.in", "CMake"),
    ("cmd", "Batch"),
    ("cob", "Cobol"),
    ("coffee", "CoffeeScript"),
    ("cpp", "C++"),
    ("cpy", "Cobol"),
    ("cql", "CQL"),
    ("cr", "Crystal"),
    ("cs", "C#"),
    ("css", "CSS"),
    ("csv", "CSV"),
    ("cts", "TypeScript"),
    ("cxx", "C++"),
    ("cyp", "Cypher"),
    ("cypher", "Cypher"),
    ("d", "D"),
    ("dart", "Dart"),
    ("diff", "Diff"),
    ("dtd", "DTD"),
    ("dyalog", "APL"),
    ("dyl", "Dylan"),
    ("dylan", "Dylan"),
    ("e", "Eiffel"),
    ("ecl", "ECL"),
    ("edn", "edn"),
    ("el", "Common Lisp"),
    ("elm", "Elm"),
    ("env", "Env"),
    ("erl", "Erlang"),
    ("f", "Fortran"),
    ("f77", "Fortran"),
    ("f90", "Fortran"),
    ("f95", "Fortran"),
    ("factor", "Factor"),
    ("feature", "Gherkin"),
    ("for", "Fortran"),
    ("forth", "Forth"),
    ("fs", "F#"),
    ("fth", "Forth"),
    ("fun", "SML"),
    ("gitattributes", "Git Attributes"),
    ("gitignore", "Git Ignore"),
    ("go", "Go"),
    ("gradle", "Groovy"),
    ("groovy", "Groovy"),
    ("gss", "Closure Stylesheets (GSS)"),
    ("h", "C"),
    ("h++", "C++"),
    ("handlebars", "HTML"),
    ("hbs", "HTML"),
    ("hh", "C++"),
    ("hpp", "C++"),
    ("hs", "Haskell"),
    ("htm", "HTML"),
    ("html", "HTML"),
    ("hx", "Haxe"),
    ("hxml", "HXML"),
    ("hxx", "C++"),
    ("in", "Properties files"),
    ("ini", "INI"),
    ("ino", "C"),
    ("intr", "Dylan"),
    ("j2", "Jinja"),
    ("jade", "Pug"),
    ("java", "Java"),
    ("jinja", "Jinja"),
    ("jinja2", "Jinja"),
    ("jl", "Julia"),
    ("js", "JavaScript"),
    ("json", "JSON"),
    ("jsonc", "JSON"),
    ("jsonld", "JSON-LD"),
    ("jsx", "JSX"),
    ("ksh", "Shell"),
    ("kt", "Kotlin"),
    ("kts", "Kotlin"),
    ("less", "LESS"),
    ("liquid", "Liquid"),
    ("lisp", "Common Lisp"),
    ("log", "Log"),
    ("ls", "LiveScript"),
    ("ltx", "LaTeX"),
    ("lua", "Lua"),
    ("m", "Mathematica"),
    ("map", "JSON"),
    ("markdown", "Markdown"),
    ("mbox", "Mbox"),
    ("md", "Markdown"),
    ("mjs", "JavaScript"),
    ("mkd", "Markdown"),
    ("ml", "OCaml"),
    ("mli", "OCaml"),
    ("mll", "OCaml"),
    ("mly", "OCaml"),
    ("mm", "Objective-C++"),
    ("mo", "Modelica"),
    ("mps", "MUMPS"),
    ("mrc", "mIRC"),
    ("msc", "MscGen"),
    ("mscgen", "MscGen"),
    ("mscin", "MscGen"),
    ("msgenny", "MsGenny"),
    ("mts", "TypeScript"),
    ("nb", "Mathematica"),
    ("nq", "NTriples"),
    ("nsh", "NSIS"),
    ("nsi", "NSIS"),
    ("nt", "NTriples"),
    ("nut", "Squirrel"),
    ("oz", "Oz"),
    ("p", "Pascal"),
    ("pas", "Pascal"),
    ("patch", "Diff"),
    ("pgp", "PGP"),
    ("php", "PHP"),
    ("php3", "PHP"),
    ("php4", "PHP"),
    ("php5", "PHP"),
    ("php7", "PHP"),
    ("phtml", "PHP"),
    ("pig", "Pig"),
    ("pl", "Perl"),
    ("pls", "PLSQL"),
    ("pm", "Perl"),
    ("pp", "Puppet"),
    ("pro", "IDL"),
    ("properties", "Properties files"),
    ("proto", "ProtoBuf"),
    ("ps1", "PowerShell"),
    ("psd1", "PowerShell"),
    ("psm1", "PowerShell"),
    ("pug", "Pug"),
    ("pxd", "Cython"),
    ("pxi", "Cython"),
    ("py", "Python"),
    ("pyw", "Python"),
    ("pyx", "Cython"),
    ("q", "Q"),
    ("r", "R"),
    ("rb", "Ruby"),
    ("rq", "SPARQL"),
    ("rs", "Rust"),
    ("rst", "reStructuredText"),
    ("s", "Gas"),
    ("sas", "SAS"),
    ("sass", "Sass"),
    ("scala", "Scala"),
    ("scm", "Scheme"),
    ("scss", "SCSS"),
    ("sh", "Shell"),
    ("sieve", "Sieve"),
    ("sig", "PGP"),
    ("siv", "Sieve"),
    ("smackspec", "SML"),
    ("sml", "SML"),
    ("sparql", "SPARQL"),
    ("spec", "RPM Spec"),
    ("sql", "SQL"),
    ("ss", "Scheme"),
    ("st", "Smalltalk"),
    ("styl", "Stylus"),
    ("sv", "SystemVerilog"),
    ("svelte", "Svelte"),
    ("svg", "XML"),
    ("svh", "SystemVerilog"),
    ("swift", "Swift"),
    ("tcl", "Tcl"),
    ("tex", "LaTeX"),
    ("text", "LaTeX"),
    ("textile", "Textile"),
    ("toml", "TOML"),
    ("ts", "TypeScript"),
    ("tsx", "TSX"),
    ("ttcn", "TTCN"),
    ("ttcn3", "TTCN"),
    ("ttcnpp", "TTCN"),
    ("ttl", "Turtle"),
    ("txt", "Plain Text"),
    ("v", "SystemVerilog"),
    ("vb", "VB.NET"),
    ("vbs", "VBScript"),
    ("vhd", "VHDL"),
    ("vhdl", "VHDL"),
    ("vtl", "Velocity"),
    ("vue", "Vue"),
    ("wast", "WebAssembly"),
    ("wat", "WebAssembly"),
    ("webidl", "Web IDL"),
    ("wl", "Mathematica"),
    ("wls", "Mathematica"),
    ("xml", "XML"),
    ("xq", "XQuery"),
    ("xqm", "XQuery"),
    ("xquery", "XQuery"),
    ("xqy", "XQuery"),
    ("xsd", "XML"),
    ("xsl", "XML"),
    ("xu", "Xù"),
    ("xy", "XQuery"),
    ("yaml", "YAML"),
    ("yml", "YAML"),
    ("ys", "Yacas"),
    ("z80", "Z80"),
    ("zsh", "Shell"),
];

pub const MARKDOWN: &str = "Markdown";
pub const PLAIN_TEXT: &str = "Plain Text";

/// Whether the preview applies to a file. Running a `.py` file through Markdown would turn
/// its comments into headings, so this decides correctness, not taste.
pub fn is_markdown(filename: &str) -> bool {
    let ext = extension(filename);
    matches!(ext.as_str(), "md" | "markdown" | "mdown" | "mkd" | "mdx")
}

/// The part after the last dot, lowercase. For `.gitignore` that is `gitignore`.
fn extension(filename: &str) -> String {
    filename
        .rsplit_once('.')
        .map(|(_, e)| e.to_lowercase())
        .unwrap_or_default()
}

/// A readable language name for a file.
pub fn label(filename: &str) -> &'static str {
    match filename {
        "Makefile" | "makefile" | "GNUmakefile" => return "Makefile",
        "Dockerfile" | "Containerfile" => return "Dockerfile",
        "CMakeLists.txt" => return "CMake",
        "Gemfile" | "Rakefile" => return "Ruby",
        _ => {}
    }
    if is_markdown(filename) {
        return MARKDOWN;
    }
    if filename.to_lowercase().ends_with(".cmake.in") {
        return "CMake";
    }
    let ext = extension(filename);
    LABELS
        .binary_search_by(|(e, _)| (*e).cmp(ext.as_str()))
        .map_or(PLAIN_TEXT, |i| LABELS[i].1)
}

/// The markers that comment out one line, opening and closing.
pub fn comment_markers(label: &str) -> Option<(&'static str, &'static str)> {
    Some(match label {
        "Markdown" | "HTML" | "XML" | "Vue" | "Svelte" | "Angular Template" => ("<!--", "-->"),
        "CSS" => ("/*", "*/"),
        "Python" | "Shell" | "YAML" | "TOML" | "Ruby" | "Perl" | "R" | "PowerShell"
        | "Makefile" | "Dockerfile" | "CMake" | "Julia" | "Properties files" | "Env"
        | "Git Ignore" | "Git Attributes" | "Nginx" | "CoffeeScript" | "Elixir" | "Tcl" => {
            ("#", "")
        }
        "SQL" | "Lua" | "Haskell" | "Elm" | "PLSQL" | "MySQL" | "PostgreSQL" | "SQLite" => {
            ("--", "")
        }
        "INI" | "Clojure" | "Common Lisp" | "Scheme" => (";", ""),
        "LaTeX" | "Erlang" | "Octave" => ("%", ""),
        "Batch" => ("REM", ""),
        "VB.NET" | "VBScript" => ("'", ""),
        "C" | "C++" | "C#" | "Java" | "JavaScript" | "TypeScript" | "JSX" | "TSX" | "Rust"
        | "Go" | "Kotlin" | "Swift" | "Dart" | "Scala" | "PHP" | "SCSS" | "LESS" | "Groovy"
        | "Objective-C" | "Objective-C++" | "JSON" | "ProtoBuf" | "Solidity" | "Zig" => ("//", ""),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_sorted_for_lookup() {
        assert!(LABELS.windows(2).all(|w| w[0].0 < w[1].0));
        for (ext, name) in LABELS {
            assert_eq!(label(&format!("file.{ext}")), *name);
        }
    }

    #[test]
    fn names_files() {
        for (file, want) in [
            ("a.md", "Markdown"),
            ("a.MDX", "Markdown"),
            ("main.dart", "Dart"),
            ("build.gradle", "Groovy"),
            ("Cargo.toml", "TOML"),
            ("a.kts", "Kotlin"),
            ("a.hpp", "C++"),
            ("a.yml", "YAML"),
            ("A.JSON", "JSON"),
            ("a.bat", "Batch"),
            ("setup.ini", "INI"),
            ("a.patch", "Diff"),
            ("app.log", "Log"),
            (".gitignore", "Git Ignore"),
            (".env", "Env"),
            ("a.txt", "Plain Text"),
            ("LICENSE", "Plain Text"),
            ("Makefile", "Makefile"),
            ("", "Plain Text"),
        ] {
            assert_eq!(label(file), want, "{file}");
        }
    }

    #[test]
    fn markdown_is_recognised_by_its_last_extension_only() {
        assert!(is_markdown("notes.MARKDOWN") && is_markdown("a.mdx"));
        assert!(!is_markdown("a.md.bak") && !is_markdown("README") && !is_markdown("main.py"));
    }

    #[test]
    fn comment_markers_exist_for_common_languages() {
        for f in [
            "a.rs", "a.py", "a.ts", "a.sql", "a.html", "a.css", "a.md", "a.sh", "a.tex",
        ] {
            assert!(comment_markers(label(f)).is_some(), "{f}");
        }
        assert_eq!(comment_markers(PLAIN_TEXT), None);
    }
}
