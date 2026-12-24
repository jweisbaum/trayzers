// Generated from kernels.rs with CubeCL 0.11.4. Do not edit.
@group(0) @binding(3) var<storage, read_write> v13: array<f32>;
@group(0) @binding(2) var<storage, read_write> v9: array<f32>;
@group(0) @binding(1) var<storage, read_write> v5: array<u32>;
@group(0) @binding(0) var<storage, read_write> v1: array<f32>;
struct info_st { static_meta: array<u32, 4> }
@group(0) @binding(4) var<storage, read> info_var: info_st;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) v711: vec3<u32>, @builtin(num_workgroups) v713: vec3<u32>, @builtin(local_invocation_index) v720: u32) {
let v747 = &v13;
let v748 = &v9;
let v749 = &v5;
let v750 = &v1;
let v665 = info_var.static_meta[0];
let v3 = u32(0);
let v667 = info_var.static_meta[2];
let v712 = v711[2];
let v689 = u32(v712);
let v714 = v713[1];
let v691 = u32(v714);
let v692 = v689 * v691;
let v715 = v713[0];
let v694 = u32(v715);
let v695 = v692 * v694;
let v716 = v711[1];
let v697 = u32(v716);
let v700 = v697 * v694;
let v701 = v695 + v700;
let v718 = v711[0];
let v703 = u32(v718);
let v704 = v701 + v703;
let v724 = u32(64);
let v707 = v704 * v724;
let v721 = v720;
let v709 = u32(v721);
let v710 = v707 + v709;
let v20 = u32(63);
let v22 = &(*v749)[v20];
let v23 = *v22;
let v24 = u32(v23);
let v29 = &(*v749)[v724];
let v30 = *v29;
let v31 = u32(v30);
let v33 = u32(50);
let v34 = v665 / v33;
let v35 = v34 / v24;
let v36 = u32(7);
let v37 = v35 * v36;
let v39 = v34 * v36;
let v40 = v710 < v37;
if v40 {
let v42 = v710 % v36;
let v46 = &(*v748)[v42];
let v47 = *v46;
let v49 = u32(3);
let v50 = v667 - v49;
let v54 = &(*v748)[v50];
let v55 = *v54;
let v57 = u32(2);
let v58 = v667 - v57;
let v62 = &(*v748)[v58];
let v63 = *v62;
let v65 = u32(1);
let v66 = v667 - v65;
let v70 = &(*v748)[v66];
let v71 = *v70;
let v72 = u32(42);
let v73 = v72 * v34;
let v75 = v710 / v36;
let v76 = v73 + v75;
let v78 = v24 - v65;
let v79 = v710 + v39;
let v80 = u32(19);
let v81 = v80 * v34;
let v82 = v81 + v710;
let v83 = v82 + v39;
let v86 = u32(5);
let v87 = v42 < v86;
if v87 {
for(var v90: u32 = v3; v90 < v24; v90 += v65) {
let v92 = v90 * v35;
let v95 = v92 + v75;
let v97 = v95 * v86;
let v100 = v97 + v42;
let v101 = u32(45);
let v102 = v101 * v34;
let v103 = v102 + v100;
let v107 = &(*v750)[v103];
let v108 = *v107;
let v109 = u32(14);
let v110 = v109 * v34;
let v111 = v110 + v100;
let v115 = &(*v747)[v111];
*v115 = v108;

}

}
for(var v119: u32 = v3; v119 < v57; v119 += v65) {
var<function> v671_store: u32;
let v671 = &v671_store;
*v671 = v710;
let v122 = f32(0.0);
var<function> v672_store: f32;
let v672 = &v672_store;
*v672 = v122;
var<function> v673_store: f32;
let v673 = &v673_store;
*v673 = v122;
let v129 = v119 == v65;
if v129 {
*v671 = v79;
let v134 = &(*v750)[v79];
let v135 = *v134;
let v136 = u32(4);
let v137 = v136 * v39;
let v138 = v710 + v137;
let v142 = &(*v750)[v138];
let v143 = *v142;
let v144 = v135 * v143;
let v146 = v86 * v39;
let v147 = v710 + v146;
let v151 = &(*v750)[v147];
let v152 = *v151;
let v153 = v144 / v152;
let v154 = sqrt(v153);
let v155 = v154 + v71;
*v672 = v155;
let v157 = v78 * v37;
let v158 = v79 + v157;
let v162 = &(*v750)[v158];
let v163 = *v162;
let v168 = v138 + v157;
let v172 = &(*v750)[v168];
let v173 = *v172;
let v174 = v163 * v173;
let v179 = v147 + v157;
let v183 = &(*v750)[v179];
let v184 = *v183;
let v185 = v174 / v184;
let v186 = sqrt(v185);
let v187 = v186 + v71;
*v673 = v187;

}
var<function> v674_store: f32;
let v674 = &v674_store;
*v674 = v122;
var<function> v675_store: f32;
let v675 = &v675_store;
let v192 = *v672;
*v675 = v192;
for(var v195: u32 = v65; v195 < v78; v195 += v65) {
let v197 = v195 * v35;
let v198 = v76 + v197;
let v202 = &(*v750)[v198];
let v203 = *v202;
let v204 = v76 + v34;
let v206 = v204 + v197;
let v210 = &(*v750)[v206];
let v211 = *v210;
var<function> v677_store: f32;
let v677 = &v677_store;
*v677 = v122;
var<function> v678_store: f32;
let v678 = &v678_store;
*v678 = v122;
var<function> v679_store: f32;
let v679 = &v679_store;
*v679 = v122;
var<function> v680_store: f32;
let v680 = &v680_store;
*v680 = v122;
var<function> v681_store: f32;
let v681 = &v681_store;
*v681 = v122;
let v228 = v119 == v3;
if v228 {
let v229 = v195 * v37;
let v230 = v710 + v229;
let v234 = &(*v750)[v230];
let v235 = *v234;
let v237 = v195 - v65;
let v238 = v237 * v37;
let v239 = v710 + v238;
let v243 = &(*v750)[v239];
let v244 = *v243;
let v245 = v235 + v244;
let v246 = f32(0.25);
let v247 = v246 * v245;
*v677 = v247;
let v249 = v195 + v65;
let v250 = v249 * v37;
let v251 = v710 + v250;
let v255 = &(*v750)[v251];
let v256 = *v255;
let v257 = v235 + v256;
let v259 = v246 * v257;
*v678 = v259;
let v261 = v57 * v34;
let v262 = v76 + v261;
let v264 = v262 + v197;
let v268 = &(*v750)[v264];
let v269 = *v268;
let v270 = f32(0.00014362619549501687);
let v271 = v270 * v269;
let v272 = v271 / v47;
let v273 = sqrt(v272);
let v274 = f32(979000.0);
let v275 = v274 * v273;
let v276 = f32(0.8999999761581421);
let v744 = f32(-0.8999999761581421);
let v726 = fma(v744, v275, v235);
let v279 = f32(0.10000000149011612);
let v280 = v279 * v275;
let v281 = v726 / v280;
let v727 = fma(v276, v275, v235);
let v287 = v727 / v280;
let v288 = f32(-2.0);
let v289 = v288 * v281;
let v290 = f32(80.0);
let v291 = min(v289, v290);
let v292 = exp(v291);
let v293 = f32(1.0);
let v294 = v293 + v292;
let v296 = v293 / v294;
let v297 = f32(2.0);
let v298 = v297 * v287;
let v300 = min(v298, v290);
let v301 = exp(v300);
let v303 = v293 + v301;
let v305 = v293 / v303;
let v307 = v49 * v39;
let v308 = v710 + v307;
let v310 = v308 + v229;
let v314 = &(*v750)[v310];
let v315 = *v314;
let v316 = v296 + v305;
let v728 = fma(v63, v316, v315);
*v679 = v728;
let v319 = v203 / v211;
*v681 = v319;
let v321 = v57 * v39;
let v322 = v710 + v321;
let v324 = v322 + v229;
let v328 = &(*v750)[v324];
let v329 = *v328;
*v680 = v329;

} else {
let v330 = v195 * v37;
let v331 = v710 + v330;
let v335 = &(*v747)[v331];
let v336 = *v335;
let v337 = v336 / v203;
let v339 = v195 - v65;
let v340 = v339 * v37;
let v341 = v710 + v340;
let v345 = &(*v747)[v341];
let v346 = *v345;
let v349 = v339 * v35;
let v350 = v76 + v349;
let v354 = &(*v750)[v350];
let v355 = *v354;
let v356 = v346 / v355;
let v357 = v337 + v356;
let v358 = f32(0.5);
let v359 = v358 * v357;
*v677 = v359;
let v361 = v195 + v65;
let v362 = v361 * v37;
let v363 = v710 + v362;
let v367 = &(*v747)[v363];
let v368 = *v367;
let v371 = v361 * v35;
let v372 = v76 + v371;
let v376 = &(*v750)[v372];
let v377 = *v376;
let v378 = v368 / v377;
let v379 = v337 + v378;
let v381 = v358 * v379;
*v678 = v381;
let v383 = v86 * v39;
let v384 = v710 + v383;
let v386 = v384 + v330;
let v390 = &(*v750)[v386];
let v391 = *v390;
*v679 = v391;
let v392 = v203 * v203;
let v393 = v392 / v211;
*v681 = v393;
let v396 = v79 + v330;
let v400 = &(*v750)[v396];
let v401 = *v400;
let v403 = u32(4);
let v404 = v403 * v39;
let v405 = v710 + v404;
let v407 = v405 + v330;
let v411 = &(*v750)[v407];
let v412 = *v411;
let v729 = fma(v401, v55, v412);
*v680 = v729;

}
let v414 = *v677;
let v416 = max(v414, v122);
let v417 = -v416;
let v418 = *v681;
let v419 = v417 * v418;
let v420 = *v679;
let v421 = v55 + v420;
let v422 = *v678;
let v424 = max(v422, v122);
let v427 = min(v414, v122);
let v428 = v424 - v427;
let v730 = fma(v428, v418, v421);
let v434 = min(v422, v122);
let v436 = v434 * v418;
let v437 = *v674;
let v731 = fma(v419, v437, v730);
let v440 = f32(1.0);
let v441 = v440 / v731;
let v442 = -v436;
let v443 = v442 * v441;
*v674 = v443;
let v444 = *v675;
let v446 = *v680;
let v732 = -v419;
let v733 = fma(v732, v444, v446);
let v448 = v733 * v441;
*v675 = v448;
let v449 = v195 * v37;
let v450 = v82 + v449;
let v454 = &(*v747)[v450];
let v455 = *v674;
*v454 = v455;
let v457 = v83 + v449;
let v461 = &(*v747)[v457];
let v462 = *v675;
*v461 = v462;

}
let v465 = *v671;
let v467 = &(*v747)[v465];
let v468 = *v672;
*v467 = v468;
let v469 = v78 * v37;
let v471 = v465 + v469;
let v475 = &(*v747)[v471];
let v476 = *v673;
*v475 = v476;
var<function> v682_store: f32;
let v682 = &v682_store;
let v478 = *v673;
*v682 = v478;
for(var v481: u32 = v65; v481 < v78; v481 += v65) {
let v483 = v78 - v481;
let v484 = v483 * v37;
let v485 = v82 + v484;
let v489 = &(*v747)[v485];
let v490 = *v489;
let v491 = *v682;
let v494 = v83 + v484;
let v498 = &(*v747)[v494];
let v499 = *v498;
let v734 = fma(v491, v490, v499);
*v682 = v734;
let v502 = *v671;
let v503 = v502 + v484;
let v507 = &(*v747)[v503];
let v508 = *v682;
*v507 = v508;

}
let v510 = v119 == v3;
if v510 {
for(var v513: u32 = v3; v513 < v31; v513 += v65) {
for(var v517: u32 = v3; v517 < v24; v517 += v65) {
let v519 = v517 + v78;
let v520 = v519 % v24;
let v522 = v517 + v65;
let v523 = v522 % v24;
let v524 = v520 * v37;
let v525 = v710 + v524;
let v529 = &(*v747)[v525];
let v530 = *v529;
let v531 = v517 * v37;
let v532 = v710 + v531;
let v536 = &(*v747)[v532];
let v537 = *v536;
let v538 = f32(2.0);
let v735 = fma(v538, v537, v530);
let v541 = v523 * v37;
let v542 = v710 + v541;
let v546 = &(*v747)[v542];
let v547 = *v546;
let v548 = v735 + v547;
let v549 = f32(0.25);
let v550 = v549 * v548;
let v552 = v82 + v531;
let v556 = &(*v747)[v552];
*v556 = v550;

}
for(var v559: u32 = v3; v559 < v78; v559 += v65) {
let v561 = v559 * v37;
let v562 = v82 + v561;
let v566 = &(*v747)[v562];
let v567 = *v566;
let v569 = v559 + v65;
let v570 = v569 * v37;
let v571 = v82 + v570;
let v575 = &(*v747)[v571];
let v576 = *v575;
let v746 = f32(-0.1715729981660843);
let v737 = fma(v746, v576, v567);
let v580 = f32(1.2071069478988647);
let v581 = v580 * v737;
let v583 = v710 + v561;
let v587 = &(*v747)[v583];
*v587 = v581;

}
let v589 = v82 + v469;
let v593 = &(*v747)[v589];
let v594 = *v593;
let v598 = &(*v747)[v710];
let v599 = *v598;
let v745 = f32(-0.1715729981660843);
let v739 = fma(v745, v599, v594);
let v603 = f32(1.2071069478988647);
let v604 = v603 * v739;
let v606 = v710 + v469;
let v610 = &(*v747)[v606];
*v610 = v604;
for(var v613: u32 = v3; v613 < v78; v613 += v65) {
let v615 = v78 - v613;
let v616 = v615 * v37;
let v617 = v710 + v616;
let v621 = &(*v747)[v617];
let v622 = *v621;
let v624 = v615 - v65;
let v625 = v624 * v37;
let v626 = v710 + v625;
let v630 = &(*v747)[v626];
let v631 = *v630;
let v741 = fma(v745, v631, v622);
let v636 = v603 * v741;
*v621 = v636;

}
let v647 = *v598;
let v654 = *v610;
let v743 = fma(v745, v654, v647);
let v659 = v603 * v743;
*v598 = v659;

}

}

}

}
return;

}

