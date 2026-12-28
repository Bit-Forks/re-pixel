//! Presets in the window: saved, chosen, renamed and deleted by keyboard, asked about before one is lost, and never
//! applied in part.

use crate::app::{Shared, dispatch, open_an_image, texts, window_over};
use craft::egui::{Key, Modifiers};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use craft::ui::testing::access::{focused_key, name, violations};
use repixel_core::{EnhanceSettings, UpscaleModel};
use repixel_engine::{Command, Presets, Services};
use std::path::Path;

/// A window over the presets in `folder`, with a picture open that lives in the returned folder.
fn open(folder: &Path) -> (Fixture, Shared, tempfile::TempDir) {
    let (mut fixture, app) = window_over(Services::standard(None).with_presets(Presets::in_folder(folder)), None);
    let picture = open_an_image(&mut fixture, &app);
    (fixture, app, picture)
}

fn settings(app: &Shared) -> EnhanceSettings {
    app.borrow().as_ref().unwrap().engine().state().current()
}

/// The preset in use and whether a setting was changed since.
fn in_use(app: &Shared) -> Option<(String, bool)> {
    app.borrow().as_ref().unwrap().engine().state().preset_in_use().map(|p| (p.name, p.changed))
}

fn focused(fixture: &Fixture) -> Option<String> {
    name(fixture.tree(), focused_key(fixture.tree())).map(str::to_owned)
}

/// Tabs to the control called `label`.
fn tab_to(fixture: &mut Fixture, label: &str) {
    for _ in 0..80 {
        if focused(fixture).as_deref() == Some(label) {
            return;
        }
        fixture.key(Key::Tab, Modifiers::NONE).settle();
    }
    panic!("Tab reaches {label}, not only {:?}", focused(fixture));
}

/// Tabs to the control called `label` and presses `key` on it.
fn press(fixture: &mut Fixture, label: &str, key: Key) {
    tab_to(fixture, label);
    fixture.key(key, Modifiers::NONE).settle();
}

/// Opens the menu of presets and runs its row `row`, both by keyboard.
fn run_row(fixture: &mut Fixture, row: &str) {
    press(fixture, "Preset", Key::Enter);
    for _ in 0..12 {
        if focused(fixture).as_deref() == Some(row) {
            fixture.key(Key::Enter, Modifiers::NONE).settle();
            return;
        }
        fixture.key(Key::ArrowDown, Modifiers::NONE).settle();
    }
    panic!("the menu has {row}: {:?}", texts(fixture));
}

/// Types `text` over the name asked for and accepts it.
fn name_it(fixture: &mut Fixture, text: &str) {
    assert_eq!(focused(fixture).as_deref(), Some("Preset name"), "the name is ready to type");
    fixture.key(Key::A, Modifiers::COMMAND).settle();
    fixture.type_text(text).settle();
    fixture.key(Key::Enter, Modifiers::NONE).settle();
}

fn shows(fixture: &Fixture, part: &str) -> bool {
    texts(fixture).iter().any(|t| t.contains(part))
}

/// What a screen reader reads as the value of the preset box.
fn preset_heard(fixture: &mut Fixture) -> Option<String> {
    tab_to(fixture, "Preset");
    fixture.tree().value_of(focused_key(fixture.tree())).map(str::to_owned)
}

#[test]
fn a_preset_is_saved_chosen_renamed_and_deleted_by_keyboard() {
    let folder = tempfile::tempdir().unwrap();
    let (mut fixture, app, _picture) = open(folder.path());
    dispatch(&app, Command::EnhanceSetSharpen { amount: 40 });
    fixture.settle();
    assert_eq!(preset_heard(&mut fixture).as_deref(), Some("Custom"));
    // With nothing saved the list has no presets of RePixel's own.
    press(&mut fixture, "Preset", Key::Enter);
    assert_eq!(fixture.by_role(Role::MENU_ITEM_CHECK_BOX).len(), 1, "{:?}", texts(&fixture));
    fixture.key(Key::Escape, Modifiers::NONE).settle();
    press(&mut fixture, "Save as Preset\u{2026}", Key::Enter);
    name_it(&mut fixture, "Crisp");
    assert_eq!(in_use(&app), Some(("Crisp".into(), false)));
    assert_eq!(focused(&fixture).as_deref(), Some("Preset"), "the focus goes to the preset, not nowhere");

    dispatch(&app, Command::EnhanceSetSharpen { amount: 5 });
    fixture.settle();
    assert!(shows(&fixture, "changed"), "the change is said in words: {:?}", texts(&fixture));
    assert_eq!(preset_heard(&mut fixture).as_deref(), Some("Crisp, changed"));
    assert_eq!(violations(fixture.ctx(), fixture.tree()), Vec::<String>::new());
    run_row(&mut fixture, "Undo Changes");
    assert_eq!((settings(&app).sharpen, in_use(&app)), (40, Some(("Crisp".into(), false))));

    run_row(&mut fixture, "Rename Preset\u{2026}");
    assert_eq!(violations(fixture.ctx(), fixture.tree()), Vec::<String>::new());
    name_it(&mut fixture, "Crisper");
    assert_eq!(in_use(&app), Some(("Crisper".into(), false)));

    run_row(&mut fixture, "Delete Preset\u{2026}");
    fixture.key(Key::Escape, Modifiers::NONE).settle();
    assert_eq!(Presets::in_folder(folder.path()).names(), ["Crisper"], "Esc deletes nothing");
    run_row(&mut fixture, "Delete Preset\u{2026}");
    press(&mut fixture, "Delete", Key::Enter);
    assert!(Presets::in_folder(folder.path()).names().is_empty());
    assert_eq!(settings(&app).sharpen, 40, "the image keeps the settings it got");
}

