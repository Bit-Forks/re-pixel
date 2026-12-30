//! A graphics card with no memory left, told apart from the card's other failures.
//!
//! Burn's GPU layer loses the reason. When the card refuses memory, wgpu's error is a panic on a thread of cubecl's own,
//! and the tile then learns only that its values were never written, as after any failure there. So the panic's words
//! are read as it passes ([`watch`]), and a tile that fails after one is said to have failed for that. A refusal alone
//! fails nothing: cubecl may make the layer another way, and the tile comes out whole.

use craft_ai_core::{AiError, ErrorKind};
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};

/// Said when a model stopped and the card had refused it memory.
pub const CARD_FULL: &str = "The graphics card may be out of memory; close other programs that use it and try again.";
/// Said when the card was lost for that, so that trying again needs a restart.
pub const CARD_FULL_AND_LOST: &str =
    "The graphics card may be out of memory and stopped answering; close RePixel and other programs that use the card, then open RePixel again.";

/// Whether the card has refused memory since a model began to load or a piece of work on the card last succeeded.
static REFUSED: AtomicBool = AtomicBool::new(false);

/// Starts watching for refusals, forgetting earlier ones: called as a model begins to load. The panic hook that was there
/// still gets every panic.
pub(crate) fn watch() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            if panic.payload_as_str().is_some_and(names_it) {
                REFUSED.store(true, Ordering::Relaxed);
            }
            before(panic);
        }));
    });
    worked();
}

/// Work on the card succeeded, so an earlier refusal explains no later failure.
pub(crate) fn worked() {
    REFUSED.store(false, Ordering::Relaxed);
}

/// Whether the card has refused memory since [`watch`] or [`worked`].
pub(crate) fn refused() -> bool {
    REFUSED.load(Ordering::Relaxed)
}

/// The error for work that failed while `doing` something, when the card's memory explains it: it refused some, or the
/// GPU layer's own reason, `why`, says so. The technical side goes to the log. An internal error, for which the shared
/// engine drops the model: its weights may be what the card refused, and the next try loads them again.
pub(crate) fn failure(lost: bool, doing: &str, why: Option<&str>) -> Option<AiError> {
    if !refused() && !why.is_some_and(names_it) {
        return None;
    }
    log::error!("the graphics card refused memory while {doing}: {}", why.unwrap_or("the panic before this says where"));
    Some(AiError::new(ErrorKind::Internal, if lost { CARD_FULL_AND_LOST } else { CARD_FULL }))
}

/// Whether an error of the GPU layer names the card's memory running out, in the words of wgpu ("Out of Memory", "Not
/// enough memory left"), cubecl ("out of device memory", "out-of-memory") or Metal ("Insufficient Memory"). A buffer too
/// large for the card at any time ("can't allocate buffer of size") is not that: closing programs does not help it.
fn names_it(error: &str) -> bool {
    let error = error.to_lowercase();
    ["out of memory", "not enough memory", "out of device memory", "out-of-memory", "insufficient memory"].iter().any(|words| error.contains(words))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a tile reads after the card refused it memory, and after any other failure on the card's thread: the same.
    const NEVER_WRITTEN: &str = "reading the latent back: An error happened during execution\nCaused by:\n  Several failures at once\nCaused by:\n  \
        The bytes were never written (failure #493349, still claiming 3 buffer(s))\n  skipped `CopyKernel`: it needed memory ManagedMemoryId \
        { value: 16753 }, which carried the failure\nCaused by:\n  An IO error happened\nCaused by:\n  couldn't find resource for that handle: \
        Memory location was never initialized";

    fn said(why: Option<&str>) -> Option<String> {
        failure(false, "decoding the tile", why).map(|e| e.message)
    }

    /// One test, since the refusal is remembered for the whole process.
    #[test]
    fn only_a_failure_after_a_refusal_is_put_down_to_memory() {
        let on_the_cards_thread = |error: &'static str| assert!(std::thread::spawn(move || panic!("{error}")).join().is_err());
        watch();
        on_the_cards_thread("wgpu error: Validation Error\n\nCaused by:\n  In Device::create_bind_group");
        on_the_cards_thread("can't allocate buffer of size: 1099511627776");
        for why in [None, Some(NEVER_WRITTEN), Some("the velocity came back the wrong size"), Some("The device is poisoned\nCaused by:\n  Destroyed: ")] {
            assert_eq!(said(why), None, "{why:?}");
        }
        on_the_cards_thread("wgpu error: Out of Memory");
        for why in [None, Some(NEVER_WRITTEN)] {
            assert_eq!(said(why).as_deref(), Some(CARD_FULL), "{why:?}");
        }
        worked();
        assert_eq!(said(Some(NEVER_WRITTEN)), None, "a tile came out since");
        // Reasons that name it themselves; the first is a card wgpu gave up on.
        for why in [
            "The device is poisoned\nCaused by:\n  Unknown: Out of memory",
            "An IO error happened\nCaused by:\n  out of device memory allocating 268435456 bytes",
            "Command buffer error: Insufficient Memory (00000008:kIOGPUCommandBufferCallbackErrorOutOfMemory)",
        ] {
            assert_eq!(said(Some(why)).as_deref(), Some(CARD_FULL), "{why}");
        }
    }
}
