//! The graphics card the large models run on and, on a PC, how much memory of its own it has.
//!
//! - On Windows, the figure its display driver records in the registry (`HardwareInformation.qwMemorySize`, 64-bit; the
//!   older 32-bit figure stops at 4 GB), in the driver entry whose hardware id names the card's PCI vendor and device,
//!   whoever makes the card.
//! - On Linux, the figure for the card's place on the PCI bus, so two cards of the same make are told apart: what AMD's
//!   driver publishes in sysfs (`mem_info_vram_total`), or what `nvidia-smi`, which comes with NVIDIA's driver, answers.
//!   Other drivers say nothing. Graphics built into a processor work in the computer's memory, with little or none set
//!   aside for them.

use repixel_upscale_diffusion::{GraphicsCard, graphics_card, graphics_card_is_integrated};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

/// The graphics card Burn's work runs on here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// The card as it names itself ("NVIDIA GeForce RTX 3070").
    pub name: String,
    /// Its own memory in bytes; `None` where it cannot be read, or where it has none to speak of ([`Card::shares_memory`]).
    pub memory: Option<u64>,
    /// Whether it is built into the processor and works in the computer's memory, with less than the large models need set
    /// aside for it. Told on Linux only; on Windows its driver's figure is what counts.
    pub shares_memory: bool,
}

/// What [`this_card`] read, until another card is chosen: the outer `None` when nothing was read yet.
static CARD: Mutex<Option<Option<Card>>> = Mutex::new(None);

/// Reads the card anew the next time it is asked for: another one was chosen.
pub(crate) fn forget() {
    *CARD.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// The graphics card the models run on, read once: `None` where none answers. Opens the card the first time.
pub(crate) fn this_card() -> Option<Card> {
    let read = || {
        // Said before the card is opened: a driver that crashes there ends the app without another word.
        log::info!("opening the graphics card for the models");
        let Some(card) = graphics_card() else {
            log::info!("no graphics card answered");
            return None;
        };
        let (memory, shares_memory) = own_memory(driver_memory(&card), || cfg!(target_os = "linux") && graphics_card_is_integrated());
        let memory_text = memory.map_or_else(|| "not read".to_owned(), |m| format!("{} MB", m >> 20));
        log::info!("the models' graphics card is {}; its own memory: {memory_text}; shares the computer's: {shares_memory}", card.name);
        Some(Card { name: card.name, memory, shares_memory })
    };
    CARD.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(read).clone()
}

/// What counts as a card's own memory, of the figure `read`, and whether the card shares the computer's instead: graphics
/// built into a processor (`integrated`) do, unless the figure shows that enough for the large models is set aside for them.
fn own_memory(read: Option<u64>, integrated: impl FnOnce() -> bool) -> (Option<u64>, bool) {
    let enough = read.is_some_and(|m| m >= crate::room::CARD_MEMORY_SEEN);
    if !enough && integrated() { (None, true) } else { (read, false) }
}

/// The file, beside the fine-detail model's files, that names the graphics card a person chose to run Fine detail on
/// at their own risk although its memory could not be read: the card's name, on one line.
const ACCEPTED_CARD_FILE: &str = "fine-detail-unread-card-accepted.txt";

/// The card a person accepted at their own risk, in the models folder `models`; `None` when none was.
pub(crate) fn accepted_card(models: &Path) -> Option<String> {
    let text = std::fs::read_to_string(models.join(crate::WEIGHTS_FOLDER).join(ACCEPTED_CARD_FILE)).ok()?;
    Some(text.trim().to_owned()).filter(|name| !name.is_empty())
}

/// Records `card` as accepted at the person's own risk in the models folder `models`, or (`None`) forgets it.
pub(crate) fn set_accepted_card(models: &Path, card: Option<&str>) -> std::io::Result<()> {
    let folder = models.join(crate::WEIGHTS_FOLDER);
    let file = folder.join(ACCEPTED_CARD_FILE);
    match card {
        Some(name) => {
            std::fs::create_dir_all(&folder)?;
            std::fs::write(file, format!("{name}\n"))
        }
        None => match std::fs::remove_file(file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        },
    }
}

/// The display drivers' entries in the registry: one subkey per adapter the computer has had.
#[cfg(windows)]
const DISPLAY_CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";

/// The memory the display driver records for the card with `card`'s PCI ids.
#[cfg(windows)]
fn driver_memory(card: &GraphicsCard) -> Option<u64> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, REG_BINARY, REG_QWORD};
    let (vendor, device) = card.pci?;
    let class = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(DISPLAY_CLASS).ok()?;
    let entries: Vec<(String, Option<u64>)> = class
        .enum_keys()
        .filter_map(Result::ok)
        .filter_map(|name| {
            // Some subkeys ("Properties") cannot be opened; they are no adapter.
            let key = class.open_subkey(name).ok()?;
            let id: String = key.get_value("MatchingDeviceId").ok()?;
            let size = key
                .get_raw_value("HardwareInformation.qwMemorySize")
                .ok()
                .filter(|v| v.vtype == REG_QWORD || v.vtype == REG_BINARY)
                .and_then(|v| <[u8; 8]>::try_from(v.bytes.as_slice()).ok())
                .map(u64::from_le_bytes);
            Some((id, size))
        })
        .collect();
    memory_of(entries, vendor, device)
}

