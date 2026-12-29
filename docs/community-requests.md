# Community requests

Ideas and requests from people who use RePixel, collected from Reddit, GitHub issues and elsewhere, so that none is
lost and each can be picked up later. A request keeps its number for good. When work starts, its branch or pull
request is linked here; when it ships, the version is noted.

To suggest something, [open an issue](https://github.com/juansebsol/re-pixel/issues/new).

**Status:** New → Planned → In progress → Shipped (in a version), or Not planned (with the reason).

## Overview

| # | Request | Area | Asked | Status |
|---|---|---|---|---|
| [1](#1-choose-which-graphics-card-runs-the-models) | Choose which graphics card runs the models | Graphics cards | 2026-12-11, Reddit | In progress |
| [2](#2-heavier-models-for-cards-with-a-lot-of-memory) | Heavier models for cards with a lot of memory | Models | 2026-12-11, Reddit | New |
| [3](#3-a-background-mode-that-leaves-room-for-other-programs) | A background mode that leaves room for other programs | Graphics cards | 2026-12-11, Reddit | New |
| [4](#4-a-flatpak-for-linux) | A Flatpak for Linux | Linux | 2026-12-11 | Planned |
| [5](#5-choose-where-models-are-installed) | Choose where models are installed | Models | by many people | Shipped in 0.4.0 |
| [6](#6-remove-dust-and-scratches-from-film-scans) | Remove dust and scratches from film scans | Restoration | 2026-12-12, [GitHub #13](https://github.com/juansebsol/re-pixel/issues/13) | Shipped in 0.5.0 |
| [7](#7-keep-the-original-files-date) | Keep the original file's date | Export | 2026-12-14, [GitHub #19](https://github.com/juansebsol/re-pixel/issues/19) | Shipped in 0.6.0 |
| [8](#8-cuda-on-nvidia-graphics-cards) | CUDA on NVIDIA graphics cards | Graphics cards | 2026-12-13, [GitHub #16](https://github.com/juansebsol/re-pixel/issues/16) | New |
| [9](#9-save-settings-as-named-presets) | Save settings as named presets | Settings | 2026-12-20 | In progress |
| [10](#10-an-appimage-for-linux) | An AppImage for Linux | Linux | 2026-12-18, [GitHub #29](https://github.com/juansebsol/re-pixel/issues/29) | New |
| [11](#11-the-interface-in-other-languages) | The interface in other languages | Interface | 2026-12-27, [GitHub #57](https://github.com/juansebsol/re-pixel/issues/57) | In progress |
| [12](#12-open-heic-photos) | Open HEIC photos | Import | 2026-12-27, [GitHub #62](https://github.com/juansebsol/re-pixel/issues/62) | In progress |

## 1. Choose which graphics card runs the models

- **Asked:** 2026-12-11 on Reddit, by someone with two cards: an RTX 3080 that drives their screen and an RTX 3090
  (24 GB) they want to use only for processing.
- **What they want:** a setting to choose the card that runs the models.
- **Built:** a **Graphics card** list in Preferences → Models, and `repixel-cli models card NAME`
  ([GitHub #50](https://github.com/juansebsol/re-pixel/issues/50), [what changed](progress/2026-12-27-choose-graphics-card.md)).
  Automatic, the default, works as before. The window is drawn separately, so the choice does not move it.
- **Still needed:** a test on a PC with two cards. Nobody on the project has one, so the person who asked could try a
  test build.
- **Code:** `crates/upscale-burn/src/device.rs`, `crates/upscale-diffusion/src/device.rs` and
  `crates/inference/src/card_choice.rs`.
- **Status:** In progress, for 0.7.0.

## 2. Heavier models for cards with a lot of memory

- **Asked:** 2026-12-11 on Reddit, in the same comment as request 1: whether bigger models could be installed for even
  better results on a 24 GB card.
- **What they want:** more model choices that use a large card's memory.
- **Today:** Fine detail (Kandinsky ImageSR 2.0, about 4 billion parameters) is the heaviest model. On a PC it needs a
  card with 4 GB of VRAM (8 GB until 2026-12-11), and uses about 2.6 GB of it whatever the card has.
  Image → Install Model… accepts a `.safetensors` file with the same architecture as a built-in model (DAT,
  RealPLKSR or compact Real-ESRGAN), which then takes that model's place. This has not been tested with files other
  than the built-in models'.
- **What it would take:**
  - support for larger architectures, such as HAT or SwinIR (phase 5 of the [roadmap](../ROADMAP.md)), each one
    checked as [model support](model-support.md) asks: licence, comparison with the reference, measured speed;
  - or room for your own models beside the built-in ones, instead of in their place.
- **Status:** New.

## 3. A background mode that leaves room for other programs

- **Asked:** 2026-12-11 on Reddit: while RePixel enhances, the rest of the PC becomes laggy.
- **What they want:** to keep using the computer while a job runs, even if the job takes longer.
- **Today:** RePixel runs the graphics card flat out until the job is done. The desktop and other programs draw with the
  same card, so they stutter. The workarounds are to start big jobs when stepping away, or press Stop.
- **What it would take:**
  - an option, off by default, since it makes jobs slower;
  - short pauses between tiles, smaller tiles, and a lower priority for the work;
  - measuring how much slower jobs get against how much smoother the desktop stays, on Windows and on a Mac.
- **Code:** `crates/engine/src/jobs.rs` (runs a job's tiles), `crates/tiling` (tile sizes), and the runners in
  `crates/upscale-burn` and `crates/upscale-diffusion`.
- **Status:** New.

## 4. A Flatpak for Linux

- **Asked:** 2026-12-11, by more than one person; where it was asked was not recorded.
- **What they want:** RePixel as a Flatpak, installable from Flathub on any Linux.
- **Today:** 0.3.0 has a `.deb`, an `.rpm` and a `.tar.gz`. A Flatpak is planned instead of an AppImage
  ([Windows and Linux plan](design/windows-linux.md)).
- **What it would take:**
  - granting the shared AI folder (`~/.config/ArtCraft`) and the graphics card through the sandbox;
  - making the window's Linux app id (now `repixel`) match the package's (`io.github.juansebsol.repixel`);
  - a Flatpak manifest, built and tested in CI like the other packages, then Flathub's review.
- **Code:** `packaging/linux/`, and the window's app id (`APP_ID` in `crates/ui-egui/src/app.rs`).
- **Status:** Planned.

## 5. Choose where models are installed

- **Asked:** by many people, mostly with a small system drive; where each asked was not recorded.
- **What they want:** to keep the models on another disk. Fine detail alone needs about 13 GB free while it installs
  and keeps 4.2 GB.
- **Today:** a folder chosen in Preferences → Models, or with `repixel-cli models folder DIR`, takes downloads and
  installs from then on. It is the shared AI layer's download folder, so the other Craft apps use it too. Models
  installed before stay where they are and keep working; RePixel lists them and never copies one a second time
  ([decision 0008](decisions/0008-choosing-the-models-folder.md)).
- **What it would take:** done in pull request 18. Moving models already installed to the new folder, with progress,
  could come later.
- **Code:** `crates/inference/src/folder.rs`, `crates/ui-egui/src/preferences.rs`, and the `models.folder`,
  `models.set_folder` and `models.reset_folder` commands in `crates/engine`.
- **Status:** Shipped in 0.4.0.

## 6. Remove dust and scratches from film scans

- **Asked:** 2026-12-12 in [GitHub issue #13](https://github.com/juansebsol/re-pixel/issues/13), by someone who
  scans film. The tool they use now removes dust well but softens the rest of the picture.
- **What they want:** dust spots and scratches removed, especially from film scans, without losing detail anywhere
  else.
- **Built:** a generative model draws the picture without the damage, and only the damaged places are taken from it
  ([design](design/dust-and-scratches.md)). It runs before enlarging, or alone, when the picture keeps its size and every
  other pixel.
- **Code:** `crates/enhancement/src/dust.rs`, `crates/upscale-diffusion/src/klein/` and the `enhance.set_dust` command.
- **Status:** Shipped in 0.5.0.

## 7. Keep the original file's date

- **Asked:** 2026-12-14 in [GitHub issue #19](https://github.com/juansebsol/re-pixel/issues/19).
- **What they want:** every processed image with the same date as the original file. Asked which date, they answered on
  2026-12-16: the created and modified dates the file manager shows, and also the information inside the photo (EXIF),
  so that nothing is lost when many photos are enhanced at once. Both as check boxes in the export window, not hidden
  in Preferences.
- **Today:**
  - the file's dates: "Keep the original file's dates" in the export window, off by default and remembered. The result
    gets the original's modified date, and its created date on Windows and a Mac (Linux lets no program set one). Also
    in Preferences, for results saved automatically, as `--keep-file-date` on the CLI and as `keep_file_date` in the
    export commands. A date that cannot be kept is reported and does not fail the export;
  - the photo's information: "Keep the photo's information" in the same places (`--keep-photo-info`, `photo_info`), off
    by default. The result gets the original's EXIF: when it was taken, the camera, lens and exposure, the description,
    author and copyright. Rotation, size and colour space describe the new picture. Damaged data is reported and does
    not fail the export;
  - the place: left out unless "Include where the photo was taken" is chosen too (`--keep-location`), so nobody shares
    it without knowing.
- **Not kept:** the embedded thumbnail, the camera maker's own data, serial numbers and the owner's name. Captions and
  keywords that photo editors write (XMP, IPTC) would be separate work. Some programs read EXIF only from JPEG files,
  not from PNG.
- **Code:** `crates/image-io/src/dates.rs`, `crates/image-io/src/photo_info.rs`, `write_export` in
  `crates/image-io/src/export.rs`, `ExportSpec` in `crates/core/src/export.rs`, and the export window in
  `crates/ui-egui/src/panels.rs`.
- **Status:** Shipped in 0.6.0.

## 8. CUDA on NVIDIA graphics cards

- **Asked:** 2026-12-13 in [GitHub issue #16](https://github.com/juansebsol/re-pixel/issues/16), with an experiment
  and measurements on Linux: an RTX 4090 (24 GB) with NVIDIA's driver 580, and a second card (AMD WX 3200) driving the
  screen.
- **What they want:** a CUDA route for NVIDIA cards on Linux and Windows, used when CUDA answers, with today's wgpu route
  kept as the fallback. On cards with plenty of memory, the transformer kept on the card between tiles, and perhaps its
  weights in bf16, chosen from the card's memory. Choosing the card (request 1) too.
- **Today:** on a PC every Burn model runs through wgpu (Vulkan or DirectX 12). Its shaders (WGSL) have no bf16, and
  its matrix products do not use NVIDIA's tensor cores. Fine detail takes about 45 s a tile on an RTX 3070 and 27.8 s on
  the RTX 4090.
- **Their experiment** (0.3.0, everything behind environment variables, not run through `cargo xtask ci`): Fine
  detail at 4× on a 512-px crop of the sample took 2.7 s a tile on CUDA, 1.85 s with the transformer kept on the card,
  and 1.5 s with bf16 weights as well (13.5 GB of the card), against 27.8 s on Vulkan. Photo on the whole sample at 4×:
  77 s on Vulkan, 52 s on CUDA. The pictures looked the same; CUDA computes in bf16, as the publisher's pipeline does.
- **What it would take:**
  - Burn's `cuda` feature, which needs NVIDIA's driver and, at run time, NVRTC from the CUDA toolkit: how a person gets
    NVRTC (installing the toolkit, or RePixel shipping it, whose licence must be on standards/licences.md first);
  - using CUDA where it answers and Vulkan otherwise, for every Burn model, and saying in the window which one runs;
  - keeping the transformer on the card, and bf16 weights, chosen from the card's memory, with the memory figures and
    Fine detail's requirement check to match (since 0.4.0 the transformer goes to the card a block at a time);
  - the real-model tests and measurements on NVIDIA cards on Windows and Linux. GitHub's runners have no NVIDIA card,
    and nobody on the project has a Linux PC with one, so the person who asked could try test builds;
  - whether it also avoids the device-lost error on an RTX 3060 in [GitHub #15](https://github.com/juansebsol/re-pixel/issues/15).
- **Code:** the `burn` features in `crates/upscale-burn/Cargo.toml` and `crates/upscale-diffusion/Cargo.toml`, the
  runners' device choice, `Turns::for_this_computer`, `activations` and `HostLinear::upload` in
  `crates/upscale-diffusion`, and `fine_detail_offered` in `crates/inference/src/room.rs`.
- **Status:** New.

## 9. Save settings as named presets

- **Asked:** 2026-12-20, by someone using RePixel on an iMac with an M3 and 16 GB of memory; where it was asked was
  not recorded.
- **What they want:** to save all the settings of a run under a name, and set the app up again in one step instead of
  changing four or five settings each time. Their example is a "Halftone Remove" preset: Fine detail, New detail 2,
  Size 1×, Real detail ⅓, and so on.
- **Built:** a **Presets** section in the settings column to save, choose, rename and delete presets, and
  `repixel-cli upscale --preset NAME` with `repixel-cli presets` ([what changed](progress/2026-12-28-named-presets.md)).
  A preset holds every image setting. The crop, rotation and straightening stay with each picture.
- **Left out for now:** the export choices (format, quality, name suffix).
- **Code:** `crates/engine/src/presets.rs` (the files) and `crates/engine/src/engine/presets.rs` (the commands),
  `crates/ui-egui/src/presets.rs` and `preset_field.rs`, and `apps/repixel-cli/src/main.rs`.
- **Status:** In progress, for 0.7.0.

## 10. An AppImage for Linux

- **Asked:** 2026-12-18 in [GitHub issue #29](https://github.com/juansebsol/re-pixel/issues/29), in one line with no
  more detail.
- **What they want:** RePixel as an AppImage: one file that runs on most Linux systems without installing anything.
- **Today:** since 0.3.0 there are a `.deb`, an `.rpm` and a `.tar.gz`. The `.tar.gz` is the closest: it runs anywhere
  once unpacked, but it is a folder rather than one file, and it adds no menu entry. A Flatpak is planned (request 4).
  One part of the [Windows and Linux plan](design/windows-linux.md) says the Flatpak replaces an AppImage, and another
  lists both for later. The two formats can both be offered: a Flatpak is installed and updated through Flathub, and an
  AppImage is downloaded and run.
- **What it would take:**
  - an AppImage built from what `package.sh` already makes: the two programs, the menu entry, the icons and the
    software-centre description. It would be `RePixel-<version>-linux-<arch>.AppImage` for x86_64 and aarch64, built on
    Ubuntu 22.04 like the other packages;
  - nothing else bundled: the programs need only glibc 2.35 and libgcc_s, which `package.sh` already checks. The
    graphics drivers and the Vulkan loader come from the system, as they do for the other packages;
  - deciding whether `repixel-cli` can be run from the AppImage too, or only the desktop app;
  - the runtime that starts an AppImage is shipped inside every file, so its licence, and the licence of the FUSE
    library it includes, must be on standards/licences.md first. The current runtime should be used, since it does not
    need the `libfuse2` that new Ubuntu versions leave out;
  - no sandbox, so the shared models folder (`~/.config/ArtCraft`) and the graphics card work as they do in the other
    packages;
  - building it in CI with the other Linux packages and checking that it starts and its `repixel-cli` runs, on Ubuntu
    and on Fedora, then adding it to the draft release;
  - updates by hand at first: people download each new version. An AppImage can carry update information later.
- **Code:** `packaging/linux/package.sh` and `packaging/linux/test-install.sh`, the `linux` job in
  `.github/workflows/packages.yml`, and `packaging/README.md`.
- **Status:** New.

## 11. The interface in other languages

- **Asked:** 2026-12-27 in [GitHub #57](https://github.com/juansebsol/re-pixel/issues/57), with a Simplified Chinese
  translation in [pull request 58](https://github.com/juansebsol/re-pixel/pull/58).
- **What they want:** the window in Simplified Chinese instead of English only.
- **Built:** a **Language** choice in Preferences → Interface, with Match System, English and Simplified Chinese
  ([what changed](progress/2026-12-28-interface-languages.md)). The translations are in this repository
  ([how to help](translations.md)).
- **Still needed:** a check of the Chinese by someone who reads it, before a release offers it; then other languages, one
  at a time.
- **Code:** `crates/ui-egui/locales/`, `crates/ui-egui/src/tr.rs` and `messages.rs`.
- **Status:** In progress, for 0.7.0.

## 12. Open HEIC photos

- **Asked:** 2026-12-27 in [GitHub #62](https://github.com/juansebsol/re-pixel/issues/62), with an offer to add it on the
  asker's own decoder.
- **What they want:** iPhone photos (HEIC) to open like PNG, JPEG, WebP and TIFF.
- **Built:** HEIC and HEIF photos open in the window and in `repixel-cli`, with Craft's own decoder
  ([what changed](progress/2026-12-29-open-heic-photos.md)). Results are still saved as PNG or JPEG.
- **Not opened:** 4:2:2 and 4:4:4 photos (some Canon and Sony cameras), HDR photos in HLG or PQ, and AVIF.
- **Still needed:** a try on Windows and Linux. A photo straight from an iPhone works on a Mac.
- **Code:** `crates/image-io/src/heic.rs`.
- **Status:** In progress, for 0.7.0.

## Adding a request

Give it the next number, add a row to the overview, and copy this:

```markdown
## N. Short title

- **Asked:** the date, where (with a link if it is public), and the person's setup if it matters.
- **What they want:** a sentence or two.
- **Today:** how RePixel behaves now.
- **What it would take:** the work, and what needs testing.
- **Code:** the files involved, if known.
- **Status:** New.
```

Keep names and personal details out unless the person asks to be credited.
