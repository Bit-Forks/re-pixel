# 2026-12-28 — Named presets

[Request 9](../community-requests.md#9-save-settings-as-named-presets): the settings of a run had to be chosen again each
time. They can now be saved under a name and given to an image in one step.

## Added

- **Presets**, a section at the top of the settings column that folds like the others. Its box shows the preset in use, or
  "Custom" while there is none. RePixel comes with no presets of its own. The box's menu lists the saved ones, with
  **Save as Preset…**, **Rename Preset…** and **Delete Preset…** under them. The bookmark button beside it also saves. The
  name is typed under the box.
- When a setting is changed after a preset was chosen, the box says "changed" and the menu also has **Save Changes…** and
  **Undo Changes**.
- **`repixel-cli upscale --preset NAME`**. An option given beside it wins over the preset's value.
- **`repixel-cli presets`**: `list`, `save`, `rename` and `delete`. `save` takes the setting options of `upscale`.
- **`repixel-cli upscale --no-faces`**, to leave out the face restoration a preset asks for.
- **Commands** `presets.list`, `presets.save`, `presets.apply`, `presets.rename` and `presets.delete`, which the window and
  the command line both use.

## How it works

- A preset holds every image setting: size, real detail, model, new detail, faces, sharpen, denoise, compression repair,
  dust, colorize and color strength.
- It does not hold the crop, rotation, flip or straightening, which belong to the picture, nor the export choices (format,
  quality, name suffix).
- It does not hold the version of Photo or Fine detail. These are one choice for the whole app, made in Preferences and in
  the download window, so a preset that changed one would change it for every other image too.
- Applying a preset sets the selected images and the next image opened. Other images keep their settings.
- Each preset is one file, `presets/enhancement/NAME.json` in the settings folder, written whole or not at all. The app and
  `repixel-cli` read the same files. With `REPIXEL_CONFIG_DIR` set to nothing, presets last until the session ends, and
  saving one says so.
- The files are kept by craft-settings' preset folder, used by the engine. The `repixel-jobs` crate, where the architecture
  planned presets, was not needed for this.
- A preset is read and checked whole before anything changes. One with an unknown model, setting or value is refused with the
  reason. It stays in the list, marked "cannot be used", and the other presets still work.
- A preset whose model is not installed is applied, and the section says what is missing and offers the
  download.
- Saving over a preset asks first (on the command line it needs `--replace`), and so does deleting one in the window.
- The box is `PresetField` (`crates/ui-egui/src/preset_field.rs`), drawn with the framework's field look. The framework's
  `Select` was not used, because its list holds only choices and this one also holds actions.

## Changed

- A finished download of the compression repair or the dust and color model no longer changes a setting that is on already.
  Before, it set compression repair to 50% whatever the setting was.

## Tests

- A preset saved from one image gives another the same settings in a later session, and leaves its crop alone.
- A preset with an unknown model, setting or value changes nothing. A damaged file is listed with its reason, and the other
  presets still load.
- On the command line a saved preset is used by the next run, and an option given wins.
- In the window, by keyboard: save, undo a change, rename and delete. A taken name and saved changes ask before they
  replace, a refused name can be typed again, and Esc loses nothing.
