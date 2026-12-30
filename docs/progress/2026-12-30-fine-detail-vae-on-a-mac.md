# 2026-12-30 — Fine detail faster on an M5, part 2

The [first part](2026-12-29-fine-detail-faster-on-a-mac.md) moved Fine detail's transformer to the matrix units of an M5. The
VAE, which reads the picture in and draws it back out, was then more than half of a tile. This change moves it there too.
Every other computer works as before.

## The change

The VAE has shaders of its own (`src/metal/vae.rs`, `src/metal/vae.metal`). They are used where the transformer runs on the
matrix units: an M5 or later with macOS 26.2 or later. Burn's VAE is then not loaded. How they work is in
[the design page](../design/kandinsky-imagesr.md#the-vae-on-the-matrix-units).

`REPIXEL_FINE_DETAIL_SHADERS=joined` or `candle` goes back to Burn's VAE, and so does a Mac that cannot run the shaders. No
`unsafe`, no new dependency.

## Measured

On an M5 Pro, on mains power. `cargo xtask speed`, the versions taking turns, nothing else using more than 13% of the graphics
chip:

| Fine detail, full version | A tile | Loading, once |
|---|---|---|
| 0.7.0 | 14.6 and 16.4 s | about 17 s |
| Part 1 | 7.0 and 7.4 s | about 16 s |
| This change | 3.9 and 4.2 s | 3.5 s |

- **All were slower than the evening before,** when 0.7.0 took 12.8 s and part 1 took 5.8 to 6.3 s. Why was not looked into.
  Compare the times within a table, not with that evening's.
- **Runs left out:** four in which Chrome used 70 to 89% of the graphics chip, and one of 0.7.0 at 20.3 s that had no such cause.
- **A picture of 9 tiles, loading included:** 38 s, 86 s with part 1.
- **Memory at the peak** over that picture: 7.2 GB, 9.2 GB with part 1.
- **The VAE alone,** in the experiment before this change: 1.2 to 1.4 s for both halves, 4.0 to 4.3 s on Burn. Its first tile
  took 1.2 s, 19.4 s on Burn, which measures its kernels then.
- **Cancel** in the VAE takes effect within about 0.35 s.

The light version uses the same VAE; its time was not measured apart.

## The picture

- Against the publisher's four reference tiles (bar 42 dB): 47.0 to 50.7 dB, and 50.9 to 53.2 dB for the light version. Part 1
  had 46.7 to 50.3 and 50.2 to 52.5.
- The picture of 9 tiles is 51.2 dB from part 1's: 0.39 of 255 levels on average, 19 at most. From 0.7.0's it is 50.8 dB.
- New tests compare each kind of layer and the attention with plain arithmetic on the processor, and the whole VAE with Burn's
  on made-up weights. Seven mistakes put in on purpose made them fail. They need an M5; elsewhere they are skipped.

## Not checked

- **Any Mac but one M5 Pro.** An M1 to M4 keeps Burn's VAE, which this change does not touch.

## Tried and left out

- **f16 for the encoder:** its latent is then only 42 dB from Burn's.
- **f32 on the matrix units:** exact, but three times slower than two f16 halves.
- **Larger strips, and 128 keys at a time** in the attention: no faster.
