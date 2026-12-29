//! HEIC photos, as an iPhone writes them: tiles, the rotation in the container, a Display P3 profile and EXIF. The
//! files are made here by `craft_heif::testdata`.

use crate::{limits, write};
use craft::cms::Builtin;
use craft::heif::testdata::{Prop, Spec, build};
use craft::metadata::{embedded, read_exif};
use craft::tiff::{IfdBuilder, TiffWriter, Value, tags};
use repixel_core::{Dimensions, ExportSpec, PhotoInfo};
use repixel_image_io::{ColorHandling, DisplayImage, ImportError, ImportLimits, SourceFormat, load_display, probe, write_export};

/// A picture of 64 × 32: an orange left half and a blue right half.
fn halves(x: u32, _: u32) -> [u16; 3] {
    if x < 32 { [150, 80, 190] } else { [90, 170, 90] }
}

fn halves_in_10_bits(x: u32, y: u32) -> [u16; 3] {
    halves(x, y).map(|v| v * 4)
}

/// EXIF with a camera, a place and the rotation the container has too.
fn camera_exif() -> Vec<u8> {
    let text = |t: &str| Value::Ascii(t.to_owned());
    let gps = IfdBuilder::new()
        .with(tags::GPS_LATITUDE_REF, text("N"))
        .with(tags::GPS_LATITUDE, Value::Rational(vec![(40, 1), (30, 1), (0, 1)]))
        .with(tags::GPS_LONGITUDE_REF, text("W"))
        .with(tags::GPS_LONGITUDE, Value::Rational(vec![(3, 1), (42, 1), (0, 1)]));
    let mut picture = IfdBuilder::new().with(tags::MAKE, text("TestCam")).with(tags::ORIENTATION, Value::Short(vec![6]));
    picture.set_child(tags::GPS_IFD, gps);
    TiffWriter::default().write(&[picture]).unwrap()
}

/// Colours by number, in full range as phones write them.
fn numbered(primaries: u16, transfer: u16) -> Prop {
    Prop::Nclx(primaries, transfer, 6, true)
}

/// `bytes` with its first coded picture made unreadable and its header left whole.
fn with_a_damaged_picture(mut bytes: Vec<u8>) -> Vec<u8> {
    let picture = position(&bytes, b"mdat") + 4;
    bytes[picture..picture + 8].fill(0xff);
    bytes
}

fn position(bytes: &[u8], what: &[u8; 4]) -> usize {
    bytes.windows(4).position(|w| w == what).unwrap()
}

fn load(bytes: &[u8]) -> Result<DisplayImage, ImportError> {
    let dir = tempfile::tempdir().unwrap();
    load_display(&write(dir.path(), "a.heic", bytes), &limits())
}

fn pixel(image: &DisplayImage, x: u32, y: u32) -> [u8; 3] {
    let at = ((y * image.dimensions.width() + x) * 4) as usize;
    image.rgba[at..at + 3].try_into().unwrap()
}

#[test]
fn a_turned_wide_gamut_photo_opens_upright_in_srgb() {
    let dir = tempfile::tempdir().unwrap();
    let p3 = Builtin::DisplayP3.profile().to_bytes().as_ref().clone();
    let flat = load(&build(&Spec { props: vec![numbered(1, 13)], ..Spec::new(64, 32, &halves) })).unwrap();
    for (bit_depth, sample) in [(8, &halves as &dyn Fn(u32, u32) -> [u16; 3]), (10, &halves_in_10_bits)] {
        // Three quarter turns to the left are one to the right: the left half ends on top.
        let props = vec![numbered(12, 13), Prop::Icc(p3.clone()), Prop::Irot(3)];
        let path = write(dir.path(), "a.heic", &build(&Spec { bit_depth, props, exif: Some(camera_exif()), ..Spec::new(64, 32, sample) }));
        let upright = Dimensions::new(32, 64).unwrap();
        let info = probe(&path, &limits()).unwrap();
        assert_eq!((info.format, info.dimensions, info.bits_per_sample), (SourceFormat::Heic, upright, Some(bit_depth)));

        let shown = load_display(&path, &limits()).unwrap();
        assert_eq!((shown.dimensions, &shown.color), (upright, &ColorHandling::Converted));
        let (top, bottom) = (pixel(&shown, 16, 8), pixel(&shown, 16, 56));
        assert!(top[0] > top[2] && bottom[2] > bottom[0], "orange on top, blue below: {top:?} {bottom:?}");
        // The same numbers in Display P3 are a stronger orange than in sRGB: less green.
        assert!(top[1] < pixel(&flat, 8, 16)[1], "{top:?}");
    }
}

