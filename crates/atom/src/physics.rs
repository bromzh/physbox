//! Analytic nonrelativistic hydrogen core in the full n <= 5 basis.
//! Lengths are in a₀, energies in hartree and time in atomic units.
//! `Wave` stores amplitudes, `Field` accelerates point evaluation, `Model` caches transitions/CDFs.
//! The proton is fixed; recombination, fine structure and two-photon decay are not calculated.

use bevy::math::DVec3;
use num_complex::Complex64 as C;
use physbox_common::linear::rotate_z;
use rand::{Rng, SeedableRng, rngs::StdRng};
use std::f64::consts::PI;

/// Atomic time unit in seconds.
pub const AU_SECONDS: f64 = 2.418_884_326_586_4e-17;
/// One hartree in electronvolts.
pub const HARTREE_EV: f64 = 27.211_386_245_988;
/// Free-cloud/base-cube half-size in Bohr radii a₀.
pub const HALF_BOX: f64 = 16.0;
/// Maximum principal quantum number supported by the analytic basis.
pub const MAX_N: usize = 5;
/// Spinless state count: sum of n² for n from 1 to MAX_N.
pub const N_STATES: usize = MAX_N * (MAX_N + 1) * (2 * MAX_N + 1) / 6;
/// Letter names of all supported orbital subshells.
pub const ORBITAL_NAMES: [&str; MAX_N] = ["s", "p", "d", "f", "g"];
/// Probability-current definition for the same wavefunction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurrentModel {
    Schrodinger,
    Pauli,
}

/// Quantum numbers of one spinless Coulomb eigenstate.
/// State order provides shared amplitude/transition-table indexing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    /// Principal quantum number from 1 to MAX_N (currently 5).
    pub n: usize,
    /// Orbital quantum number: 0 <= l < n (s, p, d, f, g).
    pub l: usize,
    /// Orbital angular-momentum projection: -l..=l.
    pub m: i32,
}
impl State {
    pub const GROUND: Self = Self { n: 1, l: 0, m: 0 };
    /// Create a valid state: `1 <= n <= 5`, `l < n`, `abs(m) <= l`.
    /// Violating these conditions is a caller error and panics.
    pub fn new(n: usize, l: usize, m: i32) -> Self {
        assert!((1..=MAX_N).contains(&n) && l < n && m.unsigned_abs() as usize <= l);
        Self { n, l, m }
    }
    /// Map `(n,l,m)` to index 0..54, ordered first by n, then l, then m.
    /// The index must agree across `Wave::c`, transition matrices and rate arrays.
    pub fn index(self) -> usize {
        (self.n - 1) * self.n * (2 * self.n - 1) / 6
            + self.l * self.l
            + (self.m + self.l as i32) as usize
    }
    /// Return energy `-1/(2 n²)` in hartree for a fixed proton.
    pub fn energy(self) -> f64 {
        -0.5 / (self.n * self.n) as f64
    }
    /// Format a short level/magnetic-number label for the UI.
    pub fn label(self) -> String {
        format!("{}{}  m={:+}", self.n, ORBITAL_NAMES[self.l], self.m)
    }
    /// Cartesian index for standard real p/d orbitals.
    pub fn real_subscript(self, sine: bool) -> Option<&'static str> {
        match (self.l, self.m.abs(), sine) {
            (1, 0, _) => Some("z"),
            (1, 1, false) => Some("x"),
            (1, 1, true) => Some("y"),
            (2, 0, _) => Some("z²"),
            (2, 1, false) => Some("xz"),
            (2, 1, true) => Some("yz"),
            (2, 2, false) => Some("x²−y²"),
            (2, 2, true) => Some("xy"),
            _ => None,
        }
    }
    /// Plain-text real-shape label for tooltips and fallback rendering.
    pub fn real_label(self, sine: bool) -> String {
        let name = format!("{}{}", self.n, ORBITAL_NAMES[self.l]);
        if let Some(index) = self.real_subscript(sine) {
            format!("{name}_{index}")
        } else if self.m == 0 {
            name
        } else {
            let harmonic = if sine { "sin" } else { "cos" };
            format!("{name} ({harmonic}, |m|={})", self.m.abs())
        }
    }
    /// Enumerate all 55 states up to n=5 in index order.
    pub fn all() -> Vec<Self> {
        (1..=MAX_N)
            .flat_map(|n| {
                (0..n).flat_map(move |l| (-(l as i32)..=l as i32).map(move |m| Self { n, l, m }))
            })
            .collect()
    }
    /// Return regular factor `f(r)` and its derivative, with `R_nl(r)=r^l f(r)`.
    /// Radius is in a₀; the factor includes normalization, exponential and Laguerre polynomial.
    /// This is not R itself: the r power is already included in `solid`.
    pub fn radial(self, r: f64) -> (f64, f64) {
        let n = self.n as f64;
        let x = 2.0 * r / n;
        let k = self.n - self.l - 1;
        let a = 2 * self.l + 1;
        let norm =
            ((2.0 / n).powi(3) * factorial(k) / (2.0 * n * factorial(self.n + self.l))).sqrt();
        let l = laguerre(k, a, x);
        let dl = if k == 0 {
            0.0
        } else {
            -laguerre(k - 1, a + 1, x) * 2.0 / n
        };
        let factor = norm * (2.0 / n).powi(self.l as i32) * (-r / n).exp();
        // R(r) = r^l f(r); f is regular even at r=0.
        (factor * l, factor * (dl - l / n))
    }
    /// Evaluate a complex orbital and three Cartesian derivatives at a point in a₀.
    /// The direct path is the reference for optimized `Field` verification.
    pub fn evaluate(self, p: DVec3) -> (C, [C; 3]) {
        let solid = solid(self.l, self.m, p);
        let r = p.length();
        let (f, df) = self.radial(r);
        let unit = if r > 1e-14 { p / r } else { DVec3::ZERO };
        (
            solid.v * f,
            std::array::from_fn(|i| solid.g[i] * f + solid.v * (df * unit[i])),
        )
    }
}
/// Calculate n! for small integer arguments; return 1 for zero.
fn factorial(n: usize) -> f64 {
    (1..=n).map(|k| k as f64).product()
}
/// Evaluate generalized `L_k^a(x)` using a three-term recurrence.
fn laguerre(k: usize, a: usize, x: f64) -> f64 {
    if k == 0 {
        return 1.0;
    }
    let mut prev = 1.0;
    let mut value = 1.0 + a as f64 - x;
    for i in 2..=k {
        let next =
            ((2 * i - 1 + a) as f64 - x) * value / i as f64 - (i - 1 + a) as f64 * prev / i as f64;
        prev = value;
        value = next;
    }
    value
}

