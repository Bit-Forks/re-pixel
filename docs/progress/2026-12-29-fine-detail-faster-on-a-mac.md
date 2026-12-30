# 2026-12-29 — Fine detail faster on a Mac

Fine detail is one of RePixel's slowest models. On a Mac its transformer took about 78% of a tile, and neither Candle
0.11.1 nor cubecl 0.11.4 uses the matrix units that an M5 has in its graphics cores. This change reaches them, and joins
small steps that every Mac made one by one. Windows and Linux are unchanged.

## The change

RePixel has shaders of its own for the transformer on Candle (`src/metal.rs`), in two sets: the joined steps for any Apple
silicon, and the matrix units for an M5 or later with macOS 26.2 or later. What a Mac cannot run, Candle does as before.
How they work is in [the design page](../design/kandinsky-imagesr.md#on-a-mac-repixels-own-shaders).
`REPIXEL_FINE_DETAIL_SHADERS=candle` forces the old way, and `joined` leaves out only the matrix units.

No `unsafe`, and Candle is not patched. `Cargo.toml` names two crates that Candle brings already, `candle-metal-kernels` and
`objc2-metal`; nothing new is downloaded.

## Measured

`cargo xtask speed` on an M5 Pro, on mains power, the released 0.7.0 against this change:

| Fine detail, full version | A tile | Loading, once |
|---|---|---|
| 0.7.0 | 13.0 s | about 25 s |
| This change | 5.8 to 6.3 s (three runs) | 15 to 22 s |
| This change without the matrix units, as on an M1 to M4 | 11.2 s | about 18 s |
| This change with the old way forced | 13.5 s | |

- **Repeated with the battery almost full:** 12.8 s before, 5.8 to 6.3 s after. docs/speed.md has 11.9 s for 0.7.0, from
  another day. Earlier in the evening 0.7.0 took 16.1 s and the experiment 8.3 s, so there too about half the time.
- **Two runs of 0.7.0 and one without the matrix units are left out** (24.7, 14.3 and 19.6 s). Chrome used up to a third of
  the graphics chip in one of them; what used it in the others was not recorded.
- **Memory** is the same: 9.0 GB at the peak over a picture of 9 tiles, 8.9 GB before over single tiles.

The light version with its real weights, whole tiles, the ways one after another in one program on the same M5 Pro:

| Fine detail, light version | A tile |
|---|---|
| The old way forced | 11.1 to 11.9 s |
| This change | 5.3 to 5.6 s |
| This change without the matrix units, as on an M1 to M4 | 9.6 s |

One tile of the old way is left out (20.6 s): Chrome used most of the graphics chip.

What each part gave, in the experiment before this change (the transformer alone, a tile, the ways taking turns):

| | Full version | Light version |
|---|---|---|
| As before | 8.9 s | 7.2 s |
| Linear layers on the matrix units | 4.9 s | |
| Also a wait every 10 blocks, not after each | 4.3 s | |
| Also the joined steps | 3.0 s | |
| Also the attention on the matrix units | 2.1 s | 1.0 s |
| Joined steps and fewer waits only, as on an M1 to M4 | 7.2 s | 5.5 s |

In this table the light version has made-up weights of the right shapes. This change waits every 5 blocks: without the
matrix units, 3, 5 and 10 were alike, and Cancel is quicker.

## The picture

- Against the publisher's four reference tiles (bar 42 dB): 46.7 to 50.3 dB with the matrix units, 46.4 to 50.4 dB with the
  joined steps only.
- A picture of 9 tiles, before against after: 51.2 dB apart, 0.38 of 255 levels on average, 23 at most.
- The light version with its real weights, against the publisher's four tiles: 50.2 to 52.5 dB with the matrix units, 50.2 to
  52.4 dB with the joined steps only. Its tile of the sample photo is 56 to 57 dB from the old way's.
- Two new tests compare both sets of shaders with Candle's own operations on toy models, for the full and the light version.
  Four mistakes put into the shaders on purpose made them fail.

## Not checked

- **A real M1, M2, M3 or M4,** and a macOS before 26.2. The times for them come from the M5 with its matrix units left out.

## Tried and left out

- **An overlap of an eighth between tiles** instead of a quarter: up to a third fewer tiles, but thin hairs get paler and
  softer near the joins.
- **The light version's attention in one call to Candle** for Macs without matrix units: slower than in chunks.

The VAE is now the larger part of a tile on an M5.
