The first public Physbox desktop and browser release, with English and Russian interfaces.

## Explore

- A continuous metric view from many-electron atomic shells through the nucleus to quarks, including elements through argon.
- Hydrogen orbitals through n=5, Schrödinger/Pauli probability currents, photon-driven transitions and optional spontaneous emission.
- Light hadrons, color exchange, meson/baryon/lepton decay chains, physical time controls, particle inspection and composition graphs.
- GPU point-cloud rendering, configurable shells/exposure, saved display settings and a live EN/RU switch.

**Play in your browser:** https://bromzh.github.io/physbox/

## Downloads

| Platform | Package | Requirements |
|---|---|---|
| Windows x86_64 | ZIP; extract and open physbox.exe | Windows 10/11, compatible graphics driver |
| macOS Apple Silicon | DMG; drag Physbox to Applications | macOS 13+, Apple Silicon |
| Linux x86_64 | tar.gz; extract and run ./physbox | glibc 2.35+, X11/Wayland, compatible graphics driver |

The Windows/macOS applications are unsigned; macOS is not notarized. No Rust installation or separate assets download is needed. SHA256SUMS contains the checksums of all three packages. Each archive includes launch instructions and font notices.

The browser edition needs WebGL 2 and runs directly from GitHub Pages. Use a recent browser and keep hardware acceleration enabled for dense clouds.

The models document their scientific approximations in the UI and README: hadron and nuclear animations are effective illustrations; electron models use analytic hydrogen or a restricted variational determinant. Particle data attribution is in the repository README.