/// Solid spherical harmonic `r^l Y_lm` and its analytic gradient.
/// The polynomial avoids spherical-coordinate singularities on the Z axis.
#[derive(Clone, Copy)]
struct Jet {
    /// Complex angular-polynomial value.
    v: C,
    /// Its analytic x/y/z derivatives.
    g: [C; 3],
}
/// Evaluate Cartesian `r^l Y_lm` polynomials/derivatives for l=0..4.
/// Negative m uses conjugation with the Condon–Shortley phase `(-1)^m`.
#[inline]
fn solid(l: usize, m: i32, p: DVec3) -> Jet {
    let w = C::new(p.x, p.y);
    let x = p.x;
    let y = p.y;
    let z = p.z;
    let (v, g, k) = match (l, m.unsigned_abs()) {
        (0, 0) => (C::ONE, [C::ZERO; 3], 1.0 / (4.0 * PI).sqrt()),
        (1, 0) => (
            C::new(z, 0.0),
            [C::ZERO, C::ZERO, C::ONE],
            (3.0 / (4.0 * PI)).sqrt(),
        ),
        (1, 1) => (w, [C::ONE, C::I, C::ZERO], -(3.0 / (8.0 * PI)).sqrt()),
        (2, 0) => (
            C::new(2.0 * z * z - x * x - y * y, 0.0),
            [
                C::new(-2.0 * x, 0.0),
                C::new(-2.0 * y, 0.0),
                C::new(4.0 * z, 0.0),
            ],
            (5.0 / (16.0 * PI)).sqrt(),
        ),
        (2, 1) => (
            z * w,
            [C::new(z, 0.0), C::I * z, w],
            -(15.0 / (8.0 * PI)).sqrt(),
        ),
        (2, 2) => (
            w * w,
            [2.0 * w, 2.0 * C::I * w, C::ZERO],
            (15.0 / (32.0 * PI)).sqrt(),
        ),
        (3, 0) => (
            C::new(z * (2.0 * z * z - 3.0 * x * x - 3.0 * y * y), 0.0),
            [
                C::new(-6.0 * x * z, 0.0),
                C::new(-6.0 * y * z, 0.0),
                C::new(6.0 * z * z - 3.0 * x * x - 3.0 * y * y, 0.0),
            ],
            (7.0 / (16.0 * PI)).sqrt(),
        ),
        (3, 1) => {
            let q = 4.0 * z * z - x * x - y * y;
            (
                w * q,
                [
                    C::new(q, 0.0) - 2.0 * x * w,
                    C::I * q - 2.0 * y * w,
                    8.0 * z * w,
                ],
                -(21.0 / (64.0 * PI)).sqrt(),
            )
        }
        (3, 2) => (
            z * w * w,
            [2.0 * z * w, 2.0 * z * C::I * w, w * w],
            (105.0 / (32.0 * PI)).sqrt(),
        ),
        (3, 3) => (
            w * w * w,
            [3.0 * w * w, 3.0 * C::I * w * w, C::ZERO],
            -(35.0 / (64.0 * PI)).sqrt(),
        ),
        // g subshell: Cartesian r⁴Y₄ₘ derived from P₄(z/r) derivatives.
        // Explicit gradients remain regular on-axis without numerical differences.
        (4, 0) => {
            let t = x * x + y * y;
            (
                C::new(8.0 * z.powi(4) - 24.0 * z * z * t + 3.0 * t * t, 0.0),
                [
                    C::new(12.0 * x * (t - 4.0 * z * z), 0.0),
                    C::new(12.0 * y * (t - 4.0 * z * z), 0.0),
                    C::new(32.0 * z.powi(3) - 48.0 * z * t, 0.0),
                ],
                (9.0 / (256.0 * PI)).sqrt(),
            )
        }
        (4, 1) => {
            let t = x * x + y * y;
            let q = z * (4.0 * z * z - 3.0 * t);
            (
                w * q,
                [
                    C::new(q, 0.0) - 6.0 * x * z * w,
                    C::I * q - 6.0 * y * z * w,
                    w * (12.0 * z * z - 3.0 * t),
                ],
                -(45.0 / (64.0 * PI)).sqrt(),
            )
        }
        (4, 2) => {
            let q = 6.0 * z * z - x * x - y * y;
            (
                w * w * q,
                [
                    2.0 * w * q - 2.0 * x * w * w,
                    2.0 * C::I * w * q - 2.0 * y * w * w,
                    12.0 * z * w * w,
                ],
                (45.0 / (128.0 * PI)).sqrt(),
            )
        }
        (4, 3) => (
            z * w * w * w,
            [3.0 * z * w * w, 3.0 * z * C::I * w * w, w * w * w],
            -(315.0 / (64.0 * PI)).sqrt(),
        ),
        (4, 4) => (
            w * w * w * w,
            [4.0 * w * w * w, 4.0 * C::I * w * w * w, C::ZERO],
            (315.0 / (512.0 * PI)).sqrt(),
        ),
        _ => unreachable!(),
    };
    let sign = if m < 0 && m % 2 != 0 { -k } else { k };
    if m < 0 {
        Jet {
            v: v.conj() * sign,
            g: g.map(|v| v.conj() * sign),
        }
    } else {
        Jet {
            v: v * k,
            g: g.map(|v| v * k),
        }
    }
}

/// Precomputed orbital parameters for repeated cloud evaluation.
/// Polynomial coefficients already include normalization and `x=2r/n` substitution.
#[derive(Clone)]
struct Basis {
    /// Cached orbital quantum numbers.
    state: State,
    /// Inverse n for the exp(-r/n) exponential.
    inv_n: f64,
    /// Regular radial-polynomial coefficients in ascending powers of r.
    polynomial: [f64; MAX_N],
}
impl Basis {
    /// Expand Laguerre into powers of r once and store the coefficients.
    fn new(state: State) -> Self {
        let n = state.n as f64;
        let k = state.n - state.l - 1;
        let alpha = 2 * state.l + 1;
        let norm = ((2.0 / n).powi(3) * factorial(k) / (2.0 * n * factorial(state.n + state.l)))
            .sqrt()
            * (2.0 / n).powi(state.l as i32);
        let mut polynomial = [0.0; MAX_N];
        for (i, c) in polynomial.iter_mut().enumerate().take(k + 1) {
            *c = norm * if i % 2 == 0 { 1.0 } else { -1.0 } * factorial(k + alpha)
                / (factorial(k - i) * factorial(alpha + i) * factorial(i))
                * (2.0 / n).powi(i as i32);
        }
        Self {
            state,
            inv_n: 1.0 / n,
            polynomial,
        }
    }
    /// Evaluate `f(r)` and `df/dr` with Horner's method using stored coefficients.
    #[inline]
    fn radial(&self, r: f64) -> (f64, f64) {
        let a = self.polynomial;
        let poly = (((a[4] * r + a[3]) * r + a[2]) * r + a[1]) * r + a[0];
        let derivative = ((4.0 * a[4] * r + 3.0 * a[3]) * r + 2.0 * a[2]) * r + a[1];
        let e = (-r * self.inv_n).exp();
        (e * poly, e * (derivative - poly * self.inv_n))
    }
    /// Return complex orbital amplitude only when no gradient is required.
    #[inline]
    fn value(&self, p: DVec3) -> C {
        solid(self.state.l, self.state.m, p).v * self.radial(p.length()).0
    }
    /// Return amplitude/gradient, reusing the calculated radius and direction.
    /// `unit` is p/r or zero at the origin.
    #[inline]
    fn evaluate(&self, p: DVec3, r: f64, unit: DVec3) -> (C, [C; 3]) {
        let h = solid(self.state.l, self.state.m, p);
        let (f, df) = self.radial(r);
        (
            h.v * f,
            std::array::from_fn(|i| h.g[i] * f + h.v * (df * unit[i])),
        )
    }
}
/// One evaluation term combining +m and -m orbitals through conjugation.
/// This reduces repeated radial calculations for real orbitals.
struct FieldTerm {
    /// Shared nonnegative-m orbital for the ±m pair.
    basis: Basis,
    /// Coefficient multiplying the direct orbital value.
    direct: C,
    /// Coefficient multiplying its conjugate, already including (-1)^m.
    conjugate: C,
}
/// Prepared ψ/current evaluator for a fixed amplitude set.
/// Create once per step/frame and share immutably among independent point workers.
pub struct Field {
    /// ψ terms after conjugate-orbital merging.
    terms: Vec<FieldTerm>,
    /// Current definition used for field evaluation.
    model: CurrentModel,
    /// Fixed Z-spin sign for Pauli current.
    spin: i32,
}
impl Field {
    /// Cache active-orbital parameters and merge ±m pairs.
    /// `spin` sets the constant Z-spin sign: +1 or -1.
    pub fn new(active: &[(State, C)], model: CurrentModel, spin: i32) -> Self {
        let mut terms: Vec<FieldTerm> = Vec::new();
        for &(state, c) in active {
            let key = State::new(state.n, state.l, state.m.abs());
            let index = if let Some(i) = terms.iter().position(|t| t.basis.state == key) {
                i
            } else {
                terms.push(FieldTerm {
                    basis: Basis::new(key),
                    direct: C::ZERO,
                    conjugate: C::ZERO,
                });
                terms.len() - 1
            };
            if state.m < 0 {
                terms[index].conjugate += c * if state.m % 2 == 0 { 1.0 } else { -1.0 };
            } else {
                terms[index].direct += c;
            }
        }
        Self { terms, model, spin }
    }
    /// Evaluate ψ without current/derivatives for phase coloring.
    #[inline]
    pub fn value(&self, p: DVec3) -> C {
        self.terms
            .iter()
            .map(|t| {
                let v = t.basis.value(p);
                t.direct * v + t.conjugate * v.conj()
            })
            .sum()
    }
    /// Return `(ψ,j)` in atomic units for the chosen current model.
    /// Pauli adds `0.5 * grad(|ψ|²) × <σ>` for constant ±Z spin.
    #[inline]
    pub fn evaluate(&self, p: DVec3) -> (C, DVec3) {
        let r = p.length();
        let unit = if r > 1e-14 { p / r } else { DVec3::ZERO };
        let mut psi = C::ZERO;
        let mut grad = [C::ZERO; 3];
        for t in &self.terms {
            let (v, g) = t.basis.evaluate(p, r, unit);
            psi += t.direct * v + t.conjugate * v.conj();
            for i in 0..3 {
                grad[i] += t.direct * g[i] + t.conjugate * g[i].conj();
            }
        }
        let orbital = DVec3::from_array(grad.map(|g| (psi.conj() * g).im));
        let spin = if self.model == CurrentModel::Pauli {
            0.5 * DVec3::from_array(grad.map(|g| 2.0 * (psi.conj() * g).re))
                .cross(DVec3::Z * f64::from(self.spin))
        } else {
            DVec3::ZERO
        };
        (psi, orbital + spin)
    }
}

