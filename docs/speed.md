# Speed

How long each model takes, one line for each release and each change that touches a model, so that one that gets slower
is seen before people feel it.

## How it is measured

```bash
cargo xtask speed path/to/repixel-cli             # every installed model
cargo xtask speed path/to/repixel-cli fine-detail # one model
```

- It runs a release build of `repixel-cli`, of any version, on at least four copies of one sample picture and prints a
  table.
- **First** is the time to the first result: the start, loading the model and choosing its kernels are in it. **Further**
  is the middle time of the pictures after it.
- The slow models get a part of the picture that is one tile for them, so **further** is also the time of a tile.
- The pictures and settings are in `xtask/src/speed.rs`. Changing them starts new tables, since the old lines no longer
  compare.

**When:** before each release, and before a change that touches a model is merged.

**For numbers that can be compared:** the same computer, on mains power (on battery a tile took a quarter longer), with
nothing else using the graphics card. The same build can differ by about 0.3 s from run to run; when two versions are
closer than that, run each again. Compare lines of one computer only. A Mac and a PC run different code, so a change can
slow down one and not the other.

## Fine detail

One 256 × 256 part of the sample at 4×, New detail 4: one 1024-px tile. The full version; the light one has not been
measured.

| Version | Computer | First | Further | What changed |
|---|---|---|---|---|
| 0.2.1 (2026-12-09) | RTX 3070 | 124 s | 47 s | |
| 0.4.0 (measured 2026-12-11) | RTX 3070 | 82 s | 45 s | Made to fit cards with 4 GB |
| 0.6.0 | M5 Pro | 27–28 s | 11.9 s | |
| After 0.6.0 (`3a6a815`) | M5 Pro | 27–28 s | 12.3 s | Shorter pieces of work for Windows. **0.4 s slower on a Mac**, not meant and not explained yet |

The lines before 0.6.0 are tiles of a larger picture, timed another way
([0.2.1](progress/2026-12-09-fine-detail-on-pcs.md),
[0.4.0](progress/2026-12-11-fine-detail-4gb-card-on-the-rtx-3070.md)).

## Remove dust and scratches

One 768 × 768 part of the sample: one tile.

| Version | Computer | First | Further | What changed |
|---|---|---|---|---|
| 0.6.0 | M5 Pro | 37–40 s | 16.8 s | |
| After 0.6.0 (`3a6a815`) | M5 Pro | 38–40 s | 17.9 s | The same change as Fine detail's. **1 s slower on a Mac** |

## Colorize

The whole sample, 1067 × 1600. A picture of any size takes about as long, since the model colors a small copy of it.

| Version | Computer | First | Further | What changed |
|---|---|---|---|---|
| Before 0.6.0 (2026-12-25), timed another way | RTX 3070 | 180–219 s | not measured | |
| 0.6.0 | M5 Pro | 38 s | 16.9 s | |
| After 0.6.0 (`3a6a815`) | M5 Pro | 39 s | 17.8 s | The same change as Fine detail's. **0.9 s slower on a Mac** |

## Not measured yet

With this command: General, Photo, Web photo, Art, Text, Faces, Compression repair and Fine detail's light version on any
computer, and every model on the RTX 3070. Other measurements, on other pictures and computers, are in
[hardware-support.md](hardware-support.md).

## Computers

| Name here | Computer |
|---|---|
| M5 Pro | Apple M5 Pro, 20 graphics cores, 64 GB, macOS 27.3 |
| RTX 3070 | NVIDIA RTX 3070 with 8 GB, 64 GB of memory, Windows 10 |
