//! One picture out of strips. The browser draws a picture of at most 16384 pixels a side; below
//! that it repeats the page from its top. A taller page is taken in strips that are joined here.

use std::io::Cursor;

/// The tallest picture the browser draws right.
pub const TALLEST: f64 = 16_384.0;
/// The height of a strip of a page that is taller.
const STRIP: f64 = 8_000.0;

/// The strips of a page of this height, each `(y, height)`.
pub fn strips(height: f64) -> Vec<(f64, f64)> {
    if height <= TALLEST {
        return vec![(0.0, height)];
    }
    let mut out = Vec::new();
    let mut y = 0.0;
    while y < height {
        out.push((y, STRIP.min(height - y)));
        y += STRIP;
    }
    out
}

/// What a PNG says of its pixels.
type Kind = (u32, png::ColorType, png::BitDepth);

fn rows(bytes: &[u8]) -> Option<(Kind, u32, Vec<u8>)> {
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().ok()?;
    let mut data = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut data).ok()?;
    data.truncate(info.buffer_size());
    let kind = (info.width, info.color_type, info.bit_depth);
    Some((kind, info.height, data))
}

/// The PNGs under each other as one; `None` when one cannot be read or is of another kind.
pub fn join(parts: &[Vec<u8>]) -> Option<Vec<u8>> {
    let mut whole: Option<Kind> = None;
    let mut height = 0;
    let mut data = Vec::new();
    for part in parts {
        let (kind, h, mut pixels) = rows(part)?;
        if *whole.get_or_insert(kind) != kind {
            return None;
        }
        height += h;
        data.append(&mut pixels);
    }
    let (width, color, depth) = whole?;
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(color);
    encoder.set_depth(depth);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&data).ok()?;
    writer.finish().ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grey picture, one value for each pixel.
    fn grey(width: u32, pixels: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, pixels.len() as u32 / width);
        encoder.set_color(png::ColorType::Grayscale);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        out
    }

    #[test]
    fn a_page_within_the_limit_is_one_strip_and_a_taller_one_has_no_gap() {
        assert_eq!(strips(TALLEST), [(0.0, TALLEST)]);
        let all = strips(18_078.0);
        assert_eq!(all, [(0.0, 8000.0), (8000.0, 8000.0), (16_000.0, 2078.0)]);
    }

    #[test]
    fn strips_are_joined_in_their_order() {
        let whole = join(&[grey(2, &[1, 2, 3, 4]), grey(2, &[5, 6])]).unwrap();
        let (kind, height, data) = rows(&whole).unwrap();
        assert_eq!((kind.0, height), (2, 3));
        assert_eq!(data, [1, 2, 3, 4, 5, 6]);
        assert!(join(&[grey(2, &[1, 2]), grey(1, &[3])]).is_none());
        assert!(join(&[b"no picture".to_vec()]).is_none());
    }
}
