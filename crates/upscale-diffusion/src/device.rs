//! The graphics card this crate's work on Burn runs on: the one Burn picks (Automatic), or one chosen, as
//! repixel-upscale-burn does. A loaded model keeps the card it was loaded on.

use burn::prelude::{Device, DeviceKind};
use std::sync::{PoisonError, RwLock};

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