/// The memory the driver of the card at `card`'s place on the PCI bus gives for it.
#[cfg(target_os = "linux")]
fn driver_memory(card: &GraphicsCard) -> Option<u64> {
    let address = card.address.as_deref()?;
    let nvidia = || card.pci.is_some_and(|(vendor, _)| vendor == NVIDIA).then(|| nvidia_smi(address)).flatten();
    sysfs_memory(Path::new("/sys/bus/pci/devices"), address).or_else(nvidia)
}

/// Elsewhere nothing is read: a Mac's memory is its card's.
#[cfg(not(any(windows, target_os = "linux")))]
fn driver_memory(_card: &GraphicsCard) -> Option<u64> {
    None
}

/// The memory AMD's driver publishes for the card at `address`, in bytes, among the PCI `devices`.
#[cfg(any(target_os = "linux", test))]
fn sysfs_memory(devices: &Path, address: &str) -> Option<u64> {
    let text = std::fs::read_to_string(devices.join(address).join("mem_info_vram_total")).ok()?;
    text.trim().parse().ok().filter(|bytes| *bytes > 0)
}

/// NVIDIA's PCI vendor id.
#[cfg(target_os = "linux")]
const NVIDIA: u32 = 0x10de;

/// The memory of the NVIDIA card at `address`, whose driver publishes none in sysfs; `None` where `nvidia-smi` is not
/// installed or gives no figure.
#[cfg(target_os = "linux")]
fn nvidia_smi(address: &str) -> Option<u64> {
    let asked = std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits", "-i", address])
        .stdin(std::process::Stdio::null())
        .output()
        .inspect_err(|e| log::info!("nvidia-smi could not be run: {}", e.kind()))
        .ok()?;
    let answer = String::from_utf8_lossy(&asked.stdout);
    let memory = nvidia_smi_memory(&answer).filter(|_| asked.status.success());
    if memory.is_none() {
        log::info!("nvidia-smi gave no memory for the card at {address} ({}): {}", asked.status, answer.trim());
    }
    memory
}

/// One card's memory, in bytes, in what `nvidia-smi` answers: whole mebibytes on a line of its own.
#[cfg(any(target_os = "linux", test))]
fn nvidia_smi_memory(answer: &str) -> Option<u64> {
    let mebibytes: u64 = answer.trim().parse().ok()?;
    mebibytes.checked_mul(1 << 20).filter(|bytes| *bytes > 0)
}

/// The memory of the card with these PCI ids among driver entries (hardware id, recorded memory): the smallest any
/// entry for it records, since an entry left by an earlier card of the same make can stay. `None` when none does.
#[cfg(any(windows, test))]
fn memory_of(entries: impl IntoIterator<Item = (String, Option<u64>)>, vendor: u32, device: u32) -> Option<u64> {
    entries.into_iter().filter(|(id, _)| pci_ids(id) == Some((vendor, device))).filter_map(|(_, size)| size).filter(|s| *s > 0).min()
}

