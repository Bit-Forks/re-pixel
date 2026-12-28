# 2026-12-28 — As fast as 0.6.0 on a Mac again

The shorter pieces of work for Windows ([2026-12-25](2026-12-25-fine-detail-while-the-pc-is-used.md)) made Remove dust and
scratches and Colorize about 1 s slower on a Mac, although nothing goes in pieces there
([2026-12-27](2026-12-27-speed-page.md)). This change takes that back. Windows keeps its pieces.

## The cause

Two leftovers of the pieces ran on a Mac too, in the network that both models use:

- **Slices of everything.** Each layer cut its stretch of tokens out first, even when the stretch was all of them. Such a
  slice copies nothing, but Burn joins neighbouring calculations into one and, by its source, cannot join a slice.
- **A norm worked out twice.** In pieces, a block works its norm out before the attention and again after it. All at once,
  0.6.0 did it once and kept it.

## The change

`by_tokens` now gets the tensors instead of the range of tokens. It cuts them where the work goes in pieces and hands them
over as they are where it does not, so no caller slices. A single block keeps its norm where every token goes at once.

## Measured

M5 Pro, mains power, nothing else on the graphics card. One program held the code of all versions and drew with them in
turn, forwards and then backwards, so heat and Burn's choice of kernels were the same for each. Three starts a model.

| | 0.6.0 | `main` | Without the slices | Also with one norm (this change) |
|---|---|---|---|---|
| Remove dust and scratches, a tile | 16.9 s | 17.9 s | 17.4 s | 17.0 s |
| Colorize, a picture | 16.8 s | 17.8 s | 17.3 s | 16.8 s |

The finished build, timed once with `cargo xtask speed`: 16.8 s a tile and 17.2 s a picture.

**Fine detail was not slower.** The note of 2026-12-27 says 0.4 s a tile. Six programs taking turns over four rounds gave
12.7 s for 0.6.0, 12.7 s with only the shorter pieces, and 12.8 s for `main`; two copies of `main` were 0.15 s apart. On a
Mac its transformer does not run on Burn, and the VAE's group norm in two passes never runs there.

**Pieces, as on Windows:** made to work in pieces on the Mac, a dust tile has the same 980 pieces and the same 1143 waits
as in `main`, in the same order.

**Pictures** are the same up to rounding. The difference to 0.6.0 is no larger than between two starts of 0.6.0, because
Burn chooses its kernels by timing them.

There is no test for the speed: a test that measures time would fail at random.

## Not measured

- Windows, with any model.
- Fine detail in pieces with its full model; its tests compare pieces with the whole on a small one.
