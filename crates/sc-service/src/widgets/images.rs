//! A widget's own pictures: PNG or WebP files beside its widget.json, drawn only as masks.

use serde_json::Value;

pub const MAX_IMAGES: usize = 8;
pub const MAX_IMAGE_BYTES: u64 = 512 * 1024;
/// A small file can name a huge picture (a 1-bit PNG of 30,000 a side is about 107 KiB and
/// decodes to 3.6 GB), so the header's width and height are held to this as well.
pub const MAX_IMAGE_SIDE: u32 = 2048;
const MAX_STEM: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Png,
    Webp,
}

impl Kind {
    /// The kind a plain file name says, `[a-z0-9-]{1,60}.png` or `.webp`; `None` for any other.
    pub fn of_name(name: &str) -> Option<Self> {
        let (stem, ext) = name.rsplit_once('.')?;
        let plain = (1..=MAX_STEM).contains(&stem.len())
            && stem
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        match ext {
            "png" if plain => Some(Self::Png),
            "webp" if plain => Some(Self::Webp),
            _ => None,
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Webp => "image/webp",
        }
    }

    fn starts(self, bytes: &[u8]) -> bool {
        match self {
            Self::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            Self::Webp => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        }
    }
}

/// The picture's kind if its bytes are what its name says, with a header that gives a width and
/// height of at most [`MAX_IMAGE_SIDE`].
pub fn check_bytes(name: &str, bytes: &[u8]) -> Result<Kind, String> {
    let kind =
        Kind::of_name(name).ok_or_else(|| format!("{name} is not a plain .png or .webp name"))?;
    let label = match kind {
        Kind::Png => "PNG",
        Kind::Webp => "WebP",
    };
    if !kind.starts(bytes) {
        return Err(format!("{name} is not a {label} picture inside"));
    }
    let size = match kind {
        Kind::Png => png_size(bytes),
        Kind::Webp => webp_size(bytes),
    };
    let Some((w, h)) = size.filter(|&(w, h)| w > 0 && h > 0) else {
        return Err(format!("{name}: its {label} header cannot be read"));
    };
    if w > MAX_IMAGE_SIDE || h > MAX_IMAGE_SIDE {
        return Err(format!(
            "{name}: picture is {w} x {h}; at most {MAX_IMAGE_SIDE} a side"
        ));
    }
    Ok(kind)
}

fn be32(b: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(..4)?.try_into().ok()?))
}

fn le(b: &[u8], n: usize) -> Option<u32> {
    let b = b.get(..n)?;
    Some(b.iter().rev().fold(0, |v, &x| v << 8 | u32::from(x)))
}

/// The width and height in the IHDR chunk, which must come first and be 13 bytes long.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let chunk = bytes.get(8..)?;
    if be32(chunk)? != 13 || chunk.get(4..8)? != b"IHDR" || chunk.len() < 8 + 13 {
        return None;
    }
    Some((be32(&chunk[8..])?, be32(&chunk[12..])?))
}

/// The canvas size from the first chunk: VP8X's canvas, else the one frame of VP8 or VP8L. The
/// chunk must hold the fields read from it and fit in the file.
fn webp_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let fourcc = bytes.get(12..16)?;
    let len = usize::try_from(le(bytes.get(16..)?, 4)?).ok()?;
    let data = bytes.get(20..)?;
    if len > data.len() {
        return None;
    }
    let data = &data[..len];
    match fourcc {
        b"VP8X" if len >= 10 => Some((le(&data[4..], 3)? + 1, le(&data[7..], 3)? + 1)),
        // A key frame (bit 0 clear) with its start code, then 14-bit width and height.
        b"VP8 " if len >= 10 && data[0] & 1 == 0 && data[3..6] == [0x9d, 0x01, 0x2a] => {
            Some((le(&data[6..], 2)? & 0x3fff, le(&data[8..], 2)? & 0x3fff))
        }
        // The signature byte, then width - 1 and height - 1 in 14 bits each.
        b"VP8L" if len >= 5 && data[0] == 0x2f => {
            let bits = le(&data[1..], 4)?;
            Some(((bits & 0x3fff) + 1, (bits >> 14 & 0x3fff) + 1))
        }
        _ => None,
    }
}

/// The `images` map's shape: at most 8 names, each a plain id, each naming a plain picture file.
pub fn check_names(v: Option<&Value>, problems: &mut Vec<(String, String)>) {
    let Some(v) = v else { return };
    let Some(images) = v.as_object() else {
        problems.push(("images".into(), "must be an object".into()));
        return;
    };
    if images.len() > MAX_IMAGES {
        problems.push(("images".into(), format!("more than {MAX_IMAGES}")));
    }
    for (name, file) in images {
        let at = format!("images.{name}");
        if !super::is_plain_id(name) {
            problems.push((
                at,
                "must be 1 to 40 lower-case letters, digits and dashes".into(),
            ));
        } else if !file.as_str().is_some_and(|f| Kind::of_name(f).is_some()) {
            problems.push((
                at,
                "must be a .png or .webp file name in the widget's folder".into(),
            ));
        }
    }
}

/// The key a look's PNG or WebP picture is kept under once read: `{ "raster": <file> }`, where an
/// SVG picture becomes geometry.
pub const RASTER: &str = "raster";

/// The PNG and WebP files a loaded look's `images` names.
pub fn rasters(look: &Value) -> impl Iterator<Item = &str> {
    look.get("images")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(_, p)| p.get(RASTER)?.as_str())
}