#[test]
fn colours_named_by_number_are_converted_and_a_videos_numbers_are_srgb() {
    let opened = |primaries, transfer| load(&build(&Spec { props: vec![numbered(primaries, transfer)], ..Spec::new(64, 32, &halves) }));
    let srgb = opened(1, 13).unwrap();
    for (primaries, transfer) in [(1, 1), (5, 6), (2, 2)] {
        let shown = opened(primaries, transfer).unwrap();
        assert_eq!((&shown.rgba, shown.color), (&srgb.rgba, ColorHandling::AssumedSrgb), "{primaries}/{transfer}");
    }
    let p3 = opened(12, 13).unwrap();
    assert_eq!(p3.color, ColorHandling::Converted);
    assert_ne!(p3.rgba, srgb.rgba);
    // PQ and HLG, whose pixels read as sRGB would be a grey, flat picture.
    for transfer in [16, 18] {
        assert!(matches!(opened(9, transfer), Err(ImportError::Unsupported(why)) if why.contains("HDR")));
    }
}

#[test]
fn a_photo_over_the_limits_is_refused_before_its_picture_is_decoded() {
    let dir = tempfile::tempdir().unwrap();
    let tight = ImportLimits { max_pixels: 1000, ..limits() };
    let path = write(dir.path(), "a.heic", &with_a_damaged_picture(build(&Spec::new(64, 32, &halves))));
    // The picture fails to decode, so a refusal for its size came first.
    assert!(load_display(&path, &limits()).is_err_and(|e| !e.is_too_large()));
    assert!(probe(&path, &tight).is_err_and(|e| e.is_too_large()));
    assert!(load_display(&path, &tight).is_err_and(|e| e.is_too_large()));
    // A crop to a few pixels does not hide the size of the picture under it.
    let cropped = build(&Spec { props: vec![Prop::Clap(8, 8, 0, 0)], ..Spec::new(64, 32, &halves) });
    assert!(load_display(&write(dir.path(), "b.heic", &cropped), &tight).is_err_and(|e| e.is_too_large()));
}

#[test]
fn an_export_keeps_a_photos_information_and_its_place_only_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let source = write(dir.path(), "a.heic", &build(&Spec { exif: Some(camera_exif()), ..Spec::new(64, 32, &halves) }));
    let kept = |photo_info| {
        let out = write_export(&load_display(&source, &limits()).unwrap(), &ExportSpec { photo_info, ..ExportSpec::default() }, &source, dir.path()).unwrap();
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
        embedded(&std::fs::read(out.path).unwrap()).exif.map(|exif| read_exif(&exif))
    };
    assert!(kept(PhotoInfo::None).is_none());
    let without = kept(PhotoInfo::WithoutLocation).unwrap();
    assert_eq!(without.make.as_deref(), Some("TestCam"));
    assert!(without.gps.is_none());
    assert!(kept(PhotoInfo::WithLocation).unwrap().gps.is_some());
}

#[test]
fn kinds_that_cannot_be_read_are_refused_in_words() {
    let refusal = |bytes: &[u8]| load(bytes).unwrap_err().to_string();
    assert!(refusal(b"\0\0\0\x18ftypmsf1\0\0\0\0msf1hevc").contains("image sequence"));
    assert!(refusal(b"\0\0\0\x18ftypavif\0\0\0\0avifmif1").contains("not supported"));
    // A photo whose header says 4:2:2 and whose picture the decoder cannot follow, as it cannot follow a real one.
    let mut bytes = with_a_damaged_picture(build(&Spec::new(64, 32, &halves)));
    let chroma = position(&bytes, b"hvcC") + 4 + 16;
    bytes[chroma] = 0xfc | 2;
    assert!(refusal(&bytes).contains("4:2:2"));
}
