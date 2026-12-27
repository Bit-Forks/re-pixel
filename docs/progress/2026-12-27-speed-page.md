# 2026-12-27 — How long each model takes, release by release

Changes to the models were merged without anyone seeing what they cost. The owner asked for a record that shows whether a
change makes a picture take longer, and by how many seconds.

## Added

- **[docs/speed.md](../speed.md):** how long each model takes now, and before and after each change that touches it, per computer.
- **`cargo xtask speed REPIXEL_CLI [MODEL...]`:** runs a built `repixel-cli` on copies of one sample picture and prints how
  long each picture took, and the loading before the first. It times the written files from outside, so released
  versions can be measured as well. A model that is not installed is named and passed over. Not part of `cargo xtask ci`.

## Found with it

On an Apple M5 Pro, on mains power, `main` at `3a6a815` against 0.6.0, loading left out:

| | 0.6.0 | `main` |
|---|---|---|
| Fine detail, a tile | 11.9 s | 12.3 s |
| Remove dust and scratches, a tile | 16.8 s | 17.9 s |
| Colorize, a picture | 16.9 s | 17.8 s |

The shorter pieces of work for Windows ([2026-12-25](2026-12-25-fine-detail-while-the-pc-is-used.md)) cause it: 0.6.0 with only
that change is as slow. That note says a Mac is unchanged. Its pictures are, its speed is not. **Why is not known yet:** the
pieces themselves are off on a Mac.

The other models are as fast as in 0.6.0, each within 0.1 s: General, Art, Photo and its faster version, Web photo, Text,
Faces and Compression repair. Fine detail's light version, which 0.6.0 does not have, takes 11.1 s a tile.

A second build of 0.6.0, made the same way as the one of `main`, was as fast as the first, so the build is not the reason.

## Not measured

- Any model on Windows with this command.
- What the shorter pieces of work cost Fine detail's light version on a Mac: only `main`, with them, was timed.
