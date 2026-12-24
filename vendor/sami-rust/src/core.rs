// Generated from SAMI2 1.00 reference equations; see tools/port_core.py.
#![allow(unused_parens,unused_variables,unused_mut,unreachable_code,clippy::all)]
pub const ALPHA0:usize=2157;pub const ALPHA0_LEN:usize=7;
pub const AMI:usize=2141;pub const AMI_LEN:usize=7;
pub const AMN:usize=2148;pub const AMN_LEN:usize=7;
pub const CQE:usize=10548;pub const CQE_LEN:usize=1;
pub const DENMIN:usize=11178;pub const DENMIN_LEN:usize=1;
pub const NION1:usize=4;pub const NION1_LEN:usize=1;
pub const NION2:usize=7;pub const NION2_LEN:usize=1;
pub const VEXB:usize=6498;pub const VEXB_LEN:usize=204;
pub const BLATS:usize=6906;pub const BLATS_LEN:usize=101;
pub const BMS:usize=3949;pub const BMS_LEN:usize=101;
pub const D22S:usize=4050;pub const D22S_LEN:usize=101;
pub const D2S:usize=12116;pub const D2S_LEN:usize=101;
pub const DELS:usize=10439;pub const DELS_LEN:usize=101;
pub const DS:usize=12015;pub const DS_LEN:usize=101;
pub const GS:usize=3844;pub const GS_LEN:usize=101;
pub const PS:usize=6805;pub const PS_LEN:usize=101;
pub const DENI:usize=2304;pub const DENI_LEN:usize=707;
pub const DENN:usize=1433;pub const DENN_LEN:usize=707;
pub const DT:usize=11177;pub const DT_LEN:usize=1;
pub const NE:usize=3025;pub const NE_LEN:usize=101;
pub const SUMVSI:usize=3137;pub const SUMVSI_LEN:usize=707;
pub const TE:usize=4152;pub const TE_LEN:usize=101;
pub const TI:usize=724;pub const TI_LEN:usize=707;
pub const TN:usize=2176;pub const TN_LEN:usize=101;
pub const VSI:usize=5783;pub const VSI_LEN:usize=707;
pub const VSID:usize=4256;pub const VSID_LEN:usize=707;
pub const NZ:usize=101;
#[derive(Clone)] pub struct Core {pub m:Vec<f64>}
impl Default for Core {fn default()->Self{Self::new()}}
impl Core {
pub fn new()->Self{let mut m=vec![0.;12954+10000];Self{m}}
pub fn update(&mut self,arg_tvn:usize,arg_nuin:usize,arg_sumnuj:usize,arg_nuij:usize,arg_nfl:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(1.0_f64).trunc();let slot=0;self.m[slot] = value;}
self.m[1]=7.0_f64;self.m[2]=1.0_f64;
pc=2;continue;},2 => {if !((self.m[2]>0.0 && self.m[0]<=self.m[1]) || (self.m[2]<0.0 && self.m[0]>=self.m[1])) {pc=17;continue;}
pc=3;continue;},3 => {{let value=(self.m[4]).trunc();let slot=3;self.m[slot] = value;}
self.m[5]=self.m[7];self.m[6]=1.0_f64;
pc=5;continue;},5 => {if !((self.m[6]>0.0 && self.m[3]<=self.m[5]) || (self.m[6]<0.0 && self.m[3]>=self.m[5])) {pc=15;continue;}
pc=6;continue;},6 => {{let value=(1.0_f64).trunc();let slot=8;self.m[slot] = value;}
self.m[9]=101.0_f64;self.m[10]=1.0_f64;
pc=8;continue;},8 => {if !((self.m[10]>0.0 && self.m[8]<=self.m[9]) || (self.m[10]<0.0 && self.m[8]>=self.m[9])) {pc=13;continue;}
pc=9;continue;},9 => {{let value=0.0_f64;let slot=arg_nuin+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[8]+=self.m[10];
pc=8;continue;},13 => {self.m[3]+=self.m[6];
pc=5;continue;},15 => {self.m[0]+=self.m[2];
pc=2;continue;},17 => {{let value=(1.0_f64).trunc();let slot=3;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=0;self.m[slot] = value;}
self.m[718]=7.0_f64;self.m[719]=1.0_f64;
pc=20;continue;},20 => {if !((self.m[719]>0.0 && self.m[0]<=self.m[718]) || (self.m[719]<0.0 && self.m[0]>=self.m[718])) {pc=39;continue;}
pc=21;continue;},21 => {{let value=(1.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[721]=101.0_f64;self.m[722]=1.0_f64;
pc=23;continue;},23 => {if !((self.m[722]>0.0 && self.m[720]<=self.m[721]) || (self.m[722]<0.0 && self.m[720]>=self.m[721])) {pc=37;continue;}
pc=24;continue;},24 => {if !(((self.m[0]) == (2.0_f64))) {pc=30;continue;}
pc=25;continue;},25 => {{let value=self.m[724+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)];let slot=723;self.m[slot] = value;}
{let value=(((1.0_f64) - (((0.047_f64) * ((self.m[723]).log10()))))).powi((2.0_f64) as i32);let slot=1431;self.m[slot] = value;}
{let value=(((self.m[723]).sqrt()) * (self.m[1431]));let slot=1432;self.m[slot] = value;}
{let value=((((6.61e-11_f64) * (self.m[1433+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (self.m[1432]));let slot=arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
pc=34;continue;},30 => {{let value=((((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2140;self.m[slot] = value;}
{let value=((self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2155;self.m[slot] = value;}
{let value=((((((2.69e-09_f64) / ((self.m[2140]).sqrt()))) * (self.m[2155]))) * ((self.m[2157+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]).sqrt()));let slot=2156;self.m[slot] = value;}
{let value=((self.m[2156]) * (self.m[1433+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
pc=34;continue;},34 => {{let value=((self.m[11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]));let slot=11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[720]+=self.m[722];
pc=23;continue;},37 => {self.m[0]+=self.m[719];
pc=20;continue;},39 => {{let value=(5.0_f64).trunc();let slot=3;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=0;self.m[slot] = value;}
self.m[2164]=7.0_f64;self.m[2165]=1.0_f64;
pc=42;continue;},42 => {if !((self.m[2165]>0.0 && self.m[0]<=self.m[2164]) || (self.m[2165]<0.0 && self.m[0]>=self.m[2164])) {pc=55;continue;}
pc=43;continue;},43 => {{let value=(1.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[2166]=101.0_f64;self.m[2167]=1.0_f64;
pc=45;continue;},45 => {if !((self.m[2167]>0.0 && self.m[720]<=self.m[2166]) || (self.m[2167]<0.0 && self.m[720]>=self.m[2166])) {pc=53;continue;}
pc=46;continue;},46 => {{let value=((((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2140;self.m[slot] = value;}
{let value=((self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2155;self.m[slot] = value;}
{let value=((((((2.69e-09_f64) / ((self.m[2140]).sqrt()))) * (self.m[2155]))) * ((self.m[2157+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]).sqrt()));let slot=2156;self.m[slot] = value;}
{let value=((self.m[2156]) * (self.m[1433+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
{let value=((self.m[11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]));let slot=11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[720]+=self.m[2167];
pc=45;continue;},53 => {self.m[0]+=self.m[2165];
pc=42;continue;},55 => {{let value=(7.0_f64).trunc();let slot=3;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=0;self.m[slot] = value;}
self.m[2168]=7.0_f64;self.m[2169]=1.0_f64;
pc=58;continue;},58 => {if !((self.m[2169]>0.0 && self.m[0]<=self.m[2168]) || (self.m[2169]<0.0 && self.m[0]>=self.m[2168])) {pc=71;continue;}
pc=59;continue;},59 => {{let value=(1.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[2170]=101.0_f64;self.m[2171]=1.0_f64;
pc=61;continue;},61 => {if !((self.m[2171]>0.0 && self.m[720]<=self.m[2170]) || (self.m[2171]<0.0 && self.m[720]>=self.m[2170])) {pc=69;continue;}
pc=62;continue;},62 => {{let value=((((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2140;self.m[slot] = value;}
{let value=((self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2155;self.m[slot] = value;}
{let value=((((((2.69e-09_f64) / ((self.m[2140]).sqrt()))) * (self.m[2155]))) * ((self.m[2157+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]).sqrt()));let slot=2156;self.m[slot] = value;}
{let value=((self.m[2156]) * (self.m[1433+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
{let value=((self.m[11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]));let slot=11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[720]+=self.m[2171];
pc=61;continue;},69 => {self.m[0]+=self.m[2169];
pc=58;continue;},71 => {{let value=(2.0_f64).trunc();let slot=3;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=0;self.m[slot] = value;}
self.m[2172]=7.0_f64;self.m[2173]=1.0_f64;
pc=74;continue;},74 => {if !((self.m[2173]>0.0 && self.m[0]<=self.m[2172]) || (self.m[2173]<0.0 && self.m[0]>=self.m[2172])) {pc=93;continue;}
pc=75;continue;},75 => {{let value=(1.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[2174]=101.0_f64;self.m[2175]=1.0_f64;
pc=77;continue;},77 => {if !((self.m[2175]>0.0 && self.m[720]<=self.m[2174]) || (self.m[2175]<0.0 && self.m[720]>=self.m[2174])) {pc=91;continue;}
pc=78;continue;},78 => {if !(((self.m[0]) == (2.0_f64))) {pc=84;continue;}
pc=79;continue;},79 => {{let value=((0.5_f64) * (((self.m[724+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (self.m[2176+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))));let slot=723;self.m[slot] = value;}
{let value=(((1.04_f64) - (((0.067_f64) * ((self.m[723]).log10()))))).powi((2.0_f64) as i32);let slot=1431;self.m[slot] = value;}
{let value=(((self.m[723]).sqrt()) * (self.m[1431]));let slot=1432;self.m[slot] = value;}
{let value=((((4.45e-11_f64) * (self.m[1433+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (self.m[1432]));let slot=arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
pc=88;continue;},84 => {{let value=((((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2140;self.m[slot] = value;}
{let value=((self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2155;self.m[slot] = value;}
{let value=((((((2.69e-09_f64) / ((self.m[2140]).sqrt()))) * (self.m[2155]))) * ((self.m[2157+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]).sqrt()));let slot=2156;self.m[slot] = value;}
{let value=((self.m[2156]) * (self.m[1433+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
pc=88;continue;},88 => {{let value=((self.m[11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]));let slot=11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[720]+=self.m[2175];
pc=77;continue;},91 => {self.m[0]+=self.m[2173];
pc=74;continue;},93 => {{let value=(6.0_f64).trunc();let slot=3;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=0;self.m[slot] = value;}
self.m[2277]=7.0_f64;self.m[2278]=1.0_f64;
pc=96;continue;},96 => {if !((self.m[2278]>0.0 && self.m[0]<=self.m[2277]) || (self.m[2278]<0.0 && self.m[0]>=self.m[2277])) {pc=115;continue;}
pc=97;continue;},97 => {{let value=(1.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[2279]=101.0_f64;self.m[2280]=1.0_f64;
pc=99;continue;},99 => {if !((self.m[2280]>0.0 && self.m[720]<=self.m[2279]) || (self.m[2280]<0.0 && self.m[720]>=self.m[2279])) {pc=113;continue;}
pc=100;continue;},100 => {if !(((self.m[0]) == (6.0_f64))) {pc=106;continue;}
pc=101;continue;},101 => {{let value=((0.5_f64) * (((self.m[724+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (self.m[2176+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))));let slot=723;self.m[slot] = value;}
{let value=(((1.04_f64) - (((0.069_f64) * ((self.m[723]).log10()))))).powi((2.0_f64) as i32);let slot=1431;self.m[slot] = value;}
{let value=(((self.m[723]).sqrt()) * (self.m[1431]));let slot=1432;self.m[slot] = value;}
{let value=((((5.14e-11_f64) * (self.m[1433+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (self.m[1432]));let slot=arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
pc=110;continue;},106 => {{let value=((((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2140;self.m[slot] = value;}
{let value=((self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2155;self.m[slot] = value;}
{let value=((((((2.69e-09_f64) / ((self.m[2140]).sqrt()))) * (self.m[2155]))) * ((self.m[2157+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]).sqrt()));let slot=2156;self.m[slot] = value;}
{let value=((self.m[2156]) * (self.m[1433+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
pc=110;continue;},110 => {{let value=((self.m[11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]));let slot=11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[720]+=self.m[2280];
pc=99;continue;},113 => {self.m[0]+=self.m[2278];
pc=96;continue;},115 => {{let value=(3.0_f64).trunc();let slot=3;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=0;self.m[slot] = value;}
self.m[2281]=7.0_f64;self.m[2282]=1.0_f64;
pc=118;continue;},118 => {if !((self.m[2282]>0.0 && self.m[0]<=self.m[2281]) || (self.m[2282]<0.0 && self.m[0]>=self.m[2281])) {pc=131;continue;}
pc=119;continue;},119 => {{let value=(1.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[2283]=101.0_f64;self.m[2284]=1.0_f64;
pc=121;continue;},121 => {if !((self.m[2284]>0.0 && self.m[720]<=self.m[2283]) || (self.m[2284]<0.0 && self.m[720]>=self.m[2283])) {pc=129;continue;}
pc=122;continue;},122 => {{let value=((((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2140;self.m[slot] = value;}
{let value=((self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2155;self.m[slot] = value;}
{let value=((((((2.69e-09_f64) / ((self.m[2140]).sqrt()))) * (self.m[2155]))) * ((self.m[2157+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]).sqrt()));let slot=2156;self.m[slot] = value;}
{let value=((self.m[2156]) * (self.m[1433+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
{let value=((self.m[11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]));let slot=11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[720]+=self.m[2284];
pc=121;continue;},129 => {self.m[0]+=self.m[2282];
pc=118;continue;},131 => {{let value=(4.0_f64).trunc();let slot=3;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=0;self.m[slot] = value;}
self.m[2285]=7.0_f64;self.m[2286]=1.0_f64;
pc=134;continue;},134 => {if !((self.m[2286]>0.0 && self.m[0]<=self.m[2285]) || (self.m[2286]<0.0 && self.m[0]>=self.m[2285])) {pc=153;continue;}
pc=135;continue;},135 => {{let value=(1.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[2287]=101.0_f64;self.m[2288]=1.0_f64;
pc=137;continue;},137 => {if !((self.m[2288]>0.0 && self.m[720]<=self.m[2287]) || (self.m[2288]<0.0 && self.m[720]>=self.m[2287])) {pc=151;continue;}
pc=138;continue;},138 => {if !(((self.m[0]) == (4.0_f64))) {pc=144;continue;}
pc=139;continue;},139 => {{let value=((0.5_f64) * (((self.m[724+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (self.m[2176+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))));let slot=723;self.m[slot] = value;}
{let value=(((1.0_f64) - (((0.073_f64) * ((self.m[723]).log10()))))).powi((2.0_f64) as i32);let slot=1431;self.m[slot] = value;}
{let value=(((self.m[723]).sqrt()) * (self.m[1431]));let slot=1432;self.m[slot] = value;}
{let value=((((2.59e-11_f64) * (self.m[1433+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (self.m[1432]));let slot=arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
pc=148;continue;},144 => {{let value=((((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2140;self.m[slot] = value;}
{let value=((self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=2155;self.m[slot] = value;}
{let value=((((((2.69e-09_f64) / ((self.m[2140]).sqrt()))) * (self.m[2155]))) * ((self.m[2157+((((self.m[0]) - (1.0_f64))*(1.0_f64)) as usize)]).sqrt()));let slot=2156;self.m[slot] = value;}
{let value=((self.m[2156]) * (self.m[1433+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
pc=148;continue;},148 => {{let value=((self.m[11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[arg_nuin+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[0]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]));let slot=11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[720]+=self.m[2288];
pc=137;continue;},151 => {self.m[0]+=self.m[2286];
pc=134;continue;},153 => {{let value=(self.m[4]).trunc();let slot=2289;self.m[slot] = value;}
self.m[2290]=self.m[7];self.m[2291]=1.0_f64;
pc=155;continue;},155 => {if !((self.m[2291]>0.0 && self.m[2289]<=self.m[2290]) || (self.m[2291]<0.0 && self.m[2289]>=self.m[2290])) {pc=169;continue;}
pc=156;continue;},156 => {{let value=(self.m[4]).trunc();let slot=3;self.m[slot] = value;}
self.m[2292]=self.m[7];self.m[2293]=1.0_f64;
pc=158;continue;},158 => {if !((self.m[2293]>0.0 && self.m[3]<=self.m[2292]) || (self.m[2293]<0.0 && self.m[3]>=self.m[2292])) {pc=167;continue;}
pc=159;continue;},159 => {{let value=(1.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[2294]=101.0_f64;self.m[2295]=1.0_f64;
pc=161;continue;},161 => {if !((self.m[2295]>0.0 && self.m[720]<=self.m[2294]) || (self.m[2295]<0.0 && self.m[720]>=self.m[2294])) {pc=165;continue;}
pc=162;continue;},162 => {{let value=0.0_f64;let slot=arg_nuij+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[2289]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
self.m[720]+=self.m[2295];
pc=161;continue;},165 => {self.m[3]+=self.m[2293];
pc=158;continue;},167 => {self.m[2289]+=self.m[2291];
pc=155;continue;},169 => {{let value=(self.m[4]).trunc();let slot=2289;self.m[slot] = value;}
self.m[2296]=self.m[7];self.m[2297]=1.0_f64;
pc=171;continue;},171 => {if !((self.m[2297]>0.0 && self.m[2289]<=self.m[2296]) || (self.m[2297]<0.0 && self.m[2289]>=self.m[2296])) {pc=194;continue;}
pc=172;continue;},172 => {{let value=(self.m[4]).trunc();let slot=3;self.m[slot] = value;}
self.m[2298]=self.m[7];self.m[2299]=1.0_f64;
pc=174;continue;},174 => {if !((self.m[2299]>0.0 && self.m[3]<=self.m[2298]) || (self.m[2299]<0.0 && self.m[3]>=self.m[2298])) {pc=192;continue;}
pc=175;continue;},175 => {if !(((self.m[3]) != (self.m[2289]))) {pc=190;continue;}
pc=176;continue;},176 => {{let value=(1.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[2300]=101.0_f64;self.m[2301]=1.0_f64;
pc=178;continue;},178 => {if !((self.m[2301]>0.0 && self.m[720]<=self.m[2300]) || (self.m[2301]<0.0 && self.m[720]>=self.m[2300])) {pc=190;continue;}
pc=179;continue;},179 => {{let value=((((((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2141+((((self.m[2289]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (11604.0_f64))) / (((((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[724+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[2289]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) + (((self.m[2141+((((self.m[2289]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[724+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))))));let slot=2302;self.m[slot] = value;}
{let value=((((((self.m[2304+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) * (11604.0_f64))) / (self.m[724+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) + (((((self.m[2304+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[2289]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) * (11604.0_f64))) / (self.m[724+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[2289]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))));let slot=2303;self.m[slot] = value;}
if !(((self.m[2303]) < (0.0_f64))) {pc=183;continue;}
pc=182;continue;},182 => {panic!("HWM reference STOP");
pc=183;continue;},183 => {{let value=((self.m[2302]) * ((self.m[2303]).sqrt()));let slot=3011;self.m[slot] = value;}
{let value=((23.0_f64) - ((self.m[3011]).ln()));let slot=3012;self.m[slot] = value;}
{let value=((((self.m[2141+((((self.m[2289]) - (1.0_f64))*(1.0_f64)) as usize)]) / (self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (((self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2141+((((self.m[2289]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=3013;self.m[slot] = value;}
{let value=((((0.092_f64) * (self.m[3012]))) * ((self.m[3013]).sqrt()));let slot=3014;self.m[slot] = value;}
{let value=((((self.m[3014]) * (self.m[2304+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[2289]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) / (((self.m[724+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]).powi((3.0_f64) as i32)).sqrt()));let slot=arg_nuij+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[2289]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize);self.m[slot] = value;}
self.m[720]+=self.m[2301];
pc=178;continue;},190 => {self.m[3]+=self.m[2299];
pc=174;continue;},192 => {self.m[2289]+=self.m[2297];
pc=171;continue;},194 => {{let value=(self.m[4]).trunc();let slot=3;self.m[slot] = value;}
self.m[3015]=self.m[7];self.m[3016]=1.0_f64;
pc=196;continue;},196 => {if !((self.m[3016]>0.0 && self.m[3]<=self.m[3015]) || (self.m[3016]<0.0 && self.m[3]>=self.m[3015])) {pc=212;continue;}
pc=197;continue;},197 => {{let value=(1.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[3017]=101.0_f64;self.m[3018]=1.0_f64;
pc=199;continue;},199 => {if !((self.m[3018]>0.0 && self.m[720]<=self.m[3017]) || (self.m[3018]<0.0 && self.m[720]>=self.m[3017])) {pc=210;continue;}
pc=200;continue;},200 => {{let value=0.0_f64;let slot=arg_sumnuj+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
{let value=(self.m[4]).trunc();let slot=2289;self.m[slot] = value;}
self.m[3019]=self.m[7];self.m[3020]=1.0_f64;
pc=203;continue;},203 => {if !((self.m[3020]>0.0 && self.m[2289]<=self.m[3019]) || (self.m[3020]<0.0 && self.m[2289]>=self.m[3019])) {pc=207;continue;}
pc=204;continue;},204 => {{let value=((self.m[arg_sumnuj+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[arg_nuij+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[2289]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]));let slot=arg_sumnuj+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[2289]+=self.m[3020];
pc=203;continue;},207 => {{let value=((self.m[arg_sumnuj+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=arg_sumnuj+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[720]+=self.m[3018];
pc=199;continue;},210 => {self.m[3]+=self.m[3016];
pc=196;continue;},212 => {{let value=(self.m[4]).trunc();let slot=3;self.m[slot] = value;}
self.m[3021]=self.m[7];self.m[3022]=1.0_f64;
pc=214;continue;},214 => {if !((self.m[3022]>0.0 && self.m[3]<=self.m[3021]) || (self.m[3022]<0.0 && self.m[3]>=self.m[3021])) {pc=223;continue;}
pc=215;continue;},215 => {{let value=(1.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[3023]=101.0_f64;self.m[3024]=1.0_f64;
pc=217;continue;},217 => {if !((self.m[3024]>0.0 && self.m[720]<=self.m[3023]) || (self.m[3024]<0.0 && self.m[720]>=self.m[3023])) {pc=221;continue;}
pc=218;continue;},218 => {{let value=1.0_f64;let slot=3025+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[720]+=self.m[3024];
pc=217;continue;},221 => {self.m[3]+=self.m[3022];
pc=214;continue;},223 => {{let value=(self.m[4]).trunc();let slot=3;self.m[slot] = value;}
self.m[3126]=self.m[7];self.m[3127]=1.0_f64;
pc=225;continue;},225 => {if !((self.m[3127]>0.0 && self.m[3]<=self.m[3126]) || (self.m[3127]<0.0 && self.m[3]>=self.m[3126])) {pc=234;continue;}
pc=226;continue;},226 => {{let value=(1.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[3128]=101.0_f64;self.m[3129]=1.0_f64;
pc=228;continue;},228 => {if !((self.m[3129]>0.0 && self.m[720]<=self.m[3128]) || (self.m[3129]<0.0 && self.m[720]>=self.m[3128])) {pc=232;continue;}
pc=229;continue;},229 => {{let value=((self.m[3025+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[2304+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=3025+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[720]+=self.m[3129];
pc=228;continue;},232 => {self.m[3]+=self.m[3127];
pc=225;continue;},234 => {{let value=(self.m[4]).trunc();let slot=3;self.m[slot] = value;}
self.m[3130]=self.m[7];self.m[3131]=1.0_f64;
pc=236;continue;},236 => {if !((self.m[3131]>0.0 && self.m[3]<=self.m[3130]) || (self.m[3131]<0.0 && self.m[3]>=self.m[3130])) {pc=258;continue;}
pc=237;continue;},237 => {{let value=(2.0_f64).trunc();let slot=720;self.m[slot] = value;}
self.m[3132]=((101.0_f64) - (1.0_f64));self.m[3133]=1.0_f64;
pc=239;continue;},239 => {if !((self.m[3133]>0.0 && self.m[720]<=self.m[3132]) || (self.m[3133]<0.0 && self.m[720]>=self.m[3132])) {pc=256;continue;}
pc=240;continue;},240 => {{let value=((1.67252e-24_f64) * (self.m[2141+((((self.m[3]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=3134;self.m[slot] = value;}
{let value=((1.38044e-16_f64) / (self.m[3134]));let slot=3135;self.m[slot] = value;}
{let value=((((((self.m[11+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[3]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[arg_tvn+((((self.m[720]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[3137+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) + (self.m[3844+((((self.m[720]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=3136;self.m[slot] = value;}
{let value=((0.5_f64) * (((((self.m[2304+((((((self.m[720]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) * (self.m[724+((((((self.m[720]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) + (((self.m[2304+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) * (self.m[724+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))))));let slot=3945;self.m[slot] = value;}
{let value=((0.5_f64) * (((((self.m[2304+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) * (self.m[724+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) + (((self.m[2304+((((((self.m[720]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) * (self.m[724+((((((self.m[720]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))))));let slot=3946;self.m[slot] = value;}
{let value=((((((self.m[2304+((((((self.m[720]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (((4.0_f64) * (self.m[2304+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))))) + (self.m[2304+((((((self.m[720]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) / (6.0_f64));let slot=3947;self.m[slot] = value;}
{let value=((((((((-(self.m[3949+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)])) * (self.m[3135]))) / (self.m[3947]))) * (((self.m[3945]) - (self.m[3946]))))) / (self.m[4050+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=3948;self.m[slot] = value;}
{let value=((0.5_f64) * (((((self.m[3025+((((((self.m[720]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[4152+((((((self.m[720]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) + (((self.m[3025+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[4152+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))));let slot=4151;self.m[slot] = value;}
{let value=((0.5_f64) * (((((self.m[3025+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[4152+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) + (((self.m[3025+((((((self.m[720]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[4152+((((((self.m[720]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))));let slot=4253;self.m[slot] = value;}
{let value=((((((self.m[3025+((((((self.m[720]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (((4.0_f64) * (self.m[3025+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))) + (self.m[3025+((((((self.m[720]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / (6.0_f64));let slot=4254;self.m[slot] = value;}
{let value=((((((((-(self.m[3949+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)])) * (self.m[3135]))) / (self.m[4254]))) * (((self.m[4151]) - (self.m[4253]))))) / (self.m[4050+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=4255;self.m[slot] = value;}
{let value=((((self.m[3136]) + (self.m[3948]))) + (self.m[4255]));let slot=4256+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize);self.m[slot] = value;}
if !(((self.m[2304+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) <= (((0.0001_f64) * (self.m[3025+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))) {pc=254;continue;}
pc=253;continue;},253 => {{let value=((self.m[4256+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) * ((((((-(0.0001_f64)) * (self.m[3025+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / (self.m[2304+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))).exp()));let slot=4256+((((self.m[720]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize);self.m[slot] = value;}
pc=254;continue;},254 => {self.m[720]+=self.m[3133];
pc=239;continue;},256 => {self.m[3]+=self.m[3131];
pc=236;continue;},258 => {{let value=(self.m[4]).trunc();let slot=3;self.m[slot] = value;}
self.m[4963]=self.m[7];self.m[4964]=1.0_f64;
pc=260;continue;},260 => {if !((self.m[4964]>0.0 && self.m[3]<=self.m[4963]) || (self.m[4964]<0.0 && self.m[3]>=self.m[4963])) {pc=265;continue;}
pc=261;continue;},261 => {{let value=self.m[4256+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)];let slot=4256+((((1.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize);self.m[slot] = value;}
{let value=self.m[4256+((((((101.0_f64) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)];let slot=4256+((((101.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[3]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize);self.m[slot] = value;}
self.m[3]+=self.m[4964];
pc=260;continue;},265 => {return;},266 => {return;}, _=>unreachable!()}}}

pub fn htemp(&mut self,arg_tti:usize,arg_tiold:usize,arg_tvn:usize,arg_nuin:usize,arg_nfl:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=((((1.67252e-24_f64) / (1.38044e-16_f64))) / (3.0_f64));let slot=4965;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=4966;self.m[slot] = value;}
self.m[4967]=101.0_f64;self.m[4968]=1.0_f64;
pc=3;continue;},3 => {if !((self.m[4968]>0.0 && self.m[4966]<=self.m[4967]) || (self.m[4968]<0.0 && self.m[4966]>=self.m[4967])) {pc=14;continue;}
pc=4;continue;},4 => {{let value=0.0_f64;let slot=4969+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=5070+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=5171+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=5272+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=5373+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=5474+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=5575+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=5676+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[4966]+=self.m[4968];
pc=3;continue;},14 => {{let value=(1.0_f64).trunc();let slot=4966;self.m[slot] = value;}
self.m[5777]=101.0_f64;self.m[5778]=1.0_f64;
pc=16;continue;},16 => {if !((self.m[5778]>0.0 && self.m[4966]<=self.m[5777]) || (self.m[5778]<0.0 && self.m[4966]>=self.m[5777])) {pc=43;continue;}
pc=17;continue;},17 => {{let value=((((((((46000.0_f64) * (((self.m[724+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]).powi((5.0_f64) as i32)).sqrt()))) / (self.m[3025+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (self.m[2304+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) / ((self.m[2141+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]).sqrt()));let slot=5676+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((0.6667_f64) * (self.m[5676+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (11604.0_f64));let slot=5676+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=5779;self.m[slot] = value;}
self.m[5780]=7.0_f64;self.m[5781]=1.0_f64;
pc=21;continue;},21 => {if !((self.m[5781]>0.0 && self.m[5779]<=self.m[5780]) || (self.m[5781]<0.0 && self.m[5779]>=self.m[5780])) {pc=27;continue;}
pc=22;continue;},22 => {{let value=((((self.m[2141+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2148+((((self.m[5779]) - (1.0_f64))*(1.0_f64)) as usize)]))) / ((((self.m[2141+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[5779]) - (1.0_f64))*(1.0_f64)) as usize)]))).powi((2.0_f64) as i32)));let slot=5782;self.m[slot] = value;}
{let value=((self.m[5070+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize)]) + (((((2.0_f64) * (self.m[arg_nuin+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[5779]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]))) * (self.m[5782]))));let slot=5070+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[5171+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize)]) + (((((((((((self.m[4965]) * (self.m[2148+((((self.m[5779]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (((((self.m[5783+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) - (self.m[arg_tvn+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize)]))).abs()).powi((2.0_f64) as i32)))) * (2.0_f64))) * (self.m[arg_nuin+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[5779]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]))) * (self.m[5782]))));let slot=5171+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[5779]+=self.m[5781];
pc=21;continue;},27 => {{let value=((self.m[5070+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2176+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=4969+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((((((((7.7e-06_f64) * (self.m[3025+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / (self.m[2141+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[4152+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / ((self.m[4152+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).sqrt()))) * (0.66667_f64))) * (11604.0_f64));let slot=5272+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[5272+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[4152+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=5373+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(self.m[4]).trunc();let slot=6490;self.m[slot] = value;}
self.m[6491]=self.m[7];self.m[6492]=1.0_f64;
pc=32;continue;},32 => {if !((self.m[6492]>0.0 && self.m[6490]<=self.m[6491]) || (self.m[6492]<0.0 && self.m[6490]>=self.m[6491])) {pc=41;continue;}
pc=33;continue;},33 => {if !(((self.m[6490]) != (1.0_f64))) {pc=39;continue;}
pc=34;continue;},34 => {{let value=((((self.m[724+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) / (self.m[2141+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) + (((self.m[724+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[6490]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) / (self.m[2141+((((self.m[6490]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=6493;self.m[slot] = value;}
{let value=((((((((((((((0.00033_f64) * (self.m[2304+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[6490]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) / (self.m[2141+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[2141+((((self.m[6490]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[6493]))) / ((self.m[6493]).sqrt()))) * (0.66667_f64))) * (11604.0_f64));let slot=6494;self.m[slot] = value;}
{let value=((self.m[6494]) * (self.m[724+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[6490]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=6495;self.m[slot] = value;}
{let value=((self.m[5474+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[6494]));let slot=5474+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[5575+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[6495]));let slot=5575+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=39;continue;},39 => {self.m[6490]+=self.m[6492];
pc=32;continue;},41 => {self.m[4966]+=self.m[5778];
pc=16;continue;},43 => {{let value=((((((101.0_f64) + (1.0_f64))) / (2.0_f64))).trunc()).trunc();let slot=6496;self.m[slot] = value;}
{let value=self.m[6498+((((self.m[6496]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(102.0_f64))) as usize)];let slot=6497;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=4966;self.m[slot] = value;}
self.m[6702]=101.0_f64;self.m[6703]=1.0_f64;
pc=47;continue;},47 => {if !((self.m[6703]>0.0 && self.m[4966]<=self.m[6702]) || (self.m[6703]<0.0 && self.m[4966]>=self.m[6702])) {pc=52;continue;}
pc=48;continue;},48 => {{let value=((((((((((6.0_f64) * (self.m[6497]))) / (((((self.m[6805+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (6370.0_f64))) * (100000.0_f64))))) * (((((self.m[6906+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (0.01745329_f64))).cos()).powi((2.0_f64) as i32)))) * (((1.0_f64) + (((((self.m[6906+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (0.01745329_f64))).sin()).powi((2.0_f64) as i32)))))) / ((((1.0_f64) + (((3.0_f64) * (((((self.m[6906+((((self.m[4966]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (0.01745329_f64))).sin()).powi((2.0_f64) as i32)))))).powi((2.0_f64) as i32)));let slot=6704+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[5070+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize)]) - (((0.6667_f64) * (self.m[6704+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=5070+((((self.m[4966]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[4966]+=self.m[6703];
pc=47;continue;},52 => {{let p0=arg_tti;let p1=arg_tiold;let p2=5676;let p3=4969;let p4=5070;let p5=5171;let p6=5272;let p7=5373;let p8=5474;let p9=5575;self.m[7007] = 1.0_f64;let p10=7007;let p11=arg_nfl;self.tisolv(p0,p1,p2,p3,p4,p5,p6,p7,p8,p9,p10,p11)};
return;},54 => {return;}, _=>unreachable!()}}}

pub fn hetemp(&mut self,arg_tti:usize,arg_tiold:usize,arg_tvn:usize,arg_nuin:usize,arg_nfl:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=((((1.67252e-24_f64) / (1.38044e-16_f64))) / (3.0_f64));let slot=7008;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=7009;self.m[slot] = value;}
self.m[7010]=101.0_f64;self.m[7011]=1.0_f64;
pc=3;continue;},3 => {if !((self.m[7011]>0.0 && self.m[7009]<=self.m[7010]) || (self.m[7011]<0.0 && self.m[7009]>=self.m[7010])) {pc=14;continue;}
pc=4;continue;},4 => {{let value=0.0_f64;let slot=7012+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=7113+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=7214+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=7315+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=7416+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=7517+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=7618+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=7719+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[7009]+=self.m[7011];
pc=3;continue;},14 => {{let value=(1.0_f64).trunc();let slot=7009;self.m[slot] = value;}
self.m[7820]=101.0_f64;self.m[7821]=1.0_f64;
pc=16;continue;},16 => {if !((self.m[7821]>0.0 && self.m[7009]<=self.m[7820]) || (self.m[7821]<0.0 && self.m[7009]>=self.m[7820])) {pc=43;continue;}
pc=17;continue;},17 => {{let value=((((((((46000.0_f64) * (((self.m[724+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((5.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]).powi((5.0_f64) as i32)).sqrt()))) / (self.m[3025+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (self.m[2304+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((5.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) / ((self.m[2141+((((5.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]).sqrt()));let slot=7719+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((0.6667_f64) * (self.m[7719+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (11604.0_f64));let slot=7719+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=7822;self.m[slot] = value;}
self.m[7823]=7.0_f64;self.m[7824]=1.0_f64;
pc=21;continue;},21 => {if !((self.m[7824]>0.0 && self.m[7822]<=self.m[7823]) || (self.m[7824]<0.0 && self.m[7822]>=self.m[7823])) {pc=27;continue;}
pc=22;continue;},22 => {{let value=((((self.m[2141+((((5.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2148+((((self.m[7822]) - (1.0_f64))*(1.0_f64)) as usize)]))) / ((((self.m[2141+((((5.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[7822]) - (1.0_f64))*(1.0_f64)) as usize)]))).powi((2.0_f64) as i32)));let slot=7825;self.m[slot] = value;}
{let value=((self.m[7113+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize)]) + (((((2.0_f64) * (self.m[arg_nuin+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((5.0_f64) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[7822]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]))) * (self.m[7825]))));let slot=7113+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[7214+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize)]) + (((((((((((self.m[7008]) * (self.m[2148+((((self.m[7822]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (((((self.m[5783+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((5.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) - (self.m[arg_tvn+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize)]))).abs()).powi((2.0_f64) as i32)))) * (2.0_f64))) * (self.m[arg_nuin+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((5.0_f64) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[7822]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]))) * (self.m[7825]))));let slot=7214+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[7822]+=self.m[7824];
pc=21;continue;},27 => {{let value=((self.m[7113+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2176+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=7012+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((((((((7.7e-06_f64) * (self.m[3025+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / (self.m[2141+((((5.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[4152+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / ((self.m[4152+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).sqrt()))) * (0.66667_f64))) * (11604.0_f64));let slot=7315+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[7315+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[4152+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=7416+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(self.m[4]).trunc();let slot=7826;self.m[slot] = value;}
self.m[7827]=self.m[7];self.m[7828]=1.0_f64;
pc=32;continue;},32 => {if !((self.m[7828]>0.0 && self.m[7826]<=self.m[7827]) || (self.m[7828]<0.0 && self.m[7826]>=self.m[7827])) {pc=41;continue;}
pc=33;continue;},33 => {if !(((self.m[7826]) != (5.0_f64))) {pc=39;continue;}
pc=34;continue;},34 => {{let value=((((self.m[724+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((5.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) / (self.m[2141+((((5.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) + (((self.m[724+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[7826]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) / (self.m[2141+((((self.m[7826]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=7829;self.m[slot] = value;}
{let value=((((((((((((((0.00033_f64) * (self.m[2304+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[7826]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) / (self.m[2141+((((5.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[2141+((((self.m[7826]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[7829]))) / ((self.m[7829]).sqrt()))) * (0.66667_f64))) * (11604.0_f64));let slot=7830;self.m[slot] = value;}
{let value=((self.m[7830]) * (self.m[724+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[7826]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=7831;self.m[slot] = value;}
{let value=((self.m[7517+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[7830]));let slot=7517+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[7618+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[7831]));let slot=7618+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=39;continue;},39 => {self.m[7826]+=self.m[7828];
pc=32;continue;},41 => {self.m[7009]+=self.m[7821];
pc=16;continue;},43 => {{let value=((((((101.0_f64) + (1.0_f64))) / (2.0_f64))).trunc()).trunc();let slot=7832;self.m[slot] = value;}
{let value=self.m[6498+((((self.m[7832]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(102.0_f64))) as usize)];let slot=7833;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=7009;self.m[slot] = value;}
self.m[7834]=101.0_f64;self.m[7835]=1.0_f64;
pc=47;continue;},47 => {if !((self.m[7835]>0.0 && self.m[7009]<=self.m[7834]) || (self.m[7835]<0.0 && self.m[7009]>=self.m[7834])) {pc=52;continue;}
pc=48;continue;},48 => {{let value=((((((((((6.0_f64) * (self.m[7833]))) / (((((self.m[6805+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (6370.0_f64))) * (100000.0_f64))))) * (((((self.m[6906+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (0.01745329_f64))).cos()).powi((2.0_f64) as i32)))) * (((1.0_f64) + (((((self.m[6906+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (0.01745329_f64))).sin()).powi((2.0_f64) as i32)))))) / ((((1.0_f64) + (((3.0_f64) * (((((self.m[6906+((((self.m[7009]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (0.01745329_f64))).sin()).powi((2.0_f64) as i32)))))).powi((2.0_f64) as i32)));let slot=7836+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[7113+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize)]) - (((0.6667_f64) * (self.m[7836+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=7113+((((self.m[7009]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[7009]+=self.m[7835];
pc=47;continue;},52 => {{let p0=arg_tti;let p1=arg_tiold;let p2=7719;let p3=7012;let p4=7113;let p5=7214;let p6=7315;let p7=7416;let p8=7517;let p9=7618;self.m[7937] = 5.0_f64;let p10=7937;let p11=arg_nfl;self.tisolv(p0,p1,p2,p3,p4,p5,p6,p7,p8,p9,p10,p11)};
return;},54 => {return;}, _=>unreachable!()}}}

pub fn otemp(&mut self,arg_tti:usize,arg_tiold:usize,arg_tvn:usize,arg_nuin:usize,arg_nfl:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=((((1.67252e-24_f64) / (1.38044e-16_f64))) / (3.0_f64));let slot=7938;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=7939;self.m[slot] = value;}
self.m[7940]=101.0_f64;self.m[7941]=1.0_f64;
pc=3;continue;},3 => {if !((self.m[7941]>0.0 && self.m[7939]<=self.m[7940]) || (self.m[7941]<0.0 && self.m[7939]>=self.m[7940])) {pc=14;continue;}
pc=4;continue;},4 => {{let value=0.0_f64;let slot=7942+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=8043+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=8144+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=8245+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=8346+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=8447+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=8548+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=8649+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[7939]+=self.m[7941];
pc=3;continue;},14 => {{let value=(1.0_f64).trunc();let slot=7939;self.m[slot] = value;}
self.m[8750]=101.0_f64;self.m[8751]=1.0_f64;
pc=16;continue;},16 => {if !((self.m[8751]>0.0 && self.m[7939]<=self.m[8750]) || (self.m[8751]<0.0 && self.m[7939]>=self.m[8750])) {pc=43;continue;}
pc=17;continue;},17 => {{let value=((((((((46000.0_f64) * (((self.m[724+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]).powi((5.0_f64) as i32)).sqrt()))) / (self.m[3025+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (self.m[2304+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) / ((self.m[2141+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]).sqrt()));let slot=8649+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((0.6667_f64) * (self.m[8649+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (11604.0_f64));let slot=8649+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=8752;self.m[slot] = value;}
self.m[8753]=7.0_f64;self.m[8754]=1.0_f64;
pc=21;continue;},21 => {if !((self.m[8754]>0.0 && self.m[8752]<=self.m[8753]) || (self.m[8754]<0.0 && self.m[8752]>=self.m[8753])) {pc=27;continue;}
pc=22;continue;},22 => {{let value=((((self.m[2141+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2148+((((self.m[8752]) - (1.0_f64))*(1.0_f64)) as usize)]))) / ((((self.m[2141+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[2148+((((self.m[8752]) - (1.0_f64))*(1.0_f64)) as usize)]))).powi((2.0_f64) as i32)));let slot=8755;self.m[slot] = value;}
{let value=((self.m[8043+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize)]) + (((((2.0_f64) * (self.m[arg_nuin+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[8752]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]))) * (self.m[8755]))));let slot=8043+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[8144+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize)]) + (((((((((((self.m[7938]) * (self.m[2148+((((self.m[8752]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (((((self.m[5783+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) - (self.m[arg_tvn+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize)]))).abs()).powi((2.0_f64) as i32)))) * (2.0_f64))) * (self.m[arg_nuin+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[8752]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(7.0_f64))) as usize)]))) * (self.m[8755]))));let slot=8144+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[8752]+=self.m[8754];
pc=21;continue;},27 => {{let value=((self.m[8043+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2176+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=7942+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((((((((7.7e-06_f64) * (self.m[3025+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / (self.m[2141+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[4152+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / ((self.m[4152+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).sqrt()))) * (0.66667_f64))) * (11604.0_f64));let slot=8245+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[8245+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[4152+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=8346+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(self.m[4]).trunc();let slot=8756;self.m[slot] = value;}
self.m[8757]=self.m[7];self.m[8758]=1.0_f64;
pc=32;continue;},32 => {if !((self.m[8758]>0.0 && self.m[8756]<=self.m[8757]) || (self.m[8758]<0.0 && self.m[8756]>=self.m[8757])) {pc=41;continue;}
pc=33;continue;},33 => {if !(((self.m[8756]) != (2.0_f64))) {pc=39;continue;}
pc=34;continue;},34 => {{let value=((((self.m[724+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) / (self.m[2141+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) + (((self.m[724+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[8756]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) / (self.m[2141+((((self.m[8756]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=8759;self.m[slot] = value;}
{let value=((((((((((((((0.00033_f64) * (self.m[2304+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[8756]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) / (self.m[2141+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[2141+((((self.m[8756]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[8759]))) / ((self.m[8759]).sqrt()))) * (0.66667_f64))) * (11604.0_f64));let slot=8760;self.m[slot] = value;}
{let value=((self.m[8760]) * (self.m[724+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[8756]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=8761;self.m[slot] = value;}
{let value=((self.m[8447+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[8760]));let slot=8447+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[8548+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[8761]));let slot=8548+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=39;continue;},39 => {self.m[8756]+=self.m[8758];
pc=32;continue;},41 => {self.m[7939]+=self.m[8751];
pc=16;continue;},43 => {{let value=((((((101.0_f64) + (1.0_f64))) / (2.0_f64))).trunc()).trunc();let slot=8762;self.m[slot] = value;}
{let value=self.m[6498+((((self.m[8762]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(102.0_f64))) as usize)];let slot=8763;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=7939;self.m[slot] = value;}
self.m[8764]=101.0_f64;self.m[8765]=1.0_f64;
pc=47;continue;},47 => {if !((self.m[8765]>0.0 && self.m[7939]<=self.m[8764]) || (self.m[8765]<0.0 && self.m[7939]>=self.m[8764])) {pc=52;continue;}
pc=48;continue;},48 => {{let value=((((((((((6.0_f64) * (self.m[8763]))) / (((((self.m[6805+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (6370.0_f64))) * (100000.0_f64))))) * (((((self.m[6906+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (0.01745329_f64))).cos()).powi((2.0_f64) as i32)))) * (((1.0_f64) + (((((self.m[6906+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (0.01745329_f64))).sin()).powi((2.0_f64) as i32)))))) / ((((1.0_f64) + (((3.0_f64) * (((((self.m[6906+((((self.m[7939]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (0.01745329_f64))).sin()).powi((2.0_f64) as i32)))))).powi((2.0_f64) as i32)));let slot=8766+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[8043+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize)]) - (((0.6667_f64) * (self.m[8766+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=8043+((((self.m[7939]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[7939]+=self.m[8765];
pc=47;continue;},52 => {{let p0=arg_tti;let p1=arg_tiold;let p2=8649;let p3=7942;let p4=8043;let p5=8144;let p6=8245;let p7=8346;let p8=8447;let p9=8548;self.m[8867] = 2.0_f64;let p10=8867;let p11=arg_nfl;self.tisolv(p0,p1,p2,p3,p4,p5,p6,p7,p8,p9,p10,p11)};
return;},54 => {return;}, _=>unreachable!()}}}

pub fn etemp(&mut self,arg_tte:usize,arg_te_old:usize,arg_phprodr:usize,arg_nfl:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(1.0_f64).trunc();let slot=8868;self.m[slot] = value;}
self.m[8869]=101.0_f64;self.m[8870]=1.0_f64;
pc=2;continue;},2 => {if !((self.m[8870]>0.0 && self.m[8868]<=self.m[8869]) || (self.m[8870]<0.0 && self.m[8868]>=self.m[8869])) {pc=16;continue;}
pc=3;continue;},3 => {{let value=0.0_f64;let slot=8871+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=8972+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=9073+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=9174+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=9275+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=9376;self.m[slot] = value;}
self.m[9377]=7.0_f64;self.m[9378]=1.0_f64;
pc=10;continue;},10 => {if !((self.m[9378]>0.0 && self.m[9376]<=self.m[9377]) || (self.m[9378]<0.0 && self.m[9376]>=self.m[9377])) {pc=14;continue;}
pc=11;continue;},11 => {{let value=0.0_f64;let slot=9379+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[9376]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
self.m[9376]+=self.m[9378];
pc=10;continue;},14 => {self.m[8868]+=self.m[8870];
pc=2;continue;},16 => {{let value=(1.0_f64).trunc();let slot=8868;self.m[slot] = value;}
self.m[10086]=101.0_f64;self.m[10087]=1.0_f64;
pc=18;continue;},18 => {if !((self.m[10087]>0.0 && self.m[8868]<=self.m[10086]) || (self.m[10087]<0.0 && self.m[8868]>=self.m[10086])) {pc=46;continue;}
pc=19;continue;},19 => {{let value=((((self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) * (1.1e-16_f64))) * (((1.0_f64) + (((0.00057_f64) * (self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))));let slot=10088;self.m[slot] = value;}
{let value=((((((self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((6.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) * (2.82e-17_f64))) * ((self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).sqrt()))) * (((1.0_f64) - (((0.00012_f64) * (self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))));let slot=10089;self.m[slot] = value;}
{let value=((((self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((4.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) * (2.2e-16_f64))) * (((1.0_f64) + (((0.036_f64) * ((self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).sqrt()))))));let slot=10090;self.m[slot] = value;}
{let value=((((self.m[10088]) + (self.m[10089]))) + (self.m[10090]));let slot=10091;self.m[slot] = value;}
{let value=((((((((770000.0_f64) * (((self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).powi((5.0_f64) as i32)).sqrt()))) * (0.6667_f64))) * (11604.0_f64))) / (((1.0_f64) + (((32200.0_f64) * ((((((self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).powi((2.0_f64) as i32)) / (self.m[3025+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (self.m[10091]))))))));let slot=9275+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((0.6667_f64) * (11604.0_f64))) * (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((6.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (((((((((1.2e-19_f64) * (((1.0_f64) - (((0.00012_f64) * (self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))))) * (self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) + (((2e-14_f64) / ((self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).sqrt()))))) + (((((6.5e-22_f64) * ((((self.m[2176+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) - (310.0_f64))).powi((2.0_f64) as i32)))) * ((((0.0023_f64) * (((self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) - (self.m[2176+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))).exp()))))));let slot=9379+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((6.0_f64) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
{let value=((((((0.6667_f64) * (11604.0_f64))) * (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((4.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (((((((7.9e-19_f64) * (((1.0_f64) + (((0.036_f64) * ((self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).sqrt()))))))) * ((self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).sqrt()))) + (((7e-14_f64) / ((self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).sqrt()))))));let slot=9379+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((4.0_f64) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
{let value=((((((((0.6667_f64) * (7.2e-18_f64))) * (11604.0_f64))) * (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * ((self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).sqrt()));let slot=9379+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
{let value=((((((((((0.6667_f64) * (6.3e-16_f64))) * (11604.0_f64))) * (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (((1.0_f64) - (((0.000135_f64) * (self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))))) * ((self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).sqrt()));let slot=9379+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=10092;self.m[slot] = value;}
self.m[10093]=7.0_f64;self.m[10094]=1.0_f64;
pc=30;continue;},30 => {if !((self.m[10094]>0.0 && self.m[10092]<=self.m[10093]) || (self.m[10094]<0.0 && self.m[10092]>=self.m[10093])) {pc=34;continue;}
pc=31;continue;},31 => {{let value=((self.m[8972+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[9379+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[10092]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=8972+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[10092]+=self.m[10094];
pc=30;continue;},34 => {{let value=((self.m[8972+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[2176+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=8871+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(self.m[4]).trunc();let slot=9376;self.m[slot] = value;}
self.m[10095]=self.m[7];self.m[10096]=1.0_f64;
pc=37;continue;},37 => {if !((self.m[10096]>0.0 && self.m[9376]<=self.m[10095]) || (self.m[10096]<0.0 && self.m[9376]>=self.m[10095])) {pc=44;continue;}
pc=38;continue;},38 => {{let value=((((((((((((7.7e-06_f64) * (self.m[2304+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[9376]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) / (self.m[2141+((((self.m[9376]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / ((self.m[4152+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).sqrt()))) * (0.66667_f64))) * (11604.0_f64));let slot=10097;self.m[slot] = value;}
{let value=((self.m[10097]) * (self.m[724+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[9376]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=10098;self.m[slot] = value;}
{let value=((self.m[9073+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[10097]));let slot=9073+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[9174+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[10098]));let slot=9174+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[9376]+=self.m[10096];
pc=37;continue;},44 => {self.m[8868]+=self.m[10087];
pc=18;continue;},46 => {{let value=(1.0_f64).trunc();let slot=8868;self.m[slot] = value;}
self.m[10099]=101.0_f64;self.m[10100]=1.0_f64;
pc=48;continue;},48 => {if !((self.m[10100]>0.0 && self.m[8868]<=self.m[10099]) || (self.m[10100]<0.0 && self.m[8868]>=self.m[10099])) {pc=58;continue;}
pc=49;continue;},49 => {{let value=0.0_f64;let slot=10101+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(self.m[4]).trunc();let slot=9376;self.m[slot] = value;}
self.m[10202]=self.m[7];self.m[10203]=1.0_f64;
pc=52;continue;},52 => {if !((self.m[10203]>0.0 && self.m[9376]<=self.m[10202]) || (self.m[10203]<0.0 && self.m[9376]>=self.m[10202])) {pc=56;continue;}
pc=53;continue;},53 => {{let value=((((self.m[arg_phprodr+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[9376]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[9376]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) + (self.m[10101+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=10101+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[9376]+=self.m[10203];
pc=52;continue;},56 => {self.m[8868]+=self.m[10100];
pc=48;continue;},58 => {{let value=(1.0_f64).trunc();let slot=8868;self.m[slot] = value;}
self.m[10204]=101.0_f64;self.m[10205]=1.0_f64;
pc=60;continue;},60 => {if !((self.m[10205]>0.0 && self.m[8868]<=self.m[10204]) || (self.m[10205]<0.0 && self.m[8868]>=self.m[10204])) {pc=64;continue;}
pc=61;continue;},61 => {{let value=((self.m[3025+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) / (((((((0.1_f64) * (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) + (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((4.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) + (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((6.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))));let slot=10206+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[8868]+=self.m[10205];
pc=60;continue;},64 => {{let value=(1.0_f64).trunc();let slot=8868;self.m[slot] = value;}
pc=65;continue;},65 => {if !(((((self.m[10206+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]) <= (0.003_f64))) && (((self.m[8868]) < (101.0_f64))))) {pc=69;continue;}
pc=66;continue;},66 => {{let value=(self.m[8868]).trunc();let slot=10307+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(((self.m[8868]) + (1.0_f64))).trunc();let slot=8868;self.m[slot] = value;}
pc=65;continue;},69 => {{let value=(101.0_f64).trunc();let slot=8868;self.m[slot] = value;}
pc=70;continue;},70 => {if !(((((self.m[10206+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]) <= (0.003_f64))) && (((self.m[8868]) > (1.0_f64))))) {pc=74;continue;}
pc=71;continue;},71 => {{let value=(self.m[8868]).trunc();let slot=10308+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(((self.m[8868]) - (1.0_f64))).trunc();let slot=8868;self.m[slot] = value;}
pc=70;continue;},74 => {if !(((self.m[10307+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]) > (self.m[10308+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]))) {pc=86;continue;}
pc=75;continue;},75 => {{let value=(1.0_f64).trunc();let slot=8868;self.m[slot] = value;}
self.m[10309]=101.0_f64;self.m[10310]=1.0_f64;
pc=77;continue;},77 => {if !((self.m[10310]>0.0 && self.m[8868]<=self.m[10309]) || (self.m[10310]<0.0 && self.m[8868]>=self.m[10309])) {pc=85;continue;}
pc=78;continue;},78 => {{let value=((self.m[3025+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) / (((((self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((4.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((6.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) + (((0.1_f64) * (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))))));let slot=10311;self.m[slot] = value;}
{let value=(self.m[10311]).ln();let slot=10312;self.m[slot] = value;}
{let value=((((((((12.75_f64) + (((6.941_f64) * (self.m[10312]))))) + (((1.166_f64) * ((self.m[10312]).powi((2.0_f64) as i32)))))) + (((0.08034_f64) * ((self.m[10312]).powi((3.0_f64) as i32)))))) + (((0.001996_f64) * ((self.m[10312]).powi((4.0_f64) as i32)))));let slot=10313;self.m[slot] = value;}
{let value=(-(self.m[10313])).exp();let slot=10314;self.m[slot] = value;}
{let value=((self.m[10314]) * (self.m[10101+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=10315+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[8868]+=self.m[10310];
pc=77;continue;},85 => {pc=159;continue;},86 => {{let value=(1.0_f64).trunc();let slot=8868;self.m[slot] = value;}
self.m[10416]=self.m[10307+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)];self.m[10417]=1.0_f64;
pc=88;continue;},88 => {if !((self.m[10417]>0.0 && self.m[8868]<=self.m[10416]) || (self.m[10417]<0.0 && self.m[8868]>=self.m[10416])) {pc=96;continue;}
pc=89;continue;},89 => {{let value=((self.m[3025+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) / (((((self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((4.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((6.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) + (((0.1_f64) * (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))))));let slot=10311;self.m[slot] = value;}
{let value=(self.m[10311]).ln();let slot=10312;self.m[slot] = value;}
{let value=((((((((12.75_f64) + (((6.941_f64) * (self.m[10312]))))) + (((1.166_f64) * ((self.m[10312]).powi((2.0_f64) as i32)))))) + (((0.08034_f64) * ((self.m[10312]).powi((3.0_f64) as i32)))))) + (((0.001996_f64) * ((self.m[10312]).powi((4.0_f64) as i32)))));let slot=10313;self.m[slot] = value;}
{let value=(-(self.m[10313])).exp();let slot=10314;self.m[slot] = value;}
{let value=((self.m[10314]) * (self.m[10101+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=10315+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[8868]+=self.m[10417];
pc=88;continue;},96 => {{let value=(self.m[10307+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]).trunc();let slot=10418;self.m[slot] = value;}
{let value=((((0.003_f64) - (self.m[10206+((((self.m[10418]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (((self.m[10206+((((((self.m[10418]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (self.m[10206+((((self.m[10418]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=10419;self.m[slot] = value;}
{let value=(((self.m[3025+((((self.m[10418]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (((((self.m[3025+((((((self.m[10418]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) - (self.m[3025+((((self.m[10418]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (self.m[10419]))))).trunc();let slot=10420;self.m[slot] = value;}
{let value=((self.m[1433+((((self.m[10418]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((4.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (((((self.m[1433+((((((self.m[10418]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((4.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) - (self.m[1433+((((self.m[10418]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((4.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (self.m[10419]))));let slot=10421;self.m[slot] = value;}
{let value=(((self.m[1433+((((self.m[10418]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((6.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (((((self.m[1433+((((((self.m[10418]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((6.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) - (self.m[1433+((((self.m[10418]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((6.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (self.m[10419]))))).trunc();let slot=10422;self.m[slot] = value;}
{let value=((self.m[1433+((((self.m[10418]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (((((self.m[1433+((((((self.m[10418]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) - (self.m[1433+((((self.m[10418]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (self.m[10419]))));let slot=10423;self.m[slot] = value;}
{let value=((self.m[10101+((((self.m[10418]) - (1.0_f64))*(1.0_f64)) as usize)]) + (((((self.m[10101+((((((self.m[10418]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (self.m[10101+((((self.m[10418]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (self.m[10419]))));let slot=10424;self.m[slot] = value;}
{let value=((self.m[10420]) / (((((self.m[10421]) + (self.m[10422]))) + (((0.1_f64) * (self.m[10423]))))));let slot=10425;self.m[slot] = value;}
{let value=(self.m[10425]).ln();let slot=10426;self.m[slot] = value;}
{let value=((((((((12.75_f64) + (((6.941_f64) * (self.m[10426]))))) + (((1.166_f64) * ((self.m[10426]).powi((2.0_f64) as i32)))))) + (((0.08034_f64) * ((self.m[10426]).powi((3.0_f64) as i32)))))) + (((0.001996_f64) * ((self.m[10426]).powi((4.0_f64) as i32)))));let slot=10427;self.m[slot] = value;}
{let value=(-(self.m[10427])).exp();let slot=10428;self.m[slot] = value;}
{let value=((((self.m[10428]) * (self.m[10424]))) / (self.m[10420]));let slot=10429;self.m[slot] = value;}
{let value=(self.m[10308+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]).trunc();let slot=8868;self.m[slot] = value;}
self.m[10430]=101.0_f64;self.m[10431]=1.0_f64;
pc=110;continue;},110 => {if !((self.m[10431]>0.0 && self.m[8868]<=self.m[10430]) || (self.m[10431]<0.0 && self.m[8868]>=self.m[10430])) {pc=118;continue;}
pc=111;continue;},111 => {{let value=((self.m[3025+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) / (((((self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((4.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((6.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) + (((0.1_f64) * (self.m[1433+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))))));let slot=10311;self.m[slot] = value;}
{let value=(self.m[10311]).ln();let slot=10312;self.m[slot] = value;}
{let value=((((((((12.75_f64) + (((6.941_f64) * (self.m[10312]))))) + (((1.166_f64) * ((self.m[10312]).powi((2.0_f64) as i32)))))) + (((0.08034_f64) * ((self.m[10312]).powi((3.0_f64) as i32)))))) + (((0.001996_f64) * ((self.m[10312]).powi((4.0_f64) as i32)))));let slot=10313;self.m[slot] = value;}
{let value=(-(self.m[10313])).exp();let slot=10314;self.m[slot] = value;}
{let value=((self.m[10314]) * (self.m[10101+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=10315+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[8868]+=self.m[10431];
pc=110;continue;},118 => {{let value=(self.m[10308+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]).trunc();let slot=10432;self.m[slot] = value;}
{let value=((((0.003_f64) - (self.m[10206+((((self.m[10432]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (((self.m[10206+((((((self.m[10432]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (self.m[10206+((((self.m[10432]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=10433;self.m[slot] = value;}
{let value=(((self.m[3025+((((self.m[10432]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (((((self.m[3025+((((((self.m[10432]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) - (self.m[3025+((((self.m[10432]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (self.m[10433]))))).trunc();let slot=10434;self.m[slot] = value;}
{let value=((self.m[1433+((((self.m[10432]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((4.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (((((self.m[1433+((((((self.m[10432]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((4.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) - (self.m[1433+((((self.m[10432]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((4.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (self.m[10433]))));let slot=10421;self.m[slot] = value;}
{let value=(((self.m[1433+((((self.m[10432]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((6.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (((((self.m[1433+((((((self.m[10432]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((6.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) - (self.m[1433+((((self.m[10432]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((6.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (self.m[10433]))))).trunc();let slot=10422;self.m[slot] = value;}
{let value=((self.m[1433+((((self.m[10432]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) + (((((self.m[1433+((((((self.m[10432]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) - (self.m[1433+((((self.m[10432]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((2.0_f64) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (self.m[10433]))));let slot=10423;self.m[slot] = value;}
{let value=((self.m[10101+((((self.m[10432]) - (1.0_f64))*(1.0_f64)) as usize)]) + (((((self.m[10101+((((((self.m[10432]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (self.m[10101+((((self.m[10432]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (self.m[10433]))));let slot=10424;self.m[slot] = value;}
{let value=((self.m[10434]) / (((((self.m[10421]) + (self.m[10422]))) + (((0.1_f64) * (self.m[10423]))))));let slot=10425;self.m[slot] = value;}
{let value=(self.m[10425]).ln();let slot=10426;self.m[slot] = value;}
{let value=((((((((12.75_f64) + (((6.941_f64) * (self.m[10426]))))) + (((1.166_f64) * ((self.m[10426]).powi((2.0_f64) as i32)))))) + (((0.08034_f64) * ((self.m[10426]).powi((3.0_f64) as i32)))))) + (((0.001996_f64) * ((self.m[10426]).powi((4.0_f64) as i32)))));let slot=10427;self.m[slot] = value;}
{let value=(-(self.m[10427])).exp();let slot=10428;self.m[slot] = value;}
{let value=((((self.m[10428]) * (self.m[10424]))) / (self.m[10434]));let slot=10435;self.m[slot] = value;}
{let value=((self.m[3949+((((self.m[10418]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (((((self.m[3949+((((((self.m[10418]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) - (self.m[3949+((((self.m[10418]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (self.m[10419]))));let slot=10436;self.m[slot] = value;}
{let value=((self.m[3949+((((self.m[10432]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (((((self.m[3949+((((((self.m[10432]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) - (self.m[3949+((((self.m[10432]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (self.m[10433]))));let slot=10437;self.m[slot] = value;}
{let value=((self.m[10439+((((self.m[10307+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[10419]));let slot=10438;self.m[slot] = value;}
{let value=((self.m[10439+((((((self.m[10308+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[10433]));let slot=10540;self.m[slot] = value;}
{let value=0.0_f64;let slot=10541;self.m[slot] = value;}
{let value=((self.m[10541]) + (((((0.5_f64) * (((self.m[3025+((((((self.m[10308+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[10434]))))) * (((self.m[10439+((((((self.m[10308+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) - (self.m[10540]))))));let slot=10541;self.m[slot] = value;}
{let value=(((self.m[10308+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]) - (2.0_f64))).trunc();let slot=8868;self.m[slot] = value;}
self.m[10542]=((self.m[10307+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]) + (1.0_f64));self.m[10543]=-(1.0_f64);
pc=138;continue;},138 => {if !((self.m[10543]>0.0 && self.m[8868]<=self.m[10542]) || (self.m[10543]<0.0 && self.m[8868]>=self.m[10542])) {pc=142;continue;}
pc=139;continue;},139 => {{let value=((self.m[10541]) + (((((0.5_f64) * (((self.m[3025+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[3025+((((((self.m[8868]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))) * (self.m[10439+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))));let slot=10541;self.m[slot] = value;}
self.m[8868]+=self.m[10543];
pc=138;continue;},142 => {if !(((((self.m[10429]) < (0.0_f64))) || (((self.m[10435]) < (0.0_f64))))) {pc=143;continue;}
pc=143;continue;},143 => {{let value=0.0_f64;let slot=10544;self.m[slot] = value;}
{let value=(((self.m[10307+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]) + (1.0_f64))).trunc();let slot=8868;self.m[slot] = value;}
self.m[10545]=((self.m[10308+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64));self.m[10546]=1.0_f64;
pc=146;continue;},146 => {if !((self.m[10546]>0.0 && self.m[8868]<=self.m[10545]) || (self.m[10546]<0.0 && self.m[8868]>=self.m[10545])) {pc=159;continue;}
pc=147;continue;},147 => {if !(((self.m[8868]) == (((self.m[10307+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]) + (1.0_f64))))) {pc=150;continue;}
pc=148;continue;},148 => {{let value=((self.m[10544]) + (((((0.5_f64) * (((self.m[10420]) + (self.m[3025+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))) * (((self.m[10439+((((self.m[10307+((((self.m[arg_nfl]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) - (self.m[10438]))))));let slot=10544;self.m[slot] = value;}
pc=152;continue;},150 => {{let value=((self.m[10544]) + (((((0.5_f64) * (((self.m[3025+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[3025+((((((self.m[8868]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))) * (self.m[10439+((((((self.m[8868]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))));let slot=10544;self.m[slot] = value;}
{let value=((self.m[10541]) - (((((0.5_f64) * (((self.m[3025+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) + (self.m[3025+((((((self.m[8868]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))) * (self.m[10439+((((((self.m[8868]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))));let slot=10541;self.m[slot] = value;}
pc=152;continue;},152 => {{let value=((self.m[10548]) * (self.m[10544]));let slot=10547;self.m[slot] = value;}
{let value=((self.m[10548]) * (self.m[10541]));let slot=10549;self.m[slot] = value;}
{let value=((((((((self.m[3025+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[10429]))) * (self.m[3949+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / (self.m[10436]))) * ((-(self.m[10547])).exp()));let slot=10550;self.m[slot] = value;}
{let value=((((((((self.m[3025+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[10435]))) * (self.m[3949+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / (self.m[10437]))) * ((-(self.m[10549])).exp()));let slot=10551;self.m[slot] = value;}
{let value=((self.m[10550]) + (self.m[10551]));let slot=10315+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[8868]+=self.m[10546];
pc=146;continue;},159 => {{let value=(1.0_f64).trunc();let slot=8868;self.m[slot] = value;}
self.m[10552]=101.0_f64;self.m[10553]=1.0_f64;
pc=161;continue;},161 => {if !((self.m[10553]>0.0 && self.m[8868]<=self.m[10552]) || (self.m[10553]<0.0 && self.m[8868]>=self.m[10552])) {pc=165;continue;}
pc=162;continue;},162 => {{let value=((((((0.66667_f64) * (11604.0_f64))) * (self.m[10315+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[3025+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=10554+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[8868]+=self.m[10553];
pc=161;continue;},165 => {{let value=((((((101.0_f64) + (1.0_f64))) / (2.0_f64))).trunc()).trunc();let slot=10655;self.m[slot] = value;}
{let value=self.m[6498+((((self.m[10655]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(102.0_f64))) as usize)];let slot=10656;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=8868;self.m[slot] = value;}
self.m[10657]=101.0_f64;self.m[10658]=1.0_f64;
pc=169;continue;},169 => {if !((self.m[10658]>0.0 && self.m[8868]<=self.m[10657]) || (self.m[10658]<0.0 && self.m[8868]>=self.m[10657])) {pc=174;continue;}
pc=170;continue;},170 => {{let value=((((((((((6.0_f64) * (self.m[10656]))) / (((((self.m[6805+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (6370.0_f64))) * (100000.0_f64))))) * (((((self.m[6906+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (0.01745329_f64))).cos()).powi((2.0_f64) as i32)))) * (((1.0_f64) + (((((self.m[6906+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (0.01745329_f64))).sin()).powi((2.0_f64) as i32)))))) / ((((1.0_f64) + (((3.0_f64) * (((((self.m[6906+((((self.m[8868]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (0.01745329_f64))).sin()).powi((2.0_f64) as i32)))))).powi((2.0_f64) as i32)));let slot=10659+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[8972+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]) - (((0.6667_f64) * (self.m[10659+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=8972+((((self.m[8868]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[8868]+=self.m[10658];
pc=169;continue;},174 => {{let p0=arg_tte;let p1=arg_te_old;let p2=9275;let p3=8871;let p4=8972;let p5=9073;let p6=9174;let p7=10554;let p8=arg_nfl;self.tesolv(p0,p1,p2,p3,p4,p5,p6,p7,p8)};
return;},176 => {return;}, _=>unreachable!()}}}

pub fn densolv2(&mut self,arg_ni:usize,arg_tdeni:usize,arg_prod:usize,arg_loss:usize,arg_oldion:usize,arg_nfl:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(1.0_f64).trunc();let slot=10760;self.m[slot] = value;}
self.m[10761]=101.0_f64;self.m[10762]=1.0_f64;
pc=2;continue;},2 => {if !((self.m[10762]>0.0 && self.m[10760]<=self.m[10761]) || (self.m[10762]<0.0 && self.m[10760]>=self.m[10761])) {pc=9;continue;}
pc=3;continue;},3 => {{let value=0.0_f64;let slot=10763+((((self.m[10760]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=10864+((((self.m[10760]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=10965+((((self.m[10760]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11066+((((self.m[10760]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[10760]+=self.m[10762];
pc=2;continue;},9 => {{let value=(2.0_f64).trunc();let slot=10760;self.m[slot] = value;}
self.m[11167]=((101.0_f64) - (1.0_f64));self.m[11168]=1.0_f64;
pc=11;continue;},11 => {if !((self.m[11168]>0.0 && self.m[10760]<=self.m[11167]) || (self.m[11168]<0.0 && self.m[10760]>=self.m[11167])) {pc=39;continue;}
pc=12;continue;},12 => {{let value=((self.m[5783+((((((self.m[10760]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[arg_ni]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) / (self.m[3949+((((((self.m[10760]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=11169;self.m[slot] = value;}
{let value=((self.m[5783+((((self.m[10760]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[arg_ni]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) / (self.m[3949+((((self.m[10760]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=11170;self.m[slot] = value;}
{let value=((self.m[5783+((((((self.m[10760]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[arg_ni]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) / (self.m[3949+((((((self.m[10760]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=11171;self.m[slot] = value;}
{let value=((0.5_f64) * (((self.m[11170]) + (self.m[11171]))));let slot=11172;self.m[slot] = value;}
{let value=((0.5_f64) * (((self.m[11170]) + (self.m[11169]))));let slot=11173;self.m[slot] = value;}
if !(((((self.m[11172]) >= (0.0_f64))) && (((self.m[11173]) >= (0.0_f64))))) {pc=21;continue;}
pc=18;continue;},18 => {{let value=-(self.m[11173]);let slot=11174;self.m[slot] = value;}
{let value=self.m[11172];let slot=11175;self.m[slot] = value;}
{let value=0.0_f64;let slot=11176;self.m[slot] = value;}
pc=21;continue;},21 => {if !(((((self.m[11172]) <= (0.0_f64))) && (((self.m[11173]) <= (0.0_f64))))) {pc=25;continue;}
pc=22;continue;},22 => {{let value=0.0_f64;let slot=11174;self.m[slot] = value;}
{let value=-(self.m[11173]);let slot=11175;self.m[slot] = value;}
{let value=self.m[11172];let slot=11176;self.m[slot] = value;}
pc=25;continue;},25 => {if !(((((self.m[11172]) >= (0.0_f64))) && (((self.m[11173]) <= (0.0_f64))))) {pc=29;continue;}
pc=26;continue;},26 => {{let value=0.0_f64;let slot=11174;self.m[slot] = value;}
{let value=((self.m[11172]) - (self.m[11173]));let slot=11175;self.m[slot] = value;}
{let value=0.0_f64;let slot=11176;self.m[slot] = value;}
pc=29;continue;},29 => {if !(((((self.m[11172]) <= (0.0_f64))) && (((self.m[11173]) >= (0.0_f64))))) {pc=33;continue;}
pc=30;continue;},30 => {{let value=-(self.m[11173]);let slot=11174;self.m[slot] = value;}
{let value=0.0_f64;let slot=11175;self.m[slot] = value;}
{let value=self.m[11172];let slot=11176;self.m[slot] = value;}
pc=33;continue;},33 => {{let value=((((self.m[11174]) * ((self.m[3949+((((self.m[10760]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).powi((2.0_f64) as i32)))) / (self.m[4050+((((self.m[10760]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=10763+((((self.m[10760]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((1.0_f64) / (self.m[11177]))) + (self.m[arg_loss+((((self.m[10760]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (((((self.m[11175]) * ((self.m[3949+((((self.m[10760]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).powi((2.0_f64) as i32)))) / (self.m[4050+((((self.m[10760]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))));let slot=10864+((((self.m[10760]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[11176]) * ((self.m[3949+((((self.m[10760]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).powi((2.0_f64) as i32)))) / (self.m[4050+((((self.m[10760]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=10965+((((self.m[10760]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[arg_oldion+((((self.m[10760]) - (1.0_f64))*(1.0_f64)) as usize)]) / (self.m[11177]))) + (self.m[arg_prod+((((self.m[10760]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=11066+((((self.m[10760]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[10760]+=self.m[11168];
pc=11;continue;},39 => {{let value=0.0_f64;let slot=10763+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=1.0_f64;let slot=10864+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=10965+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(((((((self.m[arg_tdeni+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_prod+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[arg_loss+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))).sqrt()) + (self.m[11178]));let slot=11066+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=10763+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=1.0_f64;let slot=10864+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=10965+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(((((((self.m[arg_tdeni+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_prod+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) / (self.m[arg_loss+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))).sqrt()) + (self.m[11178]));let slot=11066+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let p0=10763;let p1=10864;let p2=10965;let p3=11066;let p4=arg_tdeni;self.m[11179] = 101.0_f64;let p5=11179;self.rtryds(p0,p1,p2,p3,p4,p5)};
return;},49 => {return;}, _=>unreachable!()}}}

pub fn vsisolv(&mut self,arg_vi:usize,arg_vid:usize,arg_viold:usize,arg_snuj:usize,arg_nfl:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(1.0_f64).trunc();let slot=11180;self.m[slot] = value;}
self.m[11181]=101.0_f64;self.m[11182]=1.0_f64;
pc=2;continue;},2 => {if !((self.m[11182]>0.0 && self.m[11180]<=self.m[11181]) || (self.m[11182]<0.0 && self.m[11180]>=self.m[11181])) {pc=9;continue;}
pc=3;continue;},3 => {{let value=0.0_f64;let slot=11183+((((self.m[11180]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11284+((((self.m[11180]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11385+((((self.m[11180]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11486+((((self.m[11180]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[11180]+=self.m[11182];
pc=2;continue;},9 => {{let value=(2.0_f64).trunc();let slot=11180;self.m[slot] = value;}
self.m[11587]=((101.0_f64) - (1.0_f64));self.m[11588]=1.0_f64;
pc=11;continue;},11 => {if !((self.m[11588]>0.0 && self.m[11180]<=self.m[11587]) || (self.m[11588]<0.0 && self.m[11180]>=self.m[11587])) {pc=39;continue;}
pc=12;continue;},12 => {{let value=self.m[arg_vi+((((((self.m[11180]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)];let slot=11589;self.m[slot] = value;}
{let value=self.m[arg_vi+((((self.m[11180]) - (1.0_f64))*(1.0_f64)) as usize)];let slot=11590;self.m[slot] = value;}
{let value=self.m[arg_vi+((((((self.m[11180]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)];let slot=11591;self.m[slot] = value;}
{let value=((0.25_f64) * (((self.m[11590]) + (self.m[11591]))));let slot=11592;self.m[slot] = value;}
{let value=((0.25_f64) * (((self.m[11590]) + (self.m[11589]))));let slot=11593;self.m[slot] = value;}
if !(((((self.m[11592]) >= (0.0_f64))) && (((self.m[11593]) >= (0.0_f64))))) {pc=21;continue;}
pc=18;continue;},18 => {{let value=-(self.m[11593]);let slot=11594;self.m[slot] = value;}
{let value=self.m[11592];let slot=11595;self.m[slot] = value;}
{let value=0.0_f64;let slot=11596;self.m[slot] = value;}
pc=21;continue;},21 => {if !(((((self.m[11592]) <= (0.0_f64))) && (((self.m[11593]) <= (0.0_f64))))) {pc=25;continue;}
pc=22;continue;},22 => {{let value=0.0_f64;let slot=11594;self.m[slot] = value;}
{let value=-(self.m[11593]);let slot=11595;self.m[slot] = value;}
{let value=self.m[11592];let slot=11596;self.m[slot] = value;}
pc=25;continue;},25 => {if !(((((self.m[11592]) >= (0.0_f64))) && (((self.m[11593]) <= (0.0_f64))))) {pc=29;continue;}
pc=26;continue;},26 => {{let value=0.0_f64;let slot=11594;self.m[slot] = value;}
{let value=((self.m[11592]) - (self.m[11593]));let slot=11595;self.m[slot] = value;}
{let value=0.0_f64;let slot=11596;self.m[slot] = value;}
pc=29;continue;},29 => {if !(((((self.m[11592]) <= (0.0_f64))) && (((self.m[11593]) >= (0.0_f64))))) {pc=33;continue;}
pc=30;continue;},30 => {{let value=-(self.m[11593]);let slot=11594;self.m[slot] = value;}
{let value=0.0_f64;let slot=11595;self.m[slot] = value;}
{let value=self.m[11592];let slot=11596;self.m[slot] = value;}
pc=33;continue;},33 => {{let value=((((self.m[11594]) / (self.m[4050+((((self.m[11180]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (self.m[3949+((((self.m[11180]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=11183+((((self.m[11180]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((1.0_f64) / (self.m[11177]))) + (self.m[arg_snuj+((((self.m[11180]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (((((self.m[11595]) / (self.m[4050+((((self.m[11180]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (self.m[3949+((((self.m[11180]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))));let slot=11284+((((self.m[11180]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[11596]) / (self.m[4050+((((self.m[11180]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (self.m[3949+((((self.m[11180]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=11385+((((self.m[11180]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[arg_viold+((((self.m[11180]) - (1.0_f64))*(1.0_f64)) as usize)]) / (self.m[11177]))) + (self.m[arg_vid+((((self.m[11180]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=11486+((((self.m[11180]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[11180]+=self.m[11588];
pc=11;continue;},39 => {{let value=0.0_f64;let slot=11183+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=1.0_f64;let slot=11284+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11385+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11486+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11183+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=1.0_f64;let slot=11284+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11385+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11486+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let p0=11183;let p1=11284;let p2=11385;let p3=11486;let p4=arg_vi;self.m[11597] = 101.0_f64;let p5=11597;self.rtryds(p0,p1,p2,p3,p4,p5)};
return;},49 => {return;}, _=>unreachable!()}}}

pub fn tisolv(&mut self,arg_tti:usize,arg_tio:usize,arg_kap:usize,arg_s1:usize,arg_s2:usize,arg_s3:usize,arg_s4:usize,arg_s5:usize,arg_s6:usize,arg_s7:usize,arg_npt:usize,arg_nfl:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(1.0_f64).trunc();let slot=11598;self.m[slot] = value;}
self.m[11599]=101.0_f64;self.m[11600]=1.0_f64;
pc=2;continue;},2 => {if !((self.m[11600]>0.0 && self.m[11598]<=self.m[11599]) || (self.m[11600]<0.0 && self.m[11598]>=self.m[11599])) {pc=9;continue;}
pc=3;continue;},3 => {{let value=0.0_f64;let slot=11601+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11702+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11803+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11904+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[11598]+=self.m[11600];
pc=2;continue;},9 => {{let value=(2.0_f64).trunc();let slot=11598;self.m[slot] = value;}
self.m[12005]=((101.0_f64) - (1.0_f64));self.m[12006]=1.0_f64;
pc=11;continue;},11 => {if !((self.m[12006]>0.0 && self.m[11598]<=self.m[12005]) || (self.m[12006]<0.0 && self.m[11598]>=self.m[12005])) {pc=39;continue;}
pc=12;continue;},12 => {{let value=((self.m[3949+((((((self.m[11598]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[5783+((((((self.m[11598]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[arg_npt]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=12007;self.m[slot] = value;}
{let value=((self.m[3949+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[5783+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[arg_npt]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=12008;self.m[slot] = value;}
{let value=((self.m[3949+((((((self.m[11598]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (self.m[5783+((((((self.m[11598]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[arg_npt]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]));let slot=12009;self.m[slot] = value;}
{let value=((0.5_f64) * (((self.m[12008]) + (self.m[12009]))));let slot=12010;self.m[slot] = value;}
{let value=((0.5_f64) * (((self.m[12008]) + (self.m[12007]))));let slot=12011;self.m[slot] = value;}
if !(((((self.m[12010]) >= (0.0_f64))) && (((self.m[12011]) >= (0.0_f64))))) {pc=21;continue;}
pc=18;continue;},18 => {{let value=-(self.m[12011]);let slot=12012;self.m[slot] = value;}
{let value=self.m[12010];let slot=12013;self.m[slot] = value;}
{let value=0.0_f64;let slot=12014;self.m[slot] = value;}
pc=21;continue;},21 => {if !(((((self.m[12010]) <= (0.0_f64))) && (((self.m[12011]) <= (0.0_f64))))) {pc=25;continue;}
pc=22;continue;},22 => {{let value=0.0_f64;let slot=12012;self.m[slot] = value;}
{let value=-(self.m[12011]);let slot=12013;self.m[slot] = value;}
{let value=self.m[12010];let slot=12014;self.m[slot] = value;}
pc=25;continue;},25 => {if !(((((self.m[12010]) >= (0.0_f64))) && (((self.m[12011]) <= (0.0_f64))))) {pc=29;continue;}
pc=26;continue;},26 => {{let value=0.0_f64;let slot=12012;self.m[slot] = value;}
{let value=((self.m[12010]) - (self.m[12011]));let slot=12013;self.m[slot] = value;}
{let value=0.0_f64;let slot=12014;self.m[slot] = value;}
pc=29;continue;},29 => {if !(((((self.m[12010]) <= (0.0_f64))) && (((self.m[12011]) >= (0.0_f64))))) {pc=33;continue;}
pc=30;continue;},30 => {{let value=-(self.m[12011]);let slot=12012;self.m[slot] = value;}
{let value=0.0_f64;let slot=12013;self.m[slot] = value;}
{let value=self.m[12010];let slot=12014;self.m[slot] = value;}
pc=33;continue;},33 => {{let value=((((self.m[12012]) / (self.m[4050+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) - ((((((((((((self.m[3949+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).powi((2.0_f64) as i32)) / (self.m[2304+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[arg_npt]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) / (self.m[4050+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (0.5_f64))) * (((self.m[arg_kap+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[arg_kap+((((((self.m[11598]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[12015+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))));let slot=11601+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((((((((((1.0_f64) / (self.m[11177]))) + (((self.m[12013]) / (self.m[4050+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))) - (((((0.333333_f64) * (((((self.m[3949+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) * (((self.m[5783+((((((self.m[11598]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[arg_npt]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]) - (self.m[5783+((((((self.m[11598]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[arg_npt]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))))) + (((((5.0_f64) * (self.m[5783+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[arg_npt]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) * (((self.m[3949+((((((self.m[11598]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]) - (self.m[3949+((((((self.m[11598]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))))))) / (self.m[12116+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))) + ((((((((self.m[3949+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).powi((2.0_f64) as i32)) / (self.m[2304+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[arg_npt]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) / (self.m[4050+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (((((((0.5_f64) * (((self.m[arg_kap+((((((self.m[11598]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[arg_kap+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[12015+((((((self.m[11598]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) + (((((0.5_f64) * (((self.m[arg_kap+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[arg_kap+((((((self.m[11598]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[12015+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))))))) + (self.m[arg_s2+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[arg_s4+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[arg_s6+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=11702+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[12014]) / (self.m[4050+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) - ((((((((((((self.m[3949+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).powi((2.0_f64) as i32)) / (self.m[2304+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))+((self.m[arg_npt]) - (1.0_f64))*(((1.0_f64)*(101.0_f64))*(1.0_f64))) as usize)]))) / (self.m[4050+((((self.m[11598]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (0.5_f64))) * (((self.m[arg_kap+((((((self.m[11598]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[arg_kap+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[12015+((((((self.m[11598]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))));let slot=11803+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((((((self.m[arg_tio+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize)]) / (self.m[11177]))) + (self.m[arg_s1+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[arg_s3+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[arg_s5+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[arg_s7+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=11904+((((self.m[11598]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[11598]+=self.m[12006];
pc=11;continue;},39 => {{let value=0.0_f64;let slot=11601+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=1.0_f64;let slot=11702+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11803+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=self.m[2176+((((1.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)];let slot=11904+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11601+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=1.0_f64;let slot=11702+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=11803+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=self.m[2176+((((101.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)];let slot=11904+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let p0=11601;let p1=11702;let p2=11803;let p3=11904;let p4=arg_tti;self.m[12217] = 101.0_f64;let p5=12217;self.rtryds(p0,p1,p2,p3,p4,p5)};
return;},49 => {return;}, _=>unreachable!()}}}

pub fn tesolv(&mut self,arg_tte:usize,arg_te_old:usize,arg_kap:usize,arg_s1:usize,arg_s2:usize,arg_s3:usize,arg_s4:usize,arg_s5:usize,arg_nfl:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(1.0_f64).trunc();let slot=12218;self.m[slot] = value;}
self.m[12219]=101.0_f64;self.m[12220]=1.0_f64;
pc=2;continue;},2 => {if !((self.m[12220]>0.0 && self.m[12218]<=self.m[12219]) || (self.m[12220]<0.0 && self.m[12218]>=self.m[12219])) {pc=9;continue;}
pc=3;continue;},3 => {{let value=0.0_f64;let slot=12221+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=12322+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=12423+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=12524+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[12218]+=self.m[12220];
pc=2;continue;},9 => {{let value=(2.0_f64).trunc();let slot=12218;self.m[slot] = value;}
self.m[12625]=((101.0_f64) - (1.0_f64));self.m[12626]=1.0_f64;
pc=11;continue;},11 => {if !((self.m[12626]>0.0 && self.m[12218]<=self.m[12625]) || (self.m[12626]<0.0 && self.m[12218]>=self.m[12625])) {pc=18;continue;}
pc=12;continue;},12 => {{let value=((((((((((-((self.m[3949+((((self.m[12218]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).powi((2.0_f64) as i32))) / (self.m[3025+((((self.m[12218]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / (self.m[4050+((((self.m[12218]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (0.5_f64))) * (((self.m[arg_kap+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[arg_kap+((((((self.m[12218]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[12015+((((self.m[12218]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=12221+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((((1.0_f64) / (self.m[11177]))) + ((((((((self.m[3949+((((self.m[12218]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).powi((2.0_f64) as i32)) / (self.m[3025+((((self.m[12218]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / (self.m[4050+((((self.m[12218]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (((((((0.5_f64) * (((self.m[arg_kap+((((((self.m[12218]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[arg_kap+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[12015+((((((self.m[12218]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) + (((((0.5_f64) * (((self.m[arg_kap+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[arg_kap+((((((self.m[12218]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[12015+((((self.m[12218]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))))))))) + (self.m[arg_s2+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[arg_s3+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=12322+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((((((-((self.m[3949+((((self.m[12218]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]).powi((2.0_f64) as i32))) / (self.m[3025+((((self.m[12218]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) / (self.m[4050+((((self.m[12218]) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]))) * (0.5_f64))) * (((self.m[arg_kap+((((((self.m[12218]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[arg_kap+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (self.m[12015+((((((self.m[12218]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)]));let slot=12423+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((((self.m[arg_te_old+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize)]) / (self.m[11177]))) + (self.m[arg_s1+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[arg_s4+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[arg_s5+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=12524+((((self.m[12218]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[12218]+=self.m[12626];
pc=11;continue;},18 => {{let value=0.0_f64;let slot=12221+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=1.0_f64;let slot=12322+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=12423+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=self.m[2176+((((1.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)];let slot=12524+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=12221+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=1.0_f64;let slot=12322+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=0.0_f64;let slot=12423+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=self.m[2176+((((101.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[arg_nfl]) - (1.0_f64))*((1.0_f64)*(101.0_f64))) as usize)];let slot=12524+((((101.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let p0=12221;let p1=12322;let p2=12423;let p3=12524;let p4=arg_tte;self.m[12627] = 101.0_f64;let p5=12627;self.rtryds(p0,p1,p2,p3,p4,p5)};
return;},28 => {return;}, _=>unreachable!()}}}

pub fn rtryds(&mut self,arg_a:usize,arg_b:usize,arg_c:usize,arg_d:usize,arg_x:usize,arg_n:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(((self.m[arg_n]) - (1.0_f64))).trunc();let slot=12628;self.m[slot] = value;}
{let value=self.m[arg_d+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)];let slot=12629;self.m[slot] = value;}
{let value=((1.0_f64) / (self.m[arg_b+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=12630;self.m[slot] = value;}
{let value=((-(self.m[arg_c+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)])) * (self.m[12630]));let slot=12631+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[12629]) * (self.m[12630]));let slot=12732+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=12833;self.m[slot] = value;}
self.m[12834]=self.m[12628];self.m[12835]=1.0_f64;
pc=7;continue;},7 => {if !((self.m[12835]>0.0 && self.m[12833]<=self.m[12834]) || (self.m[12835]<0.0 && self.m[12833]>=self.m[12834])) {pc=15;continue;}
pc=8;continue;},8 => {{let value=self.m[arg_a+((((self.m[12833]) - (1.0_f64))*(1.0_f64)) as usize)];let slot=12836;self.m[slot] = value;}
{let value=((1.0_f64) / (((self.m[arg_b+((((self.m[12833]) - (1.0_f64))*(1.0_f64)) as usize)]) + (((self.m[12836]) * (self.m[12631+((((((self.m[12833]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]))))));let slot=12837;self.m[slot] = value;}
{let value=self.m[arg_d+((((self.m[12833]) - (1.0_f64))*(1.0_f64)) as usize)];let slot=12629;self.m[slot] = value;}
{let value=((-(self.m[arg_c+((((self.m[12833]) - (1.0_f64))*(1.0_f64)) as usize)])) * (self.m[12837]));let slot=12631+((((self.m[12833]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[12629]) - (((self.m[12836]) * (self.m[12732+((((((self.m[12833]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]))))) * (self.m[12837]));let slot=12732+((((self.m[12833]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[12833]+=self.m[12835];
pc=7;continue;},15 => {{let value=((((self.m[arg_d+((((self.m[arg_n]) - (1.0_f64))*(1.0_f64)) as usize)]) - (((self.m[arg_a+((((self.m[arg_n]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[12732+((((self.m[12628]) - (1.0_f64))*(1.0_f64)) as usize)]))))) / (((self.m[arg_b+((((self.m[arg_n]) - (1.0_f64))*(1.0_f64)) as usize)]) + (((self.m[arg_a+((((self.m[arg_n]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[12631+((((self.m[12628]) - (1.0_f64))*(1.0_f64)) as usize)]))))));let slot=arg_x+((((self.m[arg_n]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=12838;self.m[slot] = value;}
self.m[12839]=self.m[arg_n];self.m[12840]=1.0_f64;
pc=18;continue;},18 => {if !((self.m[12840]>0.0 && self.m[12838]<=self.m[12839]) || (self.m[12840]<0.0 && self.m[12838]>=self.m[12839])) {pc=23;continue;}
pc=19;continue;},19 => {{let value=(((((self.m[arg_n]) + (1.0_f64))) - (self.m[12838]))).trunc();let slot=12833;self.m[slot] = value;}
{let value=((((self.m[arg_x+((((((self.m[12833]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[12631+((((self.m[12833]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[12732+((((self.m[12833]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=arg_x+((((self.m[12833]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[12838]+=self.m[12840];
pc=18;continue;},23 => {return;},24 => {return;}, _=>unreachable!()}}}

pub fn smoothz(&mut self,arg_finout:usize,arg_ncomp:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(1.0_f64).trunc();let slot=12841;self.m[slot] = value;}
self.m[12842]=101.0_f64;self.m[12843]=1.0_f64;
pc=2;continue;},2 => {if !((self.m[12843]>0.0 && self.m[12841]<=self.m[12842]) || (self.m[12843]<0.0 && self.m[12841]>=self.m[12842])) {pc=12;continue;}
pc=3;continue;},3 => {{let value=(((self.m[12841]) + (1.0_f64))).trunc();let slot=12844;self.m[slot] = value;}
if !(((self.m[12841]) == (101.0_f64))) {pc=6;continue;}
pc=5;continue;},5 => {{let value=(1.0_f64).trunc();let slot=12844;self.m[slot] = value;}
pc=6;continue;},6 => {{let value=(((self.m[12841]) - (1.0_f64))).trunc();let slot=12845;self.m[slot] = value;}
if !(((self.m[12841]) == (1.0_f64))) {pc=9;continue;}
pc=8;continue;},8 => {{let value=(101.0_f64).trunc();let slot=12845;self.m[slot] = value;}
pc=9;continue;},9 => {{let value=((0.25_f64) * (((((self.m[arg_finout+((((self.m[12845]) - (1.0_f64))*(1.0_f64)) as usize)]) + (((2.0_f64) * (self.m[arg_finout+((((self.m[12841]) - (1.0_f64))*(1.0_f64)) as usize)]))))) + (self.m[arg_finout+((((self.m[12844]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=12846+((((self.m[12841]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[12841]+=self.m[12843];
pc=2;continue;},12 => {{let value=(1.0_f64).trunc();let slot=12841;self.m[slot] = value;}
self.m[12947]=101.0_f64;self.m[12948]=1.0_f64;
pc=14;continue;},14 => {if !((self.m[12948]>0.0 && self.m[12841]<=self.m[12947]) || (self.m[12948]<0.0 && self.m[12841]>=self.m[12947])) {pc=18;continue;}
pc=15;continue;},15 => {{let value=self.m[12846+((((self.m[12841]) - (1.0_f64))*(1.0_f64)) as usize)];let slot=arg_finout+((((self.m[12841]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[12841]+=self.m[12948];
pc=14;continue;},18 => {if !(((self.m[arg_ncomp]) != (0.0_f64))) {pc=38;continue;}
pc=19;continue;},19 => {{let value=(1.4571072_f64).sqrt();let slot=12949;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=12841;self.m[slot] = value;}
self.m[12950]=101.0_f64;self.m[12951]=1.0_f64;
pc=22;continue;},22 => {if !((self.m[12951]>0.0 && self.m[12841]<=self.m[12950]) || (self.m[12951]<0.0 && self.m[12841]>=self.m[12950])) {pc=29;continue;}
pc=23;continue;},23 => {{let value=(((self.m[12841]) + (1.0_f64))).trunc();let slot=12844;self.m[slot] = value;}
if !(((self.m[12841]) == (101.0_f64))) {pc=26;continue;}
pc=25;continue;},25 => {{let value=(1.0_f64).trunc();let slot=12844;self.m[slot] = value;}
pc=26;continue;},26 => {{let value=((self.m[12949]) * (((self.m[arg_finout+((((self.m[12841]) - (1.0_f64))*(1.0_f64)) as usize)]) - (((0.171573_f64) * (self.m[arg_finout+((((self.m[12844]) - (1.0_f64))*(1.0_f64)) as usize)]))))));let slot=arg_finout+((((self.m[12841]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[12841]+=self.m[12951];
pc=22;continue;},29 => {{let value=(101.0_f64).trunc();let slot=12841;self.m[slot] = value;}
self.m[12952]=1.0_f64;self.m[12953]=-(1.0_f64);
pc=31;continue;},31 => {if !((self.m[12953]>0.0 && self.m[12841]<=self.m[12952]) || (self.m[12953]<0.0 && self.m[12841]>=self.m[12952])) {pc=38;continue;}
pc=32;continue;},32 => {{let value=(((self.m[12841]) - (1.0_f64))).trunc();let slot=12845;self.m[slot] = value;}
if !(((self.m[12841]) == (1.0_f64))) {pc=35;continue;}
pc=34;continue;},34 => {{let value=(101.0_f64).trunc();let slot=12845;self.m[slot] = value;}
pc=35;continue;},35 => {{let value=((self.m[12949]) * (((self.m[arg_finout+((((self.m[12841]) - (1.0_f64))*(1.0_f64)) as usize)]) - (((0.171573_f64) * (self.m[arg_finout+((((self.m[12845]) - (1.0_f64))*(1.0_f64)) as usize)]))))));let slot=arg_finout+((((self.m[12841]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[12841]+=self.m[12953];
pc=31;continue;},38 => {return;},39 => {return;}, _=>unreachable!()}}}
}
pub const SCRATCH:usize=12954;