/// A format 2 look's mask files by image name, in file order.
pub fn masks(look: &Value) -> impl Iterator<Item = (&str, &str)> {
    look.get("masks")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(name, file)| Some((name.as_str(), file.as_str()?)))
}

/// The picture files a loaded widget names, in file order.
pub fn files(json: &Value) -> impl Iterator<Item = (&str, &str)> {
    json.get("images")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(name, file)| Some((name.as_str(), file.as_str()?)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::PUBLIC;

    fn png(w: u32, h: u32, len: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        b.extend(len.to_be_bytes());
        b.extend(b"IHDR");
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        // 1-bit grey: the smallest file for its size once decoded.
        b.extend([1, 0, 0, 0, 0, 0, 0, 0, 0]);
        b
    }

    fn webp(fourcc: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut b = b"RIFF".to_vec();
        b.extend((12 + data.len() as u32).to_le_bytes());
        b.extend(b"WEBP");
        b.extend(fourcc);
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    }

    fn vp8x(w: u32, h: u32) -> Vec<u8> {
        let mut d = vec![0; 4];
        d.extend(&(w - 1).to_le_bytes()[..3]);
        d.extend(&(h - 1).to_le_bytes()[..3]);
        webp(b"VP8X", &d)
    }

    fn vp8(w: u16, h: u16) -> Vec<u8> {
        let mut d = vec![0x10, 0, 0, 0x9d, 0x01, 0x2a];
        d.extend(w.to_le_bytes());
        d.extend(h.to_le_bytes());
        webp(b"VP8 ", &d)
    }

    fn vp8l(w: u32, h: u32) -> Vec<u8> {
        let mut d = vec![0x2f];
        d.extend(((w - 1) | (h - 1) << 14).to_le_bytes());
        webp(b"VP8L", &d)
    }

    #[test]
    fn pictures_up_to_2048_a_side_pass_in_every_kind() {
        assert_eq!(check_bytes("a.png", &png(2048, 2048, 13)), Ok(Kind::Png));
        for bytes in [vp8x(2048, 2048), vp8(2048, 1), vp8l(1, 2048)] {
            assert_eq!(check_bytes("a.webp", &bytes), Ok(Kind::Webp));
        }
        let built_in = PUBLIC.get_dir("widgets/images").unwrap();
        for file in built_in.files() {
            let name = file.path().file_name().unwrap().to_str().unwrap();
            if Kind::of_name(name).is_some() {
                assert_eq!(check_bytes(name, file.contents()), Ok(Kind::Webp), "{name}");
            }
        }
    }

    #[test]
    fn a_small_file_naming_a_huge_picture_is_refused_with_its_size() {
        let huge = png(30_000, 30_000, 13);
        assert!(huge.len() < 64);
        assert_eq!(
            check_bytes("skin.png", &huge),
            Err("skin.png: picture is 30000 x 30000; at most 2048 a side".into())
        );
        for (bytes, size) in [
            (vp8x(16_000, 16_000), "16000 x 16000"),
            (vp8x(2049, 1), "2049 x 1"),
            (vp8(1, 16_383), "1 x 16383"),
            (vp8l(16_384, 16_384), "16384 x 16384"),
        ] {
            assert_eq!(
                check_bytes("skin.webp", &bytes),
                Err(format!("skin.webp: picture is {size}; at most 2048 a side"))
            );
        }
    }

    #[test]
    fn a_header_that_cannot_be_read_is_refused() {
        let unreadable = |kind: &str| {
            Err(format!(
                "p.{kind}: its {} header cannot be read",
                if kind == "png" { "PNG" } else { "WebP" }
            ))
        };
        let good_png = png(16, 16, 13);
        for cut in [8, 12, 16, 20, 23] {
            assert_eq!(
                check_bytes("p.png", &good_png[..cut]),
                unreadable("png"),
                "{cut}"
            );
        }
        for len in [0, 12, 14, u32::MAX] {
            assert_eq!(
                check_bytes("p.png", &png(16, 16, len)),
                unreadable("png"),
                "{len}"
            );
        }
        let mut not_first = png(16, 16, 13);
        not_first[12..16].copy_from_slice(b"tEXt");
        assert_eq!(check_bytes("p.png", &not_first), unreadable("png"));
        assert_eq!(check_bytes("p.png", &png(0, 16, 13)), unreadable("png"));

        for good in [vp8x(16, 16), vp8(16, 16), vp8l(16, 16)] {
            for cut in 12..good.len() {
                assert_eq!(
                    check_bytes("p.webp", &good[..cut]),
                    unreadable("webp"),
                    "{cut}"
                );
            }
            // A chunk length past the end of the file, or too short for the fields read.
            for len in [u32::MAX, good.len() as u32, 4] {
                let mut lying = good.clone();
                lying[16..20].copy_from_slice(&len.to_le_bytes());
                assert_eq!(check_bytes("p.webp", &lying), unreadable("webp"), "{len}");
            }
        }
        let mut inter = vp8(16, 16);
        inter[20] |= 1;
        assert_eq!(check_bytes("p.webp", &inter), unreadable("webp"));
        let mut no_start = vp8(16, 16);
        no_start[23] = 0;
        assert_eq!(check_bytes("p.webp", &no_start), unreadable("webp"));
        let mut no_signature = vp8l(16, 16);
        no_signature[20] = 0;
        assert_eq!(check_bytes("p.webp", &no_signature), unreadable("webp"));
        assert_eq!(
            check_bytes("p.webp", &webp(b"ALPH", &[0; 16])),
            unreadable("webp")
        );
        assert_eq!(check_bytes("p.webp", &vp8(0, 16)), unreadable("webp"));
    }
}
