# Fine detail on Burn (experiment)

Status: built on the branch `fine-detail-burn`, 2026-12-07, for the owner to compare with today's Candle version
before the Windows and Linux port ([windows-linux.md](windows-linux.md)).

**Decided the same day: Macs keep Candle; Windows and Linux run the transformer on Burn.** The code picks the engine
by system. The app still refuses Fine detail off the Mac until it has run on real PCs.

## Why

Fine detail has two parts:
- **The VAE** (the image encoder and decoder) already runs on Burn.
- **The transformer** (the 4-billion-number part) runs on Candle.

Candle can reach a graphics card in only two ways:
- **Metal**, on Macs;
- **CUDA**, on NVIDIA cards, which needs NVIDIA's own libraries on the computer.

Burn reaches graphics cards through wgpu, using the system's standard interfaces: Metal on a Mac, Vulkan on Linux,
Vulkan or DirectX 12 on Windows. Nothing from a card maker has to be shipped or downloaded. So a transformer on Burn
could run on NVIDIA, AMD and Intel cards alike.

## What was built

`crates/upscale-diffusion/src/transformer_burn.rs` is the same network on Burn. It follows the Candle version
(`transformer.rs`) step by step, and rounds to BF16 where that version does, on a card that computes in BF16 (a
Mac's). Burn's shaders on Windows and Linux (WGSL) have no BF16, so there those steps stay in f32 (since 2026-12-09):

- **8-bit weights.** The blocks' linear layers are Burn's block-scaled 8-bit tensors (signed values, one f16 scale
  per 32), made from the very Q8_0 bytes Candle uses. There's no new file: the same 4.2 GB file, or the
  publisher's file quantized the same way as it is read. They are multiplied in f32 and rounded to BF16, as Candle
  does; on Windows and Linux in f16 since the end of December 2026 ([below](#faster-kernels-on-windows-and-linux)).
- **In f32:** layer norms, the RMS norms of queries and keys, the interleaved rotary positions, residuals and
  modulation.
- **Attention:** Burn's plain attention (scores, softmax, product), in BF16. Since 2026-12-09 it takes one head at a
  time, which holds a twentieth of the scores.
- **Patches:** cut and put back on the processor, which is exact.

**The switch.** `TransformerEngine` in the code: Candle on a Mac, Burn elsewhere. The app and `repixel-cli` read
`REPIXEL_FINE_DETAIL_ENGINE`, and `burn` or `candle` there picks the engine, to compare the two.

**Tests** (in `tests/it/main.rs`):
- `burn_and_candle_draw_the_same_tile` runs a small model of the same shape on both engines. It covers three
  forms: the publisher's file read into 8 bits, kept in BF16, and RePixel's 8-bit file.
  - The engines come out about 33 dB closer than a step to the neighbouring strength.
  - Two planted mistakes reached only 14–17 dB: a rotation turned the wrong way, and a norm over the wrong axis. The
    test asks for more than 25 dB.
- `the_real_model_matches_the_publishers_pipeline` now runs both engines against the publisher's own results.

## Measured (Apple M4, fanless, 16 GB)

**Picture.** Distance from the publisher's own pipeline on its reference crops (higher is closer; the floor is
42 dB):

| Scale, strength | Candle | Burn |
|---|---|---|
| 4×, 4 | 50.3 dB | 49.9 dB |
| 2×, 4 | 46.4 dB | 48.0 dB |
| 1×, 4 | 48.5 dB | 48.5 dB |
| 4×, 8 | 47.6 dB | 46.6 dB |

On a photo (the owl, 256 → 1024 px at strength 4), the two engines' tiles are 40.1 dB apart. That is about as far
apart as the publisher's own two precision settings (41–46 dB), and not visible.

**Speed and memory.** One 1024-px tile (the owl at 4×, strength 4), each engine in its own run of a release build,
in two passes:
- the first right after a 10-minute check, with Candle first;
- the second after waiting for the chip to cool, with Burn first.

The Mac had about 3.4–3.8 GB in swap from other open apps both times, so both engines ran slower than the 37–44 s
per tile measured on this Mac on 2026-12-06.

| | Load | First tile of a session | Each further tile | Peak memory |
|---|---|---|---|---|
| Candle, pass 1 | 5.2 s | 147 s | 59–72 s | 8.1 GB |
| Burn, pass 1 | 6.6 s | 280 s | 79–83 s | 8.0 GB |
| Candle, pass 2 | 4.4 s | 72 s | 40–44 s | 8.3 GB |
| Burn, pass 2 | 8.3 s | 210 s | 45–51 s | 8.1 GB |

- **Each further tile:** Burn is about 10% slower in the fair pass (47 s against 42.5 s on average), about 25% in
  the busier one. In pass 2 Candle ran warmer than Burn ("fair" for 16 of 21 heat readings, against 10 of 37 for
  Burn) and was still faster.
- **The first tile of a session** takes about 2¼ minutes longer on Burn. Burn measures its kernels for the
  transformer's matrix sizes and its attention (autotune), and the results are not kept between sessions. In the app
  that is once per session: the model stays loaded, and Fine detail's tiles are always 1024 px.
- **Memory:** the same, about 8 GB, since both hold the same 8-bit weights.

## What it means

- **On a Mac, nobody would see a difference in the picture.** The Burn version matches the publisher's results as
  closely as Candle does.
- **On a Mac, Candle is a little faster:** about 10% per tile, and about 2¼ minutes less for the first tile of a
  session. Keeping Candle on Macs costs nothing, since both engines read the same file.
- **On Windows and Linux, Burn is the route that needs nothing from NVIDIA** and works on AMD and Intel cards too.
  On an RTX 3070 (8 GB), with the transformer taking turns with the VAE on the card, a tile took about 45 s and
  the card held at most 5.2 GB after the first tile; with the [faster kernels](#faster-kernels-on-windows-and-linux) it takes 12 s.
  Without BF16 there, the tiles are 40.7–43.8 dB from the
  publisher's results, against 46–50 dB on the Mac ([2026-12-09-fine-detail-8gb-card-stage-2.md](../progress/2026-12-09-fine-detail-8gb-card-stage-2.md)).
- **Possible later gains:**
  - attention and the 8-bit products in f16 rather than BF16 and f32: done
    ([below](#faster-kernels-on-windows-and-linux));
  - not tried: keeping the kernel measurements between sessions: Burn's `persistence` feature, off for the reason given in
    [hardware-support.md](../hardware-support.md).

<a id="faster-kernels-on-linux"></a>

## Faster kernels on Windows and Linux

Since 2026-12-30 on Linux and 2026-12-31 on Windows, Fine detail uses other kernels on Burn than before (`PcKernels::Fast` in
`crates/upscale-diffusion/src/runner.rs`). teepean found the cause and the first remedy in
[pull request 11](https://github.com/juansebsol/re-pixel/pull/11), and measured 7.5 s a tile instead of 56 s on an RTX 3090
there. This is RePixel's own version, started from that approach.

**Why it was slow.** Through WGSL, Burn has one kernel for the VAE's convolutions, and it is slow: on a Tesla T4 the
convolutions took most of the VAE's 137 s, of 167 s for a whole tile. Burn's matrix products are well made on the same card.

**The VAE's convolutions are matrix products** (`src/products.rs`):

- A 1×1 convolution is one product.
- A 3×3 convolution that skips every other place (stride 2) is one product of the weights by the windows it reads, as in pull
  request 11. The windows are a view of the input, not a copy.
- Every other 3×3 convolution goes by Winograd's method (Lavin and Gray, 2015, arXiv:1509.09308). It needs 2.25 multiplications a
  result instead of 9 with squares of 4 × 4 results, and 4 with squares of 2 × 2. The encoder, in f32, uses 4 × 4. The decoder, in
  f16, uses 2 × 2: 4 × 4 made a tile 1.4 s faster there, but every reference tile 0.3 to 1.2 dB further from the publisher's.
- The weights are rearranged for this on the processor while loading, in about a second. On the card it took longer, because Burn first
  times its kernels for every layer's size.

One whole layer on the T4, in ms:

| Layer | Burn's convolution | Windows, as in pull request 11 | Winograd, 2 × 2 | Winograd, 4 × 4 |
|---|---|---|---|---|
| 128 channels, 1024 × 1024, f32 | 1415 | 241 | 277 | 196 |
| 256 channels, 512 × 512, f32 | 3129 | 214 | 188 | 129 |
| 512 channels, 256 × 256, f32 | 4973 | 184 | 127 | 80 |
| 512 channels, 256 × 256, f16 | 4039 | 121 | 74 | 52 |

The windows are a little faster than pull request 11's own slices (282, 239 and 202 ms for the first three).

**The transformer multiplies in f16** where the card has it: the 8-bit layers' products and the attention. Everything between them
stays in f32. A score cannot pass f16's largest number: the queries' and keys' norms bound it to 760 of 65504. Without f16 on
the card the products stay in f32. So do the light version's layers whose input is not a multiple of 512 wide: for those Burn also
tries an f16 kernel it cannot build, and its panic, though caught, reaches the log.

**The waiting weights are sent without a copy.** Between steps the transformer waits in the processor's memory. Each block was copied
there before it was sent; now it is read where it lies.

**What stays as it was:** one attention head at a time, 1024 tokens at a time, strips written in place, and a wait for the card after
each piece, so no piece keeps the card from drawing the desktop. More heads at once gained nothing on the T4.

**Memory.** The rearranged weights take about 500 MB more of the card than the plain ones. Three things make up for it:

- **A residual block is added to its own input, in that one's memory.** At the encoder's full size each tensor is 512 MB, and one less
  of them is held at once.
- **The VAE gives unused memory back after each stage.** cubecl keeps the memory of every size of piece it has seen. Giving it back
  takes no measurable time.
- **cubecl measures the card's memory before the model is on it** (`measure_memory` in `runner.rs`). To choose kernels, cubecl compares
  them with the speed of the card's memory. It measures that once per session for every doubling of the bytes a calculation moves,
  and takes 2 GB for a moment each time. Before, that happened within the first tile.

The last one is also a matter of safety. When the card refuses those 2 GB, cubecl 0.11.4 never leaves the mode it measures in, and from
then on no memory of that stream is used twice. With 4 GB free, the second tile then ran out of memory. The kernels used before have the
same trouble, but their smaller pieces got through. cubecl 0.12.0-pre.4 closes that mode after a failure too, which comes with Burn
0.23.

**On Windows** Burn takes the same route through WGSL and gains the same way: a tile on an RTX 3070 takes 12 s instead of 45 s
([measurements](../hardware-support.md#faster-fine-detail-on-windows-2026-12-31)).

**One place decides.** `PcKernels::from_env` picks these kernels on Windows and Linux. Remove dust and scratches and Colorize have
a switch of their own and use the same convolutions there ([their page](dust-and-scratches.md#faster-on-windows-and-linux)).

## Not done

- Not run on Intel cards. On Linux it has run in two community tests, on an NVIDIA and an AMD card
  ([hardware-support.md](../hardware-support.md#fine-detail-on-linux)). On Windows it has run in tests on an RTX 3070 only
  ([2026-12-09-fine-detail-8gb-card-stage-3-round-1.md](../progress/2026-12-09-fine-detail-8gb-card-stage-3-round-1.md)).
- Offered on Windows since 2026-12-09 on PCs with a graphics card with 8 GB of its own and 16 GB of memory
  ([2026-12-09-fine-detail-on-pcs.md](../progress/2026-12-09-fine-detail-on-pcs.md)), and with 4 GB since 2026-12-11:
  taking turns, the transformer goes to the card a block at a time and the VAE makes its large layers in strips
  ([2026-12-11-fine-detail-4gb-card.md](../progress/2026-12-11-fine-detail-4gb-card.md)); not yet tried on a 4 GB
  card. Offered on Linux with the same requirements since 2026-12-28
  ([2026-12-28-linux-models.md](../progress/2026-12-28-linux-models.md)).
- Burn's kernel measurements (autotune) are not kept between runs, so each session's first tile pays for them again.
