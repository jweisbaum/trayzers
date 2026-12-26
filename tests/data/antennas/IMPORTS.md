# Checking antenna imports

Run `cargo test --locked --bin Trayzers antenna::` for the model, pattern,
placement and disk round-trip tests. The small HDF5 examples can be
regenerated using [the fixture script](nf2ff_fixture.py).

To check the parsers against public examples, use **Library → Antennas →
Choose files…**. Third-party project files are kept out of this repository.

| Input | What to check |
|---|---|
| [AutoEZ collection](https://ac6la.com/adhoc/17-15_CR_Dipoles.zip) · 17m-15m Coupled Bent Dipoles.weq | 16 wires, 70 segments, 1 feed, 18.118 MHz |
| [AutoEZ four-square examples](https://ac6la.com/adhoc/4sqModels.zip) · Vertical 3-el Parasitic.weq | 45 wires, 130 segments, 6 loads, 3.65 MHz |
| [xnec2c G5RV](https://github.com/KJ7LNW/xnec2c/blob/master/examples/10-80m_G5RV.nec) | 2 wires, 102 segments and 1 feed line. The sweep starts at 3 MHz. |
| [FEKO example](https://raw.githubusercontent.com/ansys/pyaedt/main/tests/system/general/example_models/ff_test/test.ffe) | One 10 GHz entry, 18.29 dBi at the zenith |
| [CST example](https://raw.githubusercontent.com/ansys/pyaedt/main/tests/system/general/example_models/ff_test/test.ffs) | Separate patterns at 76, 76.5 and 77 GHz. Each power and frequency value is on its own line. |
| [HFSS element](https://raw.githubusercontent.com/ansys/pyaedt/main/tests/system/visualization/example_models/T46/eep/element_1_1.ffd) | One 31 GHz entry. Leave accepted power empty to normalize to directivity. |
| [HFSS single cut](https://raw.githubusercontent.com/ansys/pyaedt/main/tests/system/general/example_models/T04/test.ffd) | The importer should explain that this file has only one phi direction and cannot supply a 3D pattern. |

The microwave examples exercise file formats and unit conversions. For HF
raytracing use a pattern evaluated in the operating band. To check placement
orientation, place a pattern with a phi 90° maximum at a bearing of 135°,
then check for maximum gain towards 45° true.
