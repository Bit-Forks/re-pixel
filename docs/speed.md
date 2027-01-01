# Speed

How long each model takes now, and how long it took before and after each change.

- **A tile** is one piece of a photo. Fine detail and dust removal work through a photo tile by tile, so a photo with 24
  tiles takes 24 times as long. Colorize takes about the same time for a picture of any size.
- **The part** is 512 × 512 pixels of the sample photo, **the whole photo** is 1067 × 1600. Both are enlarged 4 times, or 2
  times by Text.
- **Loading** happens once, before the first picture. It is not part of the other times.

## Current speed (0.8.0)

| Model | Computer | Time | Loading, once |
|---|---|---|---|
| Fine detail | M5 Pro | 4.1 s a tile | about 4 s |
| Fine detail | RTX 3070 | 12 s a tile | about 32 s |
| Fine detail | Tesla T4 | 29 s a tile | about 25 s |
| Fine detail | L4 | 10.5 s a tile | not recorded |
| Fine detail, light version | M5 Pro | 5.3 s a tile, before the VAE got faster too | not measured |
| Fine detail, light version | Tesla T4 | 18 s a tile | about 19 s |
| Fine detail, light version | L4 | 7 s a tile | not recorded |
| Remove dust and scratches | M5 Pro | 6.2 s a tile | about 4 s |
| Remove dust and scratches | RTX 3070 | 18 s a tile | about 35 s |
| Remove dust and scratches | Tesla T4 | 43 s a tile | about 24 s |
| Colorize | M5 Pro | 6.1 s a picture | about 4 s |
| Colorize | RTX 3070 | 19 s a picture | about 35 s, as for dust: the same model |
| Colorize | Tesla T4 | 43 s a picture | about 24 s |
| General | M5 Pro | 2.0 s for the whole photo | about 3 s |
| Art | M5 Pro | 1.3 s for the whole photo | about 3 s |
| Photo | M5 Pro | 12.3 s for the part | about 20 s |
| Photo, faster version | M5 Pro | 7.1 s for the part | about 5 s |
| Web photo | M5 Pro | 1.6 s for the part | about 9 s |
| Text | M5 Pro | 1.5 s for the part | about 9 s |
| Faces, with General | M5 Pro | 0.8 s for the part, one face | about 22 s |
| Compression repair, with General | M5 Pro | 1.8 s for the part | about 10 s |

Fine detail, Remove dust and scratches and Colorize are from 2026-12-29 to 2027-01-01. The other M5 Pro times are from 2026-12-26 to
28: nothing since then changes what those models calculate. After installing, the first picture on a PC takes longer, while the
graphics driver compiles the shaders.

## Before and after each change

Newest first. **Before** is RePixel without the change, **after** is with it.

