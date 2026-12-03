# Unified metric atom

One viewport shows one object across atomic, nuclear and hadron scales. Geometry is always in meters; camera span is logarithmic. Detail visibility changes smoothly without replacing independent scenes. The selected nucleon keeps its identity, quark state, motion and color history while zooming. Picking and camera focus use the same calibrated centers as rendering.

The Bohr radius is 5.29177210544×10⁻¹¹ m. Nuclear charge rms data calibrate nucleon-center distributions, including the neutron's signed second charge moment; this is not a positive neutron size squared. Where no measurement exists, radii are labeled estimates. The 95% matter shell is distinct from charge rms. A scale-gap screen marker does not enlarge the nucleus.

The catalog includes NUBASE2020 H–Li ground states without duplicate isomers and representative Be–Ar isotopes. Nuclear resonances may have illustrative electronic shells but are explicitly not stationary atoms. The electronic state is a restricted variational Slater determinant in normalized 1s/2s/2p/3s/3p functions. Direct/exchange radial Slater integrals and exact s/p angular coefficients are included; correlation beyond the determinant is omitted.

Real p orbitals have angular density proportional to cos²(theta), with inverse-CDF sampling that preserves the nodal plane. Filled p subshells sum to a spherical density. Subshells/axes have distinct colors; per-orbital visibility and Solo controls expose individual lobes.

For real orbitals, j_Sch = Im(ψ*∇ψ) = 0. Pauli adds j_spin = ½∇ρ × σ in atomic units, so v = ½∇lnρ × σ. Doubly occupied orbitals split samples equally between opposite spins; their currents cancel in total, including closed He/Ne/Ar shells. Hund filling sets unpaired p spins. Density and derivatives come from the same normalized basis.

Axisymmetric s/p_z transport uses exact rotation. p_x/p_y use RK4 with node-adjacent step limiting and a 128-step budget; rare near-node samples may not complete the full requested interval. Shell clocks use independent slowdowns τ = 0.08 r₅₀² t for readable current structure, not synchronized physical layer time. Pause freezes both current transport and resampling.

Nuclear centers use bound effective dynamics for the supported light demonstration isotopes and qualitative bounded internal motion otherwise. Proton/neutron sites alternate over both hemispheres. Merging nucleon shells use a smooth field union; the overall nucleus has a separate shell. Virtual pions may coexist. Charged exchanges conserve charge at both vertices and change nucleon identities while retaining selection. Pion quarks and color changes follow exposure preferences. Unrelated exchanges dim with unrelated nucleons.

Each nucleon has independent 3D valence motion, orientation, phase and rate around a comparatively fixed Y junction. Center motion and local sample inertia are combined before shell deformation, keeping point clouds inside their fluctuating shells. These effective visual models do not solve QCD or a quantum nuclear many-body problem.

## Exposure and sampling

Short exposure resolves quarks, gluon strings and active carriers. Medium adds a virtual-pair sea while retaining strings and most valence brightness. Long exposure leaves a dense averaged cloud. Resolved detail weight is v(t)=1−g(t)³: 0.875 at the midpoint, approximately 0.281 at 0.8 and 0.082 at 0.9. Width scales by 0.65+0.35v(t), without moving centers or changing composition.

Point budgets vary continuously with zoom/exposure. Nested populations fade across 128 sample indices to avoid abrupt LOD jumps. Points × multiplies the automatic budget from 0.25 to 4; normal banks extend using orthogonal mixtures rather than duplicated coordinates. The long-exposure cache grows on demand and is rebuilt with atom composition. Pions use a compact local scale with a broad isotropic cloud so high exposure does not remain a dumbbell. Their outer-shell opacity is independent.

Debug parameters for junction width and trajectory attraction are shared with standalone hadrons. Paths for exchange, pair creation/annihilation and fusion use smooth arcs, pinned at the relevant moving endpoints. Show gluon trajectories displays the same samplers used for motion in the selected hadron. These debug curves are not a track rendering mode or a QCD force solution.

References: [spin current](https://arxiv.org/abs/1908.03276), [NIST argon](https://physics.nist.gov/PhysRefData/Handbook/Tables/argontable1_a.htm), [NIST isotope composition](https://physics.nist.gov/cgi-bin/Compositions/stand_alone.pl).
