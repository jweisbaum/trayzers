// Generated from kernels.rs with CubeCL 0.11.4. Do not edit.
@group(0) @binding(2) var<storage, read_write> v9: array<f32>;
@group(0) @binding(1) var<storage, read_write> v5: array<u32>;
@group(0) @binding(0) var<storage, read_write> v1: array<f32>;
struct info_st { static_meta: array<u32, 4> }
@group(0) @binding(3) var<storage, read> info_var: info_st;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) v112: vec3<u32>, @builtin(num_workgroups) v114: vec3<u32>, @builtin(local_invocation_index) v121: u32) {
let v128 = &v9;
let v129 = &v5;
let v130 = &v1;
let v3 = u32(0);
let v86 = info_var.static_meta[2];
let v113 = v112[2];
let v90 = u32(v113);
let v115 = v114[1];
let v92 = u32(v115);
let v93 = v90 * v92;
let v116 = v114[0];
let v95 = u32(v116);
let v96 = v93 * v95;
let v117 = v112[1];
let v98 = u32(v117);
let v101 = v98 * v95;
let v102 = v96 + v101;
let v119 = v112[0];
let v104 = u32(v119);
let v105 = v102 + v104;
let v123 = u32(64);
let v108 = v105 * v123;
let v122 = v121;
let v110 = u32(v122);
let v111 = v108 + v110;
let v15 = v111 < v86;
if v15 {
let v20 = &(*v129)[v3];
let v21 = *v20;
let v22 = u32(v21);
let v25 = u32(1);
let v27 = &(*v129)[v25];
let v28 = *v27;
let v29 = u32(v28);
var<function> v87_store: u32;
let v87 = &v87_store;
*v87 = v111;
var<function> v88_store: u32;
let v88 = &v88_store;
*v88 = v111;
let v39 = v111 / v22;
let v40 = v39 % v29;
let v42 = v40 > v3;
if v42 {
let v43 = v111 - v22;
*v87 = v43;

}
let v45 = v40 + v25;
let v46 = v45 < v29;
if v46 {
let v47 = v111 + v22;
*v88 = v47;

}
let v51 = &(*v130)[v111];
let v52 = *v51;
let v55 = *v88;
let v57 = &(*v130)[v55];
let v58 = *v57;
let v59 = v52 + v58;
let v60 = f32(0.5);
let v64 = *v87;
let v66 = &(*v130)[v64];
let v67 = *v66;
let v73 = v67 + v52;
let v75 = v60 * v73;
let v127 = fma(v60, v59, v75);
let v78 = v60 * v127;
let v82 = &(*v128)[v111];
*v82 = v78;

}
return;

}

