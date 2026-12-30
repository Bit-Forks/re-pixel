//! The engine's messages in the interface language.
//!
//! The engine, and the crates under it, say why something cannot be done in English sentences, which `repixel-cli` and
//! automation read as they are. The interface knows those sentences: [`MESSAGES`] has the ones with a value in them,
//! each value as a `{name}`, and a sentence without one is its own catalog key. A sentence this list does not know, such
//! as the system's own reason for a failed write, stays in English.

use crate::tr::Tr;

/// The sentences with a value, the most telling first: of two that fit, the first is taken. The values named `reason` and
/// `what` are messages themselves and are translated too; the others are names, sizes and numbers.
const MESSAGES: &[&str] = &[
    "{command} is not available: {reason}",
    "{file} could not be opened: {reason}",
    "{image} has no enhanced result yet",
    "{image}'s result was saved and released from memory; enhance it again to compare or export it",
    "{image} is already being worked on",
    "no open image has the id {id}",
    "no job has the id {id}",
    "there is no preset called \"{name}\"",
    "there is already a preset called \"{name}\"",
    "the preset \"{name}\" cannot be used: {reason}",
    "the presets could not be changed: {reason}",
    "its \"{key}\" is {value}, which this version of RePixel does not accept",
    "its \"{key}\" holds something this version of RePixel does not know",
    "its file holds something else ({found})",
    "its file cannot be read: {reason}",
    "Restore faces is on, but the face model cannot run: {reason}",
    "{what} is on, but its model cannot run: {reason}",
    "no model is chosen for '{task}'",
    "this build cannot {what}",
    "an image edge may be at most {max} pixels (got {size})",
    "an image may have at most {max} pixels (got {pixels})",
    "the crop ({crop}) reaches past the picture ({picture})",
    "the file could not be read: {reason}",
    "the file is {bytes} bytes; RePixel opens files up to {max} bytes",
    "{format} files are not supported yet",
    "this kind of HEIC file cannot be opened yet: {reason}",
    "the HEIC file is damaged, incomplete or stored in an unusual way: {reason}",
    "no transform from the embedded profile to sRGB ({reason})",
    "the colour conversion failed ({reason})",
    "the embedded colour profile could not be read ({reason})",
    "the embedded profile has {n} channels; only RGB and grey profiles are applied",
    "the background worker could not start: {reason}",
    "the image is {size}; RePixel opens images up to {pixels} pixels and {edge} pixels per edge",
    "the image is too large to open: {reason}",
    "the image could not be decoded: {reason}",
    "the image could not be encoded: {reason}",
    "the export could not be written: {reason}",
    "making {size} needs at least {needed} GB of memory, and this computer has {here} GB",
    "the model failed: {reason}",
    "The model's picture could not be read: {reason}",
    "the model could not be installed: {reason}",
    "the shared AI layer could not be set up: {reason}",
    "the models folder could not be made: {reason}",
    "the folder could not be made: {reason}",
    "the folder could not be read: {reason}",
    "RePixel cannot write in that folder: {reason}",
    "RePixel cannot tidy up in that folder: {reason}",
    "{file} is not the file its publisher released (its fingerprint differs)",
    "{file} is {here} bytes, not the {wanted} its publisher released",
    "{file} could not be read: {reason}",
    "{file} could not be copied: {reason}",
    "{file} could not be replaced: {reason}",
    "{file} could not be put in place: {reason}",
    "{file} is missing",
    "{what} is already installed in another models folder, and RePixel keeps using it from there. To have it in this folder instead, delete it from the other folder first (the models folder setting lists where it is), then download it again.",
    "\u{201c}{card}\u{201d} does not name one of this computer's graphics cards: {cards}.",
    "{card} did not answer, so the models stay on the card they were on.",
    "The choice could not be saved: {reason}.",
    "Fine detail needs {what}, and none answered",
    "{what} needs a Mac with at least {wanted} GB of memory; this one has {here}.",
    "Installing the model needs about {wanted} free on the disk that holds the models; {here} is free.",
    "{what} runs only on a Mac and on Windows and Linux PCs.",
    "{what} needs a graphics card with at least {card} GB of its own memory and a PC with at least {wanted} GB of memory; {reason}.",
    "this PC has {here} of memory",
    "{card} has none of its own and shares the PC's memory, and this PC has {here} of memory",
    "{card} has none of its own and shares the PC's memory",
    "{card} has {card_here} GB, and this PC has {here} of memory",
    "{card} has {here} GB",
    "RePixel cannot read how much memory {card} has of its own (VRAM), and {what} needs at least {wanted} GB of it. If the card has that much, the model can be installed and run anyway, at your own risk.",
    // A file or a step, then what went wrong with it.
    "{what}: {reason}",
];

