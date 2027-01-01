# 2027-01-01 — Remove dust and scratches and Colorize faster on a Mac

Both use one model, and on a Mac it ran on Burn. It now uses shaders of RePixel's own, as Fine detail does
([part 1](2026-12-29-fine-detail-faster-on-a-mac.md), [part 2](2026-12-30-fine-detail-vae-on-a-mac.md)). On an M5 Pro a tile or a
picture in color takes 6 s, where it took 19 s. Windows, Linux, Fine detail and all other models are unchanged.

## The change

- **M5 or later, macOS 26.2 or later:** the whole model runs on the matrix units in the graphics cores.
- **M1 to M4:** the small steps between the large products each take one pass, and Candle makes the products. The VAE stays on Burn.
- **A Mac that runs neither** keeps Burn for all of it.

How it works is in [the design page](../design/dust-and-scratches.md#faster-on-a-mac). `REPIXEL_DUST_KERNELS=burn` brings the old way
back, and `joined` is the way of an M1 to M4. No `unsafe`, no patched Burn, cubecl or Candle, and no new dependency.

## Measured

On an M5 Pro, on mains power. `cargo xtask speed`, old and new taking turns, two runs each:

| | Before | Now |
|---|---|---|
| Remove dust and scratches, a tile | 20.0 and 18.6 s | 5.9 and 6.4 s |
| Colorize, a picture | 18.7 and 19.6 s | 6.1 and 6.1 s |
| Loading, once | 22 to 25 s | 3 to 4 s |
| Memory at the peak | 6.6 GB | 5.3 GB |

- **Inside one program, in turns,** a tile alone takes 5.7 to 6.0 s, and 18.8 s before.
- **The parts of a tile** (measured on battery, before and now): encoding 0.8 and 0.3 s, the two steps 16.2 and 4.3 s, decoding 1.4
  and 0.3 s.
- **Nothing else used more** than 8% of the graphics chip. The old way was slower than in December (17.0 s): the battery was charging
  from 28%, which may be why. Compare the times within the table.
- **The first run after installing,** before macOS keeps the compiled shaders, took 10.6 s for a picture in color with loading, and 9.5 s
  after that.
- **One number went up:** what the process keeps in memory at once, without what the graphics system holds, from 1.0 to 2.9 GB. The
  peak above is what macOS counts for the process as a whole.

**An M1 to M4, estimated.** On the M5 Pro with its matrix units left out, a tile took 15.1 to 15.7 s where the old way took 18.4 to
21.0 s in turns with it: about 20% faster. Loading takes as long as before, and the peak is 6.2 GB. A real M1 to M4 has other graphics
cores, so this is a guide and not a measurement.

## The picture

- **The publisher's reference tile:** 55.7 dB, and 54.3 dB the way of an M1 to M4. Burn has 54.2 dB; the bar is 45.
- **Colorize,** eleven black and white photographs from 1870 to 2012, before and now: 56.0 to 57.1 dB apart, no value more than 10 of
  255 levels.
- **Remove dust,** two pictures with specks and scratches drawn on them: 72.2 and 72.8 dB apart, 15 levels at most. Both ways repair
  the same places.
- **The way of an M1 to M4,** before and now: 56.7 and 57.9 dB on two of the photographs in color, 69.4 dB on one with specks.
- **By eye** there is no difference between before and now in the pictures looked at: eight in color and both with specks.
- **Fine detail,** whose shader for the attention now serves both models: one tile came out the same to the byte.
- **New tests** compare whole tiles of a toy model with Burn, for both edits and both sets of shaders, and check that the shaders
  compile wherever Fine detail's do. Eight mistakes put in on purpose made them fail. The matrix units need an M5; elsewhere that part
  is skipped.

## Not checked

- **Any Mac but one M5 Pro.** A Mac with 16 GB was not tried either.
- **The window.** All of this ran from the command line.
- **A large scan with many tiles.**

## Tried and left out

- **The faster kernels of Windows and Linux on a Mac:** no faster than Burn's own, and loading took 16 s.
- **Going through a product in small tiles,** so that neighbours share what is in the cache: every size was slower.
- **The gate's half in the cores' own memory:** no faster.
