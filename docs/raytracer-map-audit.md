# Raytracer map verification

The historical table below covers the original 29 raster choices. With the
two path comparisons, single-frequency runs offer 22 layers, or 23 in 3D
with Either enabled. Only sweeps include MUF, FOT,
best band, usable window width, SPROB and the three failure percentages.
The checks compare geometry, projection, units, selection rules and arithmetic
against controlled inputs. They do not measure real-world reception.

## Why operating frequency looked like a solid circle

The fixed-frequency layer painted the requested carrier in every cell, even
where the model found no path. In the 14 MHz check this colored **755 extra
cells**. The corrected layer draws the 397 unblocked arrivals, including 19
below the reliability goal. The same rule reproduced the SNR footprint in all
seven follow-up runs, including 3D path filters and Homing Ranges.

![Before the fix all 1,152 cells were colored. After the fix 397 cells have a return and 378 reach the target.](raytracer-frequency-check.svg)

The plot uses the polar grid values. Gray marks cells outside each selection.
A fixed carrier has a single color. To compare frequencies within a run,
choose **Best band by location** with a frequency sweep enabled, or
select **Use best frequency per cell** to apply the highest-SNR carrier
at each receiver. The original Homing Ranges comparison below used the
previous map interface. The map uses fans for fourteen methods and
automatically uses endpoint searches for F and J.

The updated [frequency sweep test](../src/raytraces/map/tests.rs) used
7 and 14 MHz at 7.5 W on a controlled WAM-IPE profile. The fan launched
on 24 bearings and projected onto eight bearings × 12 ranges. Across all
96 cells, the selected frequency, SNR and received power matched the
stronger result from two independent fixed-frequency runs. Both frequencies
won cells, and cells without either arrival stayed blank. A separate test
confirmed that an additional fixed carrier outside the custom sample grid
cannot extend the MUF or split the usable window.

## What changed in matched runs

Method C used a NeQuick 2 configuration with its default settings, quiet
drivers, the embedded noise maps, a 10° geographic density grid and station A
at 40° N, 75° W. The main grid had 24 bearings × 48 ranges out to 90°.
The comparison held the original fan fixed at 0.5° through 82° in 2.5° steps,
including the upper endpoint. The daytime test used 14 MHz, 100 W, a 3 kHz
receiver and a −10 dB SNR target at 16:00 UTC on 21 December 2026.
Unless noted, runs used two hops and isotropic endpoints.

| Check | Before | After |
|---|---:|---:|
| 3D cells found with Both but missing from the union of the two 5 km route filters | 35 of 397 | 0 of 397 |
| 3D cells where the stronger of the filtered results disagreed with Both | 11, up to 3.20 dB | 0 |
| Daytime median SNR over the same 397 2.5D arrivals | 22.96 dB | 16.74 dB |
| Nighttime median SNR at 04:00 UTC and 7.1 MHz over 506 arrivals | 6.33 dB | 16.06 dB |
| Cells reaching 90% reliability with a synthetic 40° ridge in the northeast quadrant | 292 | 274 |
| Long-path arrivals with 14 hops on a 48 × 48 world grid | 221 | 329 |
| World cells with both arcs available for the power comparison | 156 | 214 |

The fan now classifies a projected arrival after interpolation. Bracketing
rays survive crossings of the great-circle threshold and the antipode.
Coverage counts include very weak arrivals. Only four of the 329 long-path
arrivals cleared the 90% reliability target in the corrected model.

**Sampling still matters.** On the same elevation range a 0.5° fan found 428
arrivals. The 2.5° fan missed 32 of those cells and added one. The 1° fan
missed seven and added none. Current map defaults use 1° steps from 1° through
90°. The finer reference is also sampled. A separate eight-cell one-hop
check found four returns with the original fan and five with homing. The
four common SNR values agreed within 0.76 dB. The full 1,152-cell homing
comparison was stopped for runtime. Use **Refine coverage gaps** for
targeted searches near fan returns, or Slice homing to check a specific link.

## Individual checks

The deterministic budget fixture in [the map tests](../src/raytraces/map/tests.rs)
uses a 100 W transmitter at 14.1 MHz, 1 kHz bandwidth, 34 dB external noise
figure, −10 dB required SNR and 90% reliability target. A one-watt received
level of −129 dBm yields −109 dBm against −110 dBm of noise. Independent normal
distribution values at 11/8 and 5/8 supply the expected probabilities.
Other cases isolate terrain, path selection and antenna effects.

The **Cells** column counts populated cells in a separate 1,152-cell 2.5D
daytime run with the HF scan and a
synthetic 40° horizon in the northeast quadrant. Counts include valid zeros.
The **Values** column counts distinct stored values before display rounding.
Four layers have one value each. The transmitter used a fixed frequency,
a single isotropic antenna and a binary terrain mask. The two-hop limit
left no common long and short path. A 14-hop world run verified that layer.

The failure map accounted for all 1,152 receivers. The search found no
14 MHz path at 755 cells, terrain blocked 105, and 18 had an arrival below
target. The other 274 met the target.
The band scan found an unblocked return at 537 cells across seven bands.
Recomputing SPROB from the exported frequencies, MUF and reliability with
an independent normal CDF agreed to within 0.00002 percentage points.

