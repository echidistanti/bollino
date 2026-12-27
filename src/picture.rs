//! A cover made small enough to show. What is inside a music file comes from anywhere: a few kilobytes can claim to be a
//! picture of gigabytes, so the size is looked at before anything is unpacked.

use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbaImage};
use std::io::Cursor;

/// What a picture may take once unpacked: about 9000 by 9000 pixels.
const MOST: u64 = 256 * 1024 * 1024;

/// The picture at most `side` pixels wide and high. `None` when it is broken, of a kind not known or too big.
pub fn preview(data: &[u8], side: u32) -> Option<RgbaImage> {
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    if decoder.total_bytes() > MOST {
        return None;
    }
    let turned = decoder.orientation().ok()?;
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(turned);
    if picture.width() > side || picture.height() > side {
        picture = picture.thumbnail(side, side);
    }
    Some(picture.into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageFormat;

    #[test]
    fn small_and_never_huge() {
        let mut png = Vec::new();
        DynamicImage::new_rgb8(400, 200)
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        assert_eq!(preview(&png, 1000).unwrap().dimensions(), (400, 200));
        assert_eq!(preview(&png, 100).unwrap().dimensions(), (100, 50));
        assert!(preview(b"no picture", 100).is_none());

        // The same file saying it is 60,000 pixels a side: the width and height are in its first block, with a sum
        // that has to be right for the lie to be believed.
        png[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        png[20..24].copy_from_slice(&60_000u32.to_be_bytes());
        let sum = crc(&png[12..29]);
        png[29..33].copy_from_slice(&sum.to_be_bytes());
        assert!(preview(&png, 100).is_none());
    }

    fn crc(data: &[u8]) -> u32 {
        !data.iter().fold(!0u32, |c, b| {
            (0..8).fold(c ^ u32::from(*b), |c, _| {
                (c >> 1) ^ (0xedb8_8320 & (c & 1).wrapping_neg())
            })
        })
    }
}
