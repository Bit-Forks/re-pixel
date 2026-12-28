//! Presets in the settings column: the section that chooses one, saves the settings shown as one, renames and deletes, and
//! the questions asked before a preset is replaced or deleted.

use crate::app::{RePixelApp, download_title, size_text};
use crate::panels::{about, download_progress};
use crate::preset_field::PresetField;
use crate::tr::Tr;
use craft::behavior::IconId;
use craft::egui::{Sense, Ui, Vec2};
use craft::theme::variant::{Emphasis, Tone, Variant};
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _, Sizing, Trigger};
use craft::ui::dialog::Prompt;
use craft::ui::display::Divider;
use craft::ui::layout_components::Row;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::notices::Notice;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::sections::{DialogRole, FooterButton, Section};
use craft::ui::text::TextField;
use repixel_core::{Colorize, DustRemoval};
use repixel_engine::{Command, DownloadModel, EngineError, JobEntry, JobKind, Outcome, PresetUse};

/// What the box shows while the settings come from no preset, which is all it has until one is saved.
const CUSTOM: &str = "Custom";
/// The places of the answers that do something, in the questions below.
const REPLACE: usize = 0;
const DELETE: usize = 0;

/// The question open over the window.
pub(crate) enum Ask {
    /// Whether to replace the preset stored as `taken` with the settings shown, under the name typed.
    Replace { name: String, taken: String },
    /// Whether to delete the preset.
    Delete { name: String },
    /// Why the preset cannot be used; it can be deleted from here.
    Refused { name: String, reason: String },
}

/// What the section keeps between passes.
#[derive(Default)]
pub(crate) struct Shown {
    menu_open: bool,
    naming: Option<Naming>,
    /// The name was taken or given up, so the focus goes back to the preset.
    named: bool,
    /// The size of the save button, whose place stays empty while a name is typed.
    save_size: Vec2,
}

/// The name being typed under the box.
#[derive(Default)]
struct Naming {
    /// The preset to rename; `None` saves the settings shown as a new one.
    rename: Option<String>,
    name: String,
    /// Why the last name was not taken.
    refused: Option<String>,
    /// The name has had the focus once.
    entered: bool,
}

/// What the section shows.
pub(crate) struct View {
    /// Each preset's name, and why it cannot be used.
    rows: Vec<(String, Option<String>)>,
    in_use: Option<PresetUse>,
    needs: Vec<Need>,
}

/// A model the preset in use needs that cannot run yet.
struct Need {
    model: DownloadModel,
    reason: String,
    label: String,
    /// Its download, while it runs.
    job: Option<JobEntry>,
}

/// What the section asks of the app after it is drawn.
#[derive(Default)]
pub(crate) struct Edits {
    apply: Option<String>,
    ask: Option<Ask>,
    /// The name typed is to be used.
    named: bool,
    download: Option<DownloadModel>,
    /// The menu was opened, so what another program saved meanwhile is read.
    refresh: bool,
}

impl View {
    pub(crate) fn of(app: &RePixelApp) -> Self {
        let state = app.engine().state();
        let in_use = state.preset_in_use();
        let needs = match &in_use {
            // A changed setting may no longer need them; the sections below say what the settings shown need.
            Some(PresetUse { name, changed: false }) => app.preset_needs(name),
            _ => Vec::new(),
        };
        let needs = needs
            .into_iter()
            .map(|(model, reason)| {
                let size = app.missing_size(model).map(|b| format!(" ({})", size_text(b))).unwrap_or_default();
                let job = state.jobs.iter().rev().find(|j| j.kind == JobKind::Download && j.name == model.label() && !j.state.is_final()).cloned();
                Need { model, reason, label: format!("{}{size}\u{2026}", download_title(app.tr(), model, app.only_denoise_missing(model))), job }
            })
            .collect();
        View { rows: app.presets().iter().map(|p| (p.name.clone(), p.problem.clone())).collect(), in_use, needs }
    }
}

