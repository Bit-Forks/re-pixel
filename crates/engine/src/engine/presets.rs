//! The preset commands: listing, saving, applying, renaming and deleting, and which image was given which preset.

use super::Engine;
use crate::commands::{Availability, DownloadModel, Outcome, PresetEntry, PresetNeed};
use crate::error::EngineError;
use crate::events::Event;
use crate::state::ChosenPreset;
use repixel_core::{Colorize, DustRemoval, EnhanceSettings, UpscaleModel};

const NO_DENOISE: &str = "The General model's denoise file is not installed, which a denoise strength under 100 needs.";

impl Engine {
    pub(super) fn list_presets(&self) -> Outcome {
        let presets = &self.services.presets;
        let entry = |name: String| match presets.read(&name) {
            Ok(settings) => PresetEntry { name, settings: Some(settings), problem: None },
            Err(why) => PresetEntry { name, settings: None, problem: Some(why) },
        };
        Outcome::Presets { presets: presets.names().into_iter().map(entry).collect(), kept: presets.kept() }
    }

    /// Saves the current settings as `name`; the selected images that have them are then images with this preset.
    pub(super) fn save_preset(&mut self, name: &str, replace: bool) -> Result<Outcome, EngineError> {
        let name = name.trim().to_owned();
        let taken = self.services.presets.stored(&name)?;
        if let Some(taken) = taken.as_ref().filter(|_| !replace) {
            return Err(EngineError::PresetExists(taken.clone()));
        }
        let settings = self.state.current();
        self.services.presets.save(&name, &settings)?;
        let saved = ChosenPreset { name: name.clone(), settings };
        let selection = self.state.selection.clone();
        let mark = |preset: &mut Option<ChosenPreset>, has: &EnhanceSettings, chosen: bool| {
            // An image that had the replaced preset keeps its own settings, now a change from the new one.
            if (chosen && *has == settings) || preset.as_ref().is_some_and(|p| Some(&p.name) == taken.as_ref()) {
                *preset = Some(saved.clone());
            }
        };
        mark(&mut self.state.preset, &self.state.settings, true);
        for image in &mut self.state.images {
            mark(&mut image.preset, &image.settings, selection.contains(&image.id));
        }
        self.events.extend([Event::PresetsChanged, Event::SettingsChanged]);
        Ok(Outcome::PresetSaved { name, settings, replaced: taken.is_some(), kept: self.services.presets.kept() })
    }

    /// Gives every selected image, and the next one opened, the settings of the preset called `name`.
    pub(super) fn apply_preset(&mut self, name: &str) -> Result<Outcome, EngineError> {
        let name = self.services.presets.existing(name)?;
        // Read and checked whole before anything changes.
        let settings = self.services.presets.read(&name).map_err(|reason| EngineError::PresetRefused { name: name.clone(), reason })?;
        let chosen = Some(ChosenPreset { name: name.clone(), settings });
        let selection = self.state.selection.clone();
        (self.state.settings, self.state.preset) = (settings, chosen.clone());
        for image in self.state.images.iter_mut().filter(|i| selection.contains(&i.id)) {
            (image.settings, image.preset) = (settings, chosen.clone());
        }
        self.events.push(Event::SettingsChanged);
        Ok(Outcome::PresetApplied { name, settings, needs: self.needs_of(&settings) })
    }

    pub(super) fn rename_preset(&mut self, name: &str, to: &str) -> Result<Outcome, EngineError> {
        let from = self.services.presets.existing(name)?;
        let to = to.trim().to_owned();
        if let Some(taken) = self.services.presets.stored(&to)?.filter(|taken| *taken != from) {
            return Err(EngineError::PresetExists(taken));
        }
        self.services.presets.rename(&from, &to)?;
        for chosen in self.chosen_presets().filter_map(Option::as_mut).filter(|p| p.name == from) {
            chosen.name.clone_from(&to);
        }
        self.events.extend([Event::PresetsChanged, Event::SettingsChanged]);
        Ok(Outcome::Done)
    }

