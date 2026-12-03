# Particle inspection

`physbox-common::inspection` owns only geometry, stable ids, links, selection history and card layout. Each physics model supplies properties and picking targets. Scene clouds, target radii and camera focus use the same positions/projection; hidden details do not become clickable just because their parent is visible.

Particles can be selected during playback or pause. A smooth real-time camera translation follows the selected object without changing angle or zoom. Selection history records particles only; side mouse buttons move back/forward while skipping vanished objects. A target disappearing clears its child selection. In hadron experiments, clearing a child returns to the primary object, which is selected by default. Primary brightness has a separate Display setting.

Composition and products form a tree: solid links connect constituents, dashed links connect reaction/decay products to their parent. Archived decayed particles keep dashed outlines and information but no cloud or hit target. Parent/child links are underlined cyan navigation links. Diagrams may grow vertically and paginate large chains without silently dropping products.

Selectable objects include nucleons, virtual pions, valence quarks, active gluons, virtual sea pairs, meson subsystems, incoming beams, weak carriers and outgoing products. Gluon cards show the SU(3) state, basis, source and target. Diagonal carriers also show coupling factors and unchanged color. Neutral meson mixtures do not acquire fictitious fixed flavors through selection.

Selected shells get a cyan/turquoise accent; points brighten and slightly enlarge. Other particles dim by ownership rather than spatial proximity, so overlapping clouds remain distinguishable. Disabled shells stay disabled; no replacement selection circle is drawn. Selected pions link to their two nucleons, selected gluons to source/target quarks. Related endpoints receive secondary brightness, distinct from primary selection.

The Atom nucleon list and scene inspection share one selection. Empty clicks, Esc, Close and All nucleons clear it consistently. Child selection maps to its parent nucleon in the list. List selection can focus nucleons even at atomic scale without enabling invisible scene hit targets.

Quark and antiquark shells inside a pion use the ordinary particle-shell setting. The pion's overall outer shell has its own independent setting. Down-flavor packets are visually 1.5 times larger than up packets to help identification; this is not a measured elementary-quark radius. Mixture components keep equal sizes without a classical flavor choice. Quark labels are smaller/dimmer and below parent particle labels.

Mathematical values use the common LaTeX renderer/cache. Bundled Noto Sans and Noto Sans Math provide portable fallback glyphs. If rasterization fails, readable text substitutes include hbar and 1/2. Ordinary prose remains text in either language. See [localization](localization.md).