/// Pure quantum state: complex amplitudes in a finite hydrogen basis.
/// Squared magnitudes of normalized amplitudes give level populations.
#[derive(Clone, Copy, Debug)]
pub struct Wave {
    /// Complex amplitudes in State::index order; squared norm gives level population.
    pub c: [C; N_STATES],
}
impl Wave {
    /// Return a real-state shape up to an overall phase.
    /// The second value selects the sine rather than cosine combination of ±m.
    pub fn real_form(self) -> Option<(State, bool)> {
        if let Some(state) = self.pure_state() {
            return (state.m == 0).then_some((state, false));
        }
        let active = self.active();
        let [(a, _), (b, _)] = active.as_slice() else {
            return None;
        };
        if a.n != b.n || a.l != b.l || a.m != -b.m {
            return None;
        }
        let ratio = self.c[b.index()] / self.c[a.index()];
        let sign = if b.m % 2 == 0 { 1.0 } else { -1.0 };
        if (ratio - C::new(sign, 0.0)).norm() < 1e-9 {
            Some((*b, false))
        } else if (ratio + C::new(sign, 0.0)).norm() < 1e-9 {
            Some((*b, true))
        } else {
            None
        }
    }

    /// Plain-text orbital label for fallback rendering.
    pub fn label(self) -> String {
        if let Some((state, sine)) = self.real_form() {
            return state.real_label(sine);
        }
        self.pure_state()
            .map_or_else(|| physbox_common::tr!("Superposition").into(), State::label)
    }
    /// Prepare a normalized real combination of +m and -m.
    /// `sine=false` selects cosine, `sine=true` sine; m=0 retains a single state.
    /// Its Schrödinger current is zero, but Pauli spin current may be nonzero.
    pub fn real_orbital(s: State, sine: bool) -> Self {
        if s.m == 0 {
            return Self::pure(s);
        }
        let a = State::new(s.n, s.l, s.m.abs());
        let b = State::new(s.n, s.l, -s.m.abs());
        let mut w = Self::coherent(a, b);
        if a.m % 2 != 0 {
            w.c[a.index()] *= -1.0;
        }
        if sine {
            w.c[a.index()] *= -C::I;
            w.c[b.index()] *= C::I;
        }
        w
    }
    /// Prepare one eigenstate with unit amplitude.
    pub fn pure(s: State) -> Self {
        let mut c = [C::ZERO; N_STATES];
        c[s.index()] = C::ONE;
        Self { c }
    }
    /// Prepare the hydrogen 1s ground state.
    pub fn ground() -> Self {
        Self::pure(State::GROUND)
    }
    /// Prepare `(a+b)/sqrt(2)` with equal initial phases.
    /// If a equals b, return one normalized eigenstate.
    pub fn coherent(a: State, b: State) -> Self {
        if a == b {
            return Self::pure(a);
        }
        let mut w = Self::pure(a);
        w.c[a.index()] = C::new(0.5_f64.sqrt(), 0.0);
        w.c[b.index()] = C::new(0.5_f64.sqrt(), 0.0);
        w
    }
    /// Keep components with population above 1e-24 to avoid negligible terms.
    pub fn active(self) -> Vec<(State, C)> {
        State::all()
            .into_iter()
            .filter_map(|s| {
                let c = self.c[s.index()];
                (c.norm_sqr() > 1e-24).then_some((s, c))
            })
            .collect()
    }
    /// Return the most populated level for UI hints.
    /// This selection is not a measurement and does not change amplitudes.
    pub fn dominant(self) -> State {
        self.active()
            .into_iter()
            .max_by(|a, b| a.1.norm_sqr().total_cmp(&b.1.norm_sqr()))
            .unwrap()
            .0
    }
    /// Recognize a nearly pure eigenstate with population above `1-1e-10`.
    pub fn pure_state(self) -> Option<State> {
        let s = self.dominant();
        (self.c[s.index()].norm_sqr() > 1.0 - 1e-10).then_some(s)
    }
    /// Choose observation half-width in a₀ from the maximum active n.
    /// This is the visible cube size, not potential walls or camera scale.
    pub fn extent(self) -> f64 {
        self.active()
            .iter()
            .map(|(s, _)| 4.0 * (s.n * s.n) as f64)
            .fold(HALF_BOX, f64::max)
    }
    /// Calculate mean state energy in hartree from level populations.
    pub fn energy(self) -> f64 {
        self.active()
            .iter()
            .map(|(s, c)| s.energy() * c.norm_sqr())
            .sum()
    }
    /// Normalize a nonzero amplitude vector while preserving relative phases.
    pub fn normalize(&mut self) {
        let n = self.c.iter().map(|c| c.norm_sqr()).sum::<f64>().sqrt();
        if n > 0.0 {
            self.c.iter_mut().for_each(|c| *c /= n);
        }
    }
    /// Advance amplitudes by dt atomic time units between jumps.
    /// Without vacuum only phases change; vacuum adds conditional `exp(-Γ dt/2)` damping.
    /// Remove the shared 1s phase after normalization; jump selection happens externally.
    pub fn evolve(&mut self, dt: f64, rates: &[f64; N_STATES], vacuum: bool) {
        for s in State::all() {
            let i = s.index();
            self.c[i] *= C::from_polar(
                if vacuum {
                    (-0.5 * rates[i] * dt).exp()
                } else {
                    1.0
                },
                -(s.energy() + 0.5) * dt,
            );
        }
        self.normalize();
    }
    /// Reference ψ/Schrödinger-current evaluation for physics tests.
    #[cfg(test)]
    pub fn evaluate(self, p: DVec3) -> (C, DVec3) {
        evaluate_active(&self.active(), p)
    }
}
/// Schrödinger-current reference helper for active-component lists in tests.
#[cfg(test)]
pub fn evaluate_active(active: &[(State, C)], p: DVec3) -> (C, DVec3) {
    evaluate_current(active, p, CurrentModel::Schrodinger, 1)
}
/// Directly calculate ψ, its gradient and current to verify the optimized field.
/// Coordinates/current are in atomic units; the Pauli spinor is spatially constant:
/// `j_P = Im(ψ* grad ψ) + 0.5 grad(|ψ|²) × (spin * e_z)`.
pub fn evaluate_current(
    active: &[(State, C)],
    p: DVec3,
    model: CurrentModel,
    spin: i32,
) -> (C, DVec3) {
    let mut psi = C::ZERO;
    let mut grad = [C::ZERO; 3];
    for (s, c) in active {
        let (v, g) = s.evaluate(p);
        psi += c * v;
        for i in 0..3 {
            grad[i] += c * g[i];
        }
    }
    let orbital = DVec3::from_array(grad.map(|g| (psi.conj() * g).im));
    let spin_current = if model == CurrentModel::Pauli {
        let gradient_rho = DVec3::from_array(grad.map(|g| 2.0 * (psi.conj() * g).re));
        0.5 * gradient_rho.cross(DVec3::Z * f64::from(spin))
    } else {
        DVec3::ZERO
    };
    (psi, orbital + spin_current)
}

