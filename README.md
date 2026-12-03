# Physbox

A quantum sandbox built with **Rust, Bevy and egui**, with three connected views:

- **Atom**: continuous metric navigation from many-electron shells to the nucleus and constituent quarks.
- **Electron shells**: analytic hydrogen orbitals through n = 5, probability currents and photon transitions.
- **Hadron**: light baryons, mesons, color exchange, weak interactions and decay chains.

The interface supports **English and Russian**. Select EN/RU in the shared header; the choice persists across launches. English is the default. Source code, comments and documentation use English; Russian interface text is kept in locale resources.

**[Open the browser edition](https://bromzh.github.io/physbox/)** · **[Download for Windows, macOS and Linux](https://github.com/bromzh/physbox/releases/latest)**

Desktop packages include embedded fonts, translations and simulation data. Windows x86_64 ships as a ZIP, macOS Apple Silicon as a DMG, and Linux x86_64 as a tar.gz. See [desktop installation](docs/desktop.md) for requirements. Releases include SHA256SUMS; Windows and macOS builds are unsigned. GitHub Actions publishes tagged desktop builds and deploys the browser edition from `main`.

## Run

Use Rust 1.96.1 or newer, a system linker and a graphics adapter supported by wgpu.

```powershell
cargo run --locked
```

For the browser, install Trunk and the WASM target:

```powershell
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
trunk serve --locked
```

Open [localhost:8080](http://localhost:8080). Do not open the source HTML with `file://`: module loading requires HTTP. The loader explains this case, reports startup errors and remains visible until the first UI frame is ready. It respects reduced-motion preferences.

For static hosting, run `trunk build --release --locked` and serve `dist/` over HTTP. For a nested path, pass `--public-url /your-path/`. Browser preferences are stored in origin-scoped localStorage. Desktop preferences use an atomically replaced settings file. Physical wavefunctions and event histories are not persisted.

## Controls and layout

Drag to rotate, use the wheel to zoom, or use A/D to rotate and W/S to zoom. Space pauses playback unless a text control owns keyboard focus. The shared translucent time bar offers play/pause, stepping, restart, speed presets from ×0.25 to ×4 and a slider.

Open panels with ☰. Object chooses the studied object; Preparation builds electronic states; Interactions contains photons, transformations and decays; Display controls appearance; Information shows properties and composition; Debug holds model diagnostics. Help is available from ? in panel titles. Panels can float, collapse, resize or dock left/right. Their placement and column widths persist separately for each tab. The camera uses the same axial/diagonal presets and Fit control in all views. The bottom metric scale has a shared appearance with model-specific ranges.

Selecting a particle centers the camera smoothly without changing zoom or orientation. Selection works during playback and pause; disappearing targets clear selection. Mouse side buttons navigate particle-selection history only. Parent links and the composition tree select related particles. Selected shells brighten in cyan, selected points brighten, and unrelated clouds dim according to Display preferences. A zero-opacity shell does not receive an extra selection circle. See [inspection](docs/inspection.md) and [workspace](docs/ui-workspace.md).

## Physics and approximations

### Electron shells

The fixed-proton, nonrelativistic Coulomb basis includes all 55 spinless states with n ≤ 5. Length is in Bohr radii, energy in hartree and time in atomic units. Sampling follows |ψ|², including radial/angular nodes and interference in coherent superpositions. Complex magnetic eigenstates and textbook real p/d/f/g combinations are different states, not alternative surfaces around the same state.

The Schrödinger current is j = Im(ψ*∇ψ) in atomic units. Real stationary states have j = 0 despite nonzero kinetic energy. The optional Pauli contribution is ½∇ρ × σ for spatially constant ±Z spin. Point transport follows j/ρ; short traces illustrate instantaneous flow rather than repeated sequential measurements. Phase, density and current coloring do not alter the probability distribution.

Photons drive allowed resonant electric-dipole transitions. The q = −1, 0, +1 controls specify spherical dipole components relative to the quantization axis, not three independent photon helicities. Selection rules are Δl = ±1 and Δm = q for absorption, with the reversed sign for emission. Higher-l states require sequential allowed transitions. The photon-route tool finds such a path without directly preparing the target.

The EM-vacuum toggle controls spontaneous E1 decay and conditional no-jump evolution. Turning it off leaves induced transitions available. Waiting times are sampled from survival probabilities, and branch weights use dipole matrix elements. The auto clock rescales the current mean rate for observation; it does not turn the lifetime into a fixed timer. Phase and fixed-nanosecond clock modes remain available. Recombination dynamics, finite nuclear motion, fine structure and two-photon 2s decay are not modeled. FLOW and EMISSION statuses explain zero current, pause, disabled settings, stable levels and slow clocks.

### Full atom

The Atom view uses one coordinate system in meters with logarithmic span control. Nucleon centers, shells, pion paths, picking and camera focus share the same physical calibration. It supports the H–Li isotope catalog and representative Be–Ar isotopes, with many-electron ground configurations through argon. A restricted variational Slater determinant includes direct/exchange terms in a normalized 1s/2s/2p/3s/3p basis; correlation beyond the determinant is omitted.

Individual real p orbitals have dumbbell densities. A filled p subshell is spherical in total, so use Solo or visibility controls to inspect one orbital. Opposite spin components in doubly occupied orbitals have opposite Pauli currents and zero net spin current. Hund filling sets unpaired p spins. Layer animation clocks are slowed independently to expose current directions; they are not one synchronized physical atomic clock.

Nuclear radii use measured charge rms values where available and explicitly labeled estimates otherwise. The Bohr radius is 5.29177210544×10⁻¹¹ m; a nucleon is approximately 1 fm. Smooth LOD fades details without enlarging the nucleus to fill the atomic scale gap. Nuclear dynamics and virtual-pion exchange are effective illustrations. Charged pion vertices conserve charge and exchange p/n identities; colors distinguish pion charge states. [Multiscale details](docs/multiscale.md)

### Hadrons and decays

Catalogs cover light u/d/s baryon families N, Δ, Λ, Σ, Ξ, Ω and confirmed 3–4-star resonances, plus light pseudoscalar/vector mesons and scalar examples. Weight diagrams use I₃/Y coordinates and retain selection after a click. Particle cards show quantum numbers, valence composition, data provenance and supported decay channels. Neutral flavor mixtures remain mixtures; their cloud blur is not a random classical flavor collapse.

Quark centers use a fixed-step velocity-Verlet effective Y potential with a Fermat junction, linear confinement and regularized pair terms −A/s + B/s², s = √(r² + ε²). Independent spatial motion prevents aligned or synchronized nucleons. Point clouds sample qualitative quark packets, with changing surface relief and a virtual sea. This is not a numerical solution of QCD.

Color exchange supports transfer, virtual pair creation/annihilation and gluon fusion. The SU(3) generators are Tₐ = λₐ/2 with Tr(TₐTᵦ) = δₐᵦ/2; there is no singlet gluon. Diagonal g₃/g₈ preserve quark colors and respect zero-coupling restrictions. Their near-white RGB tints remain labels, not physical color charges. Flux samples travel along curved strings through a smoothly widened Y junction; active selectable carriers use nearby smooth trajectories. Debug controls adjust illustrative junction width/attraction and show current paths. [Gluon states and palette](docs/gluons.md)

Manual channels and physical auto decay share the same kinematics. Random auto branches use PDG fractions normalized over supported channels; unknown fractions require explicit selection. Lifetimes are exponential; resonance means use τ = ℏ/Γ. Strong, weak and electromagnetic events use distinct colors with one legend. The event timeline persists after primary decay and stops when only stable particles remain. Auto can refit after each event; Pause on decay stops at a vertex so products can be inspected.

Supported chains include neutron ordinary/radiative/bound beta branches, meson cascades, pion decay, μ± decay and selected τ± branches. Muon kinematics use the unpolarized V−A approximation with massless neutrinos. Weak channels display virtual W/Z schematics, not additional free on-shell bosons. Multibody hadronic examples conserve four-momentum but do not implement full differential matrix elements or resonance spectral functions. Broad f₀/a₀ nominal masses and strong weights are approximate; unknown γγ fractions are not treated as measured probabilities.

Boundary controls allow all particles to leave after a minimum screen flight time, only stable particles, or nobody. Retained clouds use independent smooth 3D presentation paths rather than radial reflection. These paths do not change stored physical four-momenta or decay clocks. Unrestricted flight remains ballistic. Internal quark labels are deliberately smaller/dimmer than particle names.

## Workspace

| Crate | Responsibility |
|---|---|
| `physbox` | Window, tabs, preference storage, capture harness and browser readiness |
| `physbox-common` | Localization, LaTeX, math, camera, inspection, cloud rendering and shared UI |
| `physbox-i18n-macros` | Compile-time localized format expansion and catalog validation |
| `physbox-atom` | Hydrogen physics, many-electron basis, currents, photons and electronic UI |
| `physbox-hadron` | Hadron catalog, color dynamics, reactions, decays and embedded nucleons |
| `physbox-nucleus` | Nuclear dynamics, pions, isotopes, radii and embeddable structure; no standalone tab |
| `physbox-multiscale` | One metric atom assembled from electronic, nuclear and hadron components |

Shared code stays model-independent; specific calculations remain with their physics crate. Plugins retain independent states while switching tabs; hidden models do not advance.

## Localization

English text is the source key. Use `physbox_common::tr!("Message")` for static labels and `physbox_common::tr_format!("Value: {value:.2}")` for formatted messages. Keep matching entries in `crates/common/locales/en.json` and `ru.json`. Both format branches are expanded at compile time, preserving named/positional arguments and Rust format checking. Catalog resources are embedded in native/WASM builds. Stored electronic event messages are canonicalized and retranslated on display so switching language does not reset the experiment. See [localization](docs/localization.md).

## Validation and performance

```powershell
python scripts/check_locales.py
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked
trunk build --locked
```

Cloud geometry uses deterministic sampling blocks and parallel preparation on native Bevy workers. Radial polynomials, phases and analytic gradients are cached. One global depth order merges points with translucent surfaces. The direct GPU pass uses compact instances and shader-built sprites, while CPU sampling/physics remain on the CPU. WebGL2 and headless CPU fallback paths are supported; there is no track rendering mode.

Points × calibrates the zoom/exposure budget. Automatic point reduction targets 75 FPS after sustained samples below 60 FPS and never silently increases the budget. Low total CPU/GPU utilization can still reflect one saturated preparation/submission thread; profile frame stages rather than average utilization. [Performance harness](docs/performance.md)

```powershell
cargo test -p physbox-atom cloud_profile -- --ignored --nocapture
powershell -ExecutionPolicy Bypass -File scripts/ui_snapshots.ps1 -Label current
```

Use `PHYSBOX_LOCALE=en` or `ru` for deterministic native language captures. Capture mode isolates saved preferences. [UI inventory](docs/ui-inventory.md)

## Data and references

The baryon data/export script derive from F. Takahashi et al. (Particle Data Group), Int. J. Mod. Phys. A 41, 2630011 (2026), [PDG API](https://pdg.lbl.gov/2026/api/index.html), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Reproduce with `python scripts/export_light_baryons.py pdg-2026.0.sqlite`.

Additional model references: [PDG quark model](https://pdg.lbl.gov/2025/reviews/rpp2025-rev-quark-model.pdf), [PDG QCD](https://pdg.lbl.gov/2025/reviews/rpp2025-rev-qcd.pdf), [meson properties](https://pdg.lbl.gov/2025/tables/rpp2025-sum-mesons.pdf), [muon decay](https://pdg.lbl.gov/2025/reviews/rpp2025-rev-muon-decay-params.pdf), [radiative neutron decay](https://arxiv.org/abs/1603.00243), [bound neutron decay](https://arxiv.org/abs/1401.7809), [three-quark lattice potential](https://arxiv.org/abs/hep-lat/0204011), [spin current](https://arxiv.org/abs/1908.03276).

Local planning data (`.backlog/`), agent launcher settings (`.claude/`), build products and capture artifacts are excluded from Git. The original Russian development history is retained separately in the local archive branch.
