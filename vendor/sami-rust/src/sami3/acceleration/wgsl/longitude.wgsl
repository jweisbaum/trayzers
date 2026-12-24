// Generated from kernels.rs with CubeCL 0.11.4. Do not edit.
@group(0) @binding(2) var<storage, read_write> v9: array<f32>;
@group(0) @binding(1) var<storage, read_write> v5: array<u32>;
@group(0) @binding(0) var<storage, read_write> v1: array<f32>;
struct info_st { static_meta: array<u32, 4> }
@group(0) @binding(3) var<storage, read> info_var: info_st;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) v119: vec3<u32>, @builtin(num_workgroups) v121: vec3<u32>, @builtin(local_invocation_index) v128: u32) {
let v135 = &v9;
let v136 = &v5;
let v137 = &v1;
let v3 = u32(0);
let v93 = info_var.static_meta[2];
let v120 = v119[2];
let v97 = u32(v120);
let v122 = v121[1];
let v99 = u32(v122);
let v100 = v97 * v99;
let v123 = v121[0];
let v102 = u32(v123);
let v103 = v100 * v102;
let v124 = v119[1];
let v105 = u32(v124);
let v108 = v105 * v102;
let v109 = v103 + v108;
let v126 = v119[0];
let v111 = u32(v126);
let v112 = v109 + v111;
let v130 = u32(64);
let v115 = v112 * v130;
let v129 = v128;
let v117 = u32(v129);
let v118 = v115 + v117;
let v15 = v118 < v93;
if v15 {
let v20 = &(*v136)[v3];
let v21 = *v20;
let v22 = u32(v21);
let v25 = u32(1);
let v27 = &(*v136)[v25];
let v28 = *v27;
let v29 = u32(v28);
let v32 = u32(2);
let v34 = &(*v136)[v32];
let v35 = *v34;
let v36 = u32(v35);
var<function> v94_store: u32;
let v94 = &v94_store;
*v94 = v118;
var<function> v95_store: u32;
let v95 = &v95_store;
*v95 = v118;
let v39 = v22 * v29;
let v40 = v118 < v39;
if v40 {
let v42 = v36 - v25;
let v43 = v42 * v39;
let v44 = v118 + v43;
*v94 = v44;

} else {
let v45 = v118 - v39;
*v94 = v45;

}
let v47 = v36 - v25;
let v48 = v47 * v39;
let v49 = v118 >= v48;
if v49 {
let v51 = v36 - v32;
let v52 = v51 * v39;
let v53 = v118 - v52;
*v95 = v53;

} else {
let v54 = v118 + v39;
*v95 = v54;

}
let v58 = &(*v137)[v118];
let v59 = *v58;
let v62 = *v95;
let v64 = &(*v137)[v62];
let v65 = *v64;
let v66 = v59 + v65;
let v67 = f32(0.5);
let v71 = *v94;
let v73 = &(*v137)[v71];
let v74 = *v73;
let v80 = v74 + v59;
let v82 = v67 * v80;
let v134 = fma(v67, v66, v82);
let v85 = v67 * v134;
let v89 = &(*v135)[v118];
*v89 = v85;

}
return;

}

