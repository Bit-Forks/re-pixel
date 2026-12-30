# 2026-12-29 — Fine detail, dust removal and Colorize tested on Linux with an NVIDIA card

The change of [2026-12-28](2026-12-28-linux-models.md) had not run on a Linux PC. Its test build has now run on a rented
computer with Ubuntu 24.04 and an NVIDIA Tesla T4.

## Results

- The `.deb` installs, and RePixel names the card and reads its memory.
- Photo, Fine detail in both versions, Remove dust and scratches and Colorize download, install and make good pictures.
- Fine detail and Remove dust and scratches also work with only 4 GB of the card free, without seams between tiles.
- With the card full, both stop with the message that it may be out of memory, and Fine detail works again once there is room.

Times and memory: [hardware support](../hardware-support.md#nvidia-tesla-t4-2026-12-29).

## Decided

RePixel for Windows and for Linux is no longer called a preview: the README, the packaging notes and the description in Linux
software centers say what was tested instead. The ARM64 and aarch64 versions have only been tested on GitHub's machines, and the
README says so.

The time estimate on Linux stays the one of the RTX 3090. The T4 took about 160 s a tile where the estimate says 57 s, but it is
older and slower than the cards people have at home, and RePixel uses the PC's own time after the first run.

## Not verified

- An AMD card with this build, and an Intel card.
- A real card with 4 to 8 GB, and a PC with two cards.
- These models from RePixel's window on Linux: only the command line was used.
