# 2026-12-30 — Remove dust and scratches and Colorize faster on Linux

Both use the same model, and on Linux it was slow for one main reason: Burn's fast kernels cannot read its 4-bit weights through WGSL,
and what Burn falls back to is many times slower. Windows, the Mac, Fine detail and all other models are unchanged.

## The change

- **The weights are unpacked on the card,** a block at a time, and multiplied in f16. They still wait and travel in 4 bits.
- **The VAE's convolutions run as matrix products,** as Fine detail's do on Linux
  ([note](2026-12-30-fine-detail-faster-on-linux.md)), which started from teepean's
  [pull request 11](https://github.com/juansebsol/re-pixel/pull/11).
- **The waiting weights go to the card** without being copied first.

How it works is in [the design page](../design/dust-and-scratches.md#faster-on-linux). `REPIXEL_DUST_KERNELS=burn` brings the old kernels
back.

No `unsafe`, no patched Burn or cubecl, and no new dependency.

## Measured

A Tesla T4 (a server card of 2018, 15 GB) rented at Google Colab, Ubuntu 24.04, nothing else on the card. One tile of 768 × 768
pixels, which is also what a picture in color takes. The 491 s were measured in color:

| | Before | Now |
|---|---|---|
| A tile | 491 s | 43 s |
| The first tile after starting | 551–570 s | 88 s |
| Loading | 12 s | 24 s |
| Card memory at peak | 3.3 GB | 2.4 GB |

The parts of a tile, before and now: encoding 28 and 1.5 s, the two steps 415 and 39 s, decoding 48 and 2.5 s. Of the 39 s, attention
takes 12 and sending and unpacking the weights 2.

Whole pictures with `repixel-cli`, loading included, against [2026-12-29](2026-12-29-linux-models-on-nvidia.md):

| Picture | Before | Now |
|---|---|---|
| Remove dust and scratches, 700 × 700, 1 tile | 564 s | 110 s |
| Remove dust and scratches, 1000 × 700, 2 tiles, only 4 GB of the card free | 978 s | 154 s |
| Colorize, 1067 × 1600 | 517 s | 111 s |

**The first tile after installing takes 211 s,** because NVIDIA's driver compiles the shaders once and then keeps them on disk.

**With 3.3 GB of the card free,** two tiles took as long as with the whole card free, and the card refused nothing. With 0.7 GB free,
RePixel stopped after 14 s with the message that the card may be out of memory.

## The picture

The publisher's reference tile: 54.2 dB on the T4, and 55.8 dB on a Mac with these kernels switched on (54.2 dB with the kernels
before; the bar is 45). Before and after of the same tile differ by 54 dB in dust removal, at most 7 of 255 levels, and by 52 dB in
color, at most 12. By eye they are the same.

A new test compares whole tiles of a toy model with both kinds of kernels. At first it did not notice weights made 3% too large on
purpose, because the toy's blocks hardly changed its picture. Their gates are larger now, and the test fails with that mistake.

## Tried and left out

- **8-bit weights in f16:** 10% slower than unpacked ones, and twice as much to send.
- **1024 tokens at once** instead of 512: 2 s a tile slower.

## Not checked

- **AMD and Intel cards, and any home card.**
- **Windows.** It keeps the old kernels until this has been tried there.
- **A real card with 4 GB,** only a card with that much left free.
- **RePixel's window on Linux.** The measurements used the same code without it.
