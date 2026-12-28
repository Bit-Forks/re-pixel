//! Which graphics card the models run on: the one the GPU layer picks (Automatic, the default), or one a person chose
//! (in Preferences or with `repixel-cli models card`).
//!
//! What is remembered is the card itself, by its PCI ids, its place on the PCI bus and its name: the number the GPU
//! layer opens it by changes when a card is added or removed. A chosen card that is not in the computer is kept, and the
//! models run on Automatic until RePixel starts with it there again.

use crate::{Inference, InferenceError, WEIGHTS_FOLDER, card};
use repixel_upscale_burn::{DeviceKind, ListedCard};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{MutexGuard, PoisonError};

/// The file, in RePixel's folder of the default models folder, that names the chosen card. None is there for Automatic.
/// It is this computer's own, so it does not follow a models folder chosen on another drive.
const CHOICE_FILE: &str = "graphics-card.json";

/// This computer's graphics cards, and which one the models run on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphicsCards {
    /// The cards' names; two with the same name are told apart by a number.
    pub cards: Vec<String>,
    /// The card a person chose; `None` for Automatic.
    pub chosen: Option<String>,
    /// Whether the chosen card is not in this computer now, so the models run on Automatic.
    pub missing: bool,
}

/// A chosen card, as it is remembered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Remembered {
    name: String,
    /// Its PCI vendor and device ids; 0 where the system reports none.
    vendor: u32,
    device: u32,
    /// Its place on the PCI bus; empty where the system does not say.
    bus: String,
    /// How many cards of its make were listed before it, to tell two of them apart where the system names no place.
    before: usize,
}

impl Remembered {
    /// The card at `at` in `cards`.
    fn of(cards: &[ListedCard], at: usize) -> Option<Self> {
        let card = cards.get(at)?;
        let mut new = Remembered { name: card.name.clone(), vendor: card.pci.0, device: card.pci.1, bus: card.bus.clone(), before: 0 };
        new.before = cards.iter().take(at).filter(|c| new.is_like(c)).count();
        Some(new)
    }

    /// Whether `card` is of this card's make: by PCI ids, which a driver update does not change, or by name where there
    /// are none.
    fn is_like(&self, card: &ListedCard) -> bool {
        if (self.vendor, self.device) == (0, 0) || card.pci == (0, 0) { self.name == card.name } else { (self.vendor, self.device) == card.pci }
    }

    /// Where this card is among `cards`: at its own place on the bus; or else (no place known, or moved to another slot)
    /// in the same order among those of its make, or the first of them. `None` when none is there.
    fn among(&self, cards: &[ListedCard]) -> Option<usize> {
        let alike: Vec<usize> = cards.iter().enumerate().filter(|(_, c)| self.is_like(c)).map(|(at, _)| at).collect();
        let at_its_place = alike.iter().find(|&&at| !self.bus.is_empty() && cards[at].bus == self.bus);
        at_its_place.or_else(|| alike.get(self.before)).or_else(|| alike.first()).copied()
    }
}

/// The card chosen, and whether the models run on it.
#[derive(Debug, Default)]
pub(crate) struct Choice {
    card: Option<Remembered>,
    /// False when the chosen card was not found.
    in_use: bool,
}

/// The choice remembered in `file`; `None` for Automatic, and for a file that cannot be read.
fn remembered(file: &Path) -> Option<Remembered> {
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(&text).inspect_err(|e| log::warn!("the chosen graphics card could not be read, so Automatic is used: {e}")).ok()
}

/// Keeps `card` in `file` for the next start, or (`None`) forgets it.
fn remember(file: &Path, card: Option<&Remembered>) -> std::io::Result<()> {
    match card {
        Some(card) => {
            if let Some(folder) = file.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(file, serde_json::to_string_pretty(card)?)
        }
        None => match std::fs::remove_file(file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        },
    }
}

/// The names `cards` are shown and chosen by: a card's own, with a number after the second of the same name on.
fn labels(cards: &[ListedCard]) -> Vec<String> {
    let nth = |i: usize| cards.iter().take(i + 1).filter(|c| c.name == cards[i].name).count();
    cards.iter().enumerate().map(|(i, c)| if nth(i) > 1 { format!("{} ({})", c.name, nth(i)) } else { c.name.clone() }).collect()
}