/// The section: the preset in use and, while a name is typed or a model is missing, what goes with it. It folds as the
/// sections under it do. `busy` while the selected image is being enhanced, when its settings cannot change.
pub(crate) fn section(ui: &mut Ui, tr: &Tr, view: &View, shown: &mut Shown, busy: bool) -> Edits {
    let mut edits = Edits::default();
    let help =
        tr.t("Save the settings below under a name, then choose it to use them again on other images.\nThe crop and the rotation are not part of a preset.");
    let _ = Section::new(tr.t("Presets")).controls(|ui, _| about(ui, tr, "Presets", &help)).show(ui, |ui, _| {
        let _ = Row::new().fill_width().show(ui, |ui, _| {
            picker(ui, tr, view, shown, busy, &mut edits);
            // Not while a name is typed: its tooltip would hide the name's buttons. Its place stays, or the box would
            // grow under the pointer and show its own.
            if shown.naming.is_some() {
                let _ = ui.allocate_exact_size(shown.save_size, Sense::hover());
            } else {
                let save = tr.t("Save as Preset\u{2026}");
                // It stands out while the settings shown are in no preset.
                let unsaved = view.in_use.as_ref().is_none_or(|p| p.changed);
                let look = Variant::look(Emphasis::Ghost, if unsaved { Tone::Accent } else { Tone::Neutral });
                let out = IconButton::new(IconId::new("bookmark")).label(save).variant(look).show(ui);
                shown.save_size = out.rect.size();
                if out.clicked() {
                    shown.naming = Some(Naming::default());
                }
            }
        });
        if let Some(naming) = &mut shown.naming {
            match name_row(ui, tr, naming) {
                Some(true) => edits.named = true,
                Some(false) => (shown.naming, shown.named) = (None, true),
                None => {}
            }
        }
        for need in &view.needs {
            let _ = Notice::new(Tone::Warn, need.reason.clone()).title(tr.t("This preset needs a model that cannot run yet")).show(ui);
            match &need.job {
                Some(job) => download_progress(ui, tr, job),
                None if Button::new(need.label.clone()).icon(IconId::new("cloud")).show(ui).clicked() => edits.download = Some(need.model),
                None => {}
            }
        }
    });
    edits
}

/// The box that shows the preset in use, and its menu: the presets, then what can be done with the one in use. A preset
/// that cannot be used says so, and why under its name. Only running a row picks a preset. (A `Select` picks as the
/// arrow keys or the wheel pass over it, and each pick would replace the settings.)
fn picker(ui: &mut Ui, tr: &Tr, view: &View, shown: &mut Shown, busy: bool, edits: &mut Edits) {
    let in_use = view.in_use.as_ref();
    let changed = in_use.is_some_and(|p| p.changed);
    let name = in_use.map_or_else(|| tr.t(CUSTOM), |p| p.name.clone());
    let label = tr.t("Preset");
    let field = PresetField::new(label.clone(), name, changed.then(|| tr.t("changed")), shown.menu_open).sizing(Sizing::FillWidth).show(ui);
    shown.named = shown.named && !focus::request(ui.ctx(), FocusTarget::Id(field.id));
    // Its own trigger would open it for the pointer only; this is a click or Enter.
    if craft::ui::contract::clicked(&field) {
        shown.menu_open = !shown.menu_open;
        edits.refresh = shown.menu_open;
    }
    // The one in use, while it is still there.
    let named = in_use.map(|p| &p.name).filter(|name| view.rows.iter().any(|(row, _)| row == *name));
    let naming = &mut shown.naming;
    let _ = Menu::new(label).opened_by(&field, Trigger::Manual).open(Bind::bound(&mut shown.menu_open)).show(ui, |ui, _| {
        if in_use.is_none() {
            let _ = MenuItem::new(tr.t(CUSTOM)).check(true).default_stop().show(ui);
        }
        for (name, problem) in &view.rows {
            let checked = in_use.is_some_and(|p| p.name == *name);
            let mut row = match problem {
                Some(why) => MenuItem::new(format!("{name} ({})", tr.t("cannot be used"))).detail(why.clone()),
                None => MenuItem::new(name.clone()),
            }
            .check(checked)
            .enabled(!busy);
            if checked {
                row = row.default_stop();
            }
            if row.show(ui).ran {
                edits.apply = Some(name.clone());
            }
        }
        let _ = Divider::horizontal().show(ui);
        if let Some(name) = named.filter(|_| changed) {
            if MenuItem::new(tr.t("Save Changes\u{2026}")).show(ui).ran {
                edits.ask = Some(Ask::Replace { name: name.clone(), taken: name.clone() });
            }
            if MenuItem::new(tr.t("Undo Changes")).enabled(!busy).show(ui).ran {
                edits.apply = Some(name.clone());
            }
        }
        if MenuItem::new(tr.t("Save as Preset\u{2026}")).show(ui).ran {
            *naming = Some(Naming::default());
        }
        if let Some(name) = named {
            if MenuItem::new(tr.t("Rename Preset\u{2026}")).show(ui).ran {
                *naming = Some(Naming { rename: Some(name.clone()), name: name.clone(), ..Naming::default() });
            }
            if MenuItem::new(tr.t("Delete Preset\u{2026}")).show(ui).ran {
                edits.ask = Some(Ask::Delete { name: name.clone() });
            }
        }
    });
}

