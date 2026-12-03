//! H–Li catalog from NUBASE2020 and representative Be–Ar isotopes.

/// Nuclide; Z also sets the neutral atom's electron count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nuclide {
    pub z: u8,
    pub a: u8,
}

impl Default for Nuclide {
    fn default() -> Self {
        Self { z: 2, a: 4 }
    }
}
impl Nuclide {
    /// Evaluated ground-state catalog without duplicate isomers.
    pub fn isotopes(z: u8) -> std::ops::RangeInclusive<u8> {
        match z {
            1 => 1..=7,
            2 => 3..=10,
            3 => 3..=13,
            4 => 9..=9,
            5 => 10..=11,
            6 => 12..=14,
            7 => 14..=15,
            8 => 16..=18,
            9 => 19..=19,
            10 => 20..=22,
            11 => 23..=23,
            12 => 24..=26,
            13 => 27..=27,
            14 => 28..=30,
            15 => 31..=31,
            16 => 32..=36,
            17 => 35..=37,
            18 => 36..=40,
            _ => 0..=0,
        }
    }
    /// Validate selections, including preferences loaded from storage.
    pub fn valid(self) -> bool {
        (1..=18).contains(&self.z) && Self::isotopes(self.z).contains(&self.a)
    }
    /// Most abundant isotope for quick element selection.
    pub fn default_mass(z: u8) -> u8 {
        [
            1, 4, 7, 9, 11, 12, 14, 16, 19, 20, 23, 24, 27, 28, 31, 32, 35, 40,
        ][(z - 1) as usize]
    }
    pub fn symbol(self) -> &'static str {
        match self.z {
            1 => "H",
            2 => "He",
            3 => "Li",
            4 => "Be",
            5 => "B",
            6 => "C",
            7 => "N",
            8 => "O",
            9 => "F",
            10 => "Ne",
            11 => "Na",
            12 => "Mg",
            13 => "Al",
            14 => "Si",
            15 => "P",
            16 => "S",
            17 => "Cl",
            18 => "Ar",
            _ => "?",
        }
    }
    pub fn name(self) -> String {
        format!("{}-{}", self.symbol(), self.a)
    }
    pub fn configuration(self) -> &'static str {
        match self.z {
            1 => "1s",
            2 => "1s²",
            3 => "1s² 2s",
            4 => "1s² 2s²",
            5 => "1s² 2s² 2p",
            6 => "1s² 2s² 2p²",
            7 => "1s² 2s² 2p³",
            8 => "1s² 2s² 2p⁴",
            9 => "1s² 2s² 2p⁵",
            10 => "1s² 2s² 2p⁶",
            11 => "[Ne] 3s",
            12 => "[Ne] 3s²",
            13 => "[Ne] 3s² 3p",
            14 => "[Ne] 3s² 3p²",
            15 => "[Ne] 3s² 3p³",
            16 => "[Ne] 3s² 3p⁴",
            17 => "[Ne] 3s² 3p⁵",
            18 => "[Ne] 3s² 3p⁶",
            _ => "?",
        }
    }
    /// Status distinguishes stable atoms, radioactive nuclei and nuclear resonances.
    pub fn status(self) -> &'static str {
        match (self.z, self.a) {
            (6, 14) | (16, 35) | (17, 36) | (18, 37 | 39) => physbox_common::tr!("Radioactive"),
            (4..=18, _) => physbox_common::tr!("Stable"),
            (1, 1..=2) | (2, 3..=4) | (3, 6..=7) => physbox_common::tr!("Stable"),
            (1, 3) | (2, 6 | 8) | (3, 8 | 9 | 11) => physbox_common::tr!("Radioactive"),
            (3, 3) => physbox_common::tr!("Predicted unbound nucleus"),
            _ => physbox_common::tr!("Unbound nuclear resonance"),
        }
    }
    pub fn resonance(self) -> bool {
        self.z < 4
            && !matches!(
                (self.z, self.a),
                (1, 1..=3) | (2, 3 | 4 | 6 | 8) | (3, 6..=9 | 11)
            )
    }
}