#[test]
fn a_preset_is_replaced_only_after_a_yes() {
    let folder = tempfile::tempdir().unwrap();
    let kept = Presets::in_folder(folder.path());
    kept.save("Crisp", &EnhanceSettings { sharpen: 40, ..EnhanceSettings::default() }).unwrap();
    let (mut fixture, app, _picture) = open(folder.path());
    let sharpen = || kept.read(&kept.names()[0]).map(|s| s.sharpen);
    dispatch(&app, Command::EnhanceSetSharpen { amount: 10 });
    fixture.settle();
    press(&mut fixture, "Save as Preset\u{2026}", Key::Enter);
    name_it(&mut fixture, "crisp");
    assert!(shows(&fixture, "Replace what the preset"), "a taken name is asked about: {:?}", texts(&fixture));
    fixture.key(Key::Escape, Modifiers::NONE).settle();
    assert_eq!(sharpen(), Ok(40), "Esc replaces nothing");
    assert_eq!(focused(&fixture).as_deref(), Some("Preset name"), "and goes back to the name, to type another");
    fixture.key(Key::Enter, Modifiers::NONE).settle();
    press(&mut fixture, "Replace", Key::Enter);
    assert_eq!((kept.names().len(), sharpen()), (1, Ok(10)));

    // So are changes to the one in use.
    dispatch(&app, Command::EnhanceSetSharpen { amount: 20 });
    fixture.settle();
    run_row(&mut fixture, "Save Changes\u{2026}");
    assert_eq!(sharpen(), Ok(10));
    press(&mut fixture, "Replace", Key::Enter);
    assert_eq!(sharpen(), Ok(20));
    assert!(!in_use(&app).unwrap().1, "nothing is left to save");
}

#[test]
fn a_name_is_given_up_with_esc_and_a_refused_one_can_be_typed_again() {
    let folder = tempfile::tempdir().unwrap();
    let (mut fixture, _app, _picture) = open(folder.path());
    let names = || Presets::in_folder(folder.path()).names();
    run_row(&mut fixture, "Save as Preset\u{2026}");
    fixture.type_text("Crisp").settle();
    fixture.key(Key::Escape, Modifiers::NONE).settle();
    assert_eq!((names(), focused(&fixture).as_deref()), (vec![], Some("Preset")));
    press(&mut fixture, "Save as Preset\u{2026}", Key::Enter);
    name_it(&mut fixture, "a/b");
    assert!(names().is_empty());
    name_it(&mut fixture, "Crisp");
    assert_eq!(names(), ["Crisp"]);
}

#[test]
fn a_long_name_leaves_the_row_as_it_is() {
    let folder = tempfile::tempdir().unwrap();
    let long = "Scans of the holiday pictures of the whole family, all years, for the big printed album";
    Presets::in_folder(folder.path()).save(long, &EnhanceSettings::default()).unwrap();
    let (mut fixture, app, _picture) = open(folder.path());
    // Across the column only: it may scroll to the box that takes the focus.
    let button = |fixture: &Fixture| fixture.by_label("Save as Preset\u{2026}").map(|t| t.rect.x_range());
    let before = button(&fixture);
    run_row(&mut fixture, long);
    assert_eq!(in_use(&app), Some((long.into(), false)));
    assert!(before.is_some() && button(&fixture) == before, "the button stays beside the box: {before:?} {:?}", button(&fixture));
    let shown = |fixture: &Fixture| fixture.by_label("Preset").map(|t| t.rect.x_range());
    let before = shown(&fixture);
    press(&mut fixture, "Save as Preset\u{2026}", Key::Enter);
    assert!(button(&fixture).is_none() && shown(&fixture) == before, "the box does not grow: {before:?} {:?}", shown(&fixture));
}

#[test]
fn a_preset_whose_model_is_missing_offers_the_download_and_an_unusable_one_changes_nothing() {
    let folder = tempfile::tempdir().unwrap();
    Presets::in_folder(folder.path()).save("Drawing", &EnhanceSettings { model: UpscaleModel::Art, ..EnhanceSettings::default() }).unwrap();
    std::fs::write(folder.path().join("presets/enhancement/Odd.json"), r#"{"format": "enhancement", "model": "turbo", "sharpen": 70}"#).unwrap();
    let (mut fixture, app, _picture) = open(folder.path());
    let before = settings(&app);
    let pick = |fixture: &mut Fixture, row: &str| {
        press(fixture, "Preset", Key::Enter);
        let row = fixture.by_label(row).unwrap_or_else(|| panic!("the list shows {row}: {:?}", texts(fixture)));
        fixture.click(&row).settle();
    };
    pick(&mut fixture, "Odd (cannot be used)");
    assert!(shows(&fixture, "turbo"), "the window names what is unknown: {:?}", texts(&fixture));
    assert_eq!((settings(&app), in_use(&app)), (before, None));
    fixture.key(Key::Escape, Modifiers::NONE).settle();

    pick(&mut fixture, "Drawing");
    assert_eq!(settings(&app).model, UpscaleModel::Art);
    assert!(shows(&fixture, "needs a model that cannot run yet"), "{:?}", texts(&fixture));
    assert!(texts(&fixture).iter().any(|t| t.starts_with("Download")), "{:?}", texts(&fixture));
}
