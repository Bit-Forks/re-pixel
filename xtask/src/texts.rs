//! `cargo xtask texts`: what each language of the interface still needs. A report for translators, never a failure: a text
//! without a translation shows in English (docs/translations.md).

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::collections::BTreeSet;
use std::path::Path;

/// The comment above the rows whose English is in the framework's source, not in this repository's.
const CRAFTS_OWN: &str = "# Craft's own texts";

/// Prints, for every language, the interface's texts without a translation and the translations nothing uses.
pub fn report(root: &Path) -> Result<(), String> {
    let mut interface = Found::default();
    for file in sources(&root.join("crates/ui-egui/src"))? {
        interface.read(&file)?;
    }
    let mut anywhere = Found::default();
    for krate in entries(&root.join("crates"))? {
        for file in sources(&krate.join("src"))? {
            anywhere.read(&file)?;
        }
    }
    for language in entries(&root.join("crates/ui-egui/locales"))? {
        let rows = |name: &str| read(&language.join(name)).map(|text| catalog(&text));
        let (own, shared) = (rows("repixel.tsv")?, rows("common.tsv")?);
        let known: BTreeSet<&str> = own.iter().chain(&shared).map(|row| row.english.as_str()).collect();
        let missing: Vec<&String> = interface.shown.iter().filter(|text| !known.contains(text.as_str())).collect();
        let unused: Vec<&String> = own.iter().filter(|row| !row.crafts && !anywhere.uses(&row.english)).map(|row| &row.english).collect();
        let code = language.file_name().unwrap_or_default().to_string_lossy();
        println!("texts: {code}: {} texts, {} without a translation, {} no longer used", interface.shown.len(), missing.len(), unused.len());
        for (title, texts) in [("without a translation", missing), ("no longer used", unused)] {
            if !texts.is_empty() {
                println!("  {title}:");
                texts.iter().for_each(|text| println!("    {}", text.escape_debug()));
            }
        }
    }
    Ok(())
}

/// The texts in a crate's source, its tests left out.
#[derive(Default)]
struct Found {
    /// The ones on screen: what the translator is called with, and every other sentence or title.
    shown: BTreeSet<String>,
    /// Every string.
    all: BTreeSet<String>,
}

impl Found {
    fn read(&mut self, file: &Path) -> Result<(), String> {
        let tokens: TokenStream = read(file)?.parse().map_err(|e| format!("{}: {e}", file.display()))?;
        self.walk(tokens);
        Ok(())
    }

    fn walk(&mut self, tokens: TokenStream) {
        let tokens: Vec<TokenTree> = tokens.into_iter().collect();
        let mut at = 0;
        while let Some(token) = tokens.get(at) {
            at += 1;
            match token {
                // An attribute: an error's message is one; a doc comment is not on screen, and tests are left out.
                TokenTree::Punct(p) if p.as_char() == '#' => {
                    if let Some(TokenTree::Group(attribute)) = tokens.get(at) {
                        at += 1;
                        let text = attribute.stream().to_string().replace(' ', "");
                        if text == "cfg(test)" {
                            while !matches!(tokens.get(at), None | Some(TokenTree::Group(_))) {
                                at += 1;
                            }
                            at += 1;
                        } else if !text.starts_with("doc=") {
                            self.walk(attribute.stream());
                        }
                    }
                }
                // What goes to the log is not on screen.
                TokenTree::Ident(name) if name == "log" => {
                    while !matches!(tokens.get(at), None | Some(TokenTree::Group(_))) {
                        at += 1;
                    }
                    at += 1;
                }
                TokenTree::Ident(name) => {
                    let Some(TokenTree::Group(call)) = tokens.get(at) else { continue };
                    let method = at > 1 && matches!(&tokens[at - 2], TokenTree::Punct(p) if p.as_char() == '.');
                    if method && call.delimiter() == Delimiter::Parenthesis && self.call(&name.to_string(), call.stream()) {
                        at += 1;
                    }
                }
                TokenTree::Group(group) => self.walk(group.stream()),
                TokenTree::Literal(_) => {
                    if let Some(text) = string(token) {
                        // A title or a sentence, not an id, a file name or a format.
                        if text.starts_with(|c: char| c.is_ascii_uppercase()) && text.contains(' ') && !text.contains("{:") {
                            self.shown.insert(text.clone());
                        }
                        self.all.insert(text);
                    }
                }
                TokenTree::Punct(_) => {}
            }
        }
    }

    /// A call of one of the translator's methods. Whether it was a count, whose two forms are one text.
    fn call(&mut self, method: &str, arguments: TokenStream) -> bool {
        let texts: Vec<String> = arguments.into_iter().filter_map(|token| string(&token)).collect();
        match (method, texts.as_slice()) {
            ("t" | "with" | "fill", [text, ..]) => drop(self.shown.insert(text.clone())),
            ("count", [one, other]) => {
                self.shown.insert(format!("{one}|{other}"));
                self.all.insert(format!("{one}|{other}"));
                return true;
            }
            _ => {}
        }
        false
    }

    /// Whether `text` is one of the strings, or a part of one that is filled in.
    fn uses(&self, text: &str) -> bool {
        self.all.contains(text) || self.all.iter().any(|string| string.contains(text))
    }
}

/// A string literal's value.
fn string(token: &TokenTree) -> Option<String> {
    let TokenTree::Literal(literal) = token else { return None };
    match syn::Lit::new(literal.clone()) {
        syn::Lit::Str(text) => Some(text.value()),
        _ => None,
    }
}

/// One translation.
struct Row {
    english: String,
    /// It is under [`CRAFTS_OWN`].
    crafts: bool,
}

/// The rows of a catalog: context, English and translation, separated by tabs.
fn catalog(text: &str) -> Vec<Row> {
    let mut crafts = false;
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') {
            crafts |= line.starts_with(CRAFTS_OWN);
        } else if let Some(english) = line.split('\t').nth(1) {
            let english = english.replace("\\\\", "\0").replace("\\n", "\n").replace("\\t", "\t").replace('\0', "\\");
            rows.push(Row { english, crafts });
        }
    }
    rows
}

fn read(file: &Path) -> Result<String, String> {
    std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))
}

/// What is in a folder, in order.
fn entries(folder: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    let entries = std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut paths: Vec<_> = entries.filter_map(|entry| entry.ok().map(|e| e.path())).filter(|path| !path.ends_with(".DS_Store")).collect();
    paths.sort();
    Ok(paths)
}

/// Every Rust file under a folder.
fn sources(folder: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    let mut files = Vec::new();
    for path in entries(folder)? {
        if path.is_dir() {
            files.extend(sources(&path)?);
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texts_on_screen_are_found_and_those_of_tests_and_the_log_are_not() {
        let mut found = Found::default();
        let source = r#"
            /// "In a comment"
            fn draw(tr: &Tr) {
                tr.t("done"); // "In a comment"
                tr.count(n, "{n} image", "{n} images");
                let row = Row { label: "Two words", id: "two-words" };
                log::info!("Not on screen");
            }
            #[cfg(test)]
            mod tests { fn t() { tr.t("In a test"); } }
        "#;
        found.walk(source.parse().unwrap());
        assert_eq!(found.shown.iter().map(String::as_str).collect::<Vec<_>>(), ["Two words", "done", "{n} image|{n} images"]);
        assert!(found.uses("two-words") && !found.uses("In a test"));
    }
}