/// The card `asked` names among `labels`: by its whole name, or by a part of it that only one has ("3070").
fn named(asked: &str, labels: &[String]) -> Option<usize> {
    let asked = asked.trim().to_lowercase();
    let whole = labels.iter().position(|l| l.to_lowercase() == asked);
    whole.or_else(|| {
        let mut with = labels.iter().enumerate().filter(|(_, l)| !asked.is_empty() && l.to_lowercase().contains(&asked)).map(|(i, _)| i);
        with.next().filter(|_| with.next().is_none())
    })
}

/// Makes `card` the one every graphics-card model loads on from now on, or (`None`) the one the GPU layer picks.
fn use_card(card: Option<&DeviceKind>) {
    repixel_upscale_burn::use_graphics_card(card.cloned());
    repixel_upscale_diffusion::use_graphics_card(card.cloned());
    card::forget();
}

/// This computer's graphics cards ([`repixel_upscale_burn::graphics_cards`]).
fn cards_here() -> Vec<ListedCard> {
    let cards = repixel_upscale_burn::graphics_cards();
    #[cfg(debug_assertions)]
    if let Some(pretended) = pretended(&cards) {
        return pretended;
    }
    cards
}

/// In debug builds only, to see the choice as on a computer with several cards: `REPIXEL_PRETEND_CARDS="One card,Another"` lists
/// cards of these names, each of them really the first of `cards`. Release builds have no such switch.
#[cfg(debug_assertions)]
fn pretended(cards: &[ListedCard]) -> Option<Vec<ListedCard>> {
    let names = std::env::var("REPIXEL_PRETEND_CARDS").ok()?;
    let kind = cards.first().map_or(DeviceKind::DiscreteGpu(0), |c| c.kind.clone());
    let named = |name: &str| ListedCard { name: name.trim().to_owned(), kind: kind.clone(), pci: (0, 0), bus: String::new() };
    Some(names.split(',').map(named).collect())
}

impl Inference {
    fn choice_file(&self) -> PathBuf {
        self.default_models.join(WEIGHTS_FOLDER).join(CHOICE_FILE)
    }

    fn choice(&self) -> MutexGuard<'_, Choice> {
        self.card.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Puts the remembered choice in use, before anything opens a card. With Automatic nothing is listed.
    pub(crate) fn restore_card(self) -> Self {
        if let Some(card) = remembered(&self.choice_file()) {
            let cards = cards_here();
            let found = card.among(&cards);
            match found {
                Some(at) => use_card(Some(&cards[at].kind)),
                None => log::warn!("the chosen graphics card, {}, is not in this computer now, so Automatic is used", card.name),
            }
            *self.choice() = Choice { card: Some(card), in_use: found.is_some() };
        }
        self
    }

    /// The name of the card a person chose when it was not in this computer as RePixel started, so the models run on
    /// Automatic.
    pub fn missing_card(&self) -> Option<String> {
        let choice = self.choice();
        choice.card.as_ref().filter(|_| !choice.in_use).map(|c| c.name.clone())
    }

    /// This computer's graphics cards and which one was chosen, without opening any. Only while no model is being
    /// loaded or run ([`repixel_upscale_burn::graphics_cards`] says why).
    pub fn graphics_cards(&self) -> GraphicsCards {
        let listed = cards_here();
        let cards = labels(&listed);
        let choice = self.choice();
        let Some(card) = &choice.card else { return GraphicsCards { cards, chosen: None, missing: false } };
        let here = card.among(&listed).filter(|_| choice.in_use).and_then(|at| cards.get(at).cloned());
        GraphicsCards { cards, missing: here.is_none(), chosen: here.or_else(|| Some(card.name.clone())) }
    }

    /// Runs every graphics-card model on the card called `name` (as [`Inference::graphics_cards`] lists it, or a part of
    /// it that only one card has) from now on, and at the next start. The card is tried first, so one that does not
    /// answer is refused and the choice before stays. Loaded models are let go of; the next picture loads its model on
    /// this card. Only while no model is being loaded or run.
    pub fn choose_card(&self, name: &str) -> Result<(), InferenceError> {
        let cards = cards_here();
        let names = labels(&cards);
        let asked = named(name, &names).and_then(|at| Some((cards.get(at)?, Remembered::of(&cards, at)?)));
        let Some((card, new)) = asked else {
            return Err(InferenceError::Card(if names.is_empty() {
                "RePixel finds no graphics card in this computer.".to_owned()
            } else {
                format!("\u{201c}{}\u{201d} does not name one of this computer's graphics cards: {}.", name.trim(), names.join(", "))
            }));
        };
        let mut choice = self.choice();
        if choice.in_use && choice.card.as_ref() == Some(&new) {
            return Ok(());
        }
        let before = choice.card.as_ref().filter(|_| choice.in_use).and_then(|c| c.among(&cards)).and_then(|at| cards.get(at)).map(|c| &c.kind);
        self.client.unload_all_models();
        use_card(Some(&card.kind));
        let kept = if repixel_upscale_burn::graphics_card_answers() {
            remember(&self.choice_file(), Some(&new)).map_err(|e| format!("The choice could not be saved: {}.", e.kind()))
        } else {
            Err(format!("{} did not answer, so the models stay on the card they were on.", card.name))
        };
        match kept {
            Ok(()) => {
                log::info!("the models run on {}, as chosen", card.name);
                *choice = Choice { card: Some(new), in_use: true };
                Ok(())
            }
            Err(why) => {
                use_card(before);
                Err(InferenceError::Card(why))
            }
        }
    }

