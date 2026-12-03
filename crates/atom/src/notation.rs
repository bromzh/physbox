//! Orbital notation for the atom tab's LaTeX labels.

use super::physics::{ORBITAL_NAMES, State};

/// Typeset principal number and subshell letter.
pub fn shell(state: State) -> String {
    format!(r"{}\mathrm{{{}}}", state.n, ORBITAL_NAMES[state.l])
}

/// Typeset an eigenstate with its magnetic number.
pub fn state(state: State) -> String {
    format!(r"{}\ (m={:+})", shell(state), state.m)
}

/// Typeset Cartesian p/d shapes or sine/cosine f/g pairs.
pub fn real_orbital(state: State, sine: bool) -> String {
    let shell = shell(state);
    if let Some(index) = state.real_subscript(sine) {
        return format!("{shell}_{{{}}}", index.replace('²', "^2").replace('−', "-"));
    }
    if state.l == 0 {
        shell
    } else if state.m == 0 {
        format!("{shell}_0")
    } else {
        let harmonic = if sine { r"\sin" } else { r"\cos" };
        format!("{shell}_{{{}}}^{{{harmonic}}}", state.m.abs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{N_STATES, Wave};
    use physbox_common::latex::rasterize;
    use std::collections::HashSet;

    /// Verify every real shape is recognized and has a distinct visible label.
    #[test]
    fn all_real_forms_have_distinct_rendered_labels() {
        let mut labels = HashSet::new();
        for state in State::all().into_iter().filter(|state| state.m >= 0) {
            for &sine in if state.m == 0 {
                &[false][..]
            } else {
                &[false, true]
            } {
                assert_eq!(
                    Wave::real_orbital(state, sine).real_form(),
                    Some((state, sine))
                );
                let tex = real_orbital(state, sine);
                let image = rasterize(&tex, 17.0).unwrap();
                assert!(image.pixels.iter().any(|pixel| pixel.a() != 0), "{tex}");
                assert!(labels.insert(tex));
            }
        }
        assert_eq!(labels.len(), N_STATES);
    }
}
