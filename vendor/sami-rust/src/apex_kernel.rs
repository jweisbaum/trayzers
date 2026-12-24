// Generated from apexsh.f90 by tools/port_apex.py.
// The original shcalc and dot81 are test references for apex_basis.rs.
#![allow(unused_parens,unused_variables,unused_mut,unreachable_code,dead_code,clippy::all)]
pub const QLAT:usize=0;
pub const QLON:usize=1;
pub const LOADFLAG:usize=7;
pub const VECFLAG:usize=8;
pub const ALTLASTQ:usize=9;
pub const H:usize=10;
pub const REPH:usize=11;
pub const RHO:usize=12;
pub const POLYNOMQ:usize=16;
pub const DPOLYNOMQ:usize=21;
pub const XQCOEFF:usize=28;
pub const YQCOEFF:usize=111;
pub const ZQCOEFF:usize=194;
pub const DXQDRHOCOEFF:usize=277;
pub const DYQDRHOCOEFF:usize=360;
pub const DZQDRHOCOEFF:usize=443;
pub const QCOEFF0:usize=530;
pub const XQ:usize=1747;
pub const SH:usize=1748;
pub const YQ:usize=1829;
pub const ZQ:usize=1830;
pub const COSQLON:usize=1831;
pub const SINQLON:usize=1832;
pub const COSQLAT:usize=1833;
pub const SINQLAT:usize=1834;
pub const XQGRAD:usize=1835;
pub const SHGRADPHI:usize=1838;
pub const YQGRAD:usize=1919;
pub const ZQGRAD:usize=1922;
pub const SHGRADTHETA:usize=1925;
pub const QLATGRAD:usize=2010;
pub const QLONGRAD:usize=2013;
pub const ALTLASTG:usize=2037;
pub const POLYNOMG:usize=2041;
pub const XGCOEFF:usize=2049;
pub const YGCOEFF:usize=2132;
pub const ZGCOEFF:usize=2215;
pub const GCOEFF0:usize=2302;
pub const PBAR:usize=3555;
pub const VBAR:usize=3636;
pub const WBAR:usize=3717;
pub const NARR:usize=3816;
pub const EN:usize=3825;
pub const ANM:usize=3834;
pub const BNM:usize=3915;
pub const MARR:usize=3999;
pub const CM:usize=4008;
pub const DNM:usize=4019;
pub const SCRATCH:usize=4114;
#[derive(Clone)] pub struct ApexKernel{pub m:Vec<f64>}
impl ApexKernel{
pub fn new()->Self{let mut m=vec![0.;4114+100];Self{m}}
pub fn apxg2q(&mut self,arg_glat:usize,arg_glon:usize,arg_alt:usize,arg_vecflagin:usize,arg_qlatout:usize,arg_qlonout:usize,arg_f1:usize,arg_f2:usize,arg_f:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=-9999.0_f64;let slot=0;self.m[slot] = value;}
{let value=-9999.0_f64;let slot=1;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=2;self.m[slot] = value;}
self.m[3]=2.0_f64;self.m[4]=1.0_f64;
pc=4;continue;},4 => {if !((self.m[4]>0.0 && self.m[2]<=self.m[3]) || (self.m[4]<0.0 && self.m[2]>=self.m[3])) {pc=8;continue;}
pc=5;continue;},5 => {{let value=-9999.0_f64;let slot=arg_f1+((((self.m[2]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2]+=self.m[4];
pc=4;continue;},8 => {{let value=(1.0_f64).trunc();let slot=2;self.m[slot] = value;}
self.m[5]=2.0_f64;self.m[6]=1.0_f64;
pc=10;continue;},10 => {if !((self.m[6]>0.0 && self.m[2]<=self.m[5]) || (self.m[6]<0.0 && self.m[2]>=self.m[5])) {pc=14;continue;}
pc=11;continue;},11 => {{let value=-9999.0_f64;let slot=arg_f2+((((self.m[2]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2]+=self.m[6];
pc=10;continue;},14 => {{let value=-9999.0_f64;let slot=arg_f;self.m[slot] = value;}
if !((self.m[7] != 0.0)) {pc=17;continue;}
pc=16;continue;},16 => {return;},17 => {{let value=(self.m[arg_vecflagin]).trunc();let slot=8;self.m[slot] = value;}
if !(((self.m[arg_alt]) != (self.m[9]))) {pc=83;continue;}
pc=19;continue;},19 => {{let value=self.m[arg_alt];let slot=10;self.m[slot] = value;}
{let value=((6371.0087714150595_f64) + (self.m[10]));let slot=11;self.m[slot] = value;}
{let value=((6371.0087714150595_f64) / (self.m[11]));let slot=12;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=13;self.m[slot] = value;}
self.m[14]=4.0_f64;self.m[15]=1.0_f64;
pc=24;continue;},24 => {if !((self.m[15]>0.0 && self.m[13]<=self.m[14]) || (self.m[15]<0.0 && self.m[13]>=self.m[14])) {pc=29;continue;}
pc=25;continue;},25 => {{let value=((self.m[16+((((((self.m[13]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[12]));let slot=16+((((self.m[13]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[13]) * (self.m[16+((((((self.m[13]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=21+((((self.m[13]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[13]+=self.m[15];
pc=24;continue;},29 => {{let value=(0.0_f64).trunc();let slot=2;self.m[slot] = value;}
self.m[26]=80.0_f64;self.m[27]=1.0_f64;
pc=31;continue;},31 => {if !((self.m[27]>0.0 && self.m[2]<=self.m[26]) || (self.m[27]<0.0 && self.m[2]>=self.m[26])) {pc=35;continue;}
pc=32;continue;},32 => {{let value=0.0_f64;let slot=28+((((self.m[2]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2]+=self.m[27];
pc=31;continue;},35 => {{let value=(0.0_f64).trunc();let slot=2;self.m[slot] = value;}
self.m[109]=80.0_f64;self.m[110]=1.0_f64;
pc=37;continue;},37 => {if !((self.m[110]>0.0 && self.m[2]<=self.m[109]) || (self.m[110]<0.0 && self.m[2]>=self.m[109])) {pc=41;continue;}
pc=38;continue;},38 => {{let value=0.0_f64;let slot=111+((((self.m[2]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2]+=self.m[110];
pc=37;continue;},41 => {{let value=(0.0_f64).trunc();let slot=2;self.m[slot] = value;}
self.m[192]=80.0_f64;self.m[193]=1.0_f64;
pc=43;continue;},43 => {if !((self.m[193]>0.0 && self.m[2]<=self.m[192]) || (self.m[193]<0.0 && self.m[2]>=self.m[192])) {pc=47;continue;}
pc=44;continue;},44 => {{let value=0.0_f64;let slot=194+((((self.m[2]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2]+=self.m[193];
pc=43;continue;},47 => {{let value=(0.0_f64).trunc();let slot=2;self.m[slot] = value;}
self.m[275]=80.0_f64;self.m[276]=1.0_f64;
pc=49;continue;},49 => {if !((self.m[276]>0.0 && self.m[2]<=self.m[275]) || (self.m[276]<0.0 && self.m[2]>=self.m[275])) {pc=53;continue;}
pc=50;continue;},50 => {{let value=0.0_f64;let slot=277+((((self.m[2]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2]+=self.m[276];
pc=49;continue;},53 => {{let value=(0.0_f64).trunc();let slot=2;self.m[slot] = value;}
self.m[358]=80.0_f64;self.m[359]=1.0_f64;
pc=55;continue;},55 => {if !((self.m[359]>0.0 && self.m[2]<=self.m[358]) || (self.m[359]<0.0 && self.m[2]>=self.m[358])) {pc=59;continue;}
pc=56;continue;},56 => {{let value=0.0_f64;let slot=360+((((self.m[2]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2]+=self.m[359];
pc=55;continue;},59 => {{let value=(0.0_f64).trunc();let slot=2;self.m[slot] = value;}
self.m[441]=80.0_f64;self.m[442]=1.0_f64;
pc=61;continue;},61 => {if !((self.m[442]>0.0 && self.m[2]<=self.m[441]) || (self.m[442]<0.0 && self.m[2]>=self.m[441])) {pc=65;continue;}
pc=62;continue;},62 => {{let value=0.0_f64;let slot=443+((((self.m[2]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2]+=self.m[442];
pc=61;continue;},65 => {{let value=(0.0_f64).trunc();let slot=524;self.m[slot] = value;}
self.m[525]=((81.0_f64) - (1.0_f64));self.m[526]=1.0_f64;
pc=67;continue;},67 => {if !((self.m[526]>0.0 && self.m[524]<=self.m[525]) || (self.m[526]<0.0 && self.m[524]>=self.m[525])) {pc=82;continue;}
pc=68;continue;},68 => {{let value=(0.0_f64).trunc();let slot=13;self.m[slot] = value;}
self.m[527]=4.0_f64;self.m[528]=1.0_f64;
pc=70;continue;},70 => {if !((self.m[528]>0.0 && self.m[13]<=self.m[527]) || (self.m[528]<0.0 && self.m[13]>=self.m[527])) {pc=80;continue;}
pc=71;continue;},71 => {{let value=(((((self.m[13]) * (81.0_f64))) + (self.m[524]))).trunc();let slot=529;self.m[slot] = value;}
{let value=((self.m[28+((((self.m[524]) - (0.0_f64))*(1.0_f64)) as usize)]) + (((self.m[530+((((self.m[529]) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((404.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[16+((((self.m[13]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=28+((((self.m[524]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[111+((((self.m[524]) - (0.0_f64))*(1.0_f64)) as usize)]) + (((self.m[530+((((self.m[529]) - (0.0_f64))*(1.0_f64)+((1.0_f64) - (0.0_f64))*((1.0_f64)*(((((404.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[16+((((self.m[13]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=111+((((self.m[524]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[194+((((self.m[524]) - (0.0_f64))*(1.0_f64)) as usize)]) + (((self.m[530+((((self.m[529]) - (0.0_f64))*(1.0_f64)+((2.0_f64) - (0.0_f64))*((1.0_f64)*(((((404.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[16+((((self.m[13]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=194+((((self.m[524]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[277+((((self.m[524]) - (0.0_f64))*(1.0_f64)) as usize)]) + (((self.m[530+((((self.m[529]) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((404.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[21+((((self.m[13]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=277+((((self.m[524]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[360+((((self.m[524]) - (0.0_f64))*(1.0_f64)) as usize)]) + (((self.m[530+((((self.m[529]) - (0.0_f64))*(1.0_f64)+((1.0_f64) - (0.0_f64))*((1.0_f64)*(((((404.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[21+((((self.m[13]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=360+((((self.m[524]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[443+((((self.m[524]) - (0.0_f64))*(1.0_f64)) as usize)]) + (((self.m[530+((((self.m[529]) - (0.0_f64))*(1.0_f64)+((2.0_f64) - (0.0_f64))*((1.0_f64)*(((((404.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[21+((((self.m[13]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=443+((((self.m[524]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[13]+=self.m[528];
pc=70;continue;},80 => {self.m[524]+=self.m[526];
pc=67;continue;},82 => {{let value=self.m[arg_alt];let slot=9;self.m[slot] = value;}
pc=83;continue;},83 => {{let value=((((90.0_f64) - (self.m[arg_glat]))) * (0.017453292519943295_f64));let slot=1745;self.m[slot] = value;}
{let value=((self.m[arg_glon]) * (0.017453292519943295_f64));let slot=1746;self.m[slot] = value;}
{let p0=1745;let p1=1746;self.shcalc(p0,p1)};
{let value={let p0=1748;let p1=28;self.dot81(p0,p1)};let slot=1747;self.m[slot] = value;}
{let value={let p0=1748;let p1=111;self.dot81(p0,p1)};let slot=1829;self.m[slot] = value;}
{let value={let p0=1748;let p1=194;self.dot81(p0,p1)};let slot=1830;self.m[slot] = value;}
{let value=(self.m[1829]).atan2(self.m[1747]);let slot=1;self.m[slot] = value;}
{let value=(self.m[1]).cos();let slot=1831;self.m[slot] = value;}
{let value=(self.m[1]).sin();let slot=1832;self.m[slot] = value;}
{let value=(self.m[1830]).atan2((((((self.m[1747]) * (self.m[1747]))) + (((self.m[1829]) * (self.m[1829]))))).sqrt());let slot=0;self.m[slot] = value;}
{let value=(self.m[0]).cos();let slot=1833;self.m[slot] = value;}
{let value=(self.m[0]).sin();let slot=1834;self.m[slot] = value;}
{let value=((self.m[1]) / (0.017453292519943295_f64));let slot=arg_qlonout;self.m[slot] = value;}
{let value=((self.m[0]) / (0.017453292519943295_f64));let slot=arg_qlatout;self.m[slot] = value;}
if !(((self.m[8]) != (0.0_f64))) {pc=118;continue;}
pc=98;continue;},98 => {{let value={let p0=1838;let p1=28;self.dot81(p0,p1)};let slot=1835+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value={let p0=1838;let p1=111;self.dot81(p0,p1)};let slot=1919+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value={let p0=1838;let p1=194;self.dot81(p0,p1)};let slot=1922+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=-({let p0=1925;let p1=28;self.dot81(p0,p1)});let slot=1835+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=-({let p0=1925;let p1=111;self.dot81(p0,p1)});let slot=1919+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=-({let p0=1925;let p1=194;self.dot81(p0,p1)});let slot=1922+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(self.m[1745]).cos();let slot=2006;self.m[slot] = value;}
{let value=((1.0_f64) - (((((0.0066943799901413165_f64) * (self.m[2006]))) * (self.m[2006]))));let slot=2007;self.m[slot] = value;}
{let value=((6378.137_f64) / ((self.m[2007]).sqrt()));let slot=2008;self.m[slot] = value;}
{let value=((((self.m[10]) + (((((((1.0_f64) - (0.0066943799901413165_f64))) * (self.m[2008]))) / (self.m[2007]))))) / (self.m[11]));let slot=2009;self.m[slot] = value;}
{let value=((((self.m[10]) + (self.m[2008]))) / (self.m[11]));let slot=2008;self.m[slot] = value;}
{let value=((((((-(((((self.m[1831]) * (self.m[1835+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) + (((self.m[1832]) * (self.m[1919+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)])))))) * (self.m[1834]))) + (((self.m[1833]) * (self.m[1922+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[2008]));let slot=2010+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((-(((((self.m[1831]) * (self.m[1835+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) + (((self.m[1832]) * (self.m[1919+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)])))))) * (self.m[1834]))) + (((self.m[1833]) * (self.m[1922+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[2009]));let slot=2010+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((-(self.m[1832])) * (self.m[1835+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) + (((self.m[1831]) * (self.m[1919+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[2008]));let slot=2013+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((-(self.m[1832])) * (self.m[1835+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) + (((self.m[1831]) * (self.m[1919+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[2009]));let slot=2013+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=self.m[2010+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)];let slot=arg_f1+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=-(self.m[2010+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]);let slot=arg_f1+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=-(self.m[2013+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]);let slot=arg_f2+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=self.m[2013+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)];let slot=arg_f2+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[arg_f1+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_f2+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[arg_f1+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_f2+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_f;self.m[slot] = value;}
pc=118;continue;},118 => {return;},119 => {return;}, _=>unreachable!()}}}

pub fn apxg2all(&mut self,arg_glat:usize,arg_glon:usize,arg_alt:usize,arg_hr:usize,arg_vecflagin:usize,arg_qlatout:usize,arg_qlonout:usize,arg_mlat:usize,arg_mlon:usize,arg_f1:usize,arg_f2:usize,arg_f:usize,arg_d1:usize,arg_d2:usize,arg_d3:usize,arg_d:usize,arg_e1:usize,arg_e2:usize,arg_e3:usize){ let mut pc=0usize;loop {match pc {0 => {if !((self.m[7] != 0.0)) {pc=2;continue;}
pc=1;continue;},1 => {panic!("HWM reference STOP");
pc=2;continue;},2 => {{let value=-9999.0_f64;let slot=arg_mlat;self.m[slot] = value;}
{let value=-9999.0_f64;let slot=arg_mlon;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=2016;self.m[slot] = value;}
self.m[2017]=3.0_f64;self.m[2018]=1.0_f64;
pc=6;continue;},6 => {if !((self.m[2018]>0.0 && self.m[2016]<=self.m[2017]) || (self.m[2018]<0.0 && self.m[2016]>=self.m[2017])) {pc=10;continue;}
pc=7;continue;},7 => {{let value=-9999.0_f64;let slot=arg_d1+((((self.m[2016]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2016]+=self.m[2018];
pc=6;continue;},10 => {{let value=(1.0_f64).trunc();let slot=2016;self.m[slot] = value;}
self.m[2019]=3.0_f64;self.m[2020]=1.0_f64;
pc=12;continue;},12 => {if !((self.m[2020]>0.0 && self.m[2016]<=self.m[2019]) || (self.m[2020]<0.0 && self.m[2016]>=self.m[2019])) {pc=16;continue;}
pc=13;continue;},13 => {{let value=-9999.0_f64;let slot=arg_d2+((((self.m[2016]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2016]+=self.m[2020];
pc=12;continue;},16 => {{let value=(1.0_f64).trunc();let slot=2016;self.m[slot] = value;}
self.m[2021]=3.0_f64;self.m[2022]=1.0_f64;
pc=18;continue;},18 => {if !((self.m[2022]>0.0 && self.m[2016]<=self.m[2021]) || (self.m[2022]<0.0 && self.m[2016]>=self.m[2021])) {pc=22;continue;}
pc=19;continue;},19 => {{let value=-9999.0_f64;let slot=arg_d3+((((self.m[2016]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2016]+=self.m[2022];
pc=18;continue;},22 => {{let value=-9999.0_f64;let slot=arg_d;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=2016;self.m[slot] = value;}
self.m[2023]=3.0_f64;self.m[2024]=1.0_f64;
pc=25;continue;},25 => {if !((self.m[2024]>0.0 && self.m[2016]<=self.m[2023]) || (self.m[2024]<0.0 && self.m[2016]>=self.m[2023])) {pc=29;continue;}
pc=26;continue;},26 => {{let value=-9999.0_f64;let slot=arg_e1+((((self.m[2016]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2016]+=self.m[2024];
pc=25;continue;},29 => {{let value=(1.0_f64).trunc();let slot=2016;self.m[slot] = value;}
self.m[2025]=3.0_f64;self.m[2026]=1.0_f64;
pc=31;continue;},31 => {if !((self.m[2026]>0.0 && self.m[2016]<=self.m[2025]) || (self.m[2026]<0.0 && self.m[2016]>=self.m[2025])) {pc=35;continue;}
pc=32;continue;},32 => {{let value=-9999.0_f64;let slot=arg_e2+((((self.m[2016]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2016]+=self.m[2026];
pc=31;continue;},35 => {{let value=(1.0_f64).trunc();let slot=2016;self.m[slot] = value;}
self.m[2027]=3.0_f64;self.m[2028]=1.0_f64;
pc=37;continue;},37 => {if !((self.m[2028]>0.0 && self.m[2016]<=self.m[2027]) || (self.m[2028]<0.0 && self.m[2016]>=self.m[2027])) {pc=41;continue;}
pc=38;continue;},38 => {{let value=-9999.0_f64;let slot=arg_e3+((((self.m[2016]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2016]+=self.m[2028];
pc=37;continue;},41 => {{let p0=arg_glat;let p1=arg_glon;let p2=arg_alt;let p3=arg_vecflagin;let p4=arg_qlatout;let p5=arg_qlonout;let p6=arg_f1;let p7=arg_f2;let p8=arg_f;self.apxg2q(p0,p1,p2,p3,p4,p5,p6,p7,p8)};
if !(((self.m[arg_qlatout]) == (-9999.0_f64))) {pc=44;continue;}
pc=43;continue;},43 => {return;},44 => {{let value=self.m[arg_qlonout];let slot=arg_mlon;self.m[slot] = value;}
{let value=((((6371.0087714150595_f64) + (self.m[arg_hr]))) / (self.m[11]));let slot=2029;self.m[slot] = value;}
{let value=((self.m[1833]) * ((self.m[2029]).sqrt()));let slot=2030;self.m[slot] = value;}
if !(((self.m[2030]) <= (1.0_f64))) {pc=51;continue;}
pc=48;continue;},48 => {{let value=(((self.m[2030]).acos()) / (0.017453292519943295_f64));let slot=arg_mlat;self.m[slot] = value;}
if !(((self.m[0]) < (0.0_f64))) {pc=51;continue;}
pc=50;continue;},50 => {{let value=-(self.m[arg_mlat]);let slot=arg_mlat;self.m[slot] = value;}
pc=51;continue;},51 => {if !(((self.m[8]) != (0.0_f64))) {pc=86;continue;}
pc=52;continue;},52 => {{let value={let p0=1748;let p1=277;self.dot81(p0,p1)};let slot=1835+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value={let p0=1748;let p1=360;self.dot81(p0,p1)};let slot=1919+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value={let p0=1748;let p1=443;self.dot81(p0,p1)};let slot=1922+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[12]) * (((((((((self.m[1831]) * (self.m[1835+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) + (((self.m[1832]) * (self.m[1919+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))))) * (self.m[1834]))) - (((self.m[1833]) * (self.m[1922+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))))));let slot=2010+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[12]) * (((((self.m[1832]) * (self.m[1835+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[1831]) * (self.m[1919+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))))));let slot=2013+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((4.0_f64) / (self.m[2029]))) - (((((3.0_f64) * (self.m[1833]))) * (self.m[1833]))));let slot=2031;self.m[slot] = value;}
if !(((self.m[2031]) <= (0.0_f64))) {pc=60;continue;}
pc=59;continue;},59 => {return;},60 => {{let value=(self.m[2031]).sqrt();let slot=2031;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=2032;self.m[slot] = value;}
self.m[2033]=3.0_f64;self.m[2034]=1.0_f64;
pc=63;continue;},63 => {if !((self.m[2034]>0.0 && self.m[2032]<=self.m[2033]) || (self.m[2034]<0.0 && self.m[2032]>=self.m[2033])) {pc=68;continue;}
pc=64;continue;},64 => {{let value=((((self.m[2029]) * ((self.m[2029]).sqrt()))) * (self.m[2013+((((self.m[2032]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=arg_d1+((((self.m[2032]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((((-(2.0_f64)) * (self.m[2029]))) * (self.m[1834]))) * (self.m[2010+((((self.m[2032]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[2031]));let slot=arg_d2+((((self.m[2032]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2032]+=self.m[2034];
pc=63;continue;},68 => {{let value=((self.m[arg_d2+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) - (((((self.m[2029]) * (self.m[1833]))) / (self.m[2031]))));let slot=arg_d2+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[arg_d1+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d2+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[arg_d1+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d2+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_e3+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[arg_d1+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d2+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[arg_d1+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d2+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_e3+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[arg_d1+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d2+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[arg_d1+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d2+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_e3+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(((((self.m[arg_e3+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]).powi((2.0_f64) as i32)) + ((self.m[arg_e3+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]).powi((2.0_f64) as i32)))) + ((self.m[arg_e3+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]).powi((2.0_f64) as i32)));let slot=arg_d;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=2032;self.m[slot] = value;}
self.m[2035]=3.0_f64;self.m[2036]=1.0_f64;
pc=75;continue;},75 => {if !((self.m[2036]>0.0 && self.m[2032]<=self.m[2035]) || (self.m[2036]<0.0 && self.m[2032]>=self.m[2035])) {pc=79;continue;}
pc=76;continue;},76 => {{let value=((self.m[arg_e3+((((self.m[2032]) - (1.0_f64))*(1.0_f64)) as usize)]) / (self.m[arg_d]));let slot=arg_d3+((((self.m[2032]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2032]+=self.m[2036];
pc=75;continue;},79 => {{let value=(self.m[arg_d]).sqrt();let slot=arg_d;self.m[slot] = value;}
{let value=((((self.m[arg_d2+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d3+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[arg_d2+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d3+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_e1+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[arg_d2+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d3+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[arg_d2+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d3+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_e1+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[arg_d2+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d3+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[arg_d2+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d3+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_e1+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[arg_d3+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d1+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[arg_d3+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d1+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_e2+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[arg_d3+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d1+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[arg_d3+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d1+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_e2+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[arg_d3+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d1+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[arg_d3+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_d1+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_e2+((((3.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=86;continue;},86 => {return;},87 => {return;}, _=>unreachable!()}}}

pub fn apxq2g(&mut self,arg_qlat0:usize,arg_qlon0:usize,arg_alt:usize,arg_prec:usize,arg_glatout:usize,arg_glonout:usize,arg_error:usize){ let mut pc=0usize;loop {match pc {0 => {if !((self.m[7] != 0.0)) {pc=2;continue;}
pc=1;continue;},1 => {panic!("HWM reference STOP");
pc=2;continue;},2 => {if !(((self.m[arg_alt]) != (self.m[2037]))) {pc=43;continue;}
pc=3;continue;},3 => {{let value=((6371.0087714150595_f64) / (((6371.0087714150595_f64) + (self.m[arg_alt]))));let slot=12;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=2038;self.m[slot] = value;}
self.m[2039]=4.0_f64;self.m[2040]=1.0_f64;
pc=6;continue;},6 => {if !((self.m[2040]>0.0 && self.m[2038]<=self.m[2039]) || (self.m[2040]<0.0 && self.m[2038]>=self.m[2039])) {pc=10;continue;}
pc=7;continue;},7 => {{let value=((self.m[2041+((((((self.m[2038]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[12]));let slot=2041+((((self.m[2038]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2038]+=self.m[2040];
pc=6;continue;},10 => {{let value=(0.0_f64).trunc();let slot=2046;self.m[slot] = value;}
self.m[2047]=80.0_f64;self.m[2048]=1.0_f64;
pc=12;continue;},12 => {if !((self.m[2048]>0.0 && self.m[2046]<=self.m[2047]) || (self.m[2048]<0.0 && self.m[2046]>=self.m[2047])) {pc=16;continue;}
pc=13;continue;},13 => {{let value=0.0_f64;let slot=2049+((((self.m[2046]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2046]+=self.m[2048];
pc=12;continue;},16 => {{let value=(0.0_f64).trunc();let slot=2046;self.m[slot] = value;}
self.m[2130]=80.0_f64;self.m[2131]=1.0_f64;
pc=18;continue;},18 => {if !((self.m[2131]>0.0 && self.m[2046]<=self.m[2130]) || (self.m[2131]<0.0 && self.m[2046]>=self.m[2130])) {pc=22;continue;}
pc=19;continue;},19 => {{let value=0.0_f64;let slot=2132+((((self.m[2046]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2046]+=self.m[2131];
pc=18;continue;},22 => {{let value=(0.0_f64).trunc();let slot=2046;self.m[slot] = value;}
self.m[2213]=80.0_f64;self.m[2214]=1.0_f64;
pc=24;continue;},24 => {if !((self.m[2214]>0.0 && self.m[2046]<=self.m[2213]) || (self.m[2214]<0.0 && self.m[2046]>=self.m[2213])) {pc=28;continue;}
pc=25;continue;},25 => {{let value=0.0_f64;let slot=2215+((((self.m[2046]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2046]+=self.m[2214];
pc=24;continue;},28 => {{let value=(0.0_f64).trunc();let slot=2296;self.m[slot] = value;}
self.m[2297]=((81.0_f64) - (1.0_f64));self.m[2298]=1.0_f64;
pc=30;continue;},30 => {if !((self.m[2298]>0.0 && self.m[2296]<=self.m[2297]) || (self.m[2298]<0.0 && self.m[2296]>=self.m[2297])) {pc=42;continue;}
pc=31;continue;},31 => {{let value=(0.0_f64).trunc();let slot=2038;self.m[slot] = value;}
self.m[2299]=4.0_f64;self.m[2300]=1.0_f64;
pc=33;continue;},33 => {if !((self.m[2300]>0.0 && self.m[2038]<=self.m[2299]) || (self.m[2300]<0.0 && self.m[2038]>=self.m[2299])) {pc=40;continue;}
pc=34;continue;},34 => {{let value=(((((self.m[2038]) * (81.0_f64))) + (self.m[2296]))).trunc();let slot=2301;self.m[slot] = value;}
{let value=((self.m[2049+((((self.m[2296]) - (0.0_f64))*(1.0_f64)) as usize)]) + (((self.m[2302+((((self.m[2301]) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((404.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[2041+((((self.m[2038]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=2049+((((self.m[2296]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[2132+((((self.m[2296]) - (0.0_f64))*(1.0_f64)) as usize)]) + (((self.m[2302+((((self.m[2301]) - (0.0_f64))*(1.0_f64)+((1.0_f64) - (0.0_f64))*((1.0_f64)*(((((404.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[2041+((((self.m[2038]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=2132+((((self.m[2296]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[2215+((((self.m[2296]) - (0.0_f64))*(1.0_f64)) as usize)]) + (((self.m[2302+((((self.m[2301]) - (0.0_f64))*(1.0_f64)+((2.0_f64) - (0.0_f64))*((1.0_f64)*(((((404.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[2041+((((self.m[2038]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=2215+((((self.m[2296]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[2038]+=self.m[2300];
pc=33;continue;},40 => {self.m[2296]+=self.m[2298];
pc=30;continue;},42 => {{let value=self.m[arg_alt];let slot=2037;self.m[slot] = value;}
pc=43;continue;},43 => {{let value=((self.m[arg_qlon0]) * (0.017453292519943295_f64));let slot=3517;self.m[slot] = value;}
{let value=((((90.0_f64) - (self.m[arg_qlat0]))) * (0.017453292519943295_f64));let slot=3518;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=8;self.m[slot] = value;}
{let p0=3518;let p1=3517;self.shcalc(p0,p1)};
{let value={let p0=1748;let p1=2049;self.dot81(p0,p1)};let slot=3519;self.m[slot] = value;}
{let value={let p0=1748;let p1=2132;self.dot81(p0,p1)};let slot=3520;self.m[slot] = value;}
{let value={let p0=1748;let p1=2215;self.dot81(p0,p1)};let slot=3521;self.m[slot] = value;}
{let value=(self.m[3520]).atan2(self.m[3519]);let slot=3522;self.m[slot] = value;}
{let value=(self.m[3521]).atan2((((((self.m[3519]) * (self.m[3519]))) + (((self.m[3520]) * (self.m[3520]))))).sqrt());let slot=3523;self.m[slot] = value;}
{let value=((self.m[3523]) / (0.017453292519943295_f64));let slot=arg_glatout;self.m[slot] = value;}
{let value=((self.m[3522]) / (0.017453292519943295_f64));let slot=arg_glonout;self.m[slot] = value;}
{let value=-9999.0_f64;let slot=arg_error;self.m[slot] = value;}
if !(((self.m[arg_prec]) >= (0.0_f64))) {pc=117;continue;}
pc=56;continue;},56 => {{let value={let p0=1838;let p1=2049;self.dot81(p0,p1)};let slot=3524+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value={let p0=1838;let p1=2132;self.dot81(p0,p1)};let slot=3526+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value={let p0=1838;let p1=2215;self.dot81(p0,p1)};let slot=3528+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=-({let p0=1925;let p1=2049;self.dot81(p0,p1)});let slot=3524+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=-({let p0=1925;let p1=2132;self.dot81(p0,p1)});let slot=3526+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=-({let p0=1925;let p1=2215;self.dot81(p0,p1)});let slot=3528+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=3530;self.m[slot] = value;}
{let p0=arg_glatout;let p1=arg_glonout;let p2=arg_alt;let p3=3530;let p4=3531;let p5=3532;let p6=3533;let p7=3535;let p8=3537;self.apxg2q(p0,p1,p2,p3,p4,p5,p6,p7,p8)};
{let value=(self.m[3518]).sin();let slot=3538;self.m[slot] = value;}
{let value=(self.m[3518]).cos();let slot=3539;self.m[slot] = value;}
{let value=((((self.m[3539]) * (self.m[1834]))) + (((((self.m[3538]) * (self.m[1833]))) * ((((self.m[3517]) - (self.m[1]))).cos()))));let slot=3540;self.m[slot] = value;}
if !(((self.m[3540]) > (1.0_f64))) {pc=69;continue;}
pc=68;continue;},68 => {{let value=1.0_f64;let slot=3540;self.m[slot] = value;}
pc=69;continue;},69 => {{let value=(((self.m[3540]).acos()) / (0.017453292519943295_f64));let slot=arg_error;self.m[slot] = value;}
{let value=(0.0_f64).trunc();let slot=3541;self.m[slot] = value;}
{let value=9999.0_f64;let slot=3542;self.m[slot] = value;}
if !((((((self.m[arg_qlat0]).abs()) < (88.0_f64))) && (((self.m[arg_error]) > (self.m[arg_prec]))))) {pc=94;continue;}
pc=73;continue;},73 => {{let value=(0.0_f64).trunc();let slot=3530;self.m[slot] = value;}
pc=74;continue;},74 => {if !(((((((self.m[arg_error]) > (self.m[arg_prec]))) && (((self.m[3541]) < (10.0_f64))))) && (((self.m[arg_error]) < (((1.3_f64) * (self.m[3542]))))))) {pc=93;continue;}
pc=75;continue;},75 => {{let value=((self.m[3517]) - (self.m[1]));let slot=3543;self.m[slot] = value;}
if !((((self.m[3543]).abs()) > (3.141592653589793_f64))) {pc=78;continue;}
pc=77;continue;},77 => {{let value=-((((6.283185307179586_f64) - ((self.m[3543]).abs()))).abs().copysign(self.m[3543]));let slot=3543;self.m[slot] = value;}
pc=78;continue;},78 => {{let value=((self.m[3538]) * (self.m[3543]));let slot=3543;self.m[slot] = value;}
{let value=((((1.5707963267948966_f64) - (self.m[3518]))) - (self.m[0]));let slot=3544;self.m[slot] = value;}
{let value=((((self.m[3519]) + (((self.m[3524+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[3543]))))) + (((self.m[3524+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[3544]))));let slot=3519;self.m[slot] = value;}
{let value=((((self.m[3520]) + (((self.m[3526+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[3543]))))) + (((self.m[3526+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[3544]))));let slot=3520;self.m[slot] = value;}
{let value=((((self.m[3521]) + (((self.m[3528+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[3543]))))) + (((self.m[3528+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[3544]))));let slot=3521;self.m[slot] = value;}
{let value=(((self.m[3520]).atan2(self.m[3519])) / (0.017453292519943295_f64));let slot=arg_glonout;self.m[slot] = value;}
{let value=(((self.m[3521]).atan2((((((self.m[3519]) * (self.m[3519]))) + (((self.m[3520]) * (self.m[3520]))))).sqrt())) / (0.017453292519943295_f64));let slot=arg_glatout;self.m[slot] = value;}
{let p0=arg_glatout;let p1=arg_glonout;let p2=arg_alt;let p3=3530;let p4=3531;let p5=3532;let p6=3533;let p7=3535;let p8=3537;self.apxg2q(p0,p1,p2,p3,p4,p5,p6,p7,p8)};
{let value=((((self.m[3539]) * (self.m[1834]))) + (((((self.m[3538]) * (self.m[1833]))) * ((((self.m[3517]) - (self.m[1]))).cos()))));let slot=3540;self.m[slot] = value;}
if !(((self.m[3540]) > (1.0_f64))) {pc=89;continue;}
pc=88;continue;},88 => {{let value=1.0_f64;let slot=3540;self.m[slot] = value;}
pc=89;continue;},89 => {{let value=self.m[arg_error];let slot=3542;self.m[slot] = value;}
{let value=(((self.m[3540]).acos()) / (0.017453292519943295_f64));let slot=arg_error;self.m[slot] = value;}
{let value=(((self.m[3541]) + (1.0_f64))).trunc();let slot=3541;self.m[slot] = value;}
pc=74;continue;},93 => {pc=117;continue;},94 => {if !(((self.m[arg_error]) > (self.m[arg_prec]))) {pc=117;continue;}
pc=95;continue;},95 => {{let value=(self.m[3517]).cos();let slot=3545;self.m[slot] = value;}
{let value=(self.m[3517]).sin();let slot=3546;self.m[slot] = value;}
{let value=((self.m[3538]) / (self.m[3539]));let slot=3547;self.m[slot] = value;}
{let value=(self.m[3523]).cos();let slot=3548;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=3530;self.m[slot] = value;}
pc=100;continue;},100 => {if !(((((((self.m[arg_error]) > (self.m[arg_prec]))) && (((self.m[3541]) < (10.0_f64))))) && (((self.m[arg_error]) < (((1.3_f64) * (self.m[3542]))))))) {pc=117;continue;}
pc=101;continue;},101 => {{let value=((self.m[1830]) * (self.m[3547]));let slot=3549;self.m[slot] = value;}
{let value=((((self.m[3549]) * (self.m[3545]))) - (self.m[1747]));let slot=3550;self.m[slot] = value;}
{let value=((((self.m[3549]) * (self.m[3546]))) - (self.m[1829]));let slot=3551;self.m[slot] = value;}
{let value=((((self.m[1835+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[1919+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[1835+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[1919+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=3552;self.m[slot] = value;}
{let value=((self.m[3522]) + (((((((((self.m[3550]) * (self.m[1919+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[3551]) * (self.m[1835+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[3552]))) / (self.m[3548]))));let slot=3522;self.m[slot] = value;}
{let value=((self.m[3523]) + (((((((self.m[3551]) * (self.m[1835+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) - (((self.m[3550]) * (self.m[1919+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[3552]))));let slot=3523;self.m[slot] = value;}
{let value=((self.m[3522]) / (0.017453292519943295_f64));let slot=arg_glonout;self.m[slot] = value;}
{let value=((self.m[3523]) / (0.017453292519943295_f64));let slot=arg_glatout;self.m[slot] = value;}
{let p0=arg_glatout;let p1=arg_glonout;let p2=arg_alt;let p3=3530;let p4=3531;let p5=3532;let p6=3533;let p7=3535;let p8=3537;self.apxg2q(p0,p1,p2,p3,p4,p5,p6,p7,p8)};
{let value=((((self.m[3539]) * (self.m[1834]))) + (((((self.m[3538]) * (self.m[1833]))) * ((((self.m[3517]) - (self.m[1]))).cos()))));let slot=3540;self.m[slot] = value;}
if !(((self.m[3540]) > (1.0_f64))) {pc=113;continue;}
pc=112;continue;},112 => {{let value=1.0_f64;let slot=3540;self.m[slot] = value;}
pc=113;continue;},113 => {{let value=self.m[arg_error];let slot=3542;self.m[slot] = value;}
{let value=(((self.m[3540]).acos()) / (0.017453292519943295_f64));let slot=arg_error;self.m[slot] = value;}
{let value=(((self.m[3541]) + (1.0_f64))).trunc();let slot=3541;self.m[slot] = value;}
pc=100;continue;},117 => {return;},118 => {return;}, _=>unreachable!()}}}


#[cfg(test)]
pub fn original_shcalc(&mut self,arg_theta:usize,arg_phi:usize){ let mut pc=0usize;loop {match pc {0 => {{self.m[3553] = 8.0_f64;let p0=3553;self.m[3554] = 8.0_f64;let p1=3554;let p2=arg_theta;let p3=3555;let p4=3636;let p5=3717;self.alfbasis(p0,p1,p2,p3,p4,p5)};
{let value=(0.0_f64).trunc();let slot=3798;self.m[slot] = value;}
{let value=(0.0_f64).trunc();let slot=3799;self.m[slot] = value;}
{let value=(0.0_f64).trunc();let slot=3800;self.m[slot] = value;}
self.m[3801]=8.0_f64;self.m[3802]=1.0_f64;
pc=5;continue;},5 => {if !((self.m[3802]>0.0 && self.m[3800]<=self.m[3801]) || (self.m[3802]<0.0 && self.m[3800]>=self.m[3801])) {pc=13;continue;}
pc=6;continue;},6 => {{let value=self.m[3555+((((self.m[3800]) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)];let slot=1748+((((self.m[3798]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=self.m[3636+((((self.m[3800]) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)];let slot=1925+((((self.m[3799]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=1838+((((self.m[3799]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(((self.m[3798]) + (1.0_f64))).trunc();let slot=3798;self.m[slot] = value;}
{let value=(((self.m[3799]) + (1.0_f64))).trunc();let slot=3799;self.m[slot] = value;}
self.m[3800]+=self.m[3802];
pc=5;continue;},13 => {{let value=(1.0_f64).trunc();let slot=3803;self.m[slot] = value;}
self.m[3804]=8.0_f64;self.m[3805]=1.0_f64;
pc=15;continue;},15 => {if !((self.m[3805]>0.0 && self.m[3803]<=self.m[3804]) || (self.m[3805]<0.0 && self.m[3803]>=self.m[3804])) {pc=40;continue;}
pc=16;continue;},16 => {{let value=((self.m[3803]) * (self.m[arg_phi]));let slot=3806;self.m[slot] = value;}
{let value=(self.m[3806]).cos();let slot=3807;self.m[slot] = value;}
{let value=(self.m[3806]).sin();let slot=3808;self.m[slot] = value;}
{let value=(self.m[3803]).trunc();let slot=3800;self.m[slot] = value;}
self.m[3809]=8.0_f64;self.m[3810]=1.0_f64;
pc=21;continue;},21 => {if !((self.m[3810]>0.0 && self.m[3800]<=self.m[3809]) || (self.m[3810]<0.0 && self.m[3800]>=self.m[3809])) {pc=27;continue;}
pc=22;continue;},22 => {{let value=((self.m[3555+((((self.m[3800]) - (0.0_f64))*(1.0_f64)+((self.m[3803]) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[3807]));let slot=1748+((((self.m[3798]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[3555+((((self.m[3800]) - (0.0_f64))*(1.0_f64)+((self.m[3803]) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[3808]));let slot=1748+((((((self.m[3798]) + (1.0_f64))) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(((self.m[3798]) + (2.0_f64))).trunc();let slot=3798;self.m[slot] = value;}
self.m[3800]+=self.m[3810];
pc=21;continue;},27 => {if !(((self.m[8]) != (0.0_f64))) {pc=38;continue;}
pc=28;continue;},28 => {{let value=(self.m[3803]).trunc();let slot=3800;self.m[slot] = value;}
self.m[3811]=8.0_f64;self.m[3812]=1.0_f64;
pc=30;continue;},30 => {if !((self.m[3812]>0.0 && self.m[3800]<=self.m[3811]) || (self.m[3812]<0.0 && self.m[3800]>=self.m[3811])) {pc=38;continue;}
pc=31;continue;},31 => {{let value=((self.m[3636+((((self.m[3800]) - (0.0_f64))*(1.0_f64)+((self.m[3803]) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[3807]));let slot=1925+((((self.m[3799]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[3636+((((self.m[3800]) - (0.0_f64))*(1.0_f64)+((self.m[3803]) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[3808]));let slot=1925+((((((self.m[3799]) + (1.0_f64))) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((-(self.m[3717+((((self.m[3800]) - (0.0_f64))*(1.0_f64)+((self.m[3803]) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)])) * (self.m[3808]));let slot=1838+((((self.m[3799]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[3717+((((self.m[3800]) - (0.0_f64))*(1.0_f64)+((self.m[3803]) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[3807]));let slot=1838+((((((self.m[3799]) + (1.0_f64))) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(((self.m[3799]) + (2.0_f64))).trunc();let slot=3799;self.m[slot] = value;}
self.m[3800]+=self.m[3812];
pc=30;continue;},38 => {self.m[3803]+=self.m[3805];
pc=15;continue;},40 => {return;}, _=>unreachable!()}}}

pub fn alfbasisinit(&mut self,arg_nmax0in:usize,arg_mmax0in:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(1.0_f64).trunc();let slot=3813;self.m[slot] = value;}
self.m[3814]=8.0_f64;self.m[3815]=1.0_f64;
pc=2;continue;},2 => {if !((self.m[3815]>0.0 && self.m[3813]<=self.m[3814]) || (self.m[3815]<0.0 && self.m[3813]>=self.m[3814])) {pc=9;continue;}
pc=3;continue;},3 => {{let value=self.m[3813];let slot=3816+((((self.m[3813]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(((self.m[3813]) * (((self.m[3813]) + (1.0_f64))))).sqrt();let slot=3825+((((self.m[3813]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(((((((((2.0_f64) * (self.m[3813]))) - (1.0_f64))) * (((((2.0_f64) * (self.m[3813]))) + (1.0_f64))))).sqrt()) / (self.m[3816+((((self.m[3813]) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=3834+((((self.m[3813]) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(((((((((((((2.0_f64) * (self.m[3813]))) + (1.0_f64))) * (((self.m[3813]) - (1.0_f64))))) * (((self.m[3813]) - (1.0_f64))))) / (((((2.0_f64) * (self.m[3813]))) - (3.0_f64))))).sqrt()) / (self.m[3816+((((self.m[3813]) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=3915+((((self.m[3813]) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[3813]+=self.m[3815];
pc=2;continue;},9 => {{let value=(1.0_f64).trunc();let slot=3996;self.m[slot] = value;}
self.m[3997]=8.0_f64;self.m[3998]=1.0_f64;
pc=11;continue;},11 => {if !((self.m[3998]>0.0 && self.m[3996]<=self.m[3997]) || (self.m[3998]<0.0 && self.m[3996]>=self.m[3997])) {pc=24;continue;}
pc=12;continue;},12 => {{let value=self.m[3996];let slot=3999+((((self.m[3996]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(((((((2.0_f64) * (self.m[3996]))) + (1.0_f64))) / (((2.0_f64) * (self.m[3996]))))).sqrt();let slot=4008+((((self.m[3996]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(((self.m[3996]) + (1.0_f64))).trunc();let slot=3813;self.m[slot] = value;}
self.m[4017]=8.0_f64;self.m[4018]=1.0_f64;
pc=16;continue;},16 => {if !((self.m[4018]>0.0 && self.m[3813]<=self.m[4017]) || (self.m[4018]<0.0 && self.m[3813]>=self.m[4017])) {pc=22;continue;}
pc=17;continue;},17 => {{let value=(((((((((2.0_f64) * (self.m[3813]))) - (1.0_f64))) * (((((2.0_f64) * (self.m[3813]))) + (1.0_f64))))) / (((((self.m[3813]) - (self.m[3996]))) * (((self.m[3813]) + (self.m[3996]))))))).sqrt();let slot=3834+((((self.m[3813]) - (0.0_f64))*(1.0_f64)+((self.m[3996]) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(((((((((((2.0_f64) * (self.m[3813]))) + (1.0_f64))) * (((((self.m[3813]) + (self.m[3996]))) - (1.0_f64))))) * (((((self.m[3813]) - (self.m[3996]))) - (1.0_f64))))) / (((((((self.m[3813]) - (self.m[3996]))) * (((self.m[3813]) + (self.m[3996]))))) * (((((2.0_f64) * (self.m[3813]))) - (3.0_f64))))))).sqrt();let slot=3915+((((self.m[3813]) - (0.0_f64))*(1.0_f64)+((self.m[3996]) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(((((((((self.m[3813]) - (self.m[3996]))) * (((self.m[3813]) + (self.m[3996]))))) * (((((2.0_f64) * (self.m[3813]))) + (1.0_f64))))) / (((((2.0_f64) * (self.m[3813]))) - (1.0_f64))))).sqrt();let slot=4019+((((self.m[3813]) - (0.0_f64))*(1.0_f64)+((self.m[3996]) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[3813]+=self.m[4018];
pc=16;continue;},22 => {self.m[3996]+=self.m[3998];
pc=11;continue;},24 => {return;},25 => {return;}, _=>unreachable!()}}}

pub fn alfbasis(&mut self,arg_nmax:usize,arg_mmax:usize,arg_theta:usize,arg_p:usize,arg_v:usize,arg_w:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=0.7071067811865475_f64;let slot=arg_p+((((0.0_f64) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(self.m[arg_theta]).cos();let slot=4100;self.m[slot] = value;}
{let value=(self.m[arg_theta]).sin();let slot=4101;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=4102;self.m[slot] = value;}
self.m[4103]=self.m[arg_mmax];self.m[4104]=1.0_f64;
pc=5;continue;},5 => {if !((self.m[4104]>0.0 && self.m[4102]<=self.m[4103]) || (self.m[4104]<0.0 && self.m[4102]>=self.m[4103])) {pc=22;continue;}
pc=6;continue;},6 => {{let value=((self.m[4008+((((self.m[4102]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_p+((((((self.m[4102]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)+((((self.m[4102]) - (1.0_f64))) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_w+((((self.m[4102]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[4101]) * (self.m[arg_w+((((self.m[4102]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_p+((((self.m[4102]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(((self.m[4102]) + (1.0_f64))).trunc();let slot=4105;self.m[slot] = value;}
self.m[4106]=self.m[arg_nmax];self.m[4107]=1.0_f64;
pc=10;continue;},10 => {if !((self.m[4107]>0.0 && self.m[4105]<=self.m[4106]) || (self.m[4107]<0.0 && self.m[4105]>=self.m[4106])) {pc=17;continue;}
pc=11;continue;},11 => {{let value=((((((self.m[3834+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[4100]))) * (self.m[arg_w+((((((self.m[4105]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]))) - (((self.m[3915+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_w+((((((self.m[4105]) - (2.0_f64))) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_w+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[4101]) * (self.m[arg_w+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_p+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((((((self.m[3816+((((self.m[4105]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[4100]))) * (self.m[arg_w+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]))) - (((self.m[4019+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_w+((((((self.m[4105]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_v+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[3999+((((self.m[4102]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_w+((((((self.m[4105]) - (2.0_f64))) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_w+((((((self.m[4105]) - (2.0_f64))) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[4105]+=self.m[4107];
pc=10;continue;},17 => {{let value=((self.m[3999+((((self.m[4102]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_w+((((((self.m[arg_nmax]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_w+((((((self.m[arg_nmax]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[3999+((((self.m[4102]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_w+((((self.m[arg_nmax]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_w+((((self.m[arg_nmax]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[4100]) * (self.m[arg_w+((((self.m[4102]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_v+((((self.m[4102]) - (0.0_f64))*(1.0_f64)+((self.m[4102]) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[4102]+=self.m[4104];
pc=5;continue;},22 => {{let value=((((self.m[3834+((((1.0_f64) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[4100]))) * (self.m[arg_p+((((0.0_f64) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_p+((((1.0_f64) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((-(self.m[3825+((((1.0_f64) - (0.0_f64))*(1.0_f64)) as usize)])) * (self.m[arg_p+((((1.0_f64) - (0.0_f64))*(1.0_f64)+((1.0_f64) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_v+((((1.0_f64) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=4105;self.m[slot] = value;}
self.m[4108]=self.m[arg_nmax];self.m[4109]=1.0_f64;
pc=26;continue;},26 => {if !((self.m[4109]>0.0 && self.m[4105]<=self.m[4108]) || (self.m[4109]<0.0 && self.m[4105]>=self.m[4108])) {pc=31;continue;}
pc=27;continue;},27 => {{let value=((((((self.m[3834+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[4100]))) * (self.m[arg_p+((((((self.m[4105]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]))) - (((self.m[3915+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((8.0_f64) - (0.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_p+((((((self.m[4105]) - (2.0_f64))) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_p+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((-(self.m[3825+((((self.m[4105]) - (0.0_f64))*(1.0_f64)) as usize)])) * (self.m[arg_p+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((1.0_f64) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_v+((((self.m[4105]) - (0.0_f64))*(1.0_f64)+((0.0_f64) - (0.0_f64))*((1.0_f64)*(((((self.m[arg_nmax]) - (0.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[4105]+=self.m[4109];
pc=26;continue;},31 => {return;},32 => {return;}, _=>unreachable!()}}}

#[cfg(test)]
pub fn original_dot81(&mut self,arg_a:usize,arg_b:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {{let value=0.0_f64;let slot=4110;self.m[slot] = value;}
{let value=(0.0_f64).trunc();let slot=4111;self.m[slot] = value;}
self.m[4112]=80.0_f64;self.m[4113]=1.0_f64;
pc=3;continue;},3 => {if !((self.m[4113]>0.0 && self.m[4111]<=self.m[4112]) || (self.m[4113]<0.0 && self.m[4111]>=self.m[4112])) {pc=7;continue;}
pc=4;continue;},4 => {{let value=((self.m[4110]) + (((self.m[arg_a+((((self.m[4111]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_b+((((self.m[4111]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=4110;self.m[slot] = value;}
self.m[4111]+=self.m[4113];
pc=3;continue;},7 => {return self.m[4110];}, _=>unreachable!()}}}
}
