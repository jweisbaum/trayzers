// Generated from kernels.rs with CubeCL 0.11.4. Do not edit.
@group(0) @binding(3) var<storage, read_write> v13: array<f32>;
@group(0) @binding(2) var<storage, read_write> v9: array<f32>;
@group(0) @binding(1) var<storage, read_write> v5: array<u32>;
@group(0) @binding(0) var<storage, read_write> v1: array<f32>;
struct info_st { static_meta: array<u32, 4> }
@group(0) @binding(4) var<storage, read> info_var: info_st;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) v157: vec3<u32>, @builtin(num_workgroups) v159: vec3<u32>, @builtin(local_invocation_index) v166: u32) {
let v174 = &v13;
let v175 = &v9;
let v176 = &v5;
let v177 = &v1;
let v3 = u32(0);
let v132 = info_var.static_meta[2];
let v158 = v157[2];
let v135 = u32(v158);
let v160 = v159[1];
let v137 = u32(v160);
let v138 = v135 * v137;
let v161 = v159[0];
let v140 = u32(v161);
let v141 = v138 * v140;
let v162 = v157[1];
let v143 = u32(v162);
let v146 = v143 * v140;
let v147 = v141 + v146;
let v164 = v157[0];
let v149 = u32(v164);
let v150 = v147 + v149;
let v168 = u32(64);
let v153 = v150 * v168;
let v167 = v166;
let v155 = u32(v167);
let v156 = v153 + v155;
let v19 = u32(4);
let v20 = v132 / v19;
let v21 = v156 < v20;
if v21 {
let v26 = &(*v176)[v19];
let v27 = *v26;
let v28 = u32(v27);
let v29 = v28 + v156;
let v30 = u32(5);
let v31 = v156 + v30;
let v35 = &(*v176)[v31];
let v36 = *v35;
let v37 = u32(v36);
let v39 = v37 == v3;
if v39 {
let v43 = &(*v174)[v29];
let v44 = f32(1.0);
*v43 = v44;

} else {
let v45 = u32(1);
let v46 = v37 - v45;
let v49 = u32(3);
let v51 = &(*v176)[v49];
let v52 = *v51;
let v53 = u32(v52);
let v55 = v19 * v156;
let v59 = &(*v175)[v55];
let v60 = *v59;
let v64 = v55 + v45;
let v68 = &(*v175)[v64];
let v69 = *v68;
let v72 = u32(2);
let v73 = v55 + v72;
let v77 = &(*v175)[v73];
let v78 = *v77;
let v82 = v55 + v49;
let v86 = &(*v175)[v82];
let v87 = *v86;
let v91 = &(*v177)[v46];
let v92 = *v91;
let v95 = v46 + v45;
let v99 = &(*v177)[v95];
let v100 = *v99;
let v101 = v69 * v100;
let v171 = fma(v60, v92, v101);
let v103 = v46 + v53;
let v107 = &(*v177)[v103];
let v108 = *v107;
let v172 = fma(v87, v108, v171);
let v113 = v103 + v45;
let v117 = &(*v177)[v113];
let v118 = *v117;
let v173 = fma(v78, v118, v172);
let v121 = v60 + v69;
let v122 = v121 + v78;
let v123 = v122 + v87;
let v124 = v173 / v123;
let v128 = &(*v174)[v29];
*v128 = v124;

}

}
return;

}

