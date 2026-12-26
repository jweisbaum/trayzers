# Antenna import fixtures

Test files for the importers in `src/antenna/formats/`.

`40m-Dipole.ez`, `20m-10m-GP-WA7ARK.ez`, `W6NBC_40m_Vert_2El_OVF.ez` and
`K6STI-RX-Loop.ez` are EZNEC models from the antennaknobs project,
https://github.com/stevenmburns/antennaknobs (MIT licence, © 2024 Steven
Burns). They exercise a plain dipole, a trap ground plane fed through a
virtual segment, two phased verticals fed through L networks, and a receiving
loop fed from two corners through a crossed line.

`dipole_20m.maa` (MMANA-GAL), `yagi3.nec` (NEC-2 deck) and
`ve3ksm_dipole.json` (VE3KSM Antenna Studio save) were written for these
tests.

`nf2ff.h5` and `nf2ff-legacy.h5` are synthetic openEMS layout fixtures.
They encode the same 5 × 4 angular grid using different numeric types and
dimension orders. The peak at theta 45° and phi 180° has a linear
directivity of 4. Regenerate with `python3 nf2ff_fixture.py` using h5py and NumPy.
