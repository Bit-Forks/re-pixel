# Removing dust and scratches

Dust spots, hairs and scratches, as on scanned film, are removed without touching the rest of the picture
([issue 13](https://github.com/juansebsol/re-pixel/issues/13), [request 6](../community-requests.md#6-remove-dust-and-scratches-from-film-scans)).
A generative model draws the picture again without the damage. Only the places where its drawing shows damage are taken
from it; every other pixel keeps its value.

## The setting

`enhance.set_dust` takes one of three values:

| Value | What a run does |
|---|---|
| `off` (default) | Dust and scratches stay |
| `first` | They are removed at the source's size, then the picture is enhanced as set |
| `only` | They are removed and nothing else runs: no enlarging model, faces, compression repair or sharpening. The size and every undamaged pixel stay |

`only` exists because an enlarging model redraws the whole picture even at 1×. In the panel the setting is the switch
"Remove dust and scratches" and, below it, "Change nothing else", which it shares with [Colorize](colorize.md).

## The model

[FLUX.2 \[klein\] 4B](https://huggingface.co/black-forest-labs/FLUX.2-klein-4B) by Black Forest Labs (Apache-2.0), an
image editing model: 3.88 billion parameters, 5 double and 20 single transformer blocks 3072 wide, and a VAE with 32
latent channels.

- **Files.** The transformer in 4 bits (Q4_0) from unsloth's GGUF conversion, 2.46 GB, used as published, and the
  publisher's VAE, 168 MB. Nothing is converted on install. The tool is registered with the VAE's file, and the
  runner finds the transformer beside it, because the shared client refuses a `.gguf` file.
- **Tiles.** 768 px, overlapping by a quarter, blended as Fine detail's are.
- **The instruction.** The model reads its instruction through an 8 GB text model. RePixel gives it one instruction
  here, and one more to [colorize](colorize.md), so that text model's output, through the transformer's first layer, ships in the crate as an 8-bit table
  (`remove-dust.q8`, 1.7 MB) and the text model is not needed. [ATTRIBUTION.md](../../ATTRIBUTION.md) says how it was made.
- **Steps.** Two. The model was distilled to four; two, three and four steps marked 0.48, 0.50 and 0.49% and 0.31, 0.30
  and 0.29% of two scans, with no visible difference between them.
- **Same result.** The noise a tile starts from is always the same, so there is no seed.

`crates/upscale-diffusion/src/klein/` holds the network, on Burn. Its 4-bit weights go to the graphics card as they are in the
file, and are unpacked there on Windows and Linux ([below](#faster-on-windows-and-linux)). On a Mac the same blocks run through
RePixel's own shaders instead ([below](#faster-on-a-mac)), and on Burn only where those do not run. Off the Mac the
blocks take turns on the card with the VAE, which works in strips, as Fine detail's do ([Fine detail on Burn](fine-detail-on-burn.md)).

### Faster on Windows and Linux

This model uses other kernels than before on Linux since 2026-12-30 and on Windows since 2026-12-31. [Colorize](colorize.md) uses the
same model and gains the same.

**Why it was slow.** Through WGSL, Burn's fast matrix kernels read four numbers at a time, but 4-bit weights are packed eight to a
word. Those kernels fail, and Burn falls back to one that is many times slower. The same product on a Tesla T4, 512 tokens
through a layer of 3072 × 9216:

| Weights | Time |
|---|---|
| 4 bits, as before | 153 ms |
| Unpacked, f32 | 13.3 ms |
| 8 bits, in f16 | 9.9 ms |
| Unpacked, f16 (used now) | 9.0 ms |

**What it does now** (`Products` in `klein/network.rs`):

- The weights still wait and travel in 4 bits. Once a block is on the card, its weights are unpacked there to f16. Only one block at
  a time is on the card, so this takes about 0.5 GB for a moment.
- The products run in f16, everything between them stays in f32. Without f16 on the card, all of it stays in f32.
- The VAE's convolutions are matrix products, as in [Fine detail](fine-detail-on-burn.md#faster-kernels-on-windows-and-linux).
- The waiting weights are sent without copying them first.
- cubecl measures the card's memory before the model is on it, as for Fine detail, and for one smaller size. Without that one, the
  first tile took 2 GB more for a moment, and failed with 3.3 GB of the card free.

f16 holds numbers up to 65,504. The largest one that went into or came out of these products was 3,607, over both edits.

On the T4 a tile takes 43 s, where it took 491 s ([measurements](../hardware-support.md#faster-remove-dust-and-scratches-and-colorize-on-linux-2026-12-30)).
On an RTX 3070 on Windows it takes 18 s, where it took 134 s
([measurements](../hardware-support.md#faster-remove-dust-and-scratches-and-colorize-on-windows-2026-12-31)).

`kernels` in `klein/mod.rs` is the one place that decides, apart from Fine detail's: Windows and Linux.

### Faster on a Mac

Since 2027-01-01 the transformer runs on Candle on a Mac, with shaders of RePixel's own (`src/metal/klein.rs`), as
[Fine detail's](kandinsky-imagesr.md#on-a-mac-repixels-own-shaders) does. [Colorize](colorize.md) uses the same model and gains
the same.

| Mac | The transformer's small steps | Its products and attention | The VAE |
|---|---|---|---|
| M5 or later, macOS 26.2 or later | RePixel's shaders | RePixel's shaders, on the chip's matrix units | RePixel's shaders, on the matrix units |
| Any other Apple silicon | RePixel's shaders | Candle's | Burn's, as before |

- **The small steps** are the layer norm with its shift and scale, the RMS norm with the rotary positions, the feed-forward's gate,
  and the residual. Each takes one pass.
- **On the matrix units a product does more at once.** The feed-forward's first layer applies its gate as it goes, and a block's
  last layer adds its result to the picture. Nothing in between is written to memory.
- **The weights stay in 4 bits.** A layer is unpacked to f16 for its one product. The products and the attention run in f16, what
  blocks pass on stays in f32.
- **No tuning.** Burn measures its kernels on the first tile. On an M5 there is nothing left to measure, and elsewhere only the VAE's.
- **The VAE** is the one Fine detail uses on an M5 ([how it works](kandinsky-imagesr.md#the-vae-on-the-matrix-units)), with the two
  small layers FLUX.2 has around its latent.

What a Mac cannot run is left out as the model is loaded, and so is a model of other widths. `REPIXEL_DUST_KERNELS=burn` goes back
to Burn for all of it, and `joined` leaves out the matrix units, for comparing. `shaders` in `klein/mod.rs` decides.

What did not help: the faster kernels of Windows and Linux on a Mac, going through a product in small tiles so that neighbours share
what is in the cache, and keeping the gate's half in the cores' own memory.

The measurements are in the [progress note](../progress/2027-01-01-dust-and-colorize-faster-on-a-mac.md).

## Finding the damage

The model changes every pixel a little and can shift the tones of a whole area. `crates/enhancement/src/dust.rs`
separates that from damage:

1. **Tones.** The difference between the picture and the drawing, without anything as small as dust (a 31-px median on
   a copy a quarter the size, then a blur), is added to the drawing.
2. **Damage.** Both are blurred slightly, to take film grain down. Pixels that differ by more than 25 levels, joined
   with the neighbours that differ by more than 15, are damage; pieces with fewer than 4 strong pixels are noise.
3. **Marks the model made up.** A piece is dropped when the drawing stands out from its surroundings more than twice as
   much as the picture did. Made-up marks measured 14 times and more, real damage at most 1.4.
4. **Pasting.** Each piece is widened by 2 px. What the drawing and the picture differ by along its border is spread
   evenly over it (the membrane of "Poisson image editing", Pérez, Gangnet and Blake, 2003), so it meets the picture
   without an edge. Alpha is kept.

## Measurements

On an Apple M5 Pro (20 GPU cores, 64 GB), with the published files. Graphics memory was measured with a 4-bit file
of the same form made here.

**Quality.** Damage drawn on `samples/sample-original.jpg`, so the undamaged picture is known:

| | |
|---|---|
| Damaged pixels found | 89% |
| Changed pixels that were damaged | 78% |
| Undamaged pixels changed | 0.97% |
| Undamaged area, against the original | 44.4 dB |

On crops of public-domain film and glass-plate scans it changed 0.2–0.7% of the pixels.

**Against the reference.** A tile matches Diffusers' pipeline, with the same noise and weights, at 53–54 dB on Burn, with
everything on the card and taking turns, and at 55.7 dB on an M5's matrix units. A test holds this where the model's files are in `models/cache/flux.2-klein-4b/`.

**Speed.** About 6 s a tile since 2027-01-01, about 10 s for the first with loading; 17–19 s and 38–42 s before. A 24-megapixel scan
is 77 tiles: about 8 minutes, worked out, where it took about 22. At the peak the process has 5.3 GB, 6.6 GB before.

**Graphics memory** for one tile, as Burn reserved it:

| | Encoding | Steps | Decoding |
|---|---|---|---|
| Everything on the card (Mac) | 3.76 GB | 3.32 GB | 3.39 GB |
| Taking turns (elsewhere) | 1.14 GB | 1.95 GB | 1.77 GB |

The two ways give the same picture but for rounding: 1,134 pixels of a 4-tile picture differed, by at most 9 levels.

## Requirements

As Fine detail: Apple silicon with 16 GB of memory, or a Windows or Linux PC with 16 GB and a graphics card with 4 GB of its
own. The figures above were measured on a Mac. On Linux it has run on one card, an NVIDIA Tesla T4
([measurements](../hardware-support.md#faster-remove-dust-and-scratches-and-colorize-on-linux-2026-12-30)). On Windows it has run on one PC, with an NVIDIA RTX 3070
(8 GB, [measurements](../hardware-support.md#faster-remove-dust-and-scratches-and-colorize-on-windows-2026-12-31)).

## Limits

- Damage is missed (11% in the test above), and a small bright detail can be taken for dust.
- A large hole is filled with something plausible, not with what was there.
- Results are 8 bits a channel, as all of RePixel's are.
