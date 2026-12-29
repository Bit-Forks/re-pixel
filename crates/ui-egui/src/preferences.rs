//! What the Preferences window draws beyond the settings file's rows: the Models page and the export folder row.
//!
//! The Models page edits where models download to, which is kept in the shared AI store rather than in RePixel's
//! settings file, and the graphics card they run on, which `repixel-cli` uses too. It edits a draft; Apply or OK hands
//! the changes to the app, which runs them as the engine's `models.set_folder` or `models.reset_folder`
//! (docs/decisions/0008-choosing-the-models-folder.md) and `models.set_card` or `models.reset_card`, and gives the page
//! what the engine reports back. Reset Section goes back to the default folder and the automatic choice of card.

use crate::settings::Prefs;
use crate::tr::Tr;
use craft::egui::Ui;
use craft::host::PickRequest;
use craft::theme::TypeRole;
use craft::ui::contract::{Bind, Entry, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::form::{Field, FieldGroup, Help};
use craft::ui::patterns::form_dialogs::PathRow;
use craft::ui::patterns::preferences::{CustomSettings, PathSetting, SettingsDraft};
use craft::ui::pickers::Select;
use craft::ui::runtime::env::Label;
use repixel_engine::Outcome;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

/// The Models page's id in the Preferences window.
pub(crate) const MODELS_PAGE: &str = "models";

/// The export folder setting, drawn with a Browse… button.
pub(crate) const EXPORT_FOLDER: &str = "export.folder";

/// A change of models folder the page asks the app to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FolderChange {
    /// Models download to this folder from now on.
    Set(PathBuf),
    /// Models download to the default folder again.
    Default,
}

/// Where models download to, as the engine reports it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct FolderView {
    /// The folder models download to; empty when the engine could not say (no AI layer).
    pub folder: String,
    /// The default folder.
    pub default: String,
    /// Whether `folder` was chosen in place of the default.
    pub chosen: bool,
    /// Whether the chosen folder is missing now.
    pub missing: bool,
    /// The models installed in another folder: the model's name, its folder and the size of its file.
    pub elsewhere: Vec<(String, String, u64)>,
    /// Why the folder cannot be shown, or why the last change was refused.
    pub error: Option<String>,
}

impl FolderView {
    /// The view of what `models.folder` reported.
    pub(crate) fn of(reported: Result<Outcome, String>) -> Self {
        let text = |path: &std::path::Path| path.to_string_lossy().into_owned();
        match reported {
            Ok(Outcome::ModelsFolder { folder, default, chosen, missing, elsewhere }) => FolderView {
                folder: text(&folder),
                default: text(&default),
                chosen,
                missing,
                elsewhere: elsewhere.into_iter().map(|m| (m.model, text(&m.folder), m.bytes)).collect(),
                error: None,
            },
            Ok(_) => FolderView::default(),
            Err(why) => FolderView { error: Some(why), ..FolderView::default() },
        }
    }

    /// The field's text when nothing is edited: the chosen folder, or nothing for the default.
    fn saved(&self) -> String {
        if self.chosen { self.folder.clone() } else { String::new() }
    }
}

/// This computer's graphics cards and the one the models run on, as the engine reports them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct CardView {
    /// The cards' names.
    pub cards: Vec<String>,
    /// The card chosen; `None` for Automatic.
    pub chosen: Option<String>,
    /// Whether the chosen card is not in this computer now.
    pub missing: bool,
    /// Why the cards cannot be listed now (a picture is being enhanced).
    pub waiting: Option<String>,
    /// Why the last change was refused.
    pub error: Option<String>,
}

impl CardView {
    /// The view of what `models.card` reported.
    pub(crate) fn of(reported: Result<Outcome, String>) -> Self {
        match reported {
            Ok(Outcome::GraphicsCards { cards, chosen, missing }) => CardView { cards, chosen, missing, ..CardView::default() },
            Ok(_) => CardView::default(),
            Err(why) => CardView { waiting: Some(why), ..CardView::default() },
        }
    }

    /// Whether there is anything to choose: a second card, or a choice to go back on.
    fn offers_a_choice(&self) -> bool {
        self.cards.len() > 1 || self.chosen.is_some()
    }
}

