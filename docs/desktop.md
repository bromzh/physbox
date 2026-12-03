# Physbox desktop

Download packages and verify SHA256SUMS at https://github.com/bromzh/physbox/releases/latest.
The browser edition is at https://bromzh.github.io/physbox/.

## Start

- Windows x86_64: extract the ZIP and open `physbox.exe`. Windows 10/11 and a graphics driver compatible with wgpu are required. The release links the C runtime statically.
- macOS Apple Silicon: open the DMG and drag Physbox into Applications. Requires macOS 13 or newer. This build is unsigned and not notarized; macOS may require approval in Privacy & Security.
- Linux x86_64: extract the tar.gz and run `./physbox`. Built on Ubuntu 22.04, requiring glibc 2.35 or newer, X11 or Wayland, libxkbcommon and a compatible graphics driver (Vulkan recommended). `RUNTIME_LIBRARIES.txt` records linked libraries on the build machine.

Fonts, locale catalogs and simulation data are embedded; no source checkout, Rust installation or separate assets folder is required. Display settings and EN/RU language selection are saved on the local machine.

## Controls

Drag to rotate; use the wheel to zoom. A/D rotates and W/S zooms. Space toggles pause. The top bar selects Atom, Electron shells and Hadron, and EN/RU selects the language. The scene's time bar controls playback and speed. The ☰ button opens menus; ? opens explanations of each model. Selecting a particle opens its composition and properties.

These are scientific visualizations with explicitly described approximations, not complete QCD or many-body quantum solvers. See model help and the project README for scope and data attribution.

Project: https://github.com/bromzh/physbox
Bundled Noto fonts retain their SIL Open Font License notices in THIRD_PARTY_NOTICES. Particle catalogs cite the Particle Data Group; see the project README for attribution and model limitations.
