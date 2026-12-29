//! Interface text through `craft-i18n`, English as the key.
//!
//! Each language is a folder of two catalogs, compiled in: `locales/<code>/common.tsv`, the words every Craft app
//! shares (a copy of storytold/craft-i18n's), and `locales/<code>/repixel.tsv`, RePixel's own texts. A text is looked
//! up in RePixel's catalog, then in the shared one, and shows in English when neither has it. How to add a language or
//! a text: `docs/translations.md`.

use craft::i18n::{Direction, Embedded, I18n, Lang, direction, fmt};
use std::sync::{Arc, LazyLock};

/// The languages besides English.
static CATALOGS: &Embedded = &[("zh-hans", include_str!("../locales/zh-hans/common.tsv"), include_str!("../locales/zh-hans/repixel.tsv"))];

/// The ones Preferences offers. One left out stays in the repository and is not shown.
const OFFERED: &[&str] = &["zh-hans"];

/// The language setting that follows the system's.
pub(crate) const MATCH_SYSTEM: &str = "auto";

static I18N: LazyLock<Arc<I18n>> = LazyLock::new(|| {
    let (i18n, problems) = I18n::new(CATALOGS, OFFERED);
    for problem in problems {
        log::warn!("translation catalog: {problem}");
    }
    Arc::new(i18n)
});

/// The interface's translator. Cheap to clone.
#[derive(Clone)]
pub struct Tr {
    i18n: Arc<I18n>,
    lang: Lang,
}

impl Tr {
    /// The English interface.
    pub fn english() -> Self {
        Tr { i18n: I18N.clone(), lang: Lang::EN }
    }

    /// The interface in the language the setting names: a code, or `"auto"` for the system's. A language this version
    /// does not have (a newer version's settings) is the system's too.
    pub fn new(setting: &str) -> Self {
        let i18n = I18N.clone();
        let lang = if setting == MATCH_SYSTEM { None } else { i18n.from_code(setting) }.unwrap_or_else(|| i18n.system_lang());
        Tr { i18n, lang }
    }

    /// The languages to choose from, English first: the code the setting keeps and the language's own name.
    pub(crate) fn languages() -> Vec<(String, String)> {
        I18N.languages().into_iter().map(|lang| (I18N.code(lang).to_owned(), I18N.name(lang).to_owned())).collect()
    }

    /// The catalogs, for the framework's own widgets.
    pub(crate) fn i18n(&self) -> Arc<I18n> {
        self.i18n.clone()
    }

    /// The language, for the framework's own widgets.
    pub(crate) fn lang(&self) -> Lang {
        self.lang
    }

    /// The language's code: `en`, `zh-hans`.
    pub(crate) fn code(&self) -> &str {
        self.i18n.code(self.lang)
    }

    /// Which way the language is read.
    pub(crate) fn direction(&self) -> Direction {
        direction(self.code())
    }

    /// `source` in the interface language.
    pub fn t(&self, source: &str) -> String {
        self.i18n.t(self.lang, source).to_owned()
    }

    /// `source` in the interface language with each `{name}` in it replaced by its value. A whole sentence, never pieces
    /// joined in English order: other languages put the values elsewhere.
    pub(crate) fn fill(&self, source: &str, values: &[(&str, &str)]) -> String {
        fmt(self.i18n.t(self.lang, source), values)
    }

    /// [`Tr::fill`] for a sentence with one value, written `{}`.
    pub(crate) fn with(&self, source: &str, value: &str) -> String {
        self.fill(source, &[("", value)])
    }

    /// `n` of something, `{n}` in both forms: `one` for a count of one in English, `other` for the rest. Other languages
    /// have their own number of forms.
    pub(crate) fn count(&self, n: u64, one: &str, other: &str) -> String {
        self.i18n.trn(self.lang, n, one, other)
    }

    /// What the engine says, in the interface language ([`crate::messages`]).
    pub(crate) fn message(&self, text: &str) -> String {
        crate::messages::translated(self, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_of_every_catalog_can_be_used() {
        assert_eq!(I18N.check_all(), Vec::<String>::new());
        for (code, ..) in CATALOGS {
            assert!(OFFERED.contains(code) || I18N.from_code(code).is_none());
        }
    }

    #[test]
    fn a_setting_this_version_does_not_know_follows_the_system() {
        assert_eq!(Tr::new("tlh").code(), Tr::new(MATCH_SYSTEM).code());
        assert_eq!(Tr::new("en").t("Open Images…"), "Open Images…");
    }
}