/// Calculate eigenstate azimuthal velocity `dφ/dt` for the chosen current.
/// With fixed ±Z spin it is constant along a circle of fixed r and z.
/// Return zero on-axis and at numerically vanishing density for stability.
pub fn stationary_omega(p: DVec3, state: State, model: CurrentModel, spin: i32) -> f64 {
    let r2 = p.x * p.x + p.y * p.y;
    if r2 < 1e-24 {
        return 0.0;
    }
    if model == CurrentModel::Schrodinger {
        return f64::from(state.m) / r2;
    }
    let (psi, j) = evaluate_current(&[(state, C::ONE)], p, model, spin);
    if psi.norm_sqr() < 1e-28 {
        return 0.0;
    }
    (p.x * j.y - p.y * j.x) / (r2 * psi.norm_sqr())
}
/// Exactly transport an eigenstate point on a circle by dt atomic transport units.
/// Negative dt reconstructs short traces backward in time.
pub fn advect_stationary(p: DVec3, state: State, dt: f64, model: CurrentModel, spin: i32) -> DVec3 {
    if model == CurrentModel::Schrodinger {
        return advect_eigen(p, state.m, dt);
    }
    let angle = (stationary_omega(p, state, model, spin) * dt).rem_euclid(2.0 * PI);
    rotate_z(p, angle)
}

/// Shared hydrogen tables: states, dipole elements, E1 rates and radial CDFs.
/// Build once, then reuse immutably for dynamics and parallel sampling.
pub struct Model {
    /// Full state list in index order.
    pub states: Vec<State>,
    /// Total spontaneous E1 decay rates in inverse atomic time units.
    pub rates: [f64; N_STATES],
    /// Partial decay rates: first index is initial, second is final level.
    pub decay: [[f64; N_STATES]; N_STATES],
    /// Dipole matrix elements in atomic units; weights/rates use their squares.
    pub dipole: [[f64; N_STATES]; N_STATES],
    /// r²|R_nl|² integral tables for inverse radius sampling, shared by all m.
    radial_cdf: Vec<Vec<f64>>,
}
impl Model {
    /// Breadth-first search finds an E1 route with the fewest photons.
    /// Include absorption/stimulated emission but exclude zero energy differences.
    /// The path includes initial/final levels; random branches require later recalculation.
    pub fn photon_path(&self, from: State, target: State) -> Option<Vec<State>> {
        let mut parent = [None; N_STATES];
        let mut visited = [false; N_STATES];
        let mut queue = std::collections::VecDeque::from([from]);
        visited[from.index()] = true;
        while let Some(a) = queue.pop_front() {
            if a == target {
                let mut path = vec![a];
                while let Some(p) = parent[path.last().unwrap().index()] {
                    path.push(p);
                }
                path.reverse();
                return Some(path);
            }
            for &b in &self.states {
                if a.n != b.n
                    && self.dipole[a.index()][b.index()].abs() > 1e-8
                    && !visited[b.index()]
                {
                    visited[b.index()] = true;
                    parent[b.index()] = Some(a);
                    queue.push_back(b);
                }
            }
        }
        None
    }