    /// Deletes the preset called `name`. The images it was given to keep their settings.
    pub(super) fn delete_preset(&mut self, name: &str) -> Result<Outcome, EngineError> {
        let name = self.services.presets.existing(name)?;
        self.services.presets.delete(&name)?;
        for chosen in self.chosen_presets().filter(|p| p.as_ref().is_some_and(|p| p.name == name)) {
            *chosen = None;
        }
        self.events.extend([Event::PresetsChanged, Event::SettingsChanged]);
        Ok(Outcome::Done)
    }

    /// The preset of the next image and of every open one.
    fn chosen_presets(&mut self) -> impl Iterator<Item = &mut Option<ChosenPreset>> {
        std::iter::once(&mut self.state.preset).chain(self.state.images.iter_mut().map(|i| &mut i.preset))
    }

    /// The models `settings` need that cannot run now, in the order they would run.
    fn needs_of(&self, settings: &EnhanceSettings) -> Vec<PresetNeed> {
        let need = |model: DownloadModel, availability: Availability| match availability {
            Availability::Ready { .. } => None,
            Availability::Unavailable { reason } => Some(PresetNeed { model, reason }),
        };
        let mut needs = Vec::new();
        if settings.dust != DustRemoval::Off || settings.colorize != Colorize::Off {
            needs.extend(need(DownloadModel::Dust, self.dust_availability()));
        }
        if !settings.enlarges() {
            return needs;
        }
        if settings.compression > 0 {
            needs.extend(need(DownloadModel::Compression, self.repair_availability()));
        }
        let model = self.state.runs(settings.model);
        let enlarger = need(DownloadModel::upscaler(model), self.availability(model));
        let no_denoise = settings.model == UpscaleModel::General
            && settings.denoise < 100
            && enlarger.is_none()
            && self.services.inference.as_ref().is_some_and(|i| !i.denoise_available());
        needs.extend(enlarger);
        needs.extend(no_denoise.then(|| PresetNeed { model: DownloadModel::General, reason: NO_DENOISE.to_owned() }));
        if settings.faces.restore {
            needs.extend(need(DownloadModel::Faces, self.face_availability()));
        }
        needs
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::engine_over;
    use super::*;
    use crate::commands::Command;
    use crate::presets::Presets;
    use crate::services::Services;
    use repixel_core::{ImageId, Region, ScaleRequest, SourceDetail};
    use std::path::Path;

    /// An engine over the presets in `folder`, with two images open and the first selected.
    fn session(folder: &Path) -> Engine {
        engine_over(Services::none().with_presets(Presets::in_folder(folder)), &["300x200.png", "640x480.png"])
    }

    fn save(e: &mut Engine, name: &str) -> Result<Outcome, EngineError> {
        e.execute(Command::PresetsSave { name: name.into(), replace: false })
    }

    fn apply(e: &mut Engine, name: &str) -> Result<Outcome, EngineError> {
        e.execute(Command::PresetsApply { name: name.into() })
    }

    fn listed(e: &mut Engine) -> Vec<PresetEntry> {
        let Outcome::Presets { presets, .. } = e.execute(Command::PresetsList).unwrap() else { panic!() };
        presets
    }

    /// Puts `text` in `folder` as the file of the preset `name`.
    fn write(folder: &Path, name: &str, text: &str) {
        let presets = folder.join("presets/enhancement");
        std::fs::create_dir_all(&presets).unwrap();
        std::fs::write(presets.join(format!("{name}.json")), text).unwrap();
    }

    fn halftone(e: &mut Engine) {
        for command in [
            Command::EnhanceSetModel { model: UpscaleModel::FineDetail },
            Command::EnhanceSetCreativity { level: 2 },
            Command::EnhanceSetScale { request: ScaleRequest::Factor { factor: 1.0 } },
            Command::EnhanceSetDetail { detail: SourceDetail::Shrink { factor: 3 } },
        ] {
            e.execute(command).unwrap();
        }
    }

    #[test]
    fn a_preset_saved_from_one_image_gives_another_the_same_settings_in_a_later_session() {
        let folder = tempfile::tempdir().unwrap();
        let mut first = session(folder.path());
        halftone(&mut first);
        save(&mut first, "Halftone Remove").unwrap();
        let settings = first.state().current();

        let mut later = session(folder.path());
        let ids: Vec<ImageId> = later.state().images.iter().map(|i| i.id).collect();
        let crop = Region::new(10, 10, 100, 100).unwrap();
        later.execute(Command::ImageSelect { id: ids[1] }).unwrap();
        later.execute(Command::ImageSetCrop { id: None, region: Some(crop) }).unwrap();
        later.execute(Command::EnhanceSetSharpen { amount: 40 }).unwrap();
        apply(&mut later, "halftone remove").unwrap();
        let image = later.state().image(ids[1]).unwrap();
        assert_eq!(image.settings, settings, "every setting is the preset's, the sharpening too");
        assert_eq!(image.crop, Some(crop), "a crop is the picture's own");
        assert_ne!(later.state().image(ids[0]).unwrap().settings, settings, "an image that is not selected keeps its settings");
    }

    #[test]
    fn a_setting_changed_since_the_preset_was_chosen_shows() {
        let folder = tempfile::tempdir().unwrap();
        let mut e = session(folder.path());
        let changed = |e: &Engine| e.state().preset_in_use().map(|p| p.changed);
        e.execute(Command::EnhanceSetModel { model: UpscaleModel::FineDetail }).unwrap();
        assert_eq!(changed(&e), None);
        save(&mut e, "Detail").unwrap();
        assert_eq!(changed(&e), Some(false));
        // The strength was never chosen, so the usual one is no change.
        let usual = e.state().fine_detail_version.usual_creativity();
        e.execute(Command::EnhanceSetCreativity { level: usual }).unwrap();
        assert_eq!(changed(&e), Some(false));
        e.execute(Command::EnhanceSetCreativity { level: usual + 1 }).unwrap();
        assert_eq!(changed(&e), Some(true));
        apply(&mut e, "Detail").unwrap();
        assert_eq!(changed(&e), Some(false));
    }

    #[test]
    fn a_preset_with_something_unknown_is_refused_whole() {
        let folder = tempfile::tempdir().unwrap();
        let mut e = session(folder.path());
        for (what, fields) in [
            ("model", r#""sharpen": 30, "model": "turbo""#),
            ("sharpen", r#""model": "photo", "sharpen": 900"#),
            ("sharpening", r#""model": "photo", "sharpen": 101"#),
            ("halo", r#""model": "photo", "halo": 3"#),
            ("detail", r#""detail": {"mode": "shrink", "factor": 2, "blur": 1}"#),
            ("newer version", r#""version": 99"#),
        ] {
            write(folder.path(), "Odd", &format!(r#"{{"format": "enhancement", {fields}}}"#));
            let before = e.state().clone();
            let refused = apply(&mut e, "Odd").unwrap_err().to_string();
            assert!(refused.contains("\"Odd\" cannot be used") && refused.contains(what), "{what}: {refused}");
            assert_eq!(*e.state(), before, "{what}: nothing of it is applied");
            assert!(e.drain_events().is_empty(), "{what}");
        }
    }

    #[test]
    fn a_damaged_preset_is_listed_with_its_reason_and_the_others_still_work() {
        let folder = tempfile::tempdir().unwrap();
        let mut e = session(folder.path());
        save(&mut e, "Good").unwrap();
        write(folder.path(), "Broken", r#"{"format": "enhan"#);
        let presets = listed(&mut e);
        assert_eq!(presets.iter().map(|p| (p.name.as_str(), p.problem.is_some())).collect::<Vec<_>>(), [("Broken", true), ("Good", false)]);
        apply(&mut e, "Good").unwrap();
        assert!(matches!(save(&mut e, "broken"), Err(EngineError::PresetExists(_))), "it is not replaced without a word");
        e.execute(Command::PresetsDelete { name: "Broken".into() }).unwrap();
        assert_eq!(listed(&mut e).len(), 1);
    }

    #[test]
    fn a_name_is_taken_from_no_other_preset() {
        let folder = tempfile::tempdir().unwrap();
        let mut e = session(folder.path());
        save(&mut e, "One").unwrap();
        e.execute(Command::EnhanceSetSharpen { amount: 40 }).unwrap();
        save(&mut e, "Two").unwrap();
        assert_eq!(save(&mut e, " ONE "), Err(EngineError::PresetExists("One".into())));
        assert_eq!(e.execute(Command::PresetsRename { name: "Two".into(), to: "one".into() }), Err(EngineError::PresetExists("One".into())));
        assert_eq!(save(&mut e, "a/b"), Err(EngineError::PresetName));
        let sharpened: Vec<bool> = listed(&mut e).iter().map(|p| p.settings.unwrap().sharpen == 40).collect();
        assert_eq!(sharpened, [false, true], "both are as they were");
        // The same name in other capitals is the preset's own.
        e.execute(Command::PresetsRename { name: "Two".into(), to: "TWO".into() }).unwrap();
        assert_eq!(e.state().preset_in_use().map(|p| p.name), Some("TWO".into()), "the image follows the new name");
    }

    #[test]
    fn replacing_and_deleting_leave_every_image_its_settings() {
        let folder = tempfile::tempdir().unwrap();
        let mut e = session(folder.path());
        let ids: Vec<ImageId> = e.state().images.iter().map(|i| i.id).collect();
        save(&mut e, "Mine").unwrap();
        e.execute(Command::EnhanceApplyToAll).unwrap();
        let other = e.state().image(ids[1]).unwrap().settings;
        e.execute(Command::EnhanceSetSharpen { amount: 40 }).unwrap();
        e.execute(Command::PresetsSave { name: "mine".into(), replace: true }).unwrap();
        let uses = |e: &mut Engine| {
            let Outcome::Images { images, .. } = e.execute(Command::ImageList).unwrap() else { panic!() };
            images.into_iter().map(|i| i.preset.map(|p| p.changed)).collect::<Vec<_>>()
        };
        assert_eq!(uses(&mut e), [Some(false), Some(true)], "the other image has what the preset was before");
        assert_eq!(e.state().image(ids[1]).unwrap().settings, other);
        e.execute(Command::PresetsDelete { name: "Mine".into() }).unwrap();
        assert_eq!(uses(&mut e), [None, None]);
        assert_eq!(e.state().current().sharpen, 40);
        assert_eq!(apply(&mut e, "Mine"), Err(EngineError::UnknownPreset("Mine".into())));
    }

    #[test]
    fn applying_reports_only_the_models_its_settings_run() {
        let folder = tempfile::tempdir().unwrap();
        let mut e = session(folder.path());
        halftone(&mut e);
        e.execute(Command::EnhanceSetCompression { amount: 50 }).unwrap();
        save(&mut e, "All").unwrap();
        // Then nothing is enlarged, so only the dust model runs.
        e.execute(Command::EnhanceSetDust { dust: DustRemoval::Only }).unwrap();
        save(&mut e, "Dust").unwrap();
        let mut needs = |name: &str| {
            let Outcome::PresetApplied { needs, .. } = apply(&mut e, name).unwrap() else { panic!() };
            needs.into_iter().map(|n| n.model).collect::<Vec<_>>()
        };
        assert_eq!(needs("All"), [DownloadModel::Compression, DownloadModel::FineDetail]);
        assert_eq!(needs("Dust"), [DownloadModel::Dust]);
    }
}
