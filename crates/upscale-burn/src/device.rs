//! The graphics card the models run on: the one Burn picks (Automatic), or one chosen from [`graphics_cards`].
//!
//! The choice is the process's, since the shared engine loads models through runners that carry no settings. A loaded
//! model keeps the card it was loaded on, so a change reaches a model when it is loaded next.

use burn::prelude::{Device, DeviceKind};
use cubecl_environment::future::block_on;
use cubecl_wgpu::AutoGraphicsApi;
use cubecl_wgpu::wgpu::{AdapterInfo, Backend, DeviceType, Instance, InstanceDescriptor};
use std::sync::{Mutex, PoisonError, RwLock};

/// The card chosen; `None` for the one Burn picks.
static CHOSEN: RwLock<Option<DeviceKind>> = RwLock::new(None);

/// The device the next model loads on.
pub(crate) fn device() -> Device {
    let chosen = CHOSEN.read().unwrap_or_else(PoisonError::into_inner).clone();
    chosen.map_or_else(Device::default, Device::wgpu)
}

/// Makes `card` the one models load on from now on, or (`None`) the one Burn picks.
pub(crate) fn choose(card: Option<DeviceKind>) {
    *CHOSEN.write().unwrap_or_else(PoisonError::into_inner) = card;
}

/// A graphics card of this computer, as its driver describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedCard {
    /// The card as it names itself ("NVIDIA GeForce RTX 3070").
    pub name: String,
    /// What Burn opens it by. The number in it is the card's place in the list now, which changes when a card is added
    /// or removed.
    pub kind: DeviceKind,
    /// Its PCI vendor and device ids; 0 where the system reports none (a Mac).
    pub pci: (u32, u32),
    /// Where it sits on the PCI bus ("0000:01:00.0"), which tells two cards of the same make apart; empty where the
    /// system does not say.
    pub bus: String,
}

/// This computer's graphics cards, without opening any of them; software cards, which run on the processor, are left
/// out. Empty where there is none.
///
/// Burn's GPU layer makes and drops graphics instances of its own when it opens a card, and some Vulkan loaders crash
/// when two threads do that at once: call this while no model is being loaded.
pub fn graphics_cards() -> Vec<ListedCard> {
    crate::runner::guarded(|| listed(adapters())).unwrap_or_default()
}

/// The adapters Burn numbers the cards from: those of the first graphics API with a hardware one, as its GPU layer
/// settles on an API.
fn adapters() -> Vec<AdapterInfo> {
    // Kept for the program's life, so each is made once and never dropped.
    static INSTANCES: Mutex<Vec<(Backend, Instance)>> = Mutex::new(Vec::new());
    let mut instances = INSTANCES.lock().unwrap_or_else(PoisonError::into_inner);
    for api in AutoGraphicsApi::chain() {
        if !Instance::enabled_backend_features().contains(api.into()) {
            continue;
        }
        let kept = instances.iter().find(|(a, _)| *a == api).map(|(_, instance)| instance.clone());
        let instance = kept.unwrap_or_else(|| {
            let made = Instance::new(InstanceDescriptor { backends: api.into(), ..InstanceDescriptor::new_without_display_handle() });
            instances.push((api, made.clone()));
            made
        });
        let found: Vec<AdapterInfo> = block_on(instance.enumerate_adapters(api.into())).iter().map(|a| a.get_info()).collect();
        if found.iter().any(|a| a.device_type != DeviceType::Cpu) {
            return found;
        }
    }
    Vec::new()
}

/// The cards among `adapters`, numbered as Burn numbers them: each kind from 0, in the order the system lists them. A
/// card listed twice (by two drivers) is offered once, and still counts for the numbers after it.
fn listed(adapters: Vec<AdapterInfo>) -> Vec<ListedCard> {
    let (mut discrete, mut integrated, mut virtuals) = (0, 0, 0);
    let next = |count: &mut usize| std::mem::replace(count, *count + 1);
    let mut cards: Vec<ListedCard> = Vec::new();
    for adapter in adapters {
        let kind = match adapter.device_type {
            DeviceType::DiscreteGpu => DeviceKind::DiscreteGpu(next(&mut discrete)),
            DeviceType::IntegratedGpu => DeviceKind::IntegratedGpu(next(&mut integrated)),
            DeviceType::VirtualGpu => DeviceKind::VirtualGpu(next(&mut virtuals)),
            // A software card, or one of a kind Burn cannot be asked for.
            DeviceType::Cpu | DeviceType::Other => continue,
        };
        let bus = adapter.device_pci_bus_id;
        if bus.is_empty() || cards.iter().all(|c| c.bus != bus) {
            cards.push(ListedCard { name: adapter.name, kind, pci: (adapter.vendor, adapter.device), bus });
        }
    }
    cards
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_are_numbered_as_burn_opens_them() {
        let adapter = |name: &str, device_type, bus: &str| AdapterInfo {
            name: name.to_owned(),
            device_pci_bus_id: bus.to_owned(),
            ..AdapterInfo::new(device_type, Backend::Vulkan)
        };
        let cards = listed(vec![
            adapter("Software", DeviceType::Cpu, ""),
            adapter("Built in", DeviceType::IntegratedGpu, "0000:00:02.0"),
            adapter("First", DeviceType::DiscreteGpu, "0000:01:00.0"),
            adapter("First, by another driver", DeviceType::DiscreteGpu, "0000:01:00.0"),
            adapter("Second", DeviceType::DiscreteGpu, "0000:02:00.0"),
        ]);
        let found: Vec<(&str, DeviceKind)> = cards.iter().map(|c| (c.name.as_str(), c.kind.clone())).collect();
        // The second driver's entry is number 1 to Burn, so the next card is number 2.
        assert_eq!(found, [("Built in", DeviceKind::IntegratedGpu(0)), ("First", DeviceKind::DiscreteGpu(0)), ("Second", DeviceKind::DiscreteGpu(2))]);
    }
}
