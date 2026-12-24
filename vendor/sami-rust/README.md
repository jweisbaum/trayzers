# SAMI runtime for Trayzers

This is a snapshot of the native `sami-rust` 0.1.0 crate used by
Trayzers. The app adds an initial-density callback and uses the
shared `Accelerator::step` field-line kernels and geographic profile sampler.
Trayzers Auto tries CubeCL, direct wgpu and then CPU. Both GPU paths
chain source calculation and ion sweeps with one readback per tile.
See the [pipeline and validation notes](../../docs/sami3-field-pipeline.md).
The original `Sami3::step` remains the double-precision CPU reference. The standalone
examples, benchmark archive, external validation tools and original Fortran
distributions are omitted. The included test data supports the Rust unit tests.

See [NOTICE](NOTICE) for attribution, [PORT_STATUS.md](PORT_STATUS.md)
and [REFERENCE_DEVIATIONS.md](REFERENCE_DEVIATIONS.md) for model limitations.
[CONFIGURATION.md](CONFIGURATION.md) and [OUTPUTS.md](OUTPUTS.md) describe
the standalone crate. The app exposes a subset of those controls.
