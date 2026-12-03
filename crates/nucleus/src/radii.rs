//! Measured rms charge radii and consistent nucleon-center calibration.
use crate::nuclide::Nuclide;
use bevy_math::DVec3;
use physbox_common::linear::Motion;
/// Proton: CODATA2022; neutron: PDG2025. The neutron charge moment is not a size squared.
pub const PROTON_RMS: f64 = 0.84075;
pub const NEUTRON_R2: f64 = -0.1155;
/// Radius and data source in femtometers, not the visible shell radius.
#[derive(Clone, Copy)]
pub struct Radius {
    pub rms: f64,
    pub measured: bool,
    pub uncertainty: f64,
}
pub fn charge_radius(n: Nuclide) -> Radius {
    let r = match (n.z, n.a) {
        (1, 1) => PROTON_RMS,
        (1, 2) => 2.12778,
        (1, 3) => 1.7591,
        (2, 3) => 1.9661,
        (2, 4) => 1.6785,
        (2, 6) => 2.0660,
        (2, 8) => 1.9239,
        (3, 6) => 2.5890,
        (3, 7) => 2.4440,
        (3, 8) => 2.3390,
        (3, 9) => 2.2450,
        (3, 11) => 2.4820,
        (4, 9) => 2.5190,
        (5, 10) => 2.4277,
        (5, 11) => 2.4060,
        (6, 12) => 2.4702,
        (6, 13) => 2.4614,
        (6, 14) => 2.5025,
        (7, 14) => 2.5582,
        (7, 15) => 2.6058,
        (8, 16) => 2.6991,
        (8, 17) => 2.6932,
        (8, 18) => 2.7726,
        (9, 19) => 2.8976,
        (10, 20) => 3.0055,
        (10, 21) => 2.9695,
        (10, 22) => 2.9525,
        _ => {
            return Radius {
                rms: ((0.93 * (n.a as f64).cbrt()).powi(2) + PROTON_RMS.powi(2)).sqrt(),
                measured: false,
                uncertainty: 0.0,
            };
        }
    };
    let uncertainty = match (n.z, n.a) {
        (1, 1) => 0.00064,
        (1, 2) => 0.00027,
        (1, 3) => 0.0363,
        (2, 3) => 0.0030,
        (2, 4) => 0.0021,
        (2, 6) => 0.0111,
        (2, 8) => 0.0306,
        (3, 6) => 0.039,
        (3, 7) => 0.042,
        (3, 8) => 0.044,
        (3, 9) => 0.046,
        (3, 11) => 0.043,
        (4, 9) => 0.012,
        (5, 10) => 0.0499,
        (5, 11) => 0.0294,
        (6, 12) => 0.0022,
        (6, 13) => 0.0034,
        (6, 14) => 0.0087,
        (7, 14) => 0.007,
        (7, 15) => 0.008,
        (8, 16) => 0.0052,
        (8, 17) => 0.0075,
        (8, 18) => 0.0056,
        (9, 19) => 0.0025,
        (10, 20) => 0.0021,
        (10, 21) => 0.0033,
        (10, 22) => 0.004,
        _ => 0.0,
    };
    Radius {
        rms: r,
        measured: true,
        uncertainty,
    }
}
/// Calibrate second moments of the charge distribution:
/// Rch² = <rp_centres²> + Rp² + (N/Z) Rn².
/// This constrains the illustration's scale; it does not solve the nuclear problem.
/// Include the scale derivative in velocities so traces stay attached to clouds.
pub fn calibrate(n: Nuclide, raw: &[(bool, Motion)]) -> Vec<(bool, Motion)> {
    if n.a == 1 {
        return vec![(true, Motion::stationary(DVec3::ZERO))];
    }
    let target = (charge_radius(n).rms.powi(2)
        - PROTON_RMS.powi(2)
        - (n.a - n.z) as f64 / n.z as f64 * NEUTRON_R2)
        .max(0.01);
    let mean = raw
        .iter()
        .filter(|(p, _)| *p)
        .map(|(_, m)| m.position.length_squared())
        .sum::<f64>()
        / n.z as f64;
    let rate = raw
        .iter()
        .filter(|(p, _)| *p)
        .map(|(_, m)| m.position.dot(m.velocity))
        .sum::<f64>()
        / n.z as f64;
    let scale = (target / mean.max(1e-12)).sqrt();
    let derivative = -scale * rate / mean.max(1e-12);
    raw.iter()
        .map(|(p, m)| {
            (
                *p,
                Motion {
                    position: m.position * scale,
                    velocity: m.velocity * scale + m.position * derivative,
                },
            )
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calibrated_charge_rms_matches_empirical_values() {
        for z in 1..=10 {
            for a in Nuclide::isotopes(z) {
                let n = Nuclide { z, a };
                let sim = crate::embedded::NuclearStructure::new(z as usize, a as usize);
                let points = calibrate(n, &sim.nucleons());
                let r2 = points
                    .iter()
                    .filter(|(p, _)| *p)
                    .map(|(_, m)| m.position.length_squared())
                    .sum::<f64>()
                    / z as f64;
                let actual = r2 + PROTON_RMS.powi(2) + (a - z) as f64 / z as f64 * NEUTRON_R2;
                assert!(
                    (actual.sqrt() - charge_radius(n).rms).abs() < 1e-9,
                    "{}",
                    n.name()
                );
                assert!(
                    points
                        .iter()
                        .map(|(_, m)| m.position)
                        .sum::<DVec3>()
                        .length()
                        < 1e-8
                );
            }
        }
        assert!(!charge_radius(Nuclide { z: 1, a: 7 }).measured);
    }
}
