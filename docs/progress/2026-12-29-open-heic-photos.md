# 2026-12-29 — Open HEIC photos

[Request 12](../community-requests.md#12-open-heic-photos): iPhone photos (HEIC) were refused. They now open in the window
and in `repixel-cli`, like the other formats. Results are still saved as PNG or JPEG.

## Added

- HEIC and HEIF photos open from the Open window (`.heic`, `.heif`, `.hif`), by drag and drop, from a folder, through
  automation and in `repixel-cli`. On Linux the desktop entry lists them.
- They open upright. The rotation in the file's container is applied once, and the copy of it in the EXIF is ignored.
- Their colors are converted to sRGB from the embedded profile, such as Display P3. A file without a profile may name its
  colors by number (`nclx`). Those are converted too, and the numbers of video (BT.601, BT.709) are read as sRGB, as macOS
  does.
- 8- and 10-bit photos, single or in tiles.
- **Keep the photo's information** and the choice to include the place work for them.

## Refused, with a sentence that says why

- 4:2:2 and 4:4:4 photos, which some Canon and Sony cameras write.
- HDR photos in HLG or PQ. Shown as ordinary ones, their colors would be wrong.
- Files that hold only an image sequence. One that also has a still picture opens with that picture and a note.
- AVIF, and damaged files.

An iPhone's HDR gain map and depth map are ignored: the photo opens as its ordinary version.

## How it works

- `crates/image-io/src/heic.rs` uses `craft-heif`, from the craft-libs revision already pinned. No other revision moves.
- It calls the decoder directly instead of through `craft-image-codecs`, which cannot read this format's size from the
  header and keeps a second copy of the pixels: 0.14 s and 0.7 GB instead of 0.33 s and 0.95 GB for the photo below.
- The size limits are checked from the header, both for the picture shown and for the one stored under a crop.
- Decoding runs in the background, as for the other formats. The window only waits for the header.

## Measured

M5 Pro, release build, one picture of 8064 × 6048 (48 megapixels), three runs each:

| | Header | Opening | Peak memory |
|---|---|---|---|
| HEIC, 13 MB | 1.3 ms | 0.14 s | 0.70 GB |
| JPEG, 21 MB | | 0.31 s | 0.37 GB |
| HEIC, Display P3, turned | 1.0 ms | 0.30 s | 0.80 GB |
| JPEG, Display P3 | | 0.33 s | 0.56 GB |

HEIC uses every processor core, JPEG one.

## Tests

- A turned Display P3 photo opens upright in sRGB, in 8 and 10 bits.
- Colors named by number are converted, and HDR ones are refused.
- A photo over the size limit is refused before its picture is decoded, also when a crop hides its size.
- An export keeps the information, and the place only when asked.
- An image sequence, AVIF and 4:2:2 are refused in words.
- A photo cut at every length, and with each byte changed, never makes the decoder panic.

By hand, with files macOS wrote from our sample picture: all eight rotations and the 8- and 10-bit Display P3 files match
what macOS shows, within about one level of 255 on average.

Also by hand, with one photo straight from an iPhone (24 megapixels, Display P3, stored turned, with an HDR gain map): it
opens upright in the window and in `repixel-cli`, and matches macOS as closely. It takes 0.13 s and 0.40 GB, and the same
picture as a JPEG 0.14 s and 0.35 GB. Fine detail enlarged two parts of it, saved as PNG and JPEG with the photo's
information, and with the place only when asked. The photo is not in the repository.