/// The name to save or rename a preset under. Returns whether to use it, once that is answered: Enter does, Esc does not.
fn name_row(ui: &mut Ui, tr: &Tr, naming: &mut Naming) -> Option<bool> {
    let mut answer = None;
    let label = tr.t("Preset name");
    let _ = Row::new().fill_width().show(ui, |ui, _| {
        let field = TextField::new(label.clone(), Bind::bound(&mut naming.name))
            .placeholder(label.clone())
            .select_on_focus()
            .submits()
            .sizing(Sizing::FillWidth)
            .show(ui);
        // Asked for until it is taken: a measuring run moves no focus.
        naming.entered = naming.entered || focus::request(ui.ctx(), FocusTarget::Id(field.response.id));
        let typed = !naming.name.trim().is_empty();
        let accept = tr.t(if naming.rename.is_some() { "Rename" } else { "Save" });
        if Button::new(accept).variant(Variant::PRIMARY).enabled(typed).show(ui).clicked() || (field.submitted && typed) {
            answer = Some(true);
        }
        if Button::new(tr.t("Cancel")).show(ui).clicked() || field.escaped {
            answer = Some(false);
        }
    });
    if let Some(why) = &naming.refused {
        let _ = Notice::new(Tone::Bad, why.clone()).show(ui);
    }
    answer
}

/// Does what the section asked for.
pub(crate) fn apply_edits(app: &mut RePixelApp, edits: Edits) {
    if edits.refresh {
        app.refresh_presets();
    }
    if let Some(name) = edits.apply {
        apply(app, name);
    }
    if edits.ask.is_some() {
        app.preset_ask = edits.ask;
    }
    if edits.named
        && let Some(Naming { rename, name, .. }) = &app.drafts.presets.naming
    {
        let name = name.clone();
        match rename.clone() {
            Some(from) => rename_to(app, from, name),
            None => save(app, name, false),
        }
    }
    if let Some(model) = edits.download {
        let settings = app.engine().state().current();
        match model {
            DownloadModel::Dust => app.open_dust_download(settings.dust == DustRemoval::Off && settings.colorize != Colorize::Off),
            model => app.open_download(model),
        }
    }
}

fn apply(app: &mut RePixelApp, name: String) {
    match app.preset_command(Command::PresetsApply { name }) {
        Ok(Outcome::PresetApplied { name, needs, .. }) => {
            app.tell(format!("{} {name}", app.tr().t("Applied preset")));
            app.keep_preset_needs(name, needs);
        }
        Ok(_) => {}
        Err(EngineError::PresetRefused { name, reason }) => app.preset_ask = Some(Ask::Refused { name, reason }),
        Err(e) => {
            app.refuse(e.to_string());
            app.refresh_presets();
        }
    }
}

/// The open question, if any.
pub(crate) fn show(ui: &mut Ui, app: &mut RePixelApp) {
    let next = match app.preset_ask.take() {
        None => return,
        Some(Ask::Replace { name, taken }) => replace_window(ui, app, name, taken),
        Some(Ask::Delete { name }) => delete_window(ui, app, name),
        Some(Ask::Refused { name, reason }) => refused_window(ui, app, name, reason),
    };
    app.preset_ask = next;
}

/// Saves the settings shown as `name`; a taken name is asked about first.
fn save(app: &mut RePixelApp, name: String, replace: bool) {
    match app.preset_command(Command::PresetsSave { name: name.clone(), replace }) {
        Ok(Outcome::PresetSaved { name, kept, .. }) => {
            let saved = if kept { "Saved preset" } else { "Saved preset, until RePixel closes:" };
            app.tell(format!("{} {name}", app.tr().t(saved)));
            close_name(app);
        }
        Ok(_) => close_name(app),
        Err(EngineError::PresetExists(taken)) => app.preset_ask = Some(Ask::Replace { name, taken }),
        Err(e) => refuse_name(app, &e),
    }
}

