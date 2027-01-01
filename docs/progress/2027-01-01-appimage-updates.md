# 2027-01-01 — Update tools can update the AppImage

[GitHub #80](https://github.com/juansebsol/re-pixel/issues/80): tools such as AppImageUpdate and AppManager can find a newer RePixel
AppImage and update to it. The address sits inside the file, so it has to be there from the first release with
an AppImage. RePixel itself does not look for updates, and the app and its dependencies are unchanged.

## The change

- **Update information inside the AppImage**, in the `.upd_info` section its starter has for it:
  `gh-releases-zsync|juansebsol|re-pixel|latest|RePixel-*-linux-x86_64.AppImage.zsync`, and the same with `aarch64` in the other one.
  The format is the [AppImage specification's](https://github.com/AppImage/AppImageSpec/blob/master/draft.md#update-information).
- **`RePixel-<version>-linux-<arch>.AppImage.zsync` beside each AppImage.** appimagetool 1.9.1 makes it with the zsyncmake it carries
  (zsync 0.6.2, Artistic License 2.0), so nothing new is installed or downloaded. Without that program appimagetool only prints a
  message and goes on, so `package.sh` stops with an error if the file is not there.
- **Five `X-AppImage-*` lines** (Name, Version, Arch, Homepage, UpdateURL) in the AppImage's own menu entry. The `.deb`, `.rpm` and
  `.tar.gz` do not have them. The version is the build's. appimagetool already wrote the Version line, and only that one.
- **`test-install.sh` checks** that the update information names this processor's files and matches the name of the `.zsync`, that the
  `.zsync` has the AppImage's name, length and SHA-1, and that the version and processor in the menu entry are right.
- `.github/workflows/packages.yml` is unchanged: it already uploads everything in `dist/release/` and adds it to `SHA256SUMS.txt`.

## Who reads what

- **AppImageUpdate** reads the `.upd_info` section, asks GitHub for the latest release, and takes the `.zsync` whose name matches.
- **AppManager:** the description of its [pull request 177](https://github.com/kem-a/AppManager/pull/177) says that it reads
  `X-AppImage-Homepage`, `X-AppImage-UpdateURL` and `.upd_info`. Its README does not name them, and its code was not read (GPL-3.0).
- **Name, Version and Arch** are described in the
  [AppImage documentation](https://docs.appimage.org/reference/desktop-integration.html). The specification names none of the five.

## Checked

On the Mac, which cannot run Linux programs:
- `package.sh` for both processors, with stand-ins for the Linux tools and the real downloads: the text fits the starter's empty
  section (82 of 1024 bytes), only the AppImage's menu entry gets the new lines, and the build stops when no `.zsync` is made;
- the new checks in `test-install.sh`, on those files: they pass for both processors, and stop for the other processor's information,
  a changed AppImage, a missing `.zsync` and a renamed file;
- the two pinned appimagetool files have zsyncmake inside;
- a rehearsal of an update with zsync-rs 0.3.0, the program AppManager uses, between two x86_64 AppImages that GitHub built on
  2026-12-31, over a local server that redirects as GitHub does. The result was the newer AppImage, byte for byte. Its `.zsync` was made
  with zsync-rs, not with our build.

On GitHub's machines (the Installers workflow), for x86_64 and aarch64: the real AppImages are packed with their `.zsync`, and the new
checks pass. With those files, on the Mac:
- zsync-rs updated an older x86_64 AppImage to the new one, byte for byte, and downloaded the aarch64 one whole, for want of an older one;
- each AppImage's update information finds its own `.zsync` among the files of both processors, and no other.

**An update to a new version saves little.** In the rehearsal RePixel's code had changed, as it does in every version, and 59.6 of 64.5 MB
were still downloaded: nearly all of the file is the two programs, packed. Between two builds of the same code it was 0.1 MB. What people
gain is that the tool finds and installs the new version for them.

Not checked yet:
- an update with AppImageUpdate or AppManager on a Linux desktop, and from a real release on GitHub;
- `shellcheck`, which is not installed here.
