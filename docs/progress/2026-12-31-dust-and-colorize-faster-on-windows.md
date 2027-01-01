# 2026-12-31 — Remove dust and scratches and Colorize faster on Windows

Windows now uses the kernels that made both faster on Linux ([note](2026-12-30-dust-and-colorize-faster-on-linux.md)). Their products
in the VAE and in f16 started from teepean's [pull request 11](https://github.com/juansebsol/re-pixel/pull/11). On an RTX 3070 a
picture in color takes 19 s and a tile of dust removal 18 s, where both took 134 s. Linux, the Mac, Fine detail and all other models
are unchanged.

## The change

`kernels` in `crates/upscale-diffusion/src/klein/mod.rs` picks the faster kernels on Windows as well as on Linux.
`REPIXEL_DUST_KERNELS=burn` brings the old ones back.

## Measured

Windows 10, NVIDIA RTX 3070 (8 GB), driver 566.03. `repixel-cli` from a test build of `main` (`730f2f3`), which has both kinds of
kernels, old and new taking turns. Colorize had the sample picture (1067 × 1600), dust removal one tile of it (768 × 768) with specks
and scratches drawn on it. Two pictures a run with the old kernels, three with the new ones:

| | Before | Now |
|---|---|---|
| Colorize, a picture | 134.1 s | 18.7–19.8 s |
| Colorize, the first one, loading included | 165.7 s | 72.8 s |
| Remove dust and scratches, a tile | 134.5 s | 18.1 s |
| Remove dust and scratches, the first one, loading included | 163.3 s | 52.9 s |
| The whole card's memory at peak, Colorize | 4077 MiB | 3084 MiB |
| The whole card's memory at peak, dust removal | 3951 MiB | 3087 MiB |

Other programs held 644 to 780 MiB of the card before each run. The graphics driver reported nothing during the test. The 72.8 s are
from the first run with the new kernels on this PC, and probably include compiling their shaders.

Each old run logged 5 caught panics of cubecl, "quantized view float vector size ...": the fast kernels that cannot read 4-bit weights.
The new runs logged none.

**The picture.** By eye there is no difference, in detail or in color:

- In color, before and after are 56.1 dB apart, with no value more than 3 of 255 levels away.
- With the dust removed they are 58.6 dB apart, and 98% of the pixels are equal. In the redrawn places 31 pixels differ by more than 20
  levels, 51 at most. Both ways remove the same specks and scratches and leave the same few.
- Each way made exactly the same picture in all its turns.

In RePixel's window on the same PC, everything stayed smooth while the model ran and a video played.

## Not checked

- **Windows with an AMD or Intel card, or with a card with 4 GB.**
- **A large scan with many tiles.**
- **A build with this change in it.** The test build had the new kernels switched on by `REPIXEL_DUST_KERNELS=fast`.
