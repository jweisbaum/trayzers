"""Generate the two tiny openEMS NF2FF test layouts. No solver required."""
from pathlib import Path
import h5py
import numpy as np

for legacy in (False,True):
    name = "nf2ff-legacy.h5" if legacy else "nf2ff.h5"
    with h5py.File(Path(__file__).with_name(name), "w") as f:
        dtype = np.float32 if legacy else np.float64
        f["Mesh/theta"] = np.deg2rad([0,45,90,135,180]).astype(dtype)
        f["Mesh/phi"] = np.deg2rad([0,90,180,270]).astype(dtype)
        f["Mesh/r"] = np.array([1.])
        g = f.create_group("nf2ff")
        g.attrs["Frequency"] = np.array([14200000.],dtype)
        g.attrs["Dmax"] = np.array([4.],dtype)
        g.attrs["Prad"] = np.array([1.],dtype)
        for component in ("E_theta","E_phi"):
            field = np.ones((5,4),dtype=dtype)
            if component == "E_phi":
                field[1,2] = 3
            key = component + "/FD/f0"
            if legacy:
                g[key+"_real"] = field.T
                g[key+"_imag"] = 0*field.T
            else:
                g[key] = field.astype(np.complex128)
