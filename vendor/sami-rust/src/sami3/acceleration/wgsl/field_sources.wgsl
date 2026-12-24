// Generated from kernels.rs with CubeCL 0.11.4. Do not edit.
@group(0) @binding(3) var<storage, read_write> v13: array<f32>;
@group(0) @binding(2) var<storage, read_write> v9: array<f32>;
@group(0) @binding(1) var<storage, read_write> v5: array<u32>;
@group(0) @binding(0) var<storage, read_write> v1: array<f32>;
struct info_st { static_meta: array<u32, 4> }
@group(0) @binding(4) var<storage, read> info_var: info_st;
@compute @workgroup_size(64, 1, 1)
fn main(@builtin(workgroup_id) v776: vec3<u32>, @builtin(num_workgroups) v778: vec3<u32>, @builtin(local_invocation_index) v785: u32) {
let v810 = &v13;
let v811 = &v9;
let v812 = &v5;
let v813 = &v1;
let v735 = info_var.static_meta[0];
let v3 = u32(0);
let v737 = info_var.static_meta[2];
let v777 = v776[2];
let v754 = u32(v777);
let v779 = v778[1];
let v756 = u32(v779);
let v757 = v754 * v756;
let v780 = v778[0];
let v759 = u32(v780);
let v760 = v757 * v759;
let v781 = v776[1];
let v762 = u32(v781);
let v765 = v762 * v759;
let v766 = v760 + v765;
let v783 = v776[0];
let v768 = u32(v783);
let v769 = v766 + v768;
let v787 = u32(64);
let v772 = v769 * v787;
let v786 = v785;
let v774 = u32(v786);
let v775 = v772 + v774;
let v19 = u32(92);
let v20 = v735 / v19;
let v21 = v775 < v20;
if v21 {
let v23 = v775 * v19;
let v26 = u32(63);
let v28 = &(*v812)[v26];
let v29 = *v28;
let v30 = u32(v29);
let v31 = v20 / v30;
let v32 = v775 % v30;
let v33 = v32 * v31;
let v34 = v775 / v30;
let v35 = v33 + v34;
var<function> v739_store: array<f32, 33>= array<f32, 33>();
let v739 = &v739_store;
let v38 = u32(33);
let v42 = u32(1);
for(var v43: u32 = v3; v43 < v38; v43 += v42) {
let v48 = &(*v739)[v43];
let v49 = f32(0.0);
*v48 = v49;

}
let v51 = u32(7);
for(var v53: u32 = v3; v53 < v51; v53 += v42) {
let v58 = &(*v811)[v53];
let v59 = *v58;
let v61 = v23 + v51;
let v62 = v61 + v53;
let v66 = &(*v813)[v62];
let v67 = *v66;
let v68 = v23 + v53;
let v72 = &(*v813)[v68];
let v73 = *v72;
let v74 = v67 * v67;
let v75 = v74 * v67;
let v76 = sqrt(v75);
let v78 = v53 + v42;
for(var v81: u32 = v78; v81 < v51; v81 += v42) {
let v86 = &(*v811)[v81];
let v87 = *v86;
let v90 = v61 + v81;
let v94 = &(*v813)[v90];
let v95 = *v94;
let v96 = v23 + v81;
let v100 = &(*v813)[v96];
let v101 = *v100;
let v102 = v59 + v87;
let v103 = f32(11604.0);
let v104 = v102 * v103;
let v106 = v87 * v67;
let v799 = fma(v59, v95, v106);
let v108 = v104 / v799;
let v110 = v73 * v103;
let v111 = v110 / v67;
let v113 = v101 * v103;
let v114 = v113 / v95;
let v115 = v111 + v114;
let v116 = sqrt(v115);
let v117 = v108 * v116;
let v118 = log(v117);
let v119 = f32(23.0);
let v120 = v119 - v118;
let v121 = f32(0.09200000017881393);
let v122 = v121 * v120;
let v124 = v53 * v51;
let v126 = v51 + v124;
let v127 = v126 + v81;
let v131 = &(*v811)[v127];
let v132 = *v131;
let v133 = v122 * v132;
let v134 = v133 * v101;
let v135 = v134 / v76;
let v137 = v81 * v51;
let v139 = v51 + v137;
let v140 = v139 + v53;
let v144 = &(*v811)[v140];
let v145 = *v144;
let v146 = v122 * v145;
let v147 = v146 * v73;
let v148 = v95 * v95;
let v149 = v148 * v95;
let v150 = sqrt(v149);
let v151 = v147 / v150;
let v155 = &(*v739)[v53];
let v156 = *v155;
let v157 = v156 + v135;
*v155 = v157;
let v161 = &(*v739)[v81];
let v162 = *v161;
let v163 = v162 + v151;
*v161 = v163;
let v164 = u32(14);
let v165 = v23 + v164;
let v166 = v165 + v81;
let v170 = &(*v813)[v166];
let v171 = *v170;
let v174 = v51 + v53;
let v178 = &(*v739)[v174];
let v179 = *v178;
let v800 = fma(v135, v171, v179);
*v178 = v800;
let v183 = v165 + v53;
let v187 = &(*v813)[v183];
let v188 = *v187;
let v191 = v51 + v81;
let v195 = &(*v739)[v191];
let v196 = *v195;
let v801 = fma(v151, v188, v196);
*v195 = v801;

}

}
let v199 = u32(21);
for(var v201: u32 = v3; v201 < v199; v201 += v42) {
let v206 = &(*v812)[v201];
let v207 = *v206;
let v208 = u32(v207);
let v210 = v201 + v199;
let v214 = &(*v812)[v210];
let v215 = *v214;
let v216 = u32(v215);
let v217 = u32(42);
let v218 = v201 + v217;
let v222 = &(*v812)[v218];
let v223 = *v222;
let v224 = u32(v223);
let v225 = v23 + v208;
let v229 = &(*v813)[v225];
let v230 = *v229;
let v232 = v23 + v199;
let v233 = v232 + v216;
let v237 = &(*v813)[v233];
let v238 = *v237;
let v239 = u32(31);
let v240 = v23 + v239;
let v241 = v240 + v201;
let v245 = &(*v813)[v241];
let v246 = *v245;
let v247 = v238 * v246;
let v248 = v230 * v247;
let v249 = u32(14);
let v250 = v249 + v208;
let v254 = &(*v739)[v250];
let v255 = *v254;
let v256 = v255 + v248;
*v254 = v256;
let v258 = v199 + v224;
let v262 = &(*v739)[v258];
let v263 = *v262;
let v264 = v263 + v248;
*v262 = v264;

}
let v265 = u32(28);
let v266 = v23 + v265;
let v270 = &(*v813)[v266];
let v271 = *v270;
let v272 = f32(0.0);
let v273 = v271 >= v272;
if v273 {
let v275 = u32(59);
let v276 = v737 - v275;
let v277 = u32(9);
let v278 = v276 / v277;
for(var v281: u32 = v3; v281 < v278; v281 += v42) {
let v284 = v281 * v277;
let v285 = u32(56);
let v286 = v285 + v284;
let v297 = &(*v811)[v286];
let v298 = *v297;
let v300 = u32(29);
let v301 = v23 + v300;
let v305 = &(*v813)[v301];
let v306 = *v305;
let v308 = v286 + v42;
let v312 = &(*v811)[v308];
let v313 = *v312;
let v314 = v306 * v313;
let v802 = fma(v271, v298, v314);
let v316 = u32(30);
let v317 = v23 + v316;
let v321 = &(*v813)[v317];
let v322 = *v321;
let v323 = u32(2);
let v324 = v286 + v323;
let v328 = &(*v811)[v324];
let v329 = *v328;
let v803 = fma(v322, v329, v802);
let v332 = u32(3);
let v333 = v286 + v332;
let v337 = &(*v811)[v333];
let v338 = *v337;
let v339 = f32(22.0);
let v340 = min(v803, v339);
let v341 = -v340;
let v342 = exp(v341);
let v343 = v338 * v342;
let v344 = u32(4);
let v345 = v286 + v344;
let v351 = &(*v811)[v345];
let v352 = *v351;
let v358 = &(*v739)[v265];
let v359 = *v358;
let v804 = fma(v352, v343, v359);
*v358 = v804;
let v364 = v345 + v42;
let v368 = &(*v811)[v364];
let v369 = *v368;
let v375 = &(*v739)[v300];
let v376 = *v375;
let v805 = fma(v369, v343, v376);
*v375 = v805;
let v381 = v345 + v323;
let v385 = &(*v811)[v381];
let v386 = *v385;
let v392 = &(*v739)[v316];
let v393 = *v392;
let v806 = fma(v386, v343, v393);
*v392 = v806;
let v398 = v345 + v332;
let v402 = &(*v811)[v398];
let v403 = *v402;
let v407 = u32(31);
let v409 = &(*v739)[v407];
let v410 = *v409;
let v807 = fma(v403, v343, v410);
*v409 = v807;
let v415 = v345 + v344;
let v419 = &(*v811)[v415];
let v420 = *v419;
let v424 = u32(32);
let v426 = &(*v739)[v424];
let v427 = *v426;
let v808 = fma(v420, v343, v427);
*v426 = v808;

}

}
let v429 = true;
var<function> v745_store: bool;
let v745 = &v745_store;
*v745 = v429;
for(var v435: u32 = v3; v435 < v38; v435 += v42) {
let v440 = &(*v739)[v435];
let v441 = *v440;
let v442 = abs(v441);
let v443 = f32(3.4028234663852886e38);
let v444 = v442 <= v443;
let v445 = !v444;
if v445 {
let v446 = false;
*v745 = v446;

}

}
let v448 = u32(5);
for(var v450: u32 = v3; v450 < v448; v450 += v42) {
let v453 = v265 + v450;
let v457 = &(*v739)[v453];
let v458 = *v457;
let v459 = u32(45);
let v460 = v459 * v20;
let v462 = v35 * v448;
let v463 = v460 + v462;
let v464 = v463 + v450;
let v468 = &(*v810)[v464];
*v468 = v458;

}
let v469 = *v745;
let v470 = !v469;
if v470 {
let v471 = u32(45);
let v472 = v471 * v20;
let v474 = v35 * v448;
let v475 = v472 + v474;
let v479 = &(*v810)[v475];
let v480 = f32(-1.0);
*v479 = v480;

}
let v482 = u32(3);
for(var v484: u32 = v3; v484 < v482; v484 += v42) {
let v486 = u32(80);
let v487 = v23 + v486;
let v488 = v487 + v484;
let v492 = &(*v813)[v488];
let v493 = *v492;
let v494 = u32(42);
let v495 = v494 + v484;
let v496 = v495 * v20;
let v497 = v496 + v35;
let v501 = &(*v810)[v497];
*v501 = v493;

}
let v503 = v20 * v51;
for(var v507: u32 = v3; v507 < v51; v507 += v42) {
let v510 = v35 * v51;
let v511 = v510 + v507;
var<function> v750_store: f32;
let v750 = &v750_store;
*v750 = v272;
let v515 = u32(6);
let v516 = v507 == v515;
if v516 {
let v521 = &(*v739)[v265];
let v522 = *v521;
*v750 = v522;

}
let v524 = v507 == v42;
if v524 {
let v527 = u32(29);
let v529 = &(*v739)[v527];
let v530 = *v529;
let v531 = u32(83);
let v532 = v23 + v531;
let v536 = &(*v813)[v532];
let v537 = *v536;
let v538 = v530 * v537;
*v750 = v538;

}
let v539 = u32(4);
let v540 = v507 == v539;
if v540 {
let v543 = u32(30);
let v545 = &(*v739)[v543];
let v546 = *v545;
*v750 = v546;

}
let v548 = v507 == v448;
if v548 {
let v551 = u32(31);
let v553 = &(*v739)[v551];
let v554 = *v553;
let v555 = u32(83);
let v556 = v23 + v555;
let v560 = &(*v813)[v556];
let v561 = *v560;
let v562 = v554 * v561;
*v750 = v562;

}
let v564 = v507 == v482;
if v564 {
let v567 = u32(32);
let v569 = &(*v739)[v567];
let v570 = *v569;
let v571 = f32(1.2000000476837158);
let v572 = v570 * v571;
*v750 = v572;

}
var<function> v751_store: u32;
let v751 = &v751_store;
*v751 = v507;
let v574 = u32(84);
let v575 = v23 + v574;
let v579 = &(*v813)[v575];
let v580 = *v579;
let v582 = v580 > v272;
var<function> v752_store: bool;
let v752 = &v752_store;
if v582 {
let v584 = v507 == v3;
let v585 = u32(2);
let v586 = v507 == v585;
let v587 = v584 || v586;
*v752 = v587;

} else {
let v589 = false;
*v752 = v589;

}
let v590 = *v752;
if v590 {
*v751 = v482;

}
let v592 = u32(14);
let v593 = v23 + v592;
let v594 = v593 + v507;
let v598 = &(*v813)[v594];
let v599 = *v598;
let v603 = &(*v810)[v511];
*v603 = v599;
let v604 = v23 + v507;
let v608 = &(*v813)[v604];
let v609 = *v608;
let v610 = v503 + v511;
let v614 = &(*v810)[v610];
*v614 = v609;
let v615 = u32(52);
let v616 = v23 + v615;
let v617 = v616 + v507;
let v621 = &(*v813)[v617];
let v622 = *v621;
let v624 = v51 + v507;
let v628 = &(*v739)[v624];
let v629 = *v628;
let v630 = v622 + v629;
let v631 = u32(85);
let v632 = v23 + v631;
let v633 = v632 + v507;
let v637 = &(*v813)[v633];
let v638 = *v637;
let v639 = v630 + v638;
let v640 = u32(2);
let v641 = v640 * v503;
let v642 = v641 + v511;
let v646 = &(*v810)[v642];
*v646 = v639;
let v647 = u32(59);
let v648 = v23 + v647;
let v649 = v648 + v507;
let v653 = &(*v813)[v649];
let v654 = *v653;
let v658 = &(*v739)[v507];
let v659 = *v658;
let v660 = v654 + v659;
let v662 = v482 * v503;
let v663 = v662 + v511;
let v667 = &(*v810)[v663];
*v667 = v660;
let v668 = u32(66);
let v669 = v23 + v668;
let v670 = v669 + v507;
let v674 = &(*v813)[v670];
let v675 = *v674;
let v677 = v199 + v507;
let v681 = &(*v739)[v677];
let v682 = *v681;
let v683 = v675 + v682;
let v685 = v23 + v199;
let v686 = v685 + v507;
let v690 = &(*v813)[v686];
let v691 = *v690;
let v692 = *v750;
let v809 = fma(v692, v691, v683);
let v696 = v539 * v503;
let v697 = v696 + v511;
let v701 = &(*v810)[v697];
*v701 = v809;
let v702 = u32(73);
let v703 = v23 + v702;
let v704 = v703 + v507;
let v708 = &(*v813)[v704];
let v709 = *v708;
let v711 = *v751;
let v712 = v592 + v711;
let v716 = &(*v739)[v712];
let v717 = *v716;
let v719 = v23 + v711;
let v723 = &(*v813)[v719];
let v724 = *v723;
let v725 = v717 / v724;
let v726 = v709 + v725;
let v728 = v448 * v503;
let v729 = v728 + v511;
let v733 = &(*v810)[v729];
*v733 = v726;

}

}
return;

}

