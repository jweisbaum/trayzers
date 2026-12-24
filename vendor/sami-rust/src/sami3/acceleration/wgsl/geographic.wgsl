// Generated from kernels.rs with CubeCL 0.11.4. Do not edit.
@group(0) @binding(3) var<storage, read_write> v13: array<f32>;
@group(0) @binding(2) var<storage, read_write> v9: array<f32>;
@group(0) @binding(1) var<storage, read_write> v5: array<u32>;
@group(0) @binding(0) var<storage, read_write> v1: array<f32>;
struct info_st { static_meta: array<u32, 4> }
@group(0) @binding(4) var<storage, read> info_var: info_st;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) v263: vec3<u32>, @builtin(num_workgroups) v265: vec3<u32>, @builtin(local_invocation_index) v272: u32) {
let v285 = &v13;
let v286 = &v9;
let v287 = &v5;
let v288 = &v1;
let v3 = u32(0);
let v238 = info_var.static_meta[2];
let v264 = v263[2];
let v241 = u32(v264);
let v266 = v265[1];
let v243 = u32(v266);
let v244 = v241 * v243;
let v267 = v265[0];
let v246 = u32(v267);
let v247 = v244 * v246;
let v268 = v263[1];
let v249 = u32(v268);
let v252 = v249 * v246;
let v253 = v247 + v252;
let v270 = v263[0];
let v255 = u32(v270);
let v256 = v253 + v255;
let v274 = u32(64);
let v259 = v256 * v274;
let v273 = v272;
let v261 = u32(v273);
let v262 = v259 + v261;
let v19 = u32(4);
let v20 = v238 / v19;
let v21 = v262 < v20;
if v21 {
let v26 = &(*v287)[v3];
let v27 = *v26;
let v28 = u32(v27);
let v29 = v28 + v262;
let v30 = u32(7);
let v31 = v262 * v30;
let v32 = u32(1);
let v33 = v31 + v32;
let v34 = u32(6);
let v35 = v33 + v34;
let v39 = &(*v287)[v35];
let v40 = *v39;
let v41 = u32(0);
let v42 = v40 == v41;
if v42 {
let v46 = &(*v285)[v29];
let v47 = f32(-1.0);
*v46 = v47;

} else {
let v51 = &(*v287)[v33];
let v52 = *v51;
let v53 = u32(v52);
let v55 = v33 + v32;
let v59 = &(*v287)[v55];
let v60 = *v59;
let v61 = u32(v60);
let v63 = v19 * v262;
let v67 = &(*v286)[v63];
let v68 = *v67;
let v69 = u32(2);
let v70 = v33 + v69;
let v74 = &(*v287)[v70];
let v75 = *v74;
let v76 = u32(v75);
let v77 = v53 + v76;
let v81 = &(*v288)[v77];
let v82 = *v81;
let v83 = f32(1.0);
let v84 = v83 - v68;
let v86 = v61 + v76;
let v90 = &(*v288)[v86];
let v91 = *v90;
let v92 = v91 * v68;
let v276 = fma(v82, v84, v92);
let v94 = u32(3);
let v95 = v33 + v94;
let v99 = &(*v287)[v95];
let v100 = *v99;
let v101 = u32(v100);
let v102 = v53 + v101;
let v106 = &(*v288)[v102];
let v107 = *v106;
let v111 = v61 + v101;
let v115 = &(*v288)[v111];
let v116 = *v115;
let v117 = v116 * v68;
let v277 = fma(v107, v84, v117);
let v120 = v33 + v19;
let v124 = &(*v287)[v120];
let v125 = *v124;
let v126 = u32(v125);
let v127 = v53 + v126;
let v131 = &(*v288)[v127];
let v132 = *v131;
let v136 = v61 + v126;
let v140 = &(*v288)[v136];
let v141 = *v140;
let v142 = v141 * v68;
let v278 = fma(v132, v84, v142);
let v144 = u32(5);
let v145 = v33 + v144;
let v149 = &(*v287)[v145];
let v150 = *v149;
let v151 = u32(v150);
let v152 = v53 + v151;
let v156 = &(*v288)[v152];
let v157 = *v156;
let v161 = v61 + v151;
let v165 = &(*v288)[v161];
let v166 = *v165;
let v167 = v166 * v68;
let v279 = fma(v157, v84, v167);
let v172 = v63 + v32;
let v176 = &(*v286)[v172];
let v177 = *v176;
let v181 = v63 + v69;
let v185 = &(*v286)[v181];
let v186 = *v185;
let v190 = v63 + v94;
let v194 = &(*v286)[v190];
let v195 = *v194;
let v197 = v83 - v177;
let v199 = v177 * v277;
let v280 = fma(v197, v276, v199);
let v202 = v83 - v186;
let v204 = v186 * v279;
let v281 = fma(v202, v278, v204);
let v206 = u32(2);
let v207 = v40 == v206;
if v207 {
let v208 = f32(0.5);
let v209 = v195 <= v208;
if v209 {
let v210 = v281 - v280;
let v282 = fma(v210, v195, v280);
let v216 = &(*v285)[v29];
*v216 = v282;

} else {
let v217 = v280 - v281;
let v219 = v83 - v195;
let v283 = fma(v217, v219, v281);
let v225 = &(*v285)[v29];
*v225 = v283;

}

} else {
let v227 = v83 - v195;
let v229 = v195 * v281;
let v284 = fma(v227, v280, v229);
let v234 = &(*v285)[v29];
*v234 = v284;

}

}

}
return;

}

