//! Hermitian SU(3) basis: T_a=λ_a/2. RGB labels the basis, not measurable gluon color.
use bevy_egui::egui::Color32;
/// Complex 3×3 matrix indexed by (color, anticolor), storing [Re, Im].
pub type Matrix = [[[f64; 2]; 3]; 3];
/// One of eight traceless generators in Gell-Mann order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gluon(u8);
impl Gluon {
    pub const CARTAN: [Self; 2] = [Self(2), Self(7)];
    pub fn number(self) -> usize {
        self.0 as usize + 1
    }
    pub fn is_diagonal(self) -> bool {
        matches!(self.0, 2 | 7)
    }
    /// Real vertex entry T^a_cc; a zero entry forbids coupling to that color.
    pub fn coupling(self, color: crate::model::ColorCharge) -> f64 {
        self.generator()[color as usize][color as usize][0]
    }
    /// Normalized color states in the chosen Hermitian basis.
    pub fn state_tex(self) -> &'static str {
        [
            r"\frac{r\bar g+g\bar r}{\sqrt{2}}",
            r"\frac{-ir\bar g+ig\bar r}{\sqrt{2}}",
            r"\frac{r\bar r-g\bar g}{\sqrt{2}}",
            r"\frac{r\bar b+b\bar r}{\sqrt{2}}",
            r"\frac{-ir\bar b+ib\bar r}{\sqrt{2}}",
            r"\frac{g\bar b+b\bar g}{\sqrt{2}}",
            r"\frac{-ig\bar b+ib\bar g}{\sqrt{2}}",
            r"\frac{r\bar r+g\bar g-2b\bar b}{\sqrt{6}}",
        ][self.0 as usize]
    }
    pub const ALL: [Self; 8] = [
        Self(0),
        Self(1),
        Self(2),
        Self(3),
        Self(4),
        Self(5),
        Self(6),
        Self(7),
    ];
    /// Standard normalization Tr(T_a T_b)=δ_ab/2, without a singlet component.
    pub fn generator(self) -> Matrix {
        let mut t = [[[0.0; 2]; 3]; 3];
        match self.0 {
            0 | 1 | 3 | 4 | 5 | 6 => {
                let (i, j) = match self.0 {
                    0 | 1 => (0, 1),
                    3 | 4 => (0, 2),
                    _ => (1, 2),
                };
                if matches!(self.0, 1 | 4 | 6) {
                    t[i][j][1] = -0.5;
                    t[j][i][1] = 0.5;
                } else {
                    t[i][j][0] = 0.5;
                    t[j][i][0] = 0.5;
                }
            }
            2 => {
                t[0][0][0] = 0.5;
                t[1][1][0] = -0.5;
            }
            7 => {
                let a = 1.0 / (2.0 * 3.0_f64.sqrt());
                t[0][0][0] = a;
                t[1][1][0] = a;
                t[2][2][0] = -2.0 * a;
            }
            _ => unreachable!(),
        }
        t
    }
    /// Coefficients of normalized |g_a>=√2 Σ(T_a)_ij |i j̄>.
    pub fn state(self) -> Matrix {
        self.generator()
            .map(|row| row.map(|z| z.map(|v| v * 2.0_f64.sqrt())))
    }
    /// Six RGB color–anticolor blends and two nearly white diagonal-component tints.
    /// These are generator labels: RGB blending does not calculate a quantum superposition.
    pub fn color(self) -> Color32 {
        let [r, g, b] = [
            [250, 90, 177],
            [107, 239, 169],
            [241, 241, 241],
            [255, 154, 104],
            [83, 190, 251],
            [197, 234, 92],
            [168, 121, 246],
            [232, 232, 232],
        ][self.0 as usize];
        Color32::from_rgb(r, g, b)
    }
    /// Reproducible uniform visual-component sampling, not a QCD field-amplitude calculation.
    pub fn sample(index: usize, stream: u32, generation: u32) -> Self {
        let key = (index as u32).wrapping_mul(0x9E3779B9)
            ^ stream.wrapping_mul(0x85EBCA6B)
            ^ generation.wrapping_mul(0xC2B2AE35);
        Self::ALL[((physbox_common::noise::unit_hash(key) * 8.0) as usize).min(7)]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagonal_couplings_and_full_casimir_match_su3() {
        use crate::model::ColorCharge::{Blue, Green, Red};
        let colors = [Red, Green, Blue];
        let [a, b] = Gluon::CARTAN;
        assert_eq!(a.coupling(Blue), 0.0);
        assert_eq!(a.coupling(Red), 0.5);
        assert_eq!(a.coupling(Green), -0.5);
        for (i, &c) in colors.iter().enumerate() {
            for &d in &colors {
                let diagonal = a.coupling(c) * a.coupling(d) + b.coupling(c) * b.coupling(d);
                assert!((diagonal - if c == d { 1.0 / 3.0 } else { -1.0 / 6.0 }).abs() < 1e-14);
            }
            let mut casimir = 0.0;
            for g in Gluon::ALL {
                let t = g.generator();
                for row in t {
                    casimir += row[i][0].powi(2) + row[i][1].powi(2);
                }
            }
            assert!((casimir - 4.0 / 3.0).abs() < 1e-14);
        }
        for g in Gluon::ALL {
            assert!(physbox_common::latex::rasterize(g.state_tex(), 14.0).is_ok());
        }
    }
    #[test]
    fn generators_are_hermitian_traceless_and_orthonormal() {
        for (a, g) in Gluon::ALL.into_iter().enumerate() {
            let t = g.generator();
            let trace = [0, 1, 2].map(|i| t[i][i][0]).iter().sum::<f64>();
            assert!(trace.abs() < 1e-14);
            for (i, row) in t.iter().enumerate() {
                for (j, z) in row.iter().enumerate() {
                    assert_eq!(z[0], t[j][i][0]);
                    assert_eq!(z[1], -t[j][i][1]);
                }
            }
            for (b, h) in Gluon::ALL.into_iter().enumerate() {
                let u = h.generator();
                let mut dot = [0.0; 2];
                for (v, w) in t.iter().flatten().zip(u.iter().flatten()) {
                    dot[0] += v[0] * w[0] + v[1] * w[1];
                    dot[1] += v[0] * w[1] - v[1] * w[0];
                }
                assert!((dot[0] - if a == b { 0.5 } else { 0.0 }).abs() < 1e-14);
                assert!(dot[1].abs() < 1e-14);
            }
            let norm = g
                .state()
                .iter()
                .flatten()
                .map(|z| z[0] * z[0] + z[1] * z[1])
                .sum::<f64>();
            assert!((norm - 1.0).abs() < 1e-14);
        }
    }
    #[test]
    fn first_three_generators_have_the_standard_commutator() {
        let a = Gluon::ALL[0].generator();
        let b = Gluon::ALL[1].generator();
        let c = Gluon::ALL[2].generator();
        for i in 0..3 {
            for j in 0..3 {
                let mut comm = [0.0; 2];
                for k in 0..3 {
                    comm[0] +=
                        a[i][k][0] * b[k][j][0] - a[i][k][1] * b[k][j][1] - b[i][k][0] * a[k][j][0]
                            + b[i][k][1] * a[k][j][1];
                    comm[1] += a[i][k][0] * b[k][j][1] + a[i][k][1] * b[k][j][0]
                        - b[i][k][0] * a[k][j][1]
                        - b[i][k][1] * a[k][j][0];
                }
                assert!((comm[0] + c[i][j][1]).abs() < 1e-14);
                assert!((comm[1] - c[i][j][0]).abs() < 1e-14);
            }
        }
    }

    #[test]
    fn random_palette_covers_the_octet_and_is_stable() {
        let mut counts = [0; 8];
        for i in 0..8192 {
            let g = Gluon::sample(i, 3, 7);
            assert_eq!(g, Gluon::sample(i, 3, 7));
            counts[g.0 as usize] += 1;
        }
        assert!(counts.iter().all(|&n| n > 800 && n < 1250));
        assert!((0..256).any(|i| Gluon::sample(i, 3, 7) != Gluon::sample(i, 3, 8)));
        for (i, g) in Gluon::ALL.into_iter().enumerate() {
            assert!(Gluon::ALL[..i].iter().all(|h| h.color() != g.color()));
        }
    }
}
