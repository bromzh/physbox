//! Joint valence-quark samples and hadron carrier banks.

use bevy::math::DVec3;
use physbox_common::cloud::{PacketSamples, Sample, normal};
use rand::{SeedableRng, rngs::StdRng};
use std::sync::LazyLock;

pub const VALENCE_POINTS: usize = 2560;
pub const PACKET_POINTS: usize = 768;
pub const HALO_POINTS: usize = 6400;
const PACKET_SETS: usize = 12;

/// Reproducible offset pairs. Pause freezes their blending phase.
pub struct Samples {
    pub valence: Vec<[Sample; 3]>,
    pub halo: Vec<Sample>,
    pub packets: PacketSamples,
}

pub static SAMPLES: LazyLock<Samples> = LazyLock::new(|| {
    let mut rng = StdRng::seed_from_u64(2903);
    let valence = (0..VALENCE_POINTS)
        .map(|_| {
            let first = relative_offsets(&mut rng);
            let second = relative_offsets(&mut rng);
            std::array::from_fn(|i| Sample {
                first: first[i],
                second: second[i],
            })
        })
        .collect();
    let packets = PacketSamples::new(&mut rng, PACKET_SETS, PACKET_POINTS);
    let halo = (0..HALO_POINTS).map(|_| Sample::normal(&mut rng)).collect();
    Samples {
        valence,
        halo,
        packets,
    }
});

/// Project onto relative coordinates with unit marginal variance.
fn relative_offsets(rng: &mut StdRng) -> [DVec3; 3] {
    let offsets = [normal(rng), normal(rng), normal(rng)];
    let center = offsets.iter().sum::<DVec3>() / 3.0;
    offsets.map(|offset| (offset - center) * 1.5_f64.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;
    use physbox_common::cloud::SampleAnimation;

    /// Joint samples preserve center of mass and each specified marginal width.
    #[test]
    fn valence_samples_have_fixed_center_of_mass_and_unit_variance() {
        for time in [0.0, 0.63, 2.21] {
            let animation = SampleAnimation::new(time);
            let mut variance = [DVec3::ZERO; 3];
            for (index, samples) in SAMPLES.valence.iter().enumerate() {
                let phase = animation.phase(index);
                let offsets = samples.map(|sample| sample.offset(phase));
                assert!(offsets.iter().sum::<DVec3>().length() < 1e-14);
                for (accumulated, offset) in variance.iter_mut().zip(offsets) {
                    *accumulated += offset * offset;
                }
            }
            for value in variance {
                let mean = value / VALENCE_POINTS as f64;
                assert!((mean - DVec3::ONE).abs().max_element() < 0.08);
            }
        }
    }

    /// A sample moves even at a fixed center and is replaced after fading.
    #[test]
    fn samples_drift_and_fade_between_observations() {
        let at = |time| SampleAnimation::new(time).phase(0);
        let sample = SAMPLES.packets.packet(0)[0];
        assert_eq!(at(0.0).opacity, 0.0);
        assert!(at(0.12).opacity > 0.0 && at(0.12).opacity < 1.0);
        assert_eq!(at(0.6).opacity, 1.0);
        assert!(sample.offset(at(0.6)).distance(sample.offset(at(1.2))) > 0.1);
        assert_eq!(at(1.85).opacity, 0.0);
        assert!(at(1.94).opacity < 0.04);
        assert!(sample.offset(at(0.6)).distance(sample.offset(at(2.53))) > 0.1);
    }
}