| Change | Released in | Model | Computer | Before | After | Difference |
|---|---|---|---|---|---|---|
| RePixel's own shaders on a Mac for the dust model too ([note](progress/2027-01-01-dust-and-colorize-faster-on-a-mac.md)) | 0.8.0 | Remove dust and scratches | M5 Pro | 19.3 s | 6.2 s | **13.1 s faster** (68%), and loading 19 s faster |
| | | Colorize | M5 Pro | 19.2 s | 6.1 s | **13.1 s faster** (68%), and loading 20 s faster |
| | | Remove dust and scratches, Colorize | M1 to M4 | not measured | not measured | about 20% faster by a test on the M5 Pro without its matrix units |
| The faster kernels on Windows for the dust model too ([note](progress/2026-12-31-dust-and-colorize-faster-on-windows.md)) | 0.8.0 | Colorize | RTX 3070 | 134 s | 19 s | **115 s faster** (86%), and the first one 93 s faster |
| | | Remove dust and scratches | RTX 3070 | 134 s | 18 s | **116 s faster** (87%), and the first tile 110 s faster |
| The faster kernels on Windows too ([note](progress/2026-12-31-fine-detail-faster-on-windows.md)) | 0.8.0 | Fine detail | RTX 3070 | 45 s | 12 s | **33 s faster** (74%), and the first tile 15 to 30 s faster |
| Faster kernels on Linux for the dust model too ([note](progress/2026-12-30-dust-and-colorize-faster-on-linux.md)) | 0.8.0 | Colorize, and a tile of Remove dust and scratches | Tesla T4 | 491 s | 43 s | **448 s faster** (91%), and the first one 463 s faster |
| Faster kernels on Linux ([note](progress/2026-12-30-fine-detail-faster-on-linux.md)) | 0.8.0 | Fine detail | Tesla T4 | 168 s | 29 s | **139 s faster** (83%), and the first tile 150 s faster |
| | | Fine detail, light version | Tesla T4 | 151 s | 18 s | **133 s faster** (88%), and the first tile 175 s faster |
| | | Fine detail | L4 | 87 s | 10.5 s | **76 s faster** (88%) |
| | | Fine detail, light version | L4 | 80 s | 7 s | **73 s faster** (91%) |
| The VAE on an M5's matrix units ([note](progress/2026-12-30-fine-detail-vae-on-a-mac.md)) | 0.8.0 | Fine detail | M5 Pro | 7.2 s | 4.1 s | **3.1 s faster** (43%), and loading 12 s faster |
| RePixel's own shaders on a Mac ([note](progress/2026-12-29-fine-detail-faster-on-a-mac.md)) | 0.8.0 | Fine detail | M5 Pro | 13.0 s | 6.3 s | **6.7 s faster** (52%) |
| | | Fine detail, light version | M5 Pro | 11.5 s | 5.3 s | **6.2 s faster** (54%) |
| | | Fine detail | M1 to M4 | not measured | not measured | about 14% faster by a test on the M5 Pro without its matrix units |
| No leftovers of the pieces on a Mac ([note](progress/2026-12-28-mac-slowdown.md)) | 0.7.0 | Remove dust and scratches | M5 Pro | 17.9 s | 17.0 s | **0.9 s faster** (5%), as in 0.6.0 |
| | | Colorize | M5 Pro | 17.8 s | 16.8 s | **1.0 s faster** (5%), as in 0.6.0 |
| Shorter pieces of work, for Windows ([PR 56](https://github.com/juansebsol/re-pixel/pull/56)) | 0.7.0 | Fine detail | M5 Pro | 12.7 s | 12.7 s | none |
| | | Remove dust and scratches | M5 Pro | 16.8 s | 17.9 s | **1.1 s slower** (7%) |
| | | Colorize | M5 Pro | 16.9 s | 17.8 s | **0.9 s slower** (5%) |
| | | Fine detail | RTX 3070 | 45 s | 45 s | none (measured 2026-12-31) |
| Fits cards with 4 GB ([PR 24](https://github.com/juansebsol/re-pixel/pull/24)) | 0.4.0 | Fine detail | RTX 3070 | 45–46 s | 45 s | none; the first tile 40 s faster |

PR 56 was not meant to change anything on a Mac, but two leftovers of the pieces ran there too: slices of everything, and a
norm worked out twice. The change above it takes them away. Fine detail was first listed here as 0.4 s slower; timed again,
old and new taking turns, it is not.

The models without a line are as fast on the M5 Pro after PR 56 (`3a6a815`) as in 0.6.0: General, Art, Photo and its faster
version, Web photo, Text, Faces and Compression repair.

## How to add a change

1. Before a change that touches a model is merged, build `repixel-cli` in release mode without it and with it.
2. Run this for both, one after the other, on the same computer:

   ```bash
   cargo xtask speed path/to/repixel-cli             # every installed model
   cargo xtask speed path/to/repixel-cli fine-detail # one model
   ```

3. Add a line with the two times and the pull request.
4. At a release, fill in **Released in**, and bring **Current speed** up to date.

The computer must be on mains power (on battery a tile took a quarter longer), with nothing else using the graphics card.
The same build can differ by about 0.3 s from run to run, because Burn chooses its kernels anew at every start, and a
computer that has worked for some minutes gets slower. When before and after are closer than 1 s, run them in turn, then
again in the opposite order.

The command enlarges the same part of one sample picture every time, set in `xtask/src/speed.rs`. A Mac and a PC run
different code, so a change can slow down one and not the other.

## Not measured yet

On the RTX 3070: Fine detail's light version, and every model but Fine detail, Remove dust and scratches and Colorize in any
version. On Linux: Fine detail on any card but the T4 and the L4 since its kernels changed, and Remove dust and scratches and
Colorize on any card but the T4. Older measurements, on other pictures and computers, are in [hardware-support.md](hardware-support.md).

## Computers

| Name here | Computer |
|---|---|
| M5 Pro | Apple M5 Pro, 20 graphics cores, 64 GB, macOS 27.3 |
| RTX 3070 | NVIDIA RTX 3070 with 8 GB, 64 GB of memory, Windows 10 |
| Tesla T4 | NVIDIA Tesla T4 with 15 GB, a server card of 2018, 50 GB of memory, Ubuntu 24.04, rented at Google Colab |
| L4 | NVIDIA L4 with 22 GB, a server card of 2023, 52 GB of memory, Ubuntu 24.04, rented at Google Colab |
