# UI workspace

All tabs share `physbox-common::workspace`: translucent time controls, dockable menus, camera controls, one-row metric scale and bottom input hints. Shared controls have one implementation rather than tab-specific copies.

| Group | Atom | Electron shells | Hadron |
|---|---|---|---|
| Object | Element, isotope, status and nucleon selection | EM vacuum and proton/electron presence | Weight diagrams, resonances and leptons |
| Preparation | — | Quantum numbers, real orbitals and coherent preparation | — |
| Interactions | — | Photon energy/polarization and E1 route | Channels, decays, weak collisions, resonance formation and color-exchange mode |
| Display | Currents, spin, orbital visibility, pions, quarks, background opacity and shells | Current, spin, point budget, size, opacity, coloring, flow, traces, arrows and cutaway | Brightness, catalog opacity, boundaries, cloud and exposure |
| Camera | Axial/diagonal views, Fit, XYZ icon | Same, plus Auto fit | Same |
| Information | Composition, charge radius, energy and selected-particle card | Flow/emission statuses and recent events | Quantum numbers, composition/products, color exchange, oscillations and energies |
| Debug | Visual flux parameters | — | Visual flux parameters and model statistics |

Help is in a ? title popup, not mixed into action panels. Unsupported menu groups are absent. The ☰ scene button opens the panel list. Titles provide collapse, help, docking and close controls. Docking choices are left, floating and right. Window identities use stable tab/menu indices, independent of translated titles.

Columns default to 310 logical pixels and resize within 240–560. Narrow windows shrink both proportionally to retain at least 320 pixels for the scene. Double-click resets width. Natural panel heights are retained if they fit; large panels share remaining height when space is scarce. Information and the hadron Object diagram grow into spare space. Collapsed panels occupy a title row. Separators redistribute neighboring panel heights; double-click restores automatic allocation.

Floating windows drag by their titles and resize from the lower-right corner. Double-click the corner to fit content. New windows seek free scene space, avoiding clocks, other windows and reserved headings/logs. Excessively tall content scrolls without covering protected controls. Child UI isolation prevents long formulas from changing outer geometry. The camera is a compact scene-corner block, not a column panel.

The shared time overlay centers on the scene and fits its content width. It includes playback, ×0.25/×0.5/×1/×2/×4, a slider, stepping and restart. Tab-specific physical clock controls wrap beneath it. Scene headings move down only if needed. Hovering panels or clocks never rotates or picks objects behind them.

Preferences include `menu.N`, `menu_position.N`, `menu_collapsed.N`, `menu_size.N`, `menu_height.N` and per-tab `column.N` widths. The saved locale is global; camera/display choices remain per-tab. Physical state is not serialized. The legacy nucleus tab maps to the full atom; obsolete standalone-nucleus preferences are ignored.

## Crate boundaries

The application shell owns window, header, tabs, persistence and capture. Common owns geometry, localization, LaTeX, inspection and UI scaffolding. Atom owns hydrogen/many-electron calculations. Hadron owns color dynamics, reactions and particle catalogs. Nucleus owns nuclear dynamics/radii and embedding only. Multiscale composes those models into one metric scene. Common must not depend on a physics plugin.
