//! Opt-in CPU measurements for reference launches: PHYSBOX_PROFILE=1.
use std::{
    collections::BTreeMap,
    sync::{Mutex, OnceLock},
    time::Instant,
};
static ENABLED: OnceLock<bool> = OnceLock::new();
static SAMPLES: Mutex<BTreeMap<&'static str, (u64, f64)>> = Mutex::new(BTreeMap::new());
/// Accumulate scoped time only when profiling is explicitly enabled.
pub struct Scope {
    name: &'static str,
    start: Option<Instant>,
}
/// Without the flag, measurements create no timers and acquire no mutex.
fn enabled() -> bool {
    *ENABLED.get_or_init(|| {
        cfg!(not(target_arch = "wasm32")) && std::env::var_os("PHYSBOX_PROFILE").is_some()
    })
}
/// Start an optional named-region measurement.
pub fn scope(name: &'static str) -> Scope {
    let enabled = enabled();
    Scope {
        name,
        start: enabled.then(Instant::now),
    }
}
impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(start) = self.start {
            let elapsed = start.elapsed().as_secs_f64();
            let mut samples = SAMPLES.lock().unwrap();
            let entry = samples.entry(self.name).or_default();
            entry.0 += 1;
            entry.1 += elapsed;
        }
    }
}
/// Discard warmup, including texture creation and initial sampling tables.
pub fn reset() {
    if enabled() {
        SAMPLES.lock().unwrap().clear();
    }
}
/// Report per-frame/per-call timings, preserving nested regions separately.
pub fn print(frames: usize) {
    if !enabled() {
        return;
    }
    for (name, (count, total)) in SAMPLES.lock().unwrap().iter() {
        println!(
            "CPU {name}: {:.3} ms/frame, {:.3} ms/call, {count} calls",
            1000.0 * total / frames.max(1) as f64,
            1000.0 * total / (*count).max(1) as f64
        );
    }
}
