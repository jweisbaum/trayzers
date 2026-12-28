# Python raytracers in Trayzers

A local Python environment can supply a raytracer for the normal slice and map controls and for all five tests in **Library → Benchmark**. The built-in methods, Ensemble and offline history work without Python. The companion repository is [jweisbaum/pytrayzers](https://github.com/jweisbaum/pytrayzers/tree/feature/pytrazers). Its Python package is named **pytrazers**.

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

1. Open **Settings → Python raytracers → Manage**.
2. In **Python path**, select the Python executable in your environment. Enter `entry:hamiltonian`, `entry:snell` or select your own Python file. For a local file, **Class Name** defaults to `Solver` and also accepts the name of a factory function.
3. Give the registration a label. Choose **Trust, check and save**. This launches Python, imports the selected implementation, checks the protocol and reads its capabilities. The first actual job runs the numerical code.
4. Select the new solver in a map, slice or benchmark. To compare two environments in the same test, register each separately. Methods A–P remain the members of the built-in Ensemble.
5. Edit the file and run again. A fresh worker reads your changes. Recheck the registration after changing supported modes, geometries or devices. **Remove** removes a binding and leaves the Python environment alone.

**Only run code you trust.** Python has your account's permissions. Registration paths live in the local settings file. Opening saved plots, loading benchmarks or starting Trayzers does not launch Python. No Python interpreter is bundled or installed by the app.

## Choosing an operation

| App operation | Python geometry |
| --- | --- |
| 2D fan, homing or homing ranges with Great-circle only | `section` |
| The same slice operations with Either or Non-great-circle only | `volume` |
| 2.5D map | `sweep` |
| 3D single-frequency map or 3D frequency sweep | `volume` |

The Python solver integrates one leg for each launch in a batch. Rust uses the same flight queue, ground reflections, endpoint search, projection, scoring and plotting that it uses for the built-in raytracers. It can call Python repeatedly for a multi-hop path or a homing iteration. One worker serves the entire job and handles one frequency per call. Scalar and paired O/X propagation are supported. O and X continue independently. Custom mode conversion, solver-provided homing and custom reflection losses are outside protocol 1.

The SDK offers batched density, magnetic and soil queries. The worker writes coordinates into a memory-mapped scratch file. Rust samples the exact frozen medium and returns results in order through that file. This keeps the same coastline, SoilGrids sample radius and field interpolation in both languages. ECMWF moisture can update permittivity only where SoilGrids supplies a conductivity estimate. Unsampled land uses average ground. Batch nearby queries to amortize the round trip. The separate ray buffer carries start positions, directions, modes, outcomes and path samples. Control messages use bounded UTF-8 JSON lines over private pipes.

The [Python API and examples](https://github.com/jweisbaum/pytrayzers/tree/feature/pytrazers#implement-a-solver) describe units and solver responsibilities. GPU-capable plugins report their actual backend. The app checks that report against **Compute Backend**. A CPU-only solver is unavailable under Force GPU.

## Benchmarks

Select Python methods globally or per benchmark type. The tests use the regular UI workers, including the same capture time, launch settings, terrain and average land/sea soil model. The app starts a new Python process per benchmark row. Cancel stops the active worker and remaining queue.

Expand a row to see its saved rendering and environment information. Wall time includes Python startup. Raytrace time includes solver calls, communication and the Rust search. Python trace time is the worker's measurement inside `trace`, including any field lookups. This overlaps Raytrace. Worker setup includes imports and preparation. The recorded revision is the local file digest or installed distribution name and version. External package dependencies and imported source files are not archived. Keep a lock file with your research project.

## Integration tests

From the Trayzers checkout, point the opt-in tests at an environment containing the SDK and both examples.

```sh
export PYTRAZERS_PYTHON=/absolute/path/to/.venv/bin/python
export TRAYZERS_RAY_BACKEND=cpu
cargo test --bin Trayzers python_ -- --ignored --nocapture
```

The deterministic fixture uses a synthetic reflecting layer to test the worker boundary, O/X launches, conductivity and saved-output parity across all five benchmark types. It is not an ionospheric prediction model. Other tests exercise the installed examples on NeQuick and cancel a stalled interpreter.
