//! HEIC and HEIF photos, such as an iPhone's, through `craft-heif`: the header, the picture and its EXIF.
//!
//! The decoder is called directly rather than through `craft-image-codecs`, which has no header-only size for this
//! format and keeps a second copy of the pixels while it decodes: half the time and a quarter less memory for a
//! 48-megapixel photo.

use crate::color;
use crate::error::ImportError;
use crate::import::{DisplayImage, any_translucent};
use crate::limits::ImportLimits;
use craft::heif::{self, Chroma, Error, Info, Options};
use craft::image_codecs::{Cicp, ftyp_brands};
use repixel_core::Dimensions;

const SEQUENCE: &str = "this HEIC file holds an image sequence, and RePixel opens single photos";
const CHROMA: &str = "this HEIC photo stores its colours as 4:2:2 or 4:4:4, as some Canon and Sony cameras do, and RePixel reads only 4:2:0";
const HDR: &str = "this HEIC photo is HDR (HLG or PQ), and RePixel cannot show its colours correctly yet";
const ONLY_THE_STILL: &str = "the file also holds an image sequence; only its still picture is opened";

/// The size as shown (turned and cropped as the container says), the depth and the alpha, without decoding a picture.
/// Refuses a file that is cut short, so it needs the whole file.
pub(crate) fn header(bytes: &[u8]) -> Result<Info, ImportError> {
    heif::probe(bytes).map_err(refused)
}

/// The picture, upright, in 8-bit sRGB. The caller has checked the size [`header`] gives.
pub(crate) fn decode(bytes: &[u8], limits: &ImportLimits) -> Result<DisplayImage, ImportError> {
    // The decoder checks the size as stored too: a small crop can hide a large picture. It works in 16-bit RGBA.
    let options = Options { max_pixels: limits.max_pixels.min(limits.max_alloc / 8), apply_transforms: true, chroma: Chroma::Apple };
    let photo = heif::decode(bytes, &options).map_err(refused)?;
    let coded = Cicp { primaries: photo.colour.primaries, transfer: photo.colour.transfer, matrix: photo.colour.matrix, full_range: photo.colour.full_range };
    if coded.is_hdr() {
        return Err(ImportError::Unsupported(HDR));
    }
    let dimensions = Dimensions::new(photo.width, photo.height).map_err(|e| ImportError::Decode(e.to_string()))?;
    let mut rgba = rgba8(photo.data, photo.has_alpha);
    let color = match photo.icc {
        Some(icc) => color::to_srgb(Some(&icc), &mut rgba),
        None => color::coded_to_srgb(coded, &mut rgba),
    };
    let has_alpha = photo.has_alpha && any_translucent(&rgba);
    let sequence = ftyp_brands(bytes.get(..64).unwrap_or(bytes)).any(|brand| matches!(brand, b"msf1" | b"hevc" | b"hevx"));
    let warnings = if sequence { vec![ONLY_THE_STILL.to_owned()] } else { Vec::new() };
    Ok(DisplayImage { dimensions, rgba, has_alpha, color, warnings })
}

/// The photo's EXIF block, `None` when it has none.
pub(crate) fn exif(bytes: &[u8]) -> Result<Option<Vec<u8>>, ImportError> {
    heif::read_metadata(bytes).map(|(exif, _)| exif).map_err(refused)
}

/// 16-bit RGB or RGBA as 8-bit RGBA. Takes the samples, so they are freed before the colours are converted.
fn rgba8(samples: Vec<u16>, has_alpha: bool) -> Vec<u8> {
    let byte = |v: u16| ((u32::from(v) + 128) / 257) as u8;
    if has_alpha {
        return samples.into_iter().map(byte).collect();
    }
    let (pixels, _) = samples.as_chunks::<3>();
    let mut rgba = Vec::with_capacity(pixels.len() * 4);
    for [r, g, b] in pixels {
        rgba.extend_from_slice(&[byte(*r), byte(*g), byte(*b), 255]);
    }
    rgba
}

/// The decoder's refusal in RePixel's words.
fn refused(e: Error) -> ImportError {
    match e {
        // The decoder has one kind for all it does not read, told apart by its words.
        Error::Unsupported(what) if what.contains("sequence") => ImportError::Unsupported(SEQUENCE),
        Error::Unsupported(what) if what.contains("4:2:2") => ImportError::Unsupported(CHROMA),
        Error::Unsupported(what) => ImportError::UnsupportedHeic(what.to_owned()),
        Error::Limit(what) => ImportError::OverLimit(what),
        Error::Malformed(what) => ImportError::DamagedHeic(what),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::heif::testdata::{Prop, Spec, build};

    /// Hostile-input sweep: a photo cut at every length, and each of its bytes changed, is a picture or an error.
    #[test]
    fn a_damaged_photo_never_panics() {
        let props = vec![Prop::Nclx(12, 13, 6, true), Prop::Clap(24, 20, 0, 0), Prop::Irot(1), Prop::Imir(0)];
        let whole = build(&Spec {
            props,
            exif: Some(b"II\x2a\0\x08\0\0\0\0\0".to_vec()),
            alpha: Some(&|x, _| x as u16),
            ..Spec::new(32, 32, &|x, y| [(x + y) as u16, 128, 128])
        });
        assert!(decode(&whole, &ImportLimits::default()).is_ok());
        let read = |bytes: &[u8]| {
            let _ = header(bytes);
            let _ = exif(bytes);
            let _ = decode(bytes, &ImportLimits::default());
        };
        (0..whole.len()).for_each(|len| read(&whole[..len]));
        for at in 0..whole.len() {
            for byte in [0, 1, 0x7f, 0xff] {
                let mut bytes = whole.clone();
                bytes[at] = byte;
                read(&bytes);
            }
        }
    }
}
