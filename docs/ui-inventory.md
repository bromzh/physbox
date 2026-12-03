# UI inventory and capture checks

Use this checklist when moving controls. Verify each supported control remains accessible, not merely that its label still exists in source. The semantic menu map is in [ui-workspace.md](ui-workspace.md).

| View | Required controls/readings |
|---|---|
| Shared | EN/RU, tabs, ☰ panel list, playback/speed/step/restart, camera views/Fit/XYZ, metric scale, FPS and input hints |
| Atom | Isotope/element catalog, nucleon selection, orbital visibility/Solo/colors, Schrödinger/Pauli and Hund spin, pions/quarks, other-particle opacity, point budget/auto budget, point size/opacity, cloud/pion/nuclear shell opacity, exposure, composition/radius/energy and inspection |
| Electron shells | Vacuum, compact particle group, all n/l/m choices through n=5, real forms, coherent preparation, photon target/polarization/detuning/launch/route, current/spin/coloring, points/size/opacity/flow/traces/arrows/cutaway, Auto fit, physical clock mode, statuses and log |
| Hadron | Weight diagrams, mesons/resonances/leptons, quantum numbers/composition, manual/auto decay and channel policy, pause-on-decay, physical clock presets/Auto wait/timeline, weak laboratory, color exchange, brightness/catalog opacity/boundary policy, cloud/exposure, complete product graph and cards |
| Debug | Junction width, center/target attraction, path visibility and reset; hadron statistics |

## Captures

```powershell
powershell -ExecutionPolicy Bypass -File scripts/ui_snapshots.ps1 -Label current
```

The default matrix covers three tabs, 1440×900 and 1366×768, and default/all panel sets: 12 PNGs with adjacent layout reports in `target/ui-snapshots/<Label>/`. Use `-Sizes` to add 1920×1080. Scenarios are `multiscale`, `1s` and `proton`. Each is a fresh paused capture with isolated preferences.

`PHYSBOX_WINDOW=1366x768` fixes logical dimensions at 1.0 scale. `PHYSBOX_PANELS=all` opens all supported panels with default docking; Debug starts collapsed. `PHYSBOX_LOCALE=en|ru` selects a language. Run the same matrix in both languages; inspect title truncation/tooltips, narrow panels, physical-time wrapping, long channel names and card scrolling.

Layout reports contain allocated/natural height, free column space and scroll state. `UNNECESSARY SCROLLING` is a warning when a panel scrolls despite unused column space. The capture harness never overwrites user preferences. Real egui tests cover clicking, dragging, tab switching, panel sizing, clock boundaries, inventory labels and formula textures.
