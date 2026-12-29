# 2026-12-28 — Fine detail, Remove dust and scratches, and Colorize on Linux

RePixel refused these three models on Linux before the download, because nobody had tested them there. In December, community
testers ran Fine detail on an NVIDIA RTX 3090 and an AMD Radeon RX 7900 XT with that refusal removed.

## What changed

- **Offered on Linux PCs** with the requirements of Windows: a graphics card with at least 4 GB of its own memory, and 16 GB of
  memory in the PC, or 8 GB for Fine detail's light version. They run the same way as on Windows.
- **The card's memory is read on Linux**, for the card the models run on, so the choice in Preferences is followed and two cards
  of the same model are told apart:
  - AMD: from `mem_info_vram_total`, which AMD's driver publishes for the card's place on the PCI bus;
  - NVIDIA: from `nvidia-smi`, which comes with NVIDIA's driver;
  - others: not read. The person can then confirm that the card has at least 4 GB and accept the risk, as on Windows.
- **Graphics built into the processor** are refused with a reason of their own: they share the PC's memory. They are offered the
  models only where the PC sets aside 4 GB or more for them. This is told on Linux only. `models.terms` reports it as
  `card_shares_memory`.
- **A card out of memory is named** (on every system). When the card refuses memory and the model then fails, the message is "The
  graphics card may be out of memory; close other programs that use it and try again." instead of a long technical error that
  never mentioned memory. This covers Fine detail, Remove dust and scratches and Colorize, which report through the same place.
  - The GPU layer loses the reason: it reports the same error after any failure on its own thread. RePixel therefore notes the
    refusal as it happens. A refusal after which the tile still succeeds is forgotten, and other failures keep their text.
  - If the card was lost for it, the message asks to close RePixel and the other programs, then open RePixel again.
  - The technical error is in RePixel's log, and on standard error in the command line.
  - The model is loaded again for the next try, since its weights may be what the card refused.
- **Texts:** the window, the command line and the documentation say Windows or Linux PC. On Linux the time estimates name the
  card they were measured on, an RTX 3090.

Offering Linux PCs the same as Windows PCs, and reading the memory this way, follow
[pull request 10](https://github.com/juansebsol/re-pixel/pull/10) by teepean, who first ran and measured Fine detail on Linux.

## Checked, on a Mac

- Built the way Linux runs them (WGSL shaders instead of Metal's, the transformer and the VAE taking turns on the card):
  - Fine detail: a 300 × 300 crop of the sample at 4×, four tiles. It is 51 dB from the Mac's usual result, with no seams and none
    of the streaks along the bottom edge that an earlier version showed.
  - Colorize on the whole sample.
  - Remove dust and scratches on a crop of it with five specks and a scratch drawn on: all were removed.
- A card out of memory, by making the graphics library refuse memory beyond 900 MB:
  - all three models failed with the new message, and with the technical error on standard error;
  - with the memory given back, Fine detail and Remove dust and scratches then finished in the same process;
  - a different failure, which ends in the same technical error, kept its own text;
  - a card lost at the refusal gave the message that asks for a restart.
- The code that only Linux compiles was type-checked by building it on the Mac for the check.

## Limits

- The estimate on Linux (40 s to prepare, 57 s a tile) is from 2026-12-12, before the work was cut into shorter pieces. Newer
  figures should replace it.
- A single buffer larger than the card can ever give keeps its technical error: closing other programs would not help.
- The other models keep their own messages when the card fails, whatever the reason.

## Not verified

- **Nothing in this change has run on a Linux PC**, with an NVIDIA, AMD or Intel card.
- Remove dust and scratches, Colorize and Fine detail's light version have never run on Linux.
- The message with a card that other programs really filled.
- A card with 4 to 8 GB, a PC with two cards, and graphics built into a processor.
