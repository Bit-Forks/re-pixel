# 2026-12-31 — Fine detail faster on Windows

Windows now uses the kernels that made Fine detail faster on Linux ([note](2026-12-30-fine-detail-faster-on-linux.md)). They follow
teepean's [pull request 11](https://github.com/juansebsol/re-pixel/pull/11), which found the cause and showed the remedy. A tile on an
RTX 3070 takes 12 s instead of 45 s. Linux, the Mac and all other models are unchanged.

## The change

- `PcKernels::from_env` picks the faster kernels on Windows as well as on Linux. `REPIXEL_FINE_DETAIL_KERNELS=burn` brings the old ones
  back.
- The time RePixel shows on Windows before it has measured one itself is now 12 s a tile and 40 s to prepare the model, where it was
  45 and 80 s.

## Measured

Windows 10, NVIDIA RTX 3070 (8 GB), driver 566.03. `repixel-cli` from a test build, the full version at 4× on a 256-px crop of the
sample: one tile a picture, four pictures a run, old and new kernels taking turns.

| | Before | Now |
|---|---|---|
| A tile | 45.0–46.1 s | 11.8–11.9 s |
| The first tile, loading included, first run | 91.6 s | 76.4 s |
| The same, second run | 73.6 s | 43.7 s |
| The whole card's memory at peak | 4968 MiB | 3559 MiB |

Other programs held 770 MiB of the card before each run. The graphics driver reported nothing during the test.

Before and after of the same picture are 53.8 dB apart, with no value more than 11 of 255 levels away and no shift in color. By eye they
are the same. Each way made exactly the same picture in all its eight tiles.

In RePixel's window on the same PC, everything stayed smooth while Fine detail ran and a video played.

## Not checked

- **The light version on Windows.** It was not installed on that PC.
- **Windows with an AMD or Intel card, or with a card with 4 GB.**
