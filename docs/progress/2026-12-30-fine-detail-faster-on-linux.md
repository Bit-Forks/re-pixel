# 2026-12-30 — Fine detail faster on Linux

Fine detail was slow on Linux because Burn has only one kernel for the VAE's convolutions there, and it is slow. teepean found this
and showed the remedy in [pull request 11](https://github.com/juansebsol/re-pixel/pull/11). This is RePixel's own version, started
from that approach. Windows, the Mac and all other models are unchanged.

## The change

- **The VAE's convolutions run as matrix products** (`src/products.rs`), most of them by Winograd's method, which multiplies less
  often.
- **The transformer multiplies in f16** where the card has it.
- **The waiting weights go to the card** without being copied first.
- **Less of the card's memory at once:** a residual block is added in its input's memory, and cubecl measures the card's memory
  while loading instead of within the first tile.

How it works is in [the design page](../design/fine-detail-on-burn.md#faster-kernels-on-linux).
`REPIXEL_FINE_DETAIL_KERNELS=burn` brings the old kernels back. `PcKernels::from_env` is the one place where Windows can be switched
on.

No `unsafe`, no patched Burn or cubecl, and no new dependency.

## Measured

A Tesla T4 (a server card of 2018, 15 GB) rented at Google Colab, Ubuntu 24.04, nothing else on the card. A 512-px photo at 2×, one
tile, made three times:

| | A tile | The first tile | Loading | Card memory at peak |
|---|---|---|---|---|
| Full version, before | 168 s | 216 s | 13 s | 4.2 GB |
| Full version, pull request 11 | 36 s | 155 s | 13 s | 7.3 GB |
| Full version, now | 29 s | 63 s | 25 s | 2.8 GB |
| Light version, before | 151 s | 234 s | 7 s | 4.2 GB |
| Light version, now | 18 s | 58 s | 19 s | 2.8 GB |

On the T4 a full tile's parts, before and now: encoding 51 and 3 s, the transformer 31 and 22 s, decoding 87 and 5 s.

On a newer rented card, an NVIDIA L4 (2023), a tile took 10.5 s in the full version (87 s before, 15.5 s with pull request 11) and 7 s
in the light one (80 s before), with the same memory at the peak.

**The first tile after installing takes longer,** because NVIDIA's driver compiles the shaders once and then keeps them on disk: 148 s in
the full version on the T4, where it was 269 s.

**With 4 GB of the card free,** a picture of four tiles took 176 s, where it took 699 s before. Both versions finished without the card
refusing anything. The full version also made two tiles with 3.3 GB free. With 0.7 GB free, RePixel stopped after 17 s with the message
that the card may be out of memory.

## The picture

Distance from the publisher's own results on its four reference tiles, in dB (higher is closer, the bar is 42):

| | 4×, strength 4 | 2×, strength 4 | 1×, strength 4 | 4×, strength 8 |
|---|---|---|---|---|
| Full version, before | 43.6 | 43.3 | 41.9 | 40.7 |
| Full version, now | 47.7 | 45.9 | 45.5 | 45.6 |
| Light version, now | 51.8 | 51.8 | 50.9 | 50.4 |

Before and after of the same photo differ by about 52 dB in both versions and on both cards, 0.4 of 255 levels on average. By eye they are the same,
also in the picture of four tiles, which shows no seams.

New tests compare the products with Burn's convolution, whole layers in strips, and whole tiles of both versions with toy weights. Two
mistakes put in on purpose made them fail.

## Found on the way

A first version ran out of memory on the second tile with 4 GB free. When the card refuses cubecl 0.11.4 the 2 GB it measures memory
with, cubecl stays in the mode it measures in, and no memory of that stream is used twice. The old kernels, and the other models on
Burn, can meet the same. cubecl fixed it in 0.12.0-pre.4, so it goes away with Burn 0.23.

## Tried and left out

- **Winograd's larger squares in f16:** 1.4 s a tile faster, but every reference tile 0.3 to 1.2 dB further from the publisher's.
- **More attention heads at once, and 2048 or 4096 tokens at once:** half a second at most, for longer pieces of work on a card that
  also draws the desktop.
- **Larger and smaller strips:** no gain, or half a second slower.

## Not checked

- **AMD and Intel cards, and any home card.** teepean measured pull request 11, not this version, on an RTX 3090.
- **Windows.** It keeps the old kernels until this has been tried there.
- **A real card with 4 GB,** only a card with that much left free.
- **RePixel's window on Linux.** The measurements used the same code without it.
