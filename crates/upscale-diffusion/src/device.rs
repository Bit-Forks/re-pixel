//! The graphics card this crate's work on Burn runs on: the one Burn picks (Automatic), or one chosen, as
//! repixel-upscale-burn does. A loaded model keeps the card it was loaded on.

use burn::prelude::{Device, DeviceKind};
use burn::tensor::DeviceType;
use std::sync::{PoisonError, RwLock};

/// The card chosen; `None` for the one Burn picks.
static CHOSEN: RwLock<Option<DeviceKind>> = RwLock::new(None);

/// The device the next model loads on.
pub(crate) fn device() -> Device {
    let chosen = CHOSEN.read().unwrap_or_else(PoisonError::into_inner).clone();
    chosen.map_or_else(Device::default, Device::wgpu)
}

/// Whether models run on graphics built into the processor, which work in the computer's memory: chosen so, or picked by
/// Burn, which takes a card of its own memory wherever there is one. Lists the cards and opens none.
pub(crate) fn is_integrated() -> bool {
    match CHOSEN.read().unwrap_or_else(PoisonError::into_inner).clone() {
        Some(card) => matches!(card, DeviceKind::IntegratedGpu(_)),
        None => {
            let cards = Device::enumerate(DeviceType::Wgpu).into_vec();
            let has = |kind| cards.contains(&Device::wgpu(kind));
            has(DeviceKind::IntegratedGpu(0)) && !has(DeviceKind::DiscreteGpu(0))
        }
    }
}

/// Makes `card` the one models load on from now on, or (`None`) the one Burn picks.
pub(crate) fn choose(card: Option<DeviceKind>) {
    *CHOSEN.write().unwrap_or_else(PoisonError::into_inner) = card;
}