    /// Runs the models on the card the GPU layer picks again (Automatic), from now on and at the next start. Loaded
    /// models are let go of. Only while no model is being loaded or run.
    pub fn choose_card_automatically(&self) -> Result<(), InferenceError> {
        let mut choice = self.choice();
        remember(&self.choice_file(), None).map_err(|e| InferenceError::Card(format!("The choice could not be saved: {}.", e.kind())))?;
        if choice.in_use {
            self.client.unload_all_models();
            use_card(None);
        }
        *choice = Choice::default();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, number: usize, device: u32, bus: &str) -> ListedCard {
        ListedCard { name: name.to_owned(), kind: DeviceKind::DiscreteGpu(number), pci: (0x10de, device), bus: bus.to_owned() }
    }

    #[test]
    fn a_remembered_card_is_found_again_wherever_it_is_listed() {
        let (small, big) = (card("Small", 0, 1, "01"), card("Big", 1, 2, "02"));
        let chosen = Remembered::of(&[small.clone(), big.clone()], 1).unwrap();
        assert_eq!(chosen.among(&[small.clone(), big.clone()]), Some(1));
        // The other card taken out: this one is number 0 now, and another card has the place this one had.
        assert_eq!(chosen.among(&[card("Big", 0, 2, "02")]), Some(0));
        assert_eq!(chosen.among(&[card("Small", 0, 1, "02"), card("Big, as a newer driver calls it", 1, 2, "01")]), Some(1), "moved to another slot");
        assert_eq!(chosen.among(&[small]), None, "taken out");
        // Two of the same make: its own place on the bus says which.
        let twins = [card("Big", 0, 2, "01"), card("Big", 1, 2, "02")];
        assert_eq!(chosen.among(&twins), Some(1));
        // And where the system names no place, their order does.
        let twins = [card("Big", 0, 2, ""), card("Big", 1, 2, "")];
        let second = Remembered::of(&twins, 1).unwrap();
        assert_eq!(second.among(&twins), Some(1));
        assert_eq!(second.among(&twins[..1]), Some(0), "one of them taken out");
    }

    #[test]
    fn two_cards_of_the_same_name_can_each_be_chosen() {
        let names = labels(&[card("GeForce 4090", 0, 1, "01"), card("Radeon", 0, 2, "02"), card("GeForce 4090", 1, 1, "03")]);
        let distinct: std::collections::HashSet<&String> = names.iter().collect();
        assert_eq!(distinct.len(), names.len(), "{names:?}");
        for (i, name) in names.iter().enumerate() {
            assert_eq!(named(name, &names), Some(i), "{name}");
        }
        assert_eq!(named("radeon", &names), Some(1), "any case");
        assert_eq!(named("rade", &names), Some(1), "a part only one has");
        assert_eq!(named("e", &names), None, "a part more than one has");
        assert_eq!(named("", &names), None);
    }

    #[test]
    fn the_chosen_card_is_kept_until_it_is_forgotten_and_a_broken_file_is_automatic() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("made for it").join(CHOICE_FILE);
        assert_eq!(remembered(&file), None);
        let chosen = Remembered::of(&[card("Big", 1, 2, "02")], 0).unwrap();
        remember(&file, Some(&chosen)).unwrap();
        assert_eq!(remembered(&file), Some(chosen));
        std::fs::write(&file, "{").unwrap();
        assert_eq!(remembered(&file), None);
        remember(&file, None).unwrap();
        assert!(!file.exists());
        assert!(remember(&file, None).is_ok(), "forgetting twice is not an error");
    }
}
