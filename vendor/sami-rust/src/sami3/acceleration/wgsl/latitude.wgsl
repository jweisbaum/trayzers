// Generated from kernels.rs with CubeCL 0.11.4. Do not edit.
@group(0) @binding(2) var<storage, read_write> v9: array<f32>;
@group(0) @binding(1) var<storage, read_write> v5: array<u32>;
@group(0) @binding(0) var<storage, read_write> v1: array<f32>;
struct info_st { static_meta: array<u32, 4> }
@group(0) @binding(3) var<storage, read> info_var: info_st;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) v113: vec3<u32>, @builtin(num_workgroups) v115: vec3<u32>, @builtin(local_invocation_index) v122: u32) {
let v129 = &v9;
let v130 = &v5;
let v131 = &v1;
let v3 = u32(0);
let v87 = info_var.static_meta[2];
let v114 = v113[2];
let v91 = u32(v114);
let v116 = v115[1];
let v93 = u32(v116);
let v94 = v91 * v93;
let v117 = v115[0];
let v96 = u32(v117);
let v97 = v94 * v96;
let v118 = v113[1];
let v99 = u32(v118);
let v102 = v99 * v96;
let v103 = v97 + v102;
let v120 = v113[0];
let v105 = u32(v120);
let v106 = v103 + v105;
let v124 = u32(64);
let v109 = v106 * v124;
let v123 = v122;
let v111 = u32(v123);
let v112 = v109 + v111;
let v15 = v112 < v87;
if v15 {
let v20 = &(*v130)[v3];
let v21 = *v20;
let v22 = u32(v21);
let v25 = u32(1);
var<function> v88_store: u32;
let v88 = &v88_store;
*v88 = v112;
var<function> v89_store: u32;
let v89 = &v89_store;
*v89 = v112;
let v39 = v112 % v22;
let v41 = v39 > v3;
if v41 {
let v43 = v112 - v25;
*v88 = v43;

}
let v45 = v39 + v25;
let v46 = v45 < v22;
if v46 {
let v48 = v112 + v25;
*v89 = v48;

}
let v52 = &(*v131)[v112];
let v53 = *v52;
let v56 = *v89;
let v58 = &(*v131)[v56];
let v59 = *v58;
let v60 = v53 + v59;
let v61 = f32(0.5);
let v65 = *v88;
let v67 = &(*v131)[v65];
let v68 = *v67;
let v74 = v68 + v53;
let v76 = v61 * v74;
let v128 = fma(v61, v60, v76);
let v79 = v61 * v128;
let v83 = &(*v129)[v112];
*v83 = v79;

}
return;

}