fn rename_to(app: &mut RePixelApp, from: String, to: String) {
    match app.preset_command(Command::PresetsRename { name: from, to: to.clone() }) {
        Ok(_) => {
            app.tell(format!("{} {}", app.tr().t("Renamed the preset to"), to.trim()));
            close_name(app);
        }
        Err(e) => refuse_name(app, &e),
    }
}

/// The name was taken: its row goes.
fn close_name(app: &mut RePixelApp) {
    let shown = &mut app.drafts.presets;
    shown.named = shown.naming.take().is_some();
}

/// Says why the name was not taken, under it while it is being typed.
fn refuse_name(app: &mut RePixelApp, why: &EngineError) {
    let why = why.to_string();
    match &mut app.drafts.presets.naming {
        Some(naming) => {
            naming.refused = Some(why.clone());
            app.say(&why);
        }
        None => app.refuse(why),
    }
}

fn replace_window(ui: &mut Ui, app: &mut RePixelApp, name: String, taken: String) -> Option<Ask> {
    let tr = app.tr().clone();
    let question = tr.t("Replace what the preset \u{201c}{}\u{201d} holds with the settings shown now?").replace("{}", &taken);
    let answers = [FooterButton::new(tr.t("Replace"), DialogRole::Destructive), FooterButton::new(tr.t("Cancel"), DialogRole::Cancel)];
    match ask(ui, "repixel-replace-preset", Prompt::new(tr.t("Replace Preset"), question).answers(answers)) {
        Some(REPLACE) => save(app, name, true),
        // A name being typed is still there, to choose another.
        Some(_) => {}
        None => return Some(Ask::Replace { name, taken }),
    }
    None
}

fn delete_window(ui: &mut Ui, app: &mut RePixelApp, name: String) -> Option<Ask> {
    let tr = app.tr().clone();
    let question = tr.t("Delete the preset \u{201c}{}\u{201d}? Images keep the settings they got from it.").replace("{}", &name);
    let answers = [FooterButton::new(tr.t("Delete"), DialogRole::Destructive), FooterButton::new(tr.t("Cancel"), DialogRole::Cancel)];
    match ask(ui, "repixel-delete-preset", Prompt::new(tr.t("Delete Preset"), question).answers(answers)) {
        Some(DELETE) => delete(app, name),
        Some(_) => {}
        None => return Some(Ask::Delete { name }),
    }
    None
}

fn refused_window(ui: &mut Ui, app: &RePixelApp, name: String, reason: String) -> Option<Ask> {
    let tr = app.tr();
    let what = tr.t("The preset \u{201c}{}\u{201d} cannot be used, so nothing was changed.").replace("{}", &name);
    let answers = [FooterButton::new(tr.t("Delete Preset\u{2026}"), DialogRole::Alternate), FooterButton::new(tr.t("Close"), DialogRole::Accept)];
    let prompt = Prompt::new(tr.t("Preset Not Applied"), what).paragraph(format!("{} {reason}.", tr.t("Why:"))).answers(answers).escape(DialogRole::Accept);
    match ask(ui, "repixel-refused-preset", prompt) {
        Some(DELETE) => Some(Ask::Delete { name }),
        Some(_) => None,
        None => Some(Ask::Refused { name, reason }),
    }
}

/// Shows a question while it is unanswered; Esc gives the answer that changes nothing. Its place is `id`, so the window
/// before it does not lend it its focus, and whether it is open is the app's to say: left to itself, a question closed a
/// moment ago would stay closed when it is asked again.
fn ask(ui: &mut Ui, id: &'static str, prompt: Prompt<'_>) -> Option<usize> {
    let mut open = true;
    ui.push_id(id, |ui| prompt.opened(Bind::bound(&mut open)).show(ui).picked).inner
}

fn delete(app: &mut RePixelApp, name: String) {
    match app.preset_command(Command::PresetsDelete { name: name.clone() }) {
        Ok(_) => app.tell(format!("{} {name}", app.tr().t("Deleted preset"))),
        Err(e) => {
            app.refuse(e.to_string());
            app.refresh_presets();
        }
    }
}