/// `text`, a message of the engine, in the interface language.
pub(crate) fn translated(tr: &Tr, text: &str) -> String {
    let known = tr.t(text);
    if known != text {
        return known;
    }
    for message in MESSAGES {
        let Some(values) = values(message, text) else { continue };
        let values: Vec<(&str, String)> =
            values.into_iter().map(|(name, value)| (name, if matches!(name, "reason" | "what") { translated(tr, value) } else { value.to_owned() })).collect();
        let values: Vec<(&str, &str)> = values.iter().map(|(name, value)| (*name, value.as_str())).collect();
        return tr.fill(message, &values);
    }
    known
}

/// The value of each `{name}` in `message` when `text` is that message.
fn values<'m, 't>(message: &'m str, text: &'t str) -> Option<Vec<(&'m str, &'t str)>> {
    let mut found = Vec::new();
    let (start, mut message) = message.split_once('{')?;
    let mut text = text.strip_prefix(start)?;
    loop {
        let (name, after) = message.split_once('}')?;
        let Some((between, next)) = after.split_once('{') else {
            // The last value reaches to what follows it at the end of the text.
            let value = text.strip_suffix(after).filter(|value| !value.is_empty())?;
            found.push((name, value));
            return Some(found);
        };
        let (value, rest) = text.split_once(between).filter(|(value, _)| !value.is_empty())?;
        found.push((name, value));
        (message, text) = (next, rest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use repixel_core::{Dimensions, ImageId};
    use repixel_engine::EngineError;

    /// The engine's own sentences, as it makes them now: one reworded there would show in English here.
    #[test]
    fn the_engines_refusals_are_known() {
        let reason = || "this build has no upscaler installed".to_owned();
        let too_wide = Dimensions::new(u32::MAX, 1).unwrap_err();
        for error in [
            EngineError::UnknownImage(ImageId::new(3)),
            EngineError::NoSelection,
            EngineError::Unavailable { command: "file.open", reason: "this build has no image decoder installed" },
            EngineError::Invalid(too_wide),
            EngineError::Open { file: "a.png".into(), reason: reason() },
            EngineError::NoResult(ImageId::new(3)),
            EngineError::Released(ImageId::new(3)),
            EngineError::Busy(ImageId::new(3)),
            EngineError::UnknownPreset("Prints".into()),
            EngineError::PresetExists("Prints".into()),
            EngineError::PresetName,
            EngineError::PresetRefused { name: "Prints".into(), reason: reason() },
            EngineError::PresetFile(reason()),
        ] {
            let said = error.to_string();
            // Before the last, which fits anything with a colon in it.
            let known = MESSAGES.iter().rev().skip(1).any(|message| values(message, &said).is_some());
            assert!(known || matches!(error, EngineError::NoSelection | EngineError::PresetName | EngineError::Invalid(_)), "{said}");
        }
    }

    #[test]
    fn a_messages_values_are_found_and_a_reason_inside_it_too() {
        assert_eq!(values("{file} could not be opened: {reason}", "a: b.png could not be opened: gone"), Some(vec![("file", "a: b.png"), ("reason", "gone")]));
        assert_eq!(values("its file holds something else ({found})", "its file holds something else (a list)"), Some(vec![("found", "a list")]));
        assert_eq!(values("{file} could not be opened: {reason}", "no image is selected"), None);
        let zh = Tr::new("zh-hans");
        let shown = translated(&zh, "a.png could not be opened: not a recognised image file");
        assert!(shown.contains("a.png") && !shown.contains("opened") && !shown.contains("recognised"), "{shown}");
        // A reason nobody knows stays as it is, inside a sentence that is known.
        assert!(translated(&zh, "a.png could not be opened: entity not found").contains("entity not found"));
    }

    #[test]
    fn english_says_what_the_engine_said() {
        for said in ["a.png: no model is chosen for 'upscale-image'", "Restore faces is on, but the face model cannot run: x: y", "disk full"] {
            assert_eq!(translated(&Tr::english(), said), said);
        }
    }
}