/// The PCI vendor and device ids in a driver's hardware id (`PCI\VEN_10DE&DEV_2484`, maybe with more parts).
#[cfg(any(windows, test))]
fn pci_ids(hardware_id: &str) -> Option<(u32, u32)> {
    let id = hardware_id.to_ascii_lowercase();
    let (mut vendor, mut device) = (None, None);
    for part in id.strip_prefix(r"pci\")?.split('&') {
        if let Some(v) = part.strip_prefix("ven_") {
            vendor = u32::from_str_radix(v, 16).ok();
        } else if let Some(d) = part.strip_prefix("dev_") {
            device = u32::from_str_radix(d, 16).ok();
        }
    }
    Some((vendor?, device?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cards_own_entry_gives_its_memory_whoever_makes_it() {
        let gb = |n: u64| Some(n << 30);
        let entries = || {
            vec![
                (r"pci\ven_10de&dev_2484".to_owned(), gb(8)),
                (r"PCI\VEN_1002&DEV_73BF&REV_C1".to_owned(), gb(16)),
                (r"root\parsecvirtualdisplay".to_owned(), None),
                (r"pci\cc_0300".to_owned(), gb(1)),
            ]
        };
        assert_eq!(memory_of(entries(), 0x10de, 0x2484), gb(8));
        assert_eq!(memory_of(entries(), 0x1002, 0x73bf), gb(16), "another maker, upper case, more parts");
        assert_eq!(memory_of(entries(), 0x8086, 0x56a0), None, "a card with no entry is not given another's memory");
        let mut stale = entries();
        stale.push((r"pci\ven_10de&dev_2484".to_owned(), gb(6)));
        stale.push((r"pci\ven_10de&dev_2484".to_owned(), None));
        assert_eq!(memory_of(stale, 0x10de, 0x2484), gb(6), "of two entries for one make, the smaller");
        assert_eq!(memory_of(vec![(r"pci\ven_10de&dev_24840".to_owned(), gb(8))], 0x10de, 0x2484), None, "ids are compared whole");
    }

    #[test]
    fn a_linux_cards_memory_is_that_of_its_own_place_on_the_bus() {
        // Without the colons of a real address, which no folder's name can hold on Windows.
        let devices = tempfile::tempdir().unwrap();
        for (address, figure) in [("03.0", "17163091968\n"), ("0a.0", "8573157376\n"), ("0b.0", "0\n")] {
            std::fs::create_dir(devices.path().join(address)).unwrap();
            std::fs::write(devices.path().join(address).join("mem_info_vram_total"), figure).unwrap();
        }
        let at = |address: &str| sysfs_memory(devices.path(), address);
        assert_eq!(at("03.0"), Some(17_163_091_968));
        assert_eq!(at("0a.0"), Some(8_573_157_376), "another card, maybe of the same make");
        assert_eq!((at("0b.0"), at("0c.0")), (None, None), "a zero, and a card whose driver publishes nothing");
        assert_eq!(nvidia_smi_memory("24576\n"), Some(24 << 30));
        for not_one_cards in ["", "[N/A]\n", "0\n", "24576\n12288\n", "No devices were found\n"] {
            assert_eq!(nvidia_smi_memory(not_one_cards), None, "{not_one_cards:?}");
        }
    }

    #[test]
    fn graphics_built_into_a_processor_have_memory_of_their_own_only_where_enough_is_set_aside() {
        let gb = |n: u64| Some(n << 30);
        for too_little in [None, gb(1)] {
            assert_eq!(own_memory(too_little, || true), (None, true), "{too_little:?}");
            assert_eq!(own_memory(too_little, || false), (too_little, false), "a card is judged by its figure: {too_little:?}");
        }
        assert_eq!(own_memory(gb(8), || true), (gb(8), false));
    }

    #[test]
    fn the_accepted_card_is_kept_until_it_is_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(accepted_card(dir.path()), None);
        set_accepted_card(dir.path(), Some("Some GPU")).unwrap();
        assert_eq!(accepted_card(dir.path()).as_deref(), Some("Some GPU"));
        set_accepted_card(dir.path(), None).unwrap();
        assert_eq!(accepted_card(dir.path()), None);
        assert!(set_accepted_card(dir.path(), None).is_ok(), "forgetting twice is not an error");
    }
}