/// `path` as people read it: the home folder as `~` (on a Mac and Linux), so the part that matters shows.
pub(crate) fn shown_path(path: &str) -> String {
    let home = std::env::home_dir().map(|home| home.to_string_lossy().into_owned()).filter(|home| !home.is_empty() && !cfg!(windows));
    match home.as_deref().and_then(|home| path.strip_prefix(home)) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

/// Between the Models page and the app: the changes asked for on Apply, and the views after the app ran them.
#[derive(Default)]
pub(crate) struct ModelsLink {
    /// The change of folder the page asked for, taken by the app once the window is drawn.
    pub change: Cell<Option<FolderChange>>,
    /// What the engine reported after the change, taken by the page on its next pass.
    pub view: Cell<Option<FolderView>>,
    /// The graphics card the page asked for (the inner `None` for Automatic), taken by the app as `change` is.
    pub card_change: Cell<Option<Option<String>>>,
    /// What the engine reported after that change.
    pub card_view: Cell<Option<CardView>>,
    /// The interface's new language, once Apply changed it, taken by the app's part on its next pass.
    pub tr: Cell<Option<Tr>>,
}

/// The app's part of the Preferences window: the Models page and the export folder row.
pub(crate) struct AppPreferences {
    tr: Tr,
    link: Rc<ModelsLink>,
    view: FolderView,
    /// The models folder in the field; empty for the default.
    draft: String,
    cards: CardView,
    /// The graphics card in the list; `None` for Automatic.
    card_draft: Option<String>,
}

impl AppPreferences {
    /// The app's part over `view` and `cards`, talking to the app through `link`.
    pub(crate) fn new(tr: Tr, link: Rc<ModelsLink>, view: FolderView, cards: CardView) -> Self {
        let (draft, card_draft) = (view.saved(), cards.chosen.clone());
        AppPreferences { tr, link, view, draft, cards, card_draft }
    }

    /// The graphics card the models run on: Automatic or one of this computer's, a chosen card that is not there now,
    /// and why a change was refused. Nothing where there is one card and nothing to choose.
    fn card_setting(&mut self, ui: &mut Ui) {
        if let Some(cards) = self.link.card_view.take() {
            self.card_draft = cards.chosen.clone();
            self.cards = cards;
        }
        let tr = self.tr.clone();
        let label = tr.t("Graphics card");
        // A Mac has one graphics card, so there is nothing to wait for.
        if let Some(why) = self.cards.waiting.as_ref().filter(|_| !cfg!(target_os = "macos")) {
            Field::new(label.clone()).id_salt("graphics-card").show(ui, |ui, _| {
                let _ = Text::new(why.clone()).shade(Shade::Muted).show(ui);
            });
        }
        if self.cards.offers_a_choice() {
            let help = Help::Text(Label::from(tr.t("The card the models run on. Automatic lets RePixel choose, which suits most computers.")));
            let absent = self.cards.chosen.iter().filter(|_| self.cards.missing).map(|c| (c, tr.with("{} (not available)", c)));
            let named = self.cards.cards.iter().map(|c| (c, c.clone())).chain(absent);
            let entries: Vec<Entry<Option<String>>> =
                std::iter::once(Entry::new(None, tr.t("Automatic"))).chain(named.map(|(card, shown)| Entry::new(Some(card.clone()), shown))).collect();
            let draft = &mut self.card_draft;
            Field::new(label.clone()).id_salt("graphics-card").help(help).show(ui, |ui, _| {
                if let Some(picked) = Select::new(label.clone(), Bind::given(draft.clone()), &entries).show(ui).events.landed() {
                    draft.clone_from(picked);
                }
            });
            if self.cards.missing {
                let missing = tr.t("The chosen graphics card is not available, so RePixel uses Automatic.");
                let _ = Text::new(missing).role(TypeRole::BodyStrong).show(ui);
            }
        }
        if let Some(error) = &self.cards.error {
            let _ = Text::new(error.clone()).role(TypeRole::BodyStrong).show(ui);
        }
    }

    /// Takes the interface's new language, if it was changed while the window stays open.
    fn take_language(&mut self) {
        if let Some(tr) = self.link.tr.take() {
            self.tr = tr;
        }
    }

    /// Whether the card in the list is not the one in use.
    fn card_differs(&self) -> bool {
        self.card_draft != self.cards.chosen
    }

    /// Whether the folder in the field is not the one in use.
    fn folder_differs(&self) -> bool {
        !self.view.folder.is_empty() && self.draft.trim() != self.view.saved().trim()
    }

    /// The Models page: the folder with Browse…, what the choice means in a line, a folder that is not there, the
    /// models installed in other folders, why a change was refused, and the graphics card.
    fn models_page(&mut self, ui: &mut Ui) {
        if let Some(view) = self.link.view.take() {
            self.draft = view.saved();
            self.view = view;
        }
        let tr = self.tr.clone();
        if self.view.folder.is_empty() {
            // No AI layer in this session: nothing to choose, and the page says why.
            let _ = Text::new(self.view.error.clone().unwrap_or_else(|| tr.t("The models folder cannot be read."))).show(ui);
            return;
        }
        let label = tr.t("Models folder");
        let placeholder = shown_path(&self.view.default);
        let help = Help::Text(Label::from(tr.t("New models download here. Also used by other Craft apps; installed models stay where they are.")));
        let draft = &mut self.draft;
        Field::new(label.clone()).id_salt(MODELS_PAGE).help(help).show(ui, |ui, _| {
            let request = PickRequest::folder("models").title(tr.t("Choose Models Folder"));
            let out = PathRow::new(label.clone(), Bind::bound(&mut *draft)).pick(request).placeholder(placeholder.clone()).show(ui);
            if let Some(picked) = out.picked {
                *draft = picked;
            }
        });
        if self.view.missing {
            let missing = tr.t("This folder is not available. Connect its drive or choose another folder.");
            let _ = Text::new(missing).role(TypeRole::BodyStrong).show(ui);
        }
        if let Some(error) = &self.view.error {
            let _ = Text::new(error.clone()).role(TypeRole::BodyStrong).show(ui);
        }
        if !self.view.elsewhere.is_empty() {
            ui.add_space(ui.spacing().item_spacing.y);
            let _ = Text::new(tr.t("Installed in other folders")).role(TypeRole::BodyStrong).show(ui);
            for (model, folder, bytes) in &self.view.elsewhere {
                let line = format!("{} \u{b7} {} \u{b7} {}", tr.t(model), crate::app::size_text(*bytes), shown_path(folder));
                let _ = Text::new(line).shade(Shade::Muted).show(ui);
            }
        }
        ui.add_space(ui.spacing().item_spacing.y);
        self.card_setting(ui);
    }
}

impl CustomSettings<Prefs> for AppPreferences {
    fn row(&mut self, ui: &mut Ui, key: &str, draft: &mut SettingsDraft) {
        self.take_language();
        if key == EXPORT_FOLDER {
            let request = PickRequest::folder("export").title(self.tr.t("Choose Export Folder"));
            let _ = PathSetting::new(self.tr.t("Folder"), key, draft, request).placeholder(self.tr.t("Next to the original")).show(ui);
        }
    }

    fn page(&mut self, ui: &mut Ui, page: &str, _draft: &mut SettingsDraft) {
        self.take_language();
        if page == MODELS_PAGE {
            // One group, so the controls of its fields line up.
            let _ = FieldGroup::new(self.tr.t("Models")).show(ui, |ui, _| self.models_page(ui));
        }
    }

    fn differs(&self) -> bool {
        self.folder_differs() || self.card_differs()
    }

    fn apply(&mut self, _saved: &Prefs) -> Result<(), String> {
        let card = self.card_differs().then(|| self.card_draft.clone());
        if !self.folder_differs() {
            self.link.card_change.set(card);
            return Ok(());
        }
        let typed = self.draft.trim();
        let change = if typed.is_empty() {
            FolderChange::Default
        } else {
            let path = PathBuf::from(typed);
            if !path.is_absolute() {
                return Err(self.tr.t("Enter the folder's full path, or choose it with Browse…"));
            }
            FolderChange::Set(path)
        };
        self.link.change.set(Some(change));
        self.link.card_change.set(card);
        Ok(())
    }

    fn cancel(&mut self) {
        self.draft = self.view.saved();
        self.card_draft.clone_from(&self.cards.chosen);
    }

    fn reset_page(&mut self, page: &str) {
        if page == MODELS_PAGE {
            self.draft.clear();
            self.card_draft = None;
        }
    }
}
