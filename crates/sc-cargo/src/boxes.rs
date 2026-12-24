//! The eight cargo box sizes and their turns.
//!
//! A cell is 1.25 m, the size of a 1 SCU box. Sizes from 1/8 to 32 SCU; from 8 SCU up a box never
//! grows wider or taller than 2 cells, only longer. A 1/8 SCU box is a 0.5 m cube that goes eight
//! to a cell.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A box size. In JSON it is its SCU as a number: `0.125`, `1`, `2`, ... `32`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BoxSize {
    Eighth,
    Scu1,
    Scu2,
    Scu4,
    Scu8,
    Scu16,
    Scu24,
    Scu32,
}

/// A box's length, width and height in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Dims {
    pub l: u32,
    pub w: u32,
    pub h: u32,
}

/// How a box sits in a grid: its extent along the grid's width (`x`), depth (`y`) and height
/// (`z`), in cells. This is the box's orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Extent {
    pub x: u32,
    pub y: u32,
    pub z: u32,
}

impl Extent {
    pub fn cells(&self) -> u32 {
        self.x * self.y * self.z
    }
}

impl BoxSize {
    pub const ALL: [BoxSize; 8] = [
        BoxSize::Eighth,
        BoxSize::Scu1,
        BoxSize::Scu2,
        BoxSize::Scu4,
        BoxSize::Scu8,
        BoxSize::Scu16,
        BoxSize::Scu24,
        BoxSize::Scu32,
    ];

    /// The size in eighths of an SCU, so sums stay whole numbers.
    pub fn eighths(self) -> u32 {
        match self {
            BoxSize::Eighth => 1,
            other => other.whole_scu() * 8,
        }
    }

    /// The SCU as a number (0.125 for the smallest box).
    pub fn scu(self) -> f64 {
        f64::from(self.eighths()) / 8.0
    }

    fn whole_scu(self) -> u32 {
        match self {
            BoxSize::Eighth => 0,
            BoxSize::Scu1 => 1,
            BoxSize::Scu2 => 2,
            BoxSize::Scu4 => 4,
            BoxSize::Scu8 => 8,
            BoxSize::Scu16 => 16,
            BoxSize::Scu24 => 24,
            BoxSize::Scu32 => 32,
        }
    }

    /// The size for a whole number of SCU, if a box comes in it.
    pub fn from_scu(scu: u32) -> Option<BoxSize> {
        BoxSize::ALL
            .into_iter()
            .find(|s| *s != BoxSize::Eighth && s.whole_scu() == scu)
    }

    /// Length, width and height in cells. A 1/8 SCU box takes one cell, shared with up to seven
    /// others of its size.
    pub fn dims(self) -> Dims {
        let (l, w, h) = match self {
            BoxSize::Eighth | BoxSize::Scu1 => (1, 1, 1),
            BoxSize::Scu2 => (2, 1, 1),
            BoxSize::Scu4 => (2, 2, 1),
            BoxSize::Scu8 => (2, 2, 2),
            BoxSize::Scu16 => (4, 2, 2),
            BoxSize::Scu24 => (6, 2, 2),
            BoxSize::Scu32 => (8, 2, 2),
        };
        Dims { l, w, h }
    }

    /// Every distinct way the box can sit, turned on any axis, no taller than `max_height` cells.
    /// Lying flat comes first, then on its side, then on end.
    pub fn orientations(self, max_height: u32) -> Vec<Extent> {
        let Dims { l, w, h } = self.dims();
        let turns = [
            (l, w, h),
            (w, l, h),
            (l, h, w),
            (h, l, w),
            (w, h, l),
            (h, w, l),
        ];
        let mut out: Vec<Extent> = Vec::new();
        for (x, y, z) in turns {
            let e = Extent { x, y, z };
            if z <= max_height && !out.contains(&e) {
                out.push(e);
            }
        }
        out.sort_by_key(|e| e.z);
        out
    }
}

impl Serialize for BoxSize {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            BoxSize::Eighth => s.serialize_f64(0.125),
            other => s.serialize_u32(other.whole_scu()),
        }
    }
}

impl<'de> Deserialize<'de> for BoxSize {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let scu = f64::deserialize(d)?;
        BoxSize::ALL
            .into_iter()
            .find(|s| s.scu() == scu)
            .ok_or_else(|| serde::de::Error::custom(format!("no box of {scu} SCU")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_match_their_cells() {
        for size in BoxSize::ALL.into_iter().skip(1) {
            let d = size.dims();
            assert_eq!(d.l * d.w * d.h * 8, size.eighths(), "{size:?}");
        }
        assert_eq!(BoxSize::Eighth.eighths(), 1);
    }

    #[test]
    fn from_eight_up_only_length_grows() {
        for size in [
            BoxSize::Scu8,
            BoxSize::Scu16,
            BoxSize::Scu24,
            BoxSize::Scu32,
        ] {
            let d = size.dims();
            assert_eq!((d.w, d.h), (2, 2));
        }
    }

    #[test]
    fn a_two_stands_on_end_only_in_a_tall_grid() {
        let low = BoxSize::Scu2.orientations(1);
        assert_eq!(low.len(), 2);
        assert!(low.iter().all(|e| e.z == 1));
        let tall = BoxSize::Scu2.orientations(2);
        assert!(tall.contains(&Extent { x: 1, y: 1, z: 2 }));
        assert_eq!(tall.len(), 3);
    }

    #[test]
    fn a_cube_has_one_orientation() {
        assert_eq!(BoxSize::Scu8.orientations(2).len(), 1);
        assert!(BoxSize::Scu8.orientations(1).is_empty());
    }

    #[test]
    fn a_thirty_two_lies_or_stands_by_grid_height() {
        // Width and height are equal, so lying and on its side are the same: lengthwise or across.
        assert_eq!(BoxSize::Scu32.orientations(2).len(), 2);
        assert!(BoxSize::Scu32.orientations(8).iter().any(|e| e.z == 8));
    }

    #[test]
    fn serialises_as_scu_numbers() {
        let json = serde_json::to_string(&BoxSize::ALL).unwrap();
        assert_eq!(json, "[0.125,1,2,4,8,16,24,32]");
        let back: Vec<BoxSize> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, BoxSize::ALL);
        assert!(serde_json::from_str::<BoxSize>("3").is_err());
    }

    #[test]
    fn data_file_matches_the_code() {
        let file: serde_json::Value =
            serde_json::from_str(include_str!("../../../data/cargo-boxes.json")).unwrap();
        let boxes = file["boxes"].as_array().unwrap();
        assert_eq!(boxes.len(), 8);
        for (size, entry) in BoxSize::ALL.into_iter().zip(boxes) {
            let got: BoxSize = serde_json::from_value(entry["scu"].clone()).unwrap();
            assert_eq!(got, size);
            let cells: Dims = serde_json::from_value(entry["cells"].clone()).unwrap();
            assert_eq!(cells, size.dims());
        }
    }
}
