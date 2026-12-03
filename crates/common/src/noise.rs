//! Pseudorandom values for procedural animation.

/// Map an integer key to a reproducible value from zero to one.
pub fn unit_hash(mut bits: u32) -> f64 {
    bits = (bits ^ (bits >> 16)).wrapping_mul(0x7FEB_352D);
    bits = (bits ^ (bits >> 15)).wrapping_mul(0x846C_A68B);
    f64::from(bits ^ (bits >> 16)) / f64::from(u32::MAX)
}
