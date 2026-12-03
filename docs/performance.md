# Rendering performance

One sequential stage can limit frame rate even when total CPU/GPU utilization is low. On a 12-thread CPU, one saturated logical thread is roughly 8.3% total utilization. Geometry preparation, global transparency sorting, UI layout, upload and submission can leave the GPU waiting. Aggregate utilization alone does not identify the bottleneck.

## Current implementation

- Native preparation uses the existing Bevy worker pool for independent nucleons, pions and the nuclear shell. Workers read model state without mutating physics or accessing egui. Results merge deterministically. Sequential fallback remains in WASM and without a worker pool.
- Analytic radial polynomials, gradients, sampling phases, projection trigonometry and long-exposure samples are cached. Independent sampling blocks have stable seeds, preserving results across task schedules and cloud-size increases.
- Large point/face arrays use three radix passes matching f32::total_cmp order. Small arrays retain comparison sorting. Combined buffers reserve total capacity before merging.
- The custom GPU pass receives compact 40-byte point/face instances. The shader builds point sprites; points and shells retain one global transparency order. Persistent buffers grow as needed. WebGL2 requires no storage buffers. Headless tests retain the CPU fallback.
- Points × calibrates zoom/exposure density. Optional automatic reduction targets 75 FPS after sustained samples below 60 FPS. Physics, probability distributions and shell geometry do not change with rendering budget. Track rendering has been removed.

GPU rendering moves sprite construction/submission to the GPU; quantum sampling, current evaluation, nuclear dynamics and global preparation still run on the CPU. More workers alone cannot remove all sequential stages.

## Reproduce a measurement

Build with `cargo build --locked`. For a native reference run, set these environment variables:

| Variable | Example |
|---|---|
| PHYSBOX_PREVIEW | multiscale-nucleus |
| PHYSBOX_PROFILE | 1 |
| PHYSBOX_CAPTURE | Absolute output path ending in .ppm |
| PHYSBOX_CAPTURE_FRAME | 150 |
| PHYSBOX_ANIMATED | 1 |
| PHYSBOX_NUCLIDE | 10,22 |
| PHYSBOX_LOG_SPAN | -14.240332155 |
| PHYSBOX_EXPOSURE | 0.5 |
| PHYSBOX_POINT_SCALE | 1 |

Run `target/debug/physbox.exe` with hidden stdout/stderr capture. It exits after writing the image and timing report. Overrides do not overwrite preferences. An explicit point multiplier disables automatic budget reduction for the reference run. Remove PHYSBOX_ANIMATED for frozen image comparison. PHYSBOX_CPU_CLOUDS=1 selects the CPU fallback; unset it for GPU comparison. Remove capture variables before a normal launch.

Reports discard warmup. `multiscale rendering` measures wall time; summed worker CPU times can exceed it and must not be added to wall time. `cloud sorting and mesh` includes compact-record assembly on the GPU path; `cloud GPU upload` runs in the render world. No timers/mutex traffic is created unless profiling is enabled. The harness does not claim hardware GPU timing.

## Recorded development measurements

These are historical Windows runs, not new measurements or guarantees. The heavy case used Ne-22, 5.75 fm span, medium exposure and Points ×1, an optimized dev build on Ryzen 5 2600 (6 cores/12 logical threads). Animated phases and concurrent pion counts can differ.

| Scene | Exposure/span | CPU → GPU FPS | Median frame ms | p95 frame ms |
|---|---|---|---|---|
| Ne-22, run 1 | Medium / 5.75 fm | 28.4 → 42.8 | 35.24 → 23.34 | 40.52 → 26.96 |
| Ne-22, run 2 | Medium / 5.75 fm | 28.7 → 41.7 | 34.87 → 23.99 | 40.40 → 29.68 |
| Ne-22, final point-only build | Medium / 5.75 fm | 28.5 → 42.2 | 35.07 → 23.69 | 38.70 → 28.20 |
| Ne-22, close | Medium / log10(m)=−14.7 | 52.0 → 63.0 | 19.23 → 15.88 | 23.54 → 19.49 |
| Ne-22, close | Long / log10(m)=−14.7 | 67.4 → 74.9 | 14.83 → 13.35 | 16.60 → 13.63 |
| Hadron, proton-sea | Saved exposure | 70.7 → 75.1 | 14.15 → 13.31 | 16.78 → 13.67 |

Frozen-scene CPU/GPU comparison retained transparency order: Ne-22 had 3 pixels differing by more than 3/255 out of 974,152 scene pixels, RGB RMSE 0.0189. Electron/hadron comparisons had no pixels above that threshold. These values describe that historical setup only. Headless SwiftShader checks establish WebGL2 compatibility, not hardware FPS.

The manual hydrogen microbenchmark is `cargo test -p physbox-atom cloud_profile -- --ignored --nocapture`. It is intentionally excluded from normal tests and asserts no fixed hardware threshold.