| Raster | Cells | Values | Checked result or interpretation |
|---|---:|---:|---|
| Blocked by TX terrain | 105 | 1 | The synthetic ridge removed 105 of 397 arrivals. A clear alternate ray prevents a blockage flag. |
| Reliability | 1,152 | 253 | 91.5434% for the fixture's 11 dB margin. No usable path scores zero. |
| MUF | 644 | 7 | 14.1 MHz in the fixture. A separate blocked 21.2 MHz return still sets the pre-terrain MUF. |
| Takeoff angle | 292 | 292 | 15° at A. The angle stays unchanged on a power sweep. |
| Receive angle | 292 | 292 | 11° at the remote receiver, independent of the takeoff angle. |
| S-units | 292 | 252 | S3 at −109 dBm. The display caps at S9. |
| Received power | 292 | 292 | −139 dBW. Reducing 100 W to 0.1 W lowered every common received level by 30 dB. |
| Best band | 537 | 7 | 20 m in the fixture. A stronger off-band carrier cannot displace a sampled amateur band. |
| Ground bounce points | 110 | 6 | One intermediate ground reflection. The receiver is excluded. Shared ray prefixes count once. |
| Ionosphere bounce points | 214 | 10 | Two turns. The engine uses the geographic apex of each leg. |
| SNR | 292 | 292 | +1 dB. The 30 dB power change shifted SNR by the same amount. |
| RPWRG | 292 | 292 | −0.7476 dB. This is excess power relative to the selected target. |
| SPROB | 292 | 252 | 45.7717% at the sampled MUF. The availability term is 0.5 there. |
| MPROB | 292 | 97 | 73.4014% for the qualifying second ray. Coincident arrivals are excluded. No primary return leaves the cell blank. |
| Mode | 292 | 5 | 2F2 in the fixture. Tests also cover E and mixed hops. Classification uses a 150 km apex cutoff. |
| Loss | 292 | 292 | 159 dB net, including antenna gain. Changing TX watts left loss unchanged. |
| TGAIN | 292 | 1 | +4 dBi. A 30 dB null between fan bearings lowered the received signal by 30 dB. |
| Usable window width | 537 | 27 | 3.975 MHz from the 10.125 and 14.1 MHz samples. Failed samples split windows. Unsampled frequencies remain uncertain. |
| FOT | 644 | 7 | 11.985 MHz, or 85% of the sampled MUF. |
| Number of bounces | 292 | 2 | Two ionospheric turns for the two-hop fixture. |
| Best TX antenna | 292 | 1 | The higher-scoring real placement wins. An unassigned 0 dBi reference no longer beats a real −6 dBi placement. |
| Minimum TX power | 292 | 292 | 84.1863 W for 90%. Independent of the current TX watts. |
| Asymmetry | 292 | 292 | −41.5434 percentage points with 10 W remote power and 35 dB home noise figure. Positive means A hears the remote station more reliably. |
| Long minus short advantage | 0 | 0 | −6 dB when the long signal is 6 dB weaker. Reversing the selected arc preserves the sign for a fixed pair. |
| Reason for lack of connection | 878 | 3 | This historical run grouped all missing paths together. Current maps distinguish the observed causes described below. |
| Failures from terrain | 1,152 | 17 | One of three failed samples gives 33.33%. Missing terrain leaves this layer unavailable. |
| Failures with no path | 1,152 | 31 | One of three gives 33.33%. The count includes route exclusions and search misses. |
| Failures from signal | 1,152 | 21 | One of three gives 33.33%. The percentages sum to 100% where failures were recorded. |
| Operating frequency | 292 | 1 | The fixed-carrier layer covers only receivers with a return. A separate 7, 14 and 21 MHz Homing Ranges scan selected 14 or 21 MHz in seven of eight cells. |

## Interpretation and repeat checks

The [route comparison test](../src/raytraces/map/engine.rs) checks the
class of the winning 3D arrival against two separately filtered reference
maps, with adaptive sampling both on and off. The application retains the
class during projection and needs only one survey. The [arc comparison
tests](../src/raytraces/map/tests.rs) check both arc selections, local
receiver noise, equal powers, a single returning arc and no arrivals.
They also check that best-frequency sweeps match the winning fixed-frequency
map and that the default single-method, single-frequency map runs one pass.

The [failure tests](../src/raytraces/map/failure.rs) check the distance
comparison in both directions around Earth, out-of-map landings, empty
sectors, counts and hover labels. The [map tests](../src/raytraces/map/tests.rs)
check that an unrelated frequency cannot overwrite a fixed-frequency reason
and that conflicting misses in a best-frequency sweep are independent of
sample order. The three aggregate sweep percentages retain their original
definitions.

The [display tests](../src/raytraces/map/display.rs) exercise all 31 textures,
legends, missing values and opacity. Geometry tests cover the innermost
range, rotation, the date line and globe limb. Split views render up to
1,536 pixels per side when settled and 384 during motion.

The [engine tests](../src/raytraces/map/engine.rs) exercise real returned rays,
including terrain, antenna nulls, long paths and threshold crossings. The
[medium tests](../src/raytraces/medium.rs) cover the poles, saved SAMI3
drivers, WAM-IPE heights and geographic density sampling. The 16-method
3D ensemble test uses a controlled WAM-IPE-shaped fixture. It exercises the
shared snapshot and each method's outputs. It does not establish live feed
accuracy or test every possible combination of model and solver.

The estimates depend on quiet D-region absorption, an 8 dB signal spread,
reciprocal propagation for asymmetry and finite frequency sampling. SPROB and
MPROB are app proxies. The [VOACAP output definitions](https://www.voacap.com/2023/voacap-windows-output.html)
and [service probability caveat](https://www.voacap.com/2023/itshfbc-help/voacap-faq.html)
give background on the terminology. The app's loss estimate is simpler
than the full [ITU-R P.533 circuit model](https://www.itu.int/dms_pubrec/itu-r/rec/p/R-REC-P.533-14-201908-I%21%21PDF-E.pdf#page=13).
The [map guide](../README.md#raytracer-maps) explains the model assumptions.

Run the app's automated raytrace checks from the repository root.

```sh
cargo test --locked --offline raytraces::
```
