//! Where presets are kept: the settings of a run saved under a name, one small JSON file each, in the folder that also
//! holds the window's settings, so the window and the command line share them.
//!
//! Files, names and atomic writes are craft-settings' [`PresetFolder`]. Reading is stricter here: a preset with a model,
//! a value or a setting this version does not know is refused with the reason, never applied in part.

use crate::error::EngineError;
use craft::host::MemorySections;
use craft::settings::paths::{Location, Portable, Probe, resolve};
use craft::settings::presets::{PresetFolder, PresetFolderError};
use repixel_core::EnhanceSettings;
use serde_json::{Map, Value};
use std::path::Path;
use std::sync::Arc;

/// The id the window's settings are stored under; presets go in the same folder.
const APP_ID: &str = "repixel";
/// What the files say they hold, and the folder they are in (`presets/enhancement/<name>.json`).
const KIND: &str = "enhancement";
/// The most characters of a refused value a reason quotes.
const QUOTED: usize = 60;

/// A preset's settings as its file has them, before they are checked.
type Fields = Map<String, Value>;

/// The saved presets. Nothing is held in memory: each call reads the folder, so what another window or the command line
/// saved is seen.
pub struct Presets(PresetFolder<Fields>);

impl Default for Presets {
    /// Presets kept until the session ends.
    fn default() -> Self {
        Presets(PresetFolder::in_settings(Arc::new(MemorySections::default()), KIND))
    }
}

impl Presets {
    /// The presets in the folder of RePixel's settings: `REPIXEL_CONFIG_DIR`, or this computer's usual one. With that
    /// variable set to nothing, they are kept until the session ends.
    pub fn standard() -> Self {
        resolve(APP_ID, &Portable::DEFAULT, &Location::Auto, &Probe::default()).dir.map_or_else(Presets::default, |dir| Presets::in_folder(&dir))
    }

    /// The presets under `folder`, a folder of settings.
    pub fn in_folder(folder: &Path) -> Self {
        Presets(PresetFolder::new(Some(folder), KIND))
    }

    /// Whether presets outlast the session.
    pub fn kept(&self) -> bool {
        self.0.dir().is_some()
    }

    /// Every preset's name as it is stored, in alphabetical order; those that cannot be used too.
    pub fn names(&self) -> Vec<String> {
        let Some(folder) = self.0.dir() else { return self.0.list() };
        // The library's list leaves out what it cannot read, and a preset must not vanish without a word.
        let entries = std::fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok);
        let mut names: Vec<String> = entries
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) && p.is_file())
            .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_owned))
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort_by_cached_key(|n| n.to_lowercase());
        names
    }

    /// The settings of the preset stored as `stored`, or why it cannot be used.
    pub fn read(&self, stored: &str) -> Result<EnhanceSettings, String> {
        settings_from(&self.0.load(stored).map_err(unreadable)?)
    }

    /// `name` as its preset is stored (capitals do not matter), or `None` when no preset has it.
    pub fn stored(&self, name: &str) -> Result<Option<String>, EngineError> {
        // Whether it can be read does not matter here, only whether the name can be one and is taken.
        match self.0.load(name) {
            Err(PresetFolderError::BadName) => Err(EngineError::PresetName),
            Err(PresetFolderError::NotFound) => Ok(None),
            _ => {
                let wanted = name.trim().to_lowercase();
                Ok(self.names().into_iter().find(|n| n.to_lowercase() == wanted))
            }
        }
    }

    /// The stored name of the preset called `name`, which must be there.
    pub fn existing(&self, name: &str) -> Result<String, EngineError> {
        self.stored(name)?.ok_or_else(|| EngineError::UnknownPreset(name.trim().to_owned()))
    }

    /// Saves `settings` as `name`, in place of a preset that has it.
    pub fn save(&self, name: &str, settings: &EnhanceSettings) -> Result<(), EngineError> {
        // The version of a model is the app's choice, not the preset's.
        let settings = EnhanceSettings { model: settings.model.offered(), ..*settings };
        match serde_json::to_value(settings) {
            Ok(Value::Object(fields)) => self.0.save(name, &fields).map_err(not_written),
            Ok(_) => Err(EngineError::PresetFile("its settings are not a list of settings".to_owned())),
            Err(e) => Err(EngineError::PresetFile(e.to_string())),
        }
    }

    /// Gives the preset stored as `stored` the name `to`.
    pub fn rename(&self, stored: &str, to: &str) -> Result<(), EngineError> {
        self.0.rename(stored, to).map_err(not_written)
    }

    /// Deletes the preset stored as `stored`.
    pub fn delete(&self, stored: &str) -> Result<(), EngineError> {
        self.0.delete(stored).map_err(not_written)
    }
}

/// The settings `fields` hold. Settings that are missing (a preset saved before they were added) are the usual ones.
fn settings_from(fields: &Fields) -> Result<EnhanceSettings, String> {
    // One at a time first, so the reason names the setting.
    for (key, value) in fields {
        let alone = Value::Object(Map::from_iter([(key.clone(), value.clone())]));
        let read: EnhanceSettings =
            serde_json::from_value(alone).map_err(|_| format!("its \"{key}\" is {}, which this version of RePixel does not accept", quoted(value)))?;
        let known = serde_json::to_value(read).map_err(|e| e.to_string())?;
        if !known.get(key).is_some_and(|known| covers(known, value)) {
            return Err(format!("its \"{key}\" holds something this version of RePixel does not know"));
        }
    }
    let settings: EnhanceSettings = serde_json::from_value(Value::Object(fields.clone())).map_err(|e| e.to_string())?;
    settings.validate().map_err(|e| e.to_string())?;
    Ok(EnhanceSettings { model: settings.model.offered(), ..settings })
}

/// Whether everything `given` names was read: `known` is the same value written back.
fn covers(known: &Value, given: &Value) -> bool {
    match given {
        Value::Object(given) => given.iter().all(|(key, value)| known.get(key).is_some_and(|known| covers(known, value))),
        _ => true,
    }
}

/// `value` as a reason shows it.
fn quoted(value: &Value) -> String {
    let text = value.to_string();
    if text.chars().count() <= QUOTED { text } else { text.chars().take(QUOTED).chain(['…']).collect() }
}

/// Why a preset's file cannot be used. No paths.
fn unreadable(e: PresetFolderError) -> String {
    match e {
        PresetFolderError::BadName => "its file's name is not one a preset can have".to_owned(),
        PresetFolderError::NotFound => "its file is gone".to_owned(),
        PresetFolderError::ForeignFormat { found } => format!("its file holds something else ({found})"),
        PresetFolderError::TooLarge => "its file is too large to be a preset".to_owned(),
        PresetFolderError::Unreadable(why) => format!("its file cannot be read: {why}"),
        PresetFolderError::Io(e) => format!("its file cannot be read: {}", e.kind()),
        e => e.to_string(),
    }
}

/// Why the presets folder could not be changed. No paths.
fn not_written(e: PresetFolderError) -> EngineError {
    match e {
        PresetFolderError::BadName => EngineError::PresetName,
        PresetFolderError::Io(e) => EngineError::PresetFile(e.kind().to_string()),
        e => EngineError::PresetFile(unreadable(e)),
    }
}