    /// Calculate dipole matrix elements by quadrature and total decay rates.
    /// Tabulate radial CDFs every 0.02 a₀ up to 320 a₀ for resampling.
    /// E1 transitions only; two-photon 2s decay is not in these tables.
    pub fn new() -> Self {
        let states = State::all();
        let mut dipole = [[0.0; N_STATES]; N_STATES];
        let mut decay = dipole;
        let mut rates = [0.0; N_STATES];
        let radial_quadrature = gauss_legendre(128, 0.0, 320.0);
        let angular_quadrature = gauss_legendre(24, -1.0, 1.0);
        for &a in &states {
            for &b in &states {
                if a.l.abs_diff(b.l) != 1 || (a.m - b.m).abs() > 1 {
                    continue;
                }
                let radial: f64 = radial_quadrature
                    .iter()
                    .map(|&(r, w)| {
                        a.radial(r).0 * b.radial(r).0 * r.powi((a.l + b.l + 3) as i32) * w
                    })
                    .sum();
                let q = b.m - a.m;
                let angular: f64 = angular_quadrature
                    .iter()
                    .map(|&(z, w)| {
                        let p = DVec3::new((1.0 - z * z).sqrt(), 0.0, z);
                        let component = match q {
                            0 => z,
                            1 => -p.x / 2.0_f64.sqrt(),
                            -1 => p.x / 2.0_f64.sqrt(),
                            _ => unreachable!(),
                        };
                        (solid(b.l, b.m, p).v.conj() * solid(a.l, a.m, p).v).re
                            * component
                            * w
                            * 2.0
                            * PI
                    })
                    .sum();
                let d = radial * angular;
                dipole[a.index()][b.index()] = d;
                if b.n < a.n {
                    let omega = b.energy() - a.energy();
                    let rate =
                        4.0 / 3.0 * (1.0_f64 / 137.035999084).powi(3) * omega.abs().powi(3) * d * d;
                    decay[a.index()][b.index()] = rate;
                    rates[a.index()] += rate;
                }
            }
        }
        let mut radial_cdf = vec![Vec::new(); MAX_N * (MAX_N + 1) / 2];
        for n in 1..=MAX_N {
            for l in 0..n {
                let s = State::new(n, l, 0);
                let mut cdf = vec![0.0];
                let mut total = 0.0;
                for i in 0..16000 {
                    let r = (f64::from(i) + 0.5) * 0.02;
                    total += s.radial(r).0.powi(2) * r.powi((2 * l + 2) as i32) * 0.02;
                    cdf.push(total);
                }
                for x in &mut cdf {
                    *x /= total;
                }
                radial_cdf[n * (n - 1) / 2 + l] = cdf;
            }
        }
        Self {
            states,
            rates,
            decay,
            dipole,
            radial_cdf,
        }
    }
    /// Sample the spontaneous-jump delay in atomic time units.
    /// Solve `sum(|c_i|² exp(-Γ_i t)) = u`; a stable branch may return infinity.
    /// This is a delay, not an absolute simulation timestamp.
    pub fn waiting_time(&self, wave: Wave, rng: &mut Sampler) -> f64 {
        let active = wave.active();
        let u = rng.uniform();
        let stable: f64 = active
            .iter()
            .filter(|(s, _)| self.rates[s.index()] == 0.0)
            .map(|(_, c)| c.norm_sqr())
            .sum();
        if u <= stable {
            return f64::INFINITY;
        }
        // The unnormalized state's norm between jumps equals survival probability to t.
        // Invert it instead of using one mean-rate exponential; this matters for superpositions.
        let survival = |t: f64| {
            active
                .iter()
                .map(|(s, c)| c.norm_sqr() * (-self.rates[s.index()] * t).exp())
                .sum::<f64>()
        };
        let mut hi = 1.0;
        while survival(hi) > u {
            hi *= 2.0;
        }
        let mut lo = 0.0;
        for _ in 0..70 {
            let mid = (lo + hi) * 0.5;
            if survival(mid) > u {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (lo + hi) * 0.5
    }
    /// Select initial/final jump levels with current `|c_i|² A_if` weights.
    /// Evolve the state to the event first; return None if no channels exist.
    pub fn decay_channel(&self, wave: Wave, rng: &mut Sampler) -> Option<(State, State)> {
        let channels: Vec<_> = wave
            .active()
            .into_iter()
            .flat_map(|(a, c)| {
                self.states
                    .iter()
                    .map(move |&b| (a, b, c.norm_sqr() * self.decay[a.index()][b.index()]))
            })
            .filter(|x| x.2 > 0.0)
            .collect();
        let i = rng.weighted(&channels.iter().map(|x| x.2).collect::<Vec<_>>())?;
        Some((channels[i].0, channels[i].1))
    }
    /// Apply an effective interaction with one incoming photon of `energy` eV.
    /// Absorption uses `Δm=q`, emission `Δm=-q`; sample branches with dipole weights.
    /// Update conditional `wave`; return the level pair for an event or None for passage.
    /// Unit matched-mode efficiency is an assumption, not an absolute cross-section calculation.
    pub fn interact(
        &self,
        wave: &mut Wave,
        energy: f64,
        q: i32,
        rng: &mut Sampler,
    ) -> Option<(State, State)> {
        let mut candidates = Vec::new();
        let mut coupled = [false; N_STATES];
        for (a, c) in wave.active() {
            let mut targets = Vec::new();
            for &b in &self.states {
                let gap = b.energy() - a.energy();
                let emission = gap < 0.0;
                if (gap.abs() * HARTREE_EV - energy).abs() > 1e-6 || gap == 0.0 {
                    continue;
                }
                if b.m - a.m != if emission { -q } else { q } {
                    continue;
                }
                let strength = self.dipole[a.index()][b.index()].powi(2);
                if strength > 1e-16 {
                    targets.push((b, strength));
                }
            }
            let total: f64 = targets.iter().map(|x| x.1).sum();
            if total > 0.0 {
                coupled[a.index()] = true;
                for (b, d) in targets {
                    candidates.push((a, b, c.norm_sqr() * d / total));
                }
            }
        }
        let p: f64 = candidates.iter().map(|x| x.2).sum();
        if rng.uniform() < p {
            let i = rng.weighted(&candidates.iter().map(|x| x.2).collect::<Vec<_>>())?;
            let (a, b, _) = candidates[i];
            *wave = Wave::pure(b);
            Some((a, b))
        } else {
            // Noninteraction also gives information: retain only components uncoupled
            // to this photon. Their relative phases remain coherent.
            for (i, c) in wave.c.iter_mut().enumerate() {
                if coupled[i] {
                    *c = C::ZERO;
                }
            }
            wave.normalize();
            None
        }
    }
    /// Sample one eigenstate position: radius from CDF, angles from `|Y_lm|²`.
    fn basis_point(&self, s: State, rng: &mut Sampler) -> DVec3 {
        let cdf = &self.radial_cdf[s.n * (s.n - 1) / 2 + s.l];
        let u = rng.uniform();
        let i = cdf.partition_point(|&v| v < u).clamp(1, cdf.len() - 1);
        let r = ((i - 1) as f64 + (u - cdf[i - 1]) / (cdf[i] - cdf[i - 1])) * 0.02;
        let z = loop {
            let z = 2.0 * rng.uniform() - 1.0;
            let p = DVec3::new((1.0 - z * z).sqrt(), 0.0, z);
            if rng.uniform() * (2 * s.l + 1) as f64 / (4.0 * PI) <= solid(s.l, s.m, p).v.norm_sqr()
            {
                break z;
            }
        };
        let phi = 2.0 * PI * rng.uniform();
        let xy = (1.0 - z * z).sqrt();
        r * DVec3::new(xy * phi.cos(), xy * phi.sin(), z)
    }
    /// Build a Born-rule cloud, dividing large samples into independent blocks.
    /// Fixed block seeds and index-ordered merging make results independent of thread scheduling.
    /// Returned points are possible positions of one electron, not separate electrons.
    pub fn sample(&self, wave: Wave, count: usize) -> Vec<DVec3> {
        if count < 4096 {
            return self.sample_seed(wave, count, 3917);
        }
        let mut batches = bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new)
            .scope(|scope| {
                for index in 0..count.div_ceil(2048) {
                    let size = (count - index * 2048).min(2048);
                    let seed =
                        3917_u64.wrapping_add((index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
                    scope.spawn(async move { (index, self.sample_seed(wave, size, seed)) });
                }
            });
        batches.sort_unstable_by_key(|(index, _)| *index);
        let mut points = Vec::with_capacity(count);
        for (_, mut batch) in batches {
            points.append(&mut batch);
        }
        points
    }
    /// Create one reproducible sampling block with the specified seed.
    /// For superpositions, reject against a density-mixture envelope to preserve interference.
    fn sample_seed(&self, wave: Wave, count: usize, seed: u64) -> Vec<DVec3> {
        let mut rng = Sampler::new(seed);
        let active = wave.active();
        let basis: Vec<_> = active.iter().map(|(s, _)| Basis::new(*s)).collect();
        // A mixture of individual densities is the proposal, not the final distribution.
        // Rejection uses |sum c_i ψ_i|², preserving interference nodes.
        let weights: Vec<_> = active.iter().map(|(_, c)| c.norm_sqr()).collect();
        let mut points = Vec::with_capacity(count);
        while points.len() < count {
            let s = active[rng.weighted(&weights).unwrap()].0;
            let p = self.basis_point(s, &mut rng);
            if active.len() == 1 {
                points.push(p);
                continue;
            }
            let mut psi = C::ZERO;
            let mut proposal = 0.0;
            for ((_, c), basis) in active.iter().zip(&basis) {
                let b = basis.value(p);
                psi += c * b;
                proposal += c.norm_sqr() * b.norm_sqr();
            }
            if rng.uniform() * active.len() as f64 * proposal <= psi.norm_sqr() {
                points.push(p);
            }
        }
        points
    }
}

/// Exactly rotate a point by Schrödinger current with `dφ/dt=m/(x²+y²)`.
/// Preserve radius/z; m=0 and on-axis points stay fixed.
pub fn advect_eigen(p: DVec3, m: i32, dt: f64) -> DVec3 {
    let r2 = p.x * p.x + p.y * p.y;
    if r2 < 1e-20 || m == 0 {
        return p;
    }
    let a = (f64::from(m) * dt / r2).rem_euclid(2.0 * PI);
    rotate_z(p, a)
}

/// Reproducible random generator for samples and quantum events.
/// Cloud sampling receives separate seeds without consuming the event-generator sequence.
pub struct Sampler(StdRng);
impl Sampler {
    /// Create a generator with a specified seed for reproducible runs.
    pub fn new(seed: u64) -> Self {
        Self(StdRng::seed_from_u64(seed))
    }
    /// Return a positive uniform value below one, safe for logarithms.
    pub fn uniform(&mut self) -> f64 {
        self.0.random_range(f64::EPSILON..1.0)
    }
    /// Sample an index from nonnegative, not necessarily normalized weights.
    /// Return None when the weight sum is nonpositive.
    pub fn weighted(&mut self, weights: &[f64]) -> Option<usize> {
        let total: f64 = weights.iter().sum();
        if total <= 0.0 {
            return None;
        }
        let mut u = self.uniform() * total;
        for (i, &w) in weights.iter().enumerate() {
            u -= w;
            if u < 0.0 {
                return Some(i);
            }
        }
        weights.iter().rposition(|&w| w > 0.0)
    }
    /// Sample uniformly in the ±16 a₀ cube for a zero-momentum free particle.
    pub fn free_point(&mut self) -> DVec3 {
        DVec3::new(self.uniform(), self.uniform(), self.uniform()) * 2.0 * HALF_BOX
            - DVec3::splat(HALF_BOX)
    }
}
/// Calculate n-point Gauss–Legendre nodes/weights on `[a,b]`.
fn gauss_legendre(n: usize, a: f64, b: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for i in 0..n {
        let mut x = (PI * (i as f64 + 0.75) / (n as f64 + 0.5)).cos();
        let mut derivative = 0.0;
        for _ in 0..30 {
            let mut p = 1.0;
            let mut prev = 0.0;
            for k in 1..=n {
                let next = ((2 * k - 1) as f64 * x * p - (k - 1) as f64 * prev) / k as f64;
                prev = p;
                p = next;
            }
            derivative = n as f64 * (x * p - prev) / (x * x - 1.0);
            let step = p / derivative;
            x -= step;
            if step.abs() < 1e-15 {
                break;
            }
        }
        let weight = 2.0 / ((1.0 - x * x) * derivative * derivative);
        out.push(((a + b) * 0.5 + (b - a) * 0.5 * x, weight * (b - a) * 0.5));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Verify task-order-independent sampling and prefix preservation as the cloud grows.
    #[test]
    fn parallel_born_samples_are_deterministic_and_keep_prefixes() {
        let model = Model::new();
        let wave = Wave::coherent(State::GROUND, State::new(3, 2, 1));
        let a = model.sample(wave, 5000);
        assert_eq!(a, model.sample(wave, 5000));
        assert_eq!(a, model.sample(wave, 6000)[..5000]);
    }
    /// Compare optimized amplitudes/currents with direct formulas, including Z-axis and superpositions.
    #[test]
    fn compiled_fields_match_reference_for_all_states_and_superpositions() {
        let mut waves: Vec<_> = State::all()
            .into_iter()
            .flat_map(|s| {
                [
                    Wave::pure(s),
                    Wave::real_orbital(s, false),
                    Wave::coherent(State::GROUND, s),
                ]
            })
            .collect();
        let mut many = Wave::ground();
        for s in State::all() {
            many.c[s.index()] =
                C::from_polar(1.0 / (s.index() + 1) as f64, s.index() as f64 * 0.31);
        }
        many.normalize();
        waves.push(many);
        for wave in waves {
            let active = wave.active();
            for model in [CurrentModel::Schrodinger, CurrentModel::Pauli] {
                for spin in [-1, 1] {
                    let field = Field::new(&active, model, spin);
                    for p in [
                        DVec3::new(1.2, -0.7, 2.1),
                        DVec3::new(-3.1, 5.0, 0.8),
                        DVec3::new(0.0, 0.0, 2.0),
                        DVec3::new(12.0, 4.0, -8.0),
                    ] {
                        let (psi, j) = evaluate_current(&active, p, model, spin);
                        let (fast_psi, fast_j) = field.evaluate(p);
                        assert!((psi - fast_psi).norm() < 1e-12);
                        assert!((j - fast_j).length() < 1e-12);
                        assert!((field.value(p) - psi).norm() < 1e-12);
                    }
                }
            }
        }
    }
    /// Verify analytic 1s spin current, spin-sign reversal and exact circular transport.
    #[test]
    fn pauli_ground_state_current_and_spin_reversal() {
        let p = DVec3::new(1.2, -0.7, 2.1);
        let active = Wave::ground().active();
        let (psi, sch) = evaluate_current(&active, p, CurrentModel::Schrodinger, 1);
        let (_, up) = evaluate_current(&active, p, CurrentModel::Pauli, 1);
        let (_, down) = evaluate_current(&active, p, CurrentModel::Pauli, -1);
        let expected = psi.norm_sqr() * DVec3::new(-p.y, p.x, 0.0) / p.length();
        assert_eq!(sch, DVec3::ZERO);
        assert!((up - expected).length() < 1e-14);
        assert!((down + up).length() < 1e-14);
        for state in State::all() {
            let a = Wave::pure(state).active();
            let (psi, j) = evaluate_current(&a, p, CurrentModel::Pauli, 1);
            let moved = advect_stationary(p, state, 1e-5, CurrentModel::Pauli, 1);
            let backward = advect_stationary(p, state, -1e-5, CurrentModel::Pauli, 1);
            let velocity = (moved - backward) / 2e-5;
            assert!((velocity - j / psi.norm_sqr()).length() < 1e-8, "{state:?}");
            let density = evaluate_current(&a, moved, CurrentModel::Pauli, 1)
                .0
                .norm_sqr();
            assert!((density - psi.norm_sqr()).abs() < 1e-14);
        }
    }
    /// Verify density preservation and zero divergence of the added spin current.
    #[test]
    fn spin_term_is_divergence_free_and_preserves_density() {
        let active = Wave::coherent(State::GROUND, State::new(3, 2, 1)).active();
        let p = DVec3::new(1.3, -0.8, 2.2);
        let h = 1e-4;
        let (psi, sch) = evaluate_current(&active, p, CurrentModel::Schrodinger, 1);
        let (psi_p, up) = evaluate_current(&active, p, CurrentModel::Pauli, 1);
        let (_, down) = evaluate_current(&active, p, CurrentModel::Pauli, -1);
        assert_eq!(psi, psi_p);
        assert!((up + down - 2.0 * sch).length() < 1e-14);
        let spin_current = |p| {
            evaluate_current(&active, p, CurrentModel::Pauli, 1).1
                - evaluate_current(&active, p, CurrentModel::Schrodinger, 1).1
        };
        let mut divergence = 0.0;
        for i in 0..3 {
            let mut d = DVec3::ZERO;
            d[i] = h;
            divergence += (spin_current(p + d)[i] - spin_current(p - d)[i]) / (2.0 * h);
        }
        assert!(divergence.abs() < 1e-9);
    }
    /// Distinguish axisymmetric complex densities from nodal planes of real p/d shapes.
    #[test]
    fn complex_density_is_axisymmetric_and_real_orbitals_have_nodal_planes() {
        for state in [State::new(2, 1, 1), State::new(3, 2, 2)] {
            let complex = Wave::pure(state);
            let a = complex.evaluate(DVec3::new(2.0, 0.0, 0.0)).0.norm_sqr();
            let b = complex
                .evaluate(DVec3::new(2.0_f64.sqrt(), 2.0_f64.sqrt(), 0.0))
                .0
                .norm_sqr();
            assert!((a - b).abs() < 1e-14);
        }
        let px = Wave::real_orbital(State::new(2, 1, 1), false);
        let py = Wave::real_orbital(State::new(2, 1, 1), true);
        assert_eq!(px.label(), "2p_x");
        assert_eq!(py.label(), "2p_y");
        assert!(px.evaluate(DVec3::Y * 2.0).0.norm() < 1e-14);
        assert!(py.evaluate(DVec3::X * 2.0).0.norm() < 1e-14);
        assert!(px.evaluate(DVec3::X * 2.0).0.norm() > 1e-3);
        let dx2 = Wave::real_orbital(State::new(3, 2, 2), false);
        let dxy = Wave::real_orbital(State::new(3, 2, 2), true);
        assert!(dx2.evaluate(DVec3::new(2.0, 2.0, 1.0)).0.norm() < 1e-14);
        assert!(dxy.evaluate(DVec3::new(2.0, 0.0, 1.0)).0.norm() < 1e-14);
        assert!(dxy.evaluate(DVec3::new(2.0, 2.0, 1.0)).0.norm() > 1e-4);
        for w in [px, py, dx2, dxy] {
            assert!((w.c.iter().map(|c| c.norm_sqr()).sum::<f64>() - 1.0).abs() < 1e-14);
            assert!(w.evaluate(DVec3::new(1.2, 0.7, 2.1)).1.length() < 1e-14);
        }
        assert!(State::new(4, 2, 2).evaluate(DVec3::X * 12.0).0.norm() < 1e-14);
    }
    /// Verify normalization and Schrödinger equations for every state with independent finite differences.
    #[test]
    fn all_fifty_five_states_normalized_and_satisfy_schrodinger() {
        let radial = gauss_legendre(128, 0.0, 320.0);
        let angular = gauss_legendre(24, -1.0, 1.0);
        let p = DVec3::new(1.3, 0.8, -0.9);
        let h = 0.002;
        let states = State::all();
        assert_eq!(states.len(), 55);
        for (index, s) in states.into_iter().enumerate() {
            assert_eq!(index, s.index());
            let norm: f64 = radial
                .iter()
                .map(|&(r, w)| {
                    angular
                        .iter()
                        .map(|&(z, v)| {
                            s.evaluate(r * DVec3::new((1.0 - z * z).sqrt(), 0.0, z))
                                .0
                                .norm_sqr()
                                * r
                                * r
                                * w
                                * v
                                * 2.0
                                * PI
                        })
                        .sum::<f64>()
                })
                .sum();
            assert!((norm - 1.0).abs() < 1e-8, "{s:?} normalization={norm}");
            let psi = s.evaluate(p).0;
            let mut lap = C::ZERO;
            for i in 0..3 {
                let mut d = DVec3::ZERO;
                d[i] = h;
                lap += (-s.evaluate(p + 2.0 * d).0 + 16.0 * s.evaluate(p + d).0 - 30.0 * psi
                    + 16.0 * s.evaluate(p - d).0
                    - s.evaluate(p - 2.0 * d).0)
                    / (12.0 * h * h);
            }
            assert!(
                (-0.5 * lap - psi / p.length() - s.energy() * psi).norm() < 1e-9,
                "{s:?}"
            );
        }
    }
    /// Compare current with analytic azimuthal velocity and verify reversible transport.
    #[test]
    fn current_and_exact_transport_for_every_orbital() {
        let p = DVec3::new(1.2, -0.7, 2.0);
        for s in State::all() {
            let wave = Wave::pure(s);
            let (psi, j) = wave.evaluate(p);
            let velocity = f64::from(s.m) * DVec3::new(-p.y, p.x, 0.0) / (p.x * p.x + p.y * p.y);
            assert!((j - psi.norm_sqr() * velocity).length() < 1e-14);
            let moved = advect_eigen(p, s.m, 0.7);
            assert!((moved.length() - p.length()).abs() < 1e-12);
            assert!((wave.evaluate(moved).0.norm_sqr() - psi.norm_sqr()).abs() < 1e-14);
            assert!((advect_eigen(moved, s.m, -0.7) - p).length() < 1e-12);
        }
    }

    /// Verify analytic derivatives and continuity equation for an evolving superposition.
    #[test]
    fn analytic_gradients_and_time_dependent_continuity() {
        let p = DVec3::new(1.3, -0.7, 2.1);
        let h = 1e-4;
        for s in State::all() {
            let (_, grad) = s.evaluate(p);
            for i in 0..3 {
                let mut d = DVec3::ZERO;
                d[i] = h;
                let numerical = (s.evaluate(p + d).0 - s.evaluate(p - d).0) / (2.0 * h);
                assert!((numerical - grad[i]).norm() < 1e-9, "gradient {s:?}");
            }
        }
        let model = Model::new();
        let mut wave = Wave::coherent(State::GROUND, State::new(4, 2, 1));
        wave.evolve(2.3, &model.rates, false);
        let mut plus = wave;
        let mut minus = wave;
        plus.evolve(h, &model.rates, false);
        minus.evolve(-h, &model.rates, false);
        let drho = (plus.evaluate(p).0.norm_sqr() - minus.evaluate(p).0.norm_sqr()) / (2.0 * h);
        let mut divergence = 0.0;
        for i in 0..3 {
            let mut d = DVec3::ZERO;
            d[i] = h;
            divergence += (wave.evaluate(p + d).1[i] - wave.evaluate(p - d).1[i]) / (2.0 * h);
        }
        assert!((drho + divergence).abs() < 1e-9);
    }
    /// Verify E1 selection rules, 2p rate, 2s metastability and jump-time statistics.
    #[test]
    fn dipole_rules_rates_and_cascade_lifetimes() {
        let model = Model::new();
        let p = State::new(2, 1, 1);
        assert!((model.rates[p.index()] / AU_SECONDS - 6.2683e8).abs() < 1e5);
        assert_eq!(model.rates[State::new(2, 0, 0).index()], 0.0); // E1 metastability.
        for &s in &model.states {
            for &t in &model.states {
                if model.decay[s.index()][t.index()] > 1e-20 {
                    assert!(t.n < s.n && t.l.abs_diff(s.l) == 1 && (t.m - s.m).abs() <= 1);
                }
            }
            if s.n > 2 {
                assert!(model.rates[s.index()] > 0.0, "{s:?}");
            }
        }
        let mut rng = Sampler::new(42);
        let n = 10000;
        let mean: f64 = (0..n)
            .map(|_| model.waiting_time(Wave::pure(p), &mut rng) * model.rates[p.index()])
            .sum::<f64>()
            / n as f64;
        assert!((mean - 1.0).abs() < 0.035);
    }
    /// Verify absorption, stimulated emission and absence of forbidden photon transitions.
    #[test]
    fn induced_absorption_emission_and_forbidden_channels() {
        let model = Model::new();
        let mut rng = Sampler::new(27);
        let p = State::new(2, 1, 1);
        let gap = (p.energy() - State::GROUND.energy()) * HARTREE_EV;
        let mut wave = Wave::ground();
        assert_eq!(
            model.interact(&mut wave, gap, 1, &mut rng),
            Some((State::GROUND, p))
        );
        assert_eq!(
            model.interact(&mut wave, gap, 1, &mut rng),
            Some((p, State::GROUND))
        );
        let mut wave = Wave::pure(State::new(2, 0, 0));
        let before = wave.c;
        assert!(model.interact(&mut wave, gap, 0, &mut rng).is_none());
        assert_eq!(wave.c, before);
        for a in State::all() {
            for b in State::all() {
                if a.n < b.n && model.dipole[a.index()][b.index()].abs() > 1e-8 {
                    let mut w = Wave::pure(a);
                    let energy = (b.energy() - a.energy()) * HARTREE_EV;
                    let (_, to) = model.interact(&mut w, energy, b.m - a.m, &mut rng).unwrap();
                    assert_eq!(to.n, b.n);
                    assert_eq!(to.m, b.m);
                    assert_eq!(to.l.abs_diff(a.l), 1);
                }
            }
        }
    }
    /// Verify mean radii, radial nodes and interference contributions to position sampling.
    #[test]
    fn born_moments_nodes_and_coherent_interference() {
        let model = Model::new();
        for s in [
            State::GROUND,
            State::new(2, 1, 0),
            State::new(3, 0, 0),
            State::new(4, 2, 2),
            State::new(4, 3, -3),
            State::new(5, 0, 0),
            State::new(5, 1, 0),
            State::new(5, 2, -1),
            State::new(5, 3, 2),
            State::new(5, 4, -4),
            State::new(5, 4, 0),
        ] {
            let pts = model.sample(Wave::pure(s), 15000);
            let r = pts.iter().map(|p| p.length()).sum::<f64>() / pts.len() as f64;
            let expected = 0.5 * (3 * s.n * s.n - s.l * (s.l + 1)) as f64;
            assert!(
                (r - expected).abs() < 0.025 * expected,
                "{s:?}: {r} vs {expected}"
            );
        }
        let pts = model.sample(Wave::coherent(State::GROUND, State::new(2, 1, 0)), 25000);
        let z = pts.iter().map(|p| p.z).sum::<f64>() / pts.len() as f64;
        assert!((z - 256.0 / (243.0 * 2.0_f64.sqrt())).abs() < 0.05);
        // 2s radial node at r=2 a0; 3p at r=6 a0.
        assert!(State::new(2, 0, 0).evaluate(DVec3::X * 2.0).0.norm() < 1e-14);
        assert!(State::new(3, 1, 1).evaluate(DVec3::X * 6.0).0.norm() < 1e-14);
    }
    /// Independently compare g harmonics with P₄ derivatives and their mutual orthogonality.
    #[test]
    fn g_harmonics_match_legendre_definition_and_are_orthonormal() {
        for z in [-0.91_f64, -0.3, 0.0, 0.47, 0.93] {
            let phi = 0.71_f64;
            let t = (1.0 - z * z).sqrt();
            let p = DVec3::new(t * phi.cos(), t * phi.sin(), z);
            let derivatives = [
                (35.0 * z.powi(4) - 30.0 * z * z + 3.0) / 8.0,
                (140.0 * z.powi(3) - 60.0 * z) / 8.0,
                (420.0 * z * z - 60.0) / 8.0,
                105.0 * z,
                105.0,
            ];
            for (m, derivative) in derivatives.into_iter().enumerate() {
                // Y_lm = N_lm (-1)^m (1-z²)^(m/2) d^m P_l(z)/dz^m exp(i m φ).
                let norm = (9.0 / (4.0 * PI) * factorial(4 - m) / factorial(4 + m)).sqrt();
                let expected = C::from_polar(1.0, m as f64 * phi)
                    * norm
                    * if m % 2 == 0 { 1.0 } else { -1.0 }
                    * t.powi(m as i32)
                    * derivative;
                assert!((solid(4, m as i32, p).v - expected).norm() < 1e-13);
                let negative = solid(4, -(m as i32), p).v;
                assert!(
                    (negative - expected.conj() * if m % 2 == 0 { 1.0 } else { -1.0 }).norm()
                        < 1e-13
                );
            }
        }
        for m in -4..=4 {
            for other in -4..=4 {
                let mut overlap = C::ZERO;
                for (z, weight) in gauss_legendre(24, -1.0, 1.0) {
                    for i in 0..32 {
                        let phi = 2.0 * PI * f64::from(i) / 32.0;
                        let t = (1.0 - z * z).sqrt();
                        let p = DVec3::new(t * phi.cos(), t * phi.sin(), z);
                        overlap += solid(4, m, p).v.conj()
                            * solid(4, other, p).v
                            * weight
                            * (2.0 * PI / 32.0);
                    }
                }
                let expected = if m == other { C::ONE } else { C::ZERO };
                assert!((overlap - expected).norm() < 1e-12, "m={m}, other={other}");
            }
        }
    }
    /// Verify E1-graph reachability of all 25 new states and sampled 5g angular density.
    #[test]
    fn fifth_shell_paths_and_g_born_angular_moments() {
        let model = Model::new();
        for state in State::all().into_iter().filter(|s| s.n == 5) {
            let path = model.photon_path(State::GROUND, state).unwrap();
            assert_eq!(path.last(), Some(&state));
            for pair in path.windows(2) {
                assert_ne!(pair[0].n, pair[1].n);
                assert_eq!(pair[0].l.abs_diff(pair[1].l), 1);
                assert!((pair[0].m - pair[1].m).abs() <= 1);
            }
        }
        for m in -4..=4 {
            let points = model.sample(Wave::pure(State::new(5, 4, m)), 15000);
            let moment = points
                .iter()
                .map(|p| p.z * p.z / p.length_squared())
                .sum::<f64>()
                / points.len() as f64;
            let expected = f64::from(25 - m * m) / 99.0 + f64::from(16 - m * m) / 63.0;
            assert!(
                (moment - expected).abs() < 0.015,
                "5g m={m}: {moment} vs {expected}"
            );
        }
    }
    /// Verify vacuum-free population preservation and conditional excited-state damping with vacuum.
    #[test]
    fn vacuum_off_is_unitary_and_vacuum_on_has_conditional_decay() {
        let model = Model::new();
        let s = State::new(2, 1, 0);
        let mut w = Wave::coherent(State::GROUND, s);
        let before = w.c.map(|c| c.norm_sqr());
        w.evolve(1e10, &model.rates, false);
        for (a, b) in before.into_iter().zip(w.c) {
            assert!((a - b.norm_sqr()).abs() < 1e-12);
        }
        let mut w = Wave::coherent(State::GROUND, s);
        w.evolve(1.0 / model.rates[s.index()], &model.rates, true);
        assert!((w.c[s.index()].norm_sqr() - 1.0 / (1.0 + 1.0_f64.exp())).abs() < 1e-12);
    }
}
