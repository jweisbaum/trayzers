# Python raytracers in Trayzers

A local Python environment can supply a raytracer for **Raytracing**, **Live Verify** and **Benchmark**. The built-in methods, Ensemble and offline history work without Python. The companion repository is [jweisbaum/pytrayzers](https://github.com/jweisbaum/pytrayzers/tree/feature/pytrazers). Its Python package is named **pytrazers**.

## Set up an environment

Use Python 3.10 or newer. The SDK needs only the standard library at runtime. Each optional example has a separate package. You can use a different interpreter for every registration, including multiple versions of the same solver.

```sh
git clone --branch feature/pytrazers https://github.com/jweisbaum/pytrayzers.git
cd pytrayzers
python3 -m venv .venv
.venv/bin/python -m pip install -e .
.venv/bin/python -m pip install -e examples/hamiltonian
.venv/bin/python -c "import sys; print(sys.executable)"
```

On Windows use `.venv\Scripts\python.exe`. To try the smaller spherical Snell example, install `examples/snell`. A local Python file can use just the SDK and its own dependencies.

1. Open **Library → Python Raytracers** and choose **Add Python raytracer**.
2. Enter a **Name** or leave it blank to use the solver’s name. In **Python path**, select your environment’s Python executable.
3. Enter `entry:hamiltonian`, `entry:snell` or select a Python file. For a local file, **Class Name** defaults to `Solver` and also accepts the name of a factory function.
4. Choose **Trust, check and save**. This launches Python, imports the implementation, checks the protocol and reads its capabilities. If the check fails, the form stays open with the error. Correct the entry and try again, or choose **Cancel** or the back arrow to discard the draft. The first actual job runs the numerical code.
5. Check the box beside a solver to enable it. Hover over a disabled option in a picker to see which geometry or compute setting it requires. To compare two environments in one run, register each separately.

Each run starts a fresh worker. Use **Edit** to recheck the registration after changing supported modes, geometries or devices. Editing preserves the enabled state. **Remove** deletes only the registration. Completed raytraces remain available in the map, slice and **Graph Playground** pickers wherever their data fits. A benchmark referencing a disabled or removed solver needs that solver enabled or replaced before it can run again.

**Only run code you trust.** Python has your account's permissions. Registration paths live in the local settings file. Opening saved plots, loading benchmarks or starting Trayzers does not launch Python. No Python interpreter is bundled or installed by the app.

## Choosing an operation

| App operation | Python geometry |
| --- | --- |
| 2D fan, homing or homing ranges with Great-circle only | `section` |
| The same slice operations with Great-Circle or Non-GC, or Non-great-circle only | `volume` |
| 2.5D map | `sweep` |
| 3D single-frequency map or 3D frequency sweep | `volume` |
| Live Verify | First supported geometry from `sweep`, `section`, `volume` |

The original interface integrates one leg for each launch in a batch. Rust uses the same flight queue, ground reflections, endpoint search, projection, scoring and plotting that it uses for the built-in raytracers. It can call Python repeatedly for a multi-hop path or a homing iteration. One worker serves the entire job and handles one frequency per call. Scalar and paired O/X propagation are supported. O and X continue independently. Custom mode conversion, solver-provided homing and custom reflection losses are outside protocol 1.

The SDK offers batched density, magnetic and soil queries. For channels without a local snapshot, the following host query path is used. The worker writes coordinates into a memory-mapped scratch file. Rust samples the exact frozen medium and returns results in order through that file. This keeps the same coastline, SoilGrids sample radius and field interpolation in both languages. ECMWF moisture can update permittivity only where SoilGrids supplies a conductivity estimate. Unsampled land uses average ground. Batch nearby queries to amortize the round trip. The separate ray buffer carries start positions, directions, modes, outcomes and path samples. Control messages use bounded UTF-8 JSON lines over private pipes.

The [Python API and examples](https://github.com/jweisbaum/pytrayzers/tree/feature/pytrazers#implement-a-solver) describe units and solver responsibilities. GPU-capable plugins report their actual backend. The app checks that report against **Compute Backend**. A CPU-only solver is unavailable under Force GPU.

## Optional accelerated solvers

Install SDK 0.1.1 or newer and the local examples together from the pytrayzers root. Only the accelerated examples need Numba. No Python dependencies are added to the desktop build.

```sh
.venv/bin/python -m pip install --only-binary=numba,llvmlite,numpy -e . -e examples/hamiltonian -e examples/ionotrace -e examples/numba
.venv/bin/python -m pytrazers.check entry:hamiltonian-numba --case 3d --hops 3 --profile
.venv/bin/python -m pytrazers.check entry:ionotrace-numba --case sweep --hops 2 --profile
```

Register each entry in **Library → Python Raytracers** using the same interpreter. Select **CPU** or **Auto**. The scalar entry compiles propagation and density sampling. The O/X entry compiles local sampling and the IonoTrace derivatives. Its step controller runs in NumPy. Run a reference entry alongside it to compare stop codes and endpoint locations.

A compatible solver can request either of two protocol 2 features. Older registrations and single-leg solvers continue to work. The app probes the active worker for each run. Recheck the registration to refresh the capabilities displayed in the Library. `trace_paths` indicates multi-hop support, `Ne` requests local density and `B ≈ 2°` requests an interpolated magnetic field.

* **Multi-hop batches** use the configured hop limit. Rust still accepts or rejects each hit, scores losses and handles searches. A precomputed leg is reused only for a matching launch, mode, hop, carrier, integration settings and path policy. When the engine changes course or the bounded cache fills, it can request another batch. The app can discard speculative legs. Keep `trace(batch)` available for single-hop requests.
* **Shared fields** are job-private memory maps. Density preserves the section basis or the native volume spacing and vertical knots. Magnetic sampling is an opt-in approximation on a 2° grid with at most 50 km vertical spacing. Gradients can differ from direct WMM evaluation. Omit `field` from `SolverSpec.shared_fields` for host evaluation. Unsupported snapshots and unrequested channels use host queries. Soil stays in Rust. Grid preparation uses temporary disk space and can outweigh savings on small jobs.

See the SDK [performance guide](https://github.com/jweisbaum/pytrayzers/blob/feature/pytrazers/docs/performance.md) for the API, numerical assumptions, testing and wire layout. The worker's snapshots are separate from ray-only `.trz` files.

## Benchmarks

Select Python methods in the **Raytracer** picker on **Benchmark**. Each solver and path runs separately with the selected density, launch settings, terrain and conductivity source. The app starts a new Python process per benchmark row. Cancel stops the active worker and remaining queue.

Expand a row to see its saved rendering and environment information. Wall time includes Python startup. Raytrace time includes solver calls, communication and the Rust search. Python trace time is the worker's measurement inside `trace`, including any field lookups. This overlaps Raytrace. Worker setup includes imports and preparation. The recorded revision is the local file digest or installed distribution name and version. External package dependencies and imported source files are not archived. Keep a lock file with your research project.

New reports include worker encode/decode time, local lookup time, host evaluation, approximate communication overhead, request and point counts, and reused hops. Solver time includes fused sampling and first-use compilation where applicable. The leg total includes speculative work. Compare equal model epochs and launch settings. Check wall time as well as warm solver time, particularly for short runs.

## Integration tests

From the Trayzers checkout, point the opt-in tests at an environment containing the SDK and both examples.

```sh
export PYTRAZERS_PYTHON=/absolute/path/to/.venv/bin/python
export TRAYZERS_RAY_BACKEND=cpu
cargo test --bin Trayzers python_ -- --ignored --nocapture --test-threads=1
# With the optional compiled examples installed
cargo test --bin Trayzers accelerated_example_fans -- --ignored --nocapture
```

The deterministic fixture uses a synthetic reflecting layer to test the worker boundary, O/X launches, conductivity and saved-output parity between interactive runs and benchmarks. It is not an ionospheric prediction model. Other tests exercise the installed examples on NeQuick and cancel a stalled interpreter.

The accelerated fixture runs two-hop NeQuick fans, checks continuation reuse and frequency isolation, and prints the first and repeat timings against forced protocol 1 on the same atmosphere. It compares scalar endpoints and reports O/X differences.
