// Generated from kernels.rs with CubeCL 0.11.4. Do not edit.
@group(0) @binding(3) var<storage, read_write> v13: array<f32>;
@group(0) @binding(2) var<storage, read_write> v9: array<f32>;
@group(0) @binding(1) var<storage, read_write> v5: array<u32>;
@group(0) @binding(0) var<storage, read_write> v1: array<f32>;
struct info_st { static_meta: array<u32, 4> }
@group(0) @binding(4) var<storage, read> info_var: info_st;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) v233: vec3<u32>, @builtin(num_workgroups) v235: vec3<u32>, @builtin(local_invocation_index) v242: u32) {
let v252 = &v13;
let v253 = &v9;
let v254 = &v5;
let v255 = &v1;
let v195 = info_var.static_meta[0];
let v3 = u32(0);
let v234 = v233[2];
let v211 = u32(v234);
let v236 = v235[1];
let v213 = u32(v236);
let v214 = v211 * v213;
let v237 = v235[0];
let v216 = u32(v237);
let v217 = v214 * v216;
let v238 = v233[1];
let v219 = u32(v238);
let v222 = v219 * v216;
let v223 = v217 + v222;
let v240 = v233[0];
let v225 = u32(v240);
let v226 = v223 + v225;
let v246 = u32(64);
let v229 = v226 * v246;
let v243 = v242;
let v231 = u32(v243);
let v232 = v229 + v231;
let v22 = &(*v254)[v3];
let v23 = *v22;
let v24 = u32(v23);
let v27 = u32(1);
let v29 = &(*v254)[v27];
let v30 = *v29;
let v31 = u32(v30);
let v33 = v195 / v24;
let v34 = v232 < v33;
if v34 {
let v37 = u32(2);
let v39 = &(*v254)[v37];
let v40 = *v39;
let v41 = u32(v40);
let v44 = u32(3);
let v46 = &(*v254)[v44];
let v47 = *v46;
let v48 = u32(v47);
let v51 = u32(4);
let v53 = &(*v254)[v51];
let v54 = *v53;
let v56 = v31 + v27;
let v57 = v232 * v56;
let v58 = f32(0.0);
var<function> v199_store: f32;
let v199 = &v199_store;
*v199 = v58;
let v61 = true;
var<function> v200_store: bool;
let v200 = &v200_store;
*v200 = v61;
var<function> v201_store: bool;
let v201 = &v201_store;
*v201 = v61;
let v67 = f32(-1.0);
var<function> v202_store: f32;
let v202 = &v202_store;
*v202 = v67;
var<function> v203_store: f32;
let v203 = &v203_store;
*v203 = v67;
var<function> v204_store: u32;
let v204 = &v204_store;
*v204 = v3;
var<function> v205_store: u32;
let v205 = &v205_store;
*v205 = v3;
var<function> v206_store: f32;
let v206 = &v206_store;
*v206 = v58;
for(var v84: u32 = v3; v84 < v24; v84 += v27) {
let v86 = v232 * v24;
let v87 = v86 + v84;
let v91 = &(*v255)[v87];
let v92 = *v91;
let v94 = v92 < v58;
if v94 {
let v95 = false;
*v200 = v95;

}
let v97 = v84 > v3;
let v98 = *v200;
let v99 = v97 && v98;
if v99 {
var<function> v208_store: f32;
let v208 = &v208_store;
let v101 = *v206;
*v208 = v101;
let v102 = u32(0);
let v103 = v54 != v102;
if v103 {
let v104 = f32(0.5);
let v105 = *v206;
let v108 = v104 * v92;
let v250 = fma(v104, v105, v108);
*v208 = v250;

}
let v113 = &(*v253)[v84];
let v114 = *v113;
let v115 = *v208;
let v116 = v115 * v114;
let v117 = f32(1.0000000116860974e-7);
let v119 = *v199;
let v251 = fma(v116, v117, v119);
*v199 = v251;

}
let v121 = *v205;
let v122 = v121 < v31;
if v122 {
let v123 = u32(5);
let v125 = v123 + v121;
let v129 = &(*v254)[v125];
let v130 = *v129;
let v131 = u32(v130);
let v132 = v84 == v131;
if v132 {
let v133 = *v200;
if v133 {
let v135 = v57 + v121;
let v139 = &(*v252)[v135];
let v140 = *v199;
*v139 = v140;

} else {
let v142 = v57 + v121;
let v146 = &(*v252)[v142];
*v146 = v67;

}
let v150 = v121 + v27;
*v205 = v150;

}

}
let v151 = v84 >= v41;
let v152 = v84 < v48;
let v153 = v151 && v152;
if v153 {
if v94 {
let v156 = false;
*v201 = v156;

}
let v157 = *v202;
let v158 = v92 >= v157;
if v158 {
*v203 = v157;
*v202 = v92;
*v204 = v84;

} else {
let v160 = *v203;
let v161 = v92 > v160;
if v161 {
*v203 = v92;

}

}

}
*v206 = v92;

}
var<function> v209_store: f32;
let v209 = &v209_store;
*v209 = v67;
let v166 = v41 + v44;
let v167 = v48 >= v166;
let v168 = *v201;
let v169 = v168 && v167;
if v169 {
let v170 = *v202;
let v171 = *v203;
let v172 = v170 - v171;
let v174 = f32(1.9999999494757503e-5);
let v175 = v170 * v174;
let v176 = v172 <= v175;
if v176 {
let v177 = f32(-2.0);
*v209 = v177;

} else {
let v178 = *v204;
let v179 = v178 == v41;
if v179 {
let v180 = f32(-3.0);
*v209 = v180;

} else {
let v183 = v178 + v27;
let v184 = v183 == v48;
if v184 {
let v185 = f32(-4.0);
*v209 = v185;

} else {
let v187 = f32(v178);
*v209 = v187;

}

}

}

}
let v188 = v57 + v31;
let v192 = &(*v252)[v188];
let v193 = *v209;
*v192 = v193;

}
return;

}

