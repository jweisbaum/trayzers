// Generated from SAMI3 sevp13_dp.f; see tools/port_sevp.py.
#![allow(unused_parens,unused_variables,unused_mut,unreachable_code,dead_code,clippy::all)]
pub const SCRATCH:usize=260;
#[derive(Clone)] pub struct SevpKernel{pub m:Vec<f64>}
impl Default for SevpKernel{fn default()->Self{Self::new()}}
impl SevpKernel{
pub fn new()->Self{let mut m=vec![0.;260];Self{m}}
pub fn sevp(&mut self,arg_ax:usize,arg_ay:usize,arg_cx:usize,arg_cy:usize,arg_bb:usize,arg_rinv:usize,arg_rinv1:usize,arg_rcor:usize,arg_nbsiz2:usize,arg_is:usize,arg_ie:usize,arg_inx:usize,arg_sumf:usize,arg_dummy1:usize,arg_rtilda:usize,arg_x:usize,arg_f:usize,arg_err:usize,arg_f11:usize,arg_f1n:usize,arg_f21:usize,arg_f2m:usize,arg_m:usize,arg_n:usize,arg_m1:usize,arg_n1:usize,arg_m2:usize,arg_n2:usize,arg_nblk:usize,arg_nblk1:usize,arg_b1:usize,arg_b2:usize,arg_a11:usize,arg_a1n:usize,arg_a21:usize,arg_a2m:usize,arg_icy:usize,arg_tol:usize,arg_iflg:usize,arg_mx:usize,arg_nx:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=((((((((self.m[arg_a11]) + (self.m[arg_a1n]))) + (self.m[arg_a21]))) + (self.m[arg_a2m]))).trunc()).trunc();let slot=0;self.m[slot] = value;}
{let value=(0.0_f64).trunc();let slot=1;self.m[slot] = value;}
if !(((self.m[0]) == (4.0_f64))) {pc=4;continue;}
pc=3;continue;},3 => {{let value=(1.0_f64).trunc();let slot=1;self.m[slot] = value;}
pc=4;continue;},4 => {if !(((((self.m[arg_icy]) == (1.0_f64))) && (((self.m[0]) == (2.0_f64))))) {pc=6;continue;}
pc=5;continue;},5 => {{let value=(1.0_f64).trunc();let slot=1;self.m[slot] = value;}
pc=6;continue;},6 => {{let value=(0.0_f64).trunc();let slot=2;self.m[slot] = value;}
{let value=5e-15_f64;let slot=3;self.m[slot] = value;}
{let value=(14.0_f64).trunc();let slot=4;self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=5;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=6;self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=7;self.m[slot] = value;}
{let value=(self.m[arg_tol]).max(((self.m[3]) * (100.0_f64)));let slot=arg_tol;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=8;self.m[slot] = value;}
self.m[9]=self.m[arg_m];self.m[10]=1.0_f64;
pc=15;continue;},15 => {if !((self.m[10]>0.0 && self.m[8]<=self.m[9]) || (self.m[10]<0.0 && self.m[8]>=self.m[9])) {pc=19;continue;}
pc=16;continue;},16 => {{let value=(self.m[8]).trunc();let slot=arg_inx+((((self.m[8]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[8]+=self.m[10];
pc=15;continue;},19 => {if !(((self.m[arg_icy]) == (1.0_f64))) {pc=24;continue;}
pc=20;continue;},20 => {{let value=0.0_f64;let slot=arg_a21;self.m[slot] = value;}
{let value=0.0_f64;let slot=arg_a2m;self.m[slot] = value;}
{let value=(((self.m[arg_m]) - (1.0_f64))).trunc();let slot=arg_inx+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=arg_inx+((((self.m[arg_m]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=24;continue;},24 => {{let p0=arg_nbsiz2;let p1=arg_nblk;let p2=arg_nblk1;let p3=arg_n;let p4=arg_a1n;let p5=4;self.blksiz(p0,p1,p2,p3,p4,p5)};
{let value=(((self.m[arg_nbsiz2+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) + (2.0_f64))).trunc();let slot=arg_ie+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
if !(((self.m[arg_nblk]) == (1.0_f64))) {pc=28;continue;}
pc=27;continue;},27 => {pc=40;continue;},28 => {{let value=(2.0_f64).trunc();let slot=11;self.m[slot] = value;}
self.m[12]=self.m[arg_nblk];self.m[13]=1.0_f64;
pc=30;continue;},30 => {if !((self.m[13]>0.0 && self.m[11]<=self.m[12]) || (self.m[13]<0.0 && self.m[11]>=self.m[12])) {pc=34;continue;}
pc=31;continue;},31 => {{let value=(((((self.m[arg_ie+((((((self.m[11]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[arg_nbsiz2+((((self.m[11]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (1.0_f64))).trunc();let slot=arg_ie+((((self.m[11]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[11]+=self.m[13];
pc=30;continue;},34 => {{let value=(1.0_f64).trunc();let slot=11;self.m[slot] = value;}
self.m[14]=self.m[arg_nblk1];self.m[15]=1.0_f64;
pc=36;continue;},36 => {if !((self.m[15]>0.0 && self.m[11]<=self.m[14]) || (self.m[15]<0.0 && self.m[11]>=self.m[14])) {pc=40;continue;}
pc=37;continue;},37 => {{let value=(((self.m[arg_ie+((((self.m[11]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))).trunc();let slot=arg_is+((((((self.m[11]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[11]+=self.m[15];
pc=36;continue;},40 => {{let value=(1.0_f64).trunc();let slot=arg_is+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=11;self.m[slot] = value;}
self.m[16]=self.m[arg_nblk];self.m[17]=1.0_f64;
pc=43;continue;},43 => {if !((self.m[17]>0.0 && self.m[11]<=self.m[16]) || (self.m[17]<0.0 && self.m[11]>=self.m[16])) {pc=47;continue;}
pc=44;continue;},44 => {{let value=0.0_f64;let slot=arg_sumf+((((self.m[11]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[11]+=self.m[17];
pc=43;continue;},47 => {{let value=(1.0_f64).trunc();let slot=11;self.m[slot] = value;}
self.m[18]=self.m[arg_nblk];self.m[19]=1.0_f64;
pc=49;continue;},49 => {if !((self.m[19]>0.0 && self.m[11]<=self.m[18]) || (self.m[19]<0.0 && self.m[11]>=self.m[18])) {pc=59;continue;}
pc=50;continue;},50 => {{let value=(((self.m[arg_ie+((((self.m[11]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))).trunc();let slot=20;self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=8;self.m[slot] = value;}
self.m[21]=self.m[arg_m1];self.m[22]=1.0_f64;
pc=53;continue;},53 => {if !((self.m[22]>0.0 && self.m[8]<=self.m[21]) || (self.m[22]<0.0 && self.m[8]>=self.m[21])) {pc=57;continue;}
pc=54;continue;},54 => {{let value=((self.m[arg_sumf+((((self.m[11]) - (1.0_f64))*(1.0_f64)) as usize)]) + ((self.m[arg_f+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[20]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]).abs()));let slot=arg_sumf+((((self.m[11]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[8]+=self.m[22];
pc=53;continue;},57 => {self.m[11]+=self.m[19];
pc=49;continue;},59 => {{let value=(1.0_f64).trunc();let slot=11;self.m[slot] = value;}
self.m[23]=self.m[arg_nblk];self.m[24]=1.0_f64;
pc=61;continue;},61 => {if !((self.m[24]>0.0 && self.m[11]<=self.m[23]) || (self.m[24]<0.0 && self.m[11]>=self.m[23])) {pc=67;continue;}
pc=62;continue;},62 => {if !(((self.m[arg_sumf+((((self.m[11]) - (1.0_f64))*(1.0_f64)) as usize)]) > (0.0_f64))) {pc=64;continue;}
pc=63;continue;},63 => {pc=65;continue;},64 => {{let value=((1.0_f64) * (((self.m[arg_m]) - (2.0_f64))));let slot=arg_sumf+((((self.m[11]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=65;continue;},65 => {self.m[11]+=self.m[24];
pc=61;continue;},67 => {{let value=(2.0_f64).trunc();let slot=25;self.m[slot] = value;}
self.m[26]=self.m[arg_n1];self.m[27]=1.0_f64;
pc=69;continue;},69 => {if !((self.m[27]>0.0 && self.m[25]<=self.m[26]) || (self.m[27]<0.0 && self.m[25]>=self.m[26])) {pc=78;continue;}
pc=70;continue;},70 => {{let value=((self.m[arg_bb+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((self.m[arg_ax+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_a21]))));let slot=arg_bb+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[arg_f+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((((self.m[arg_ax+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_f21+((((self.m[25]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (self.m[arg_a21]))));let slot=arg_f+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((((1.0_f64) - (self.m[arg_a21]))) * (self.m[arg_x+((((1.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_x+((((1.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[arg_bb+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((self.m[arg_cx+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_a2m]))));let slot=arg_bb+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[arg_f+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((((self.m[arg_cx+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_f2m+((((self.m[25]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (self.m[arg_a2m]))));let slot=arg_f+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((((1.0_f64) - (self.m[arg_a2m]))) * (self.m[arg_x+((((self.m[arg_m]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_x+((((self.m[arg_m]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[25]+=self.m[27];
pc=69;continue;},78 => {if !(((self.m[1]) == (1.0_f64))) {pc=82;continue;}
pc=79;continue;},79 => {{let value=self.m[arg_bb+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[7]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=28;self.m[slot] = value;}
{let value=self.m[arg_x+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[6]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=29;self.m[slot] = value;}
{let value=self.m[arg_f+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[7]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=30;self.m[slot] = value;}
pc=82;continue;},82 => {{let value=(2.0_f64).trunc();let slot=8;self.m[slot] = value;}
self.m[31]=self.m[arg_m1];self.m[32]=1.0_f64;
pc=84;continue;},84 => {if !((self.m[32]>0.0 && self.m[8]<=self.m[31]) || (self.m[32]<0.0 && self.m[8]>=self.m[31])) {pc=93;continue;}
pc=85;continue;},85 => {{let value=((self.m[arg_bb+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((self.m[arg_ay+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_a11]))));let slot=arg_bb+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[arg_f+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((((self.m[arg_ay+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_f11+((((self.m[8]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (self.m[arg_a11]))));let slot=arg_f+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((((1.0_f64) - (self.m[arg_a11]))) * (self.m[arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[arg_bb+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((self.m[arg_cy+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_a1n]))));let slot=arg_bb+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[arg_f+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_cy+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (((((self.m[arg_f1n+((((self.m[8]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_a1n]))) + (((((1.0_f64) - (self.m[arg_a1n]))) * (self.m[arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[arg_n]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))))));let slot=arg_f+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((((1.0_f64) - (self.m[arg_a1n]))) * (self.m[arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[arg_n]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[arg_n]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[8]+=self.m[32];
pc=84;continue;},93 => {if !(((self.m[1]) == (1.0_f64))) {pc=99;continue;}
pc=94;continue;},94 => {{let value=self.m[28];let slot=arg_bb+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[7]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=self.m[29];let slot=arg_x+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[6]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=self.m[30];let slot=arg_f+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[7]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
if !(((self.m[6]) == (self.m[arg_n]))) {pc=99;continue;}
pc=98;continue;},98 => {{let value=((self.m[arg_f+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_cy+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[arg_n]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_f+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
pc=99;continue;},99 => {if !(((self.m[2]) == (1.0_f64))) {pc=100;continue;}
pc=100;continue;},100 => {if !(((self.m[arg_iflg]) != (1.0_f64))) {pc=102;continue;}
pc=101;continue;},101 => {pc=103;continue;},102 => {{let p0=arg_ax;let p1=arg_ay;let p2=arg_bb;let p3=arg_cx;let p4=arg_cy;let p5=arg_rinv;let p6=arg_rinv1;let p7=arg_rcor;let p8=arg_dummy1;let p9=arg_nbsiz2;let p10=arg_is;let p11=arg_ie;let p12=arg_inx;let p13=arg_m;let p14=arg_n;let p15=arg_m1;let p16=arg_n1;let p17=arg_m2;let p18=arg_n2;let p19=arg_nblk;let p20=arg_nblk1;let p21=arg_b1;let p22=arg_b2;let p23=arg_mx;let p24=arg_nx;self.bsm1(p0,p1,p2,p3,p4,p5,p6,p7,p8,p9,p10,p11,p12,p13,p14,p15,p16,p17,p18,p19,p20,p21,p22,p23,p24)};
pc=103;continue;},103 => {{let p0=arg_ax;let p1=arg_ay;let p2=arg_bb;let p3=arg_cx;let p4=arg_cy;let p5=arg_rinv;let p6=arg_rinv1;let p7=arg_rcor;let p8=arg_f;let p9=arg_x;let p10=arg_rtilda;let p11=arg_tol;let p12=arg_sumf;let p13=arg_is;let p14=arg_ie;let p15=arg_inx;let p16=arg_m;let p17=arg_n;let p18=arg_m1;let p19=arg_n1;let p20=arg_m2;let p21=arg_n2;let p22=arg_nblk;let p23=arg_nblk1;let p24=2;let p25=arg_mx;let p26=arg_nx;self.bsm2(p0,p1,p2,p3,p4,p5,p6,p7,p8,p9,p10,p11,p12,p13,p14,p15,p16,p17,p18,p19,p20,p21,p22,p23,p24,p25,p26)};
{let value=(2.0_f64).trunc();let slot=25;self.m[slot] = value;}
self.m[33]=self.m[arg_n1];self.m[34]=1.0_f64;
pc=106;continue;},106 => {if !((self.m[34]>0.0 && self.m[25]<=self.m[33]) || (self.m[34]<0.0 && self.m[25]>=self.m[33])) {pc=111;continue;}
pc=107;continue;},107 => {{let value=((((((1.0_f64) - (self.m[arg_a21]))) * (self.m[arg_x+((((1.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))) + (((self.m[arg_a21]) * (((self.m[arg_x+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (self.m[arg_f21+((((self.m[25]) - (1.0_f64))*(1.0_f64)) as usize)]))))));let slot=arg_x+((((1.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((((((1.0_f64) - (self.m[arg_a2m]))) * (self.m[arg_x+((((self.m[arg_m]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))) + (((self.m[arg_a2m]) * (((self.m[arg_x+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (self.m[arg_f2m+((((self.m[25]) - (1.0_f64))*(1.0_f64)) as usize)]))))));let slot=arg_x+((((self.m[arg_m]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[25]+=self.m[34];
pc=106;continue;},111 => {if !(((self.m[1]) == (1.0_f64))) {pc=113;continue;}
pc=112;continue;},112 => {{let value=self.m[arg_x+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[6]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=29;self.m[slot] = value;}
pc=113;continue;},113 => {{let value=(2.0_f64).trunc();let slot=8;self.m[slot] = value;}
self.m[35]=self.m[arg_m1];self.m[36]=1.0_f64;
pc=115;continue;},115 => {if !((self.m[36]>0.0 && self.m[8]<=self.m[35]) || (self.m[36]<0.0 && self.m[8]>=self.m[35])) {pc=120;continue;}
pc=116;continue;},116 => {{let value=((((((1.0_f64) - (self.m[arg_a11]))) * (self.m[arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))) + (((self.m[arg_a11]) * (((self.m[arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (self.m[arg_f11+((((self.m[8]) - (1.0_f64))*(1.0_f64)) as usize)]))))));let slot=arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((((((1.0_f64) - (self.m[arg_a1n]))) * (self.m[arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[arg_n]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))) + (((self.m[arg_a1n]) * (((self.m[arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (self.m[arg_f1n+((((self.m[8]) - (1.0_f64))*(1.0_f64)) as usize)]))))));let slot=arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[arg_n]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[8]+=self.m[36];
pc=115;continue;},120 => {if !(((self.m[1]) == (1.0_f64))) {pc=122;continue;}
pc=121;continue;},121 => {{let value=self.m[29];let slot=arg_x+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[6]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
pc=122;continue;},122 => {if !(((self.m[arg_icy]) == (1.0_f64))) {pc=130;continue;}
pc=123;continue;},123 => {{let value=(1.0_f64).trunc();let slot=25;self.m[slot] = value;}
self.m[37]=self.m[arg_n];self.m[38]=1.0_f64;
pc=125;continue;},125 => {if !((self.m[38]>0.0 && self.m[25]<=self.m[37]) || (self.m[38]<0.0 && self.m[25]>=self.m[37])) {pc=130;continue;}
pc=126;continue;},126 => {{let value=self.m[arg_x+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_x+((((1.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=self.m[arg_x+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_x+((((self.m[arg_m]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[25]+=self.m[38];
pc=125;continue;},130 => {{let value=(2.0_f64).trunc();let slot=25;self.m[slot] = value;}
self.m[39]=self.m[arg_n1];self.m[40]=1.0_f64;
pc=132;continue;},132 => {if !((self.m[40]>0.0 && self.m[25]<=self.m[39]) || (self.m[40]<0.0 && self.m[25]>=self.m[39])) {pc=139;continue;}
pc=133;continue;},133 => {{let value=((self.m[arg_bb+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_ax+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_a21]))));let slot=arg_bb+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[arg_f+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((((self.m[arg_ax+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_f21+((((self.m[25]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (self.m[arg_a21]))));let slot=arg_f+((((2.0_f64) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[arg_bb+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_cx+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_a2m]))));let slot=arg_bb+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[arg_f+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((((self.m[arg_cx+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_f2m+((((self.m[25]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (self.m[arg_a2m]))));let slot=arg_f+((((((self.m[arg_m]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[25]+=self.m[40];
pc=132;continue;},139 => {if !(((self.m[1]) == (1.0_f64))) {pc=142;continue;}
pc=140;continue;},140 => {{let value=self.m[arg_bb+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[7]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=28;self.m[slot] = value;}
{let value=self.m[arg_f+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[7]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=30;self.m[slot] = value;}
pc=142;continue;},142 => {{let value=(2.0_f64).trunc();let slot=8;self.m[slot] = value;}
self.m[41]=self.m[arg_m1];self.m[42]=1.0_f64;
pc=144;continue;},144 => {if !((self.m[42]>0.0 && self.m[8]<=self.m[41]) || (self.m[42]<0.0 && self.m[8]>=self.m[41])) {pc=151;continue;}
pc=145;continue;},145 => {{let value=((self.m[arg_bb+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_ay+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_a11]))));let slot=arg_bb+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[arg_f+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((((self.m[arg_ay+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_f11+((((self.m[8]) - (1.0_f64))*(1.0_f64)) as usize)]))) * (self.m[arg_a11]))));let slot=arg_f+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[arg_bb+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_cy+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_a1n]))));let slot=arg_bb+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=((self.m[arg_f+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((self.m[arg_cy+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (((((self.m[arg_f1n+((((self.m[8]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_a1n]))) + (((((1.0_f64) - (self.m[arg_a1n]))) * (self.m[arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[arg_n]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))))));let slot=arg_f+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[8]+=self.m[42];
pc=144;continue;},151 => {if !(((self.m[1]) == (1.0_f64))) {pc=154;continue;}
pc=152;continue;},152 => {{let value=self.m[28];let slot=arg_bb+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[7]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=self.m[30];let slot=arg_f+((((self.m[5]) - (1.0_f64))*(1.0_f64)+((self.m[7]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
pc=154;continue;},154 => {{let value=(2.0_f64).trunc();let slot=8;self.m[slot] = value;}
self.m[43]=self.m[arg_m1];self.m[44]=1.0_f64;
pc=156;continue;},156 => {if !((self.m[44]>0.0 && self.m[8]<=self.m[43]) || (self.m[44]<0.0 && self.m[8]>=self.m[43])) {pc=165;continue;}
pc=157;continue;},157 => {{let value=(2.0_f64).trunc();let slot=25;self.m[slot] = value;}
self.m[45]=self.m[arg_n1];self.m[46]=1.0_f64;
pc=159;continue;},159 => {if !((self.m[46]>0.0 && self.m[25]<=self.m[45]) || (self.m[46]<0.0 && self.m[25]>=self.m[45])) {pc=163;continue;}
pc=160;continue;},160 => {{let value=((((((((((self.m[arg_f+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_ay+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[25]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_ax+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[8]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_bb+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_cx+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[8]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_cy+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((((self.m[25]) + (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_err+((((self.m[8]) - (1.0_f64))*(1.0_f64)+((self.m[25]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[25]+=self.m[46];
pc=159;continue;},163 => {self.m[8]+=self.m[44];
pc=156;continue;},165 => {return;},166 => {return;}, _=>unreachable!()}}}

pub fn blksiz(&mut self,arg_nbsiz2:usize,arg_nblk:usize,arg_nblk1:usize,arg_n:usize,arg_a1n:usize,arg_maxsiz:usize){ let mut pc=0usize;loop {match pc {0 => {if !(((self.m[arg_nblk]) == (1.0_f64))) {pc=3;continue;}
pc=1;continue;},1 => {{let value=(((self.m[arg_n]) - (2.0_f64))).trunc();let slot=arg_nbsiz2+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=30;continue;},3 => {if !((((self.m[arg_a1n]).trunc()) == (1.0_f64))) {pc=14;continue;}
pc=4;continue;},4 => {{let value=(4.0_f64).trunc();let slot=arg_nbsiz2+((((self.m[arg_nblk]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((((((((self.m[arg_n]) - (self.m[arg_nblk]))) - (1.0_f64))) - (4.0_f64))) / (self.m[arg_nblk1]))).trunc()).trunc();let slot=47;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=48;self.m[slot] = value;}
self.m[49]=self.m[arg_nblk1];self.m[50]=1.0_f64;
pc=8;continue;},8 => {if !((self.m[50]>0.0 && self.m[48]<=self.m[49]) || (self.m[50]<0.0 && self.m[48]>=self.m[49])) {pc=12;continue;}
pc=9;continue;},9 => {{let value=(self.m[47]).trunc();let slot=arg_nbsiz2+((((self.m[48]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[48]+=self.m[50];
pc=8;continue;},12 => {{let value=(((((((((self.m[arg_n]) - (self.m[arg_nblk]))) - (1.0_f64))) - (4.0_f64))) - (((self.m[arg_nblk1]) * (self.m[47]))))).trunc();let slot=51;self.m[slot] = value;}
pc=22;continue;},14 => {{let value=((((((((self.m[arg_n]) - (self.m[arg_nblk]))) - (1.0_f64))) / (self.m[arg_nblk]))).trunc()).trunc();let slot=47;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=48;self.m[slot] = value;}
self.m[52]=self.m[arg_nblk];self.m[53]=1.0_f64;
pc=17;continue;},17 => {if !((self.m[53]>0.0 && self.m[48]<=self.m[52]) || (self.m[53]<0.0 && self.m[48]>=self.m[52])) {pc=21;continue;}
pc=18;continue;},18 => {{let value=(self.m[47]).trunc();let slot=arg_nbsiz2+((((self.m[48]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[48]+=self.m[53];
pc=17;continue;},21 => {{let value=(((((((self.m[arg_n]) - (self.m[arg_nblk]))) - (1.0_f64))) - (((self.m[arg_nblk]) * (self.m[47]))))).trunc();let slot=51;self.m[slot] = value;}
pc=22;continue;},22 => {if !(((self.m[51]) == (0.0_f64))) {pc=24;continue;}
pc=23;continue;},23 => {pc=30;continue;},24 => {{let value=(1.0_f64).trunc();let slot=48;self.m[slot] = value;}
self.m[54]=self.m[51];self.m[55]=1.0_f64;
pc=26;continue;},26 => {if !((self.m[55]>0.0 && self.m[48]<=self.m[54]) || (self.m[55]<0.0 && self.m[48]>=self.m[54])) {pc=30;continue;}
pc=27;continue;},27 => {{let value=(((self.m[arg_nbsiz2+((((self.m[48]) - (1.0_f64))*(1.0_f64)) as usize)]) + (1.0_f64))).trunc();let slot=arg_nbsiz2+((((self.m[48]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[48]+=self.m[55];
pc=26;continue;},30 => {{let value=(1.0_f64).trunc();let slot=48;self.m[slot] = value;}
self.m[56]=self.m[arg_nblk];self.m[57]=1.0_f64;
pc=32;continue;},32 => {if !((self.m[57]>0.0 && self.m[48]<=self.m[56]) || (self.m[57]<0.0 && self.m[48]>=self.m[56])) {pc=40;continue;}
pc=33;continue;},33 => {{let value=(3.0_f64).trunc();let slot=58;self.m[slot] = value;}
if !(((self.m[48]) == (1.0_f64))) {pc=36;continue;}
pc=35;continue;},35 => {{let value=(2.0_f64).trunc();let slot=58;self.m[slot] = value;}
pc=36;continue;},36 => {if !(((((self.m[arg_nbsiz2+((((self.m[48]) - (1.0_f64))*(1.0_f64)) as usize)]) + (self.m[58]))) > (self.m[arg_maxsiz]))) {pc=38;continue;}
pc=37;continue;},37 => {pc=41;continue;},38 => {self.m[48]+=self.m[57];
pc=32;continue;},40 => {pc=41;continue;},41 => {return;},42 => {return;}, _=>unreachable!()}}}

pub fn bsm1(&mut self,arg_ax:usize,arg_ay:usize,arg_bb:usize,arg_cx:usize,arg_cy:usize,arg_rinv:usize,arg_rinv1:usize,arg_rcor:usize,arg_dummy1:usize,arg_nbsiz2:usize,arg_is:usize,arg_ie:usize,arg_inx:usize,arg_m:usize,arg_n:usize,arg_m1:usize,arg_n1:usize,arg_m2:usize,arg_n2:usize,arg_nblk:usize,arg_nblk1:usize,arg_b1:usize,arg_b2:usize,arg_mx:usize,arg_nx:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(1.0_f64).trunc();let slot=59;self.m[slot] = value;}
self.m[60]=self.m[arg_m2];self.m[61]=1.0_f64;
pc=2;continue;},2 => {if !((self.m[61]>0.0 && self.m[59]<=self.m[60]) || (self.m[61]<0.0 && self.m[59]>=self.m[60])) {pc=55;continue;}
pc=3;continue;},3 => {{let value=(1.0_f64).trunc();let slot=62;self.m[slot] = value;}
self.m[63]=3.0_f64;self.m[64]=1.0_f64;
pc=5;continue;},5 => {if !((self.m[64]>0.0 && self.m[62]<=self.m[63]) || (self.m[64]<0.0 && self.m[62]>=self.m[63])) {pc=14;continue;}
pc=6;continue;},6 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[66]=self.m[arg_m];self.m[67]=1.0_f64;
pc=8;continue;},8 => {if !((self.m[67]>0.0 && self.m[65]<=self.m[66]) || (self.m[67]<0.0 && self.m[65]>=self.m[66])) {pc=12;continue;}
pc=9;continue;},9 => {{let value=0.0_f64;let slot=arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[67];
pc=8;continue;},12 => {self.m[62]+=self.m[64];
pc=5;continue;},14 => {{let value=1.0_f64;let slot=arg_rcor+((((((self.m[59]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(((self.m[arg_ie+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))).trunc();let slot=68;self.m[slot] = value;}
if !(((self.m[arg_nblk]) == (1.0_f64))) {pc=18;continue;}
pc=17;continue;},17 => {{let value=(((self.m[arg_n]) - (2.0_f64))).trunc();let slot=68;self.m[slot] = value;}
pc=18;continue;},18 => {{let value=(2.0_f64).trunc();let slot=69;self.m[slot] = value;}
self.m[70]=self.m[68];self.m[71]=1.0_f64;
pc=20;continue;},20 => {if !((self.m[71]>0.0 && self.m[69]<=self.m[70]) || (self.m[71]<0.0 && self.m[69]>=self.m[70])) {pc=36;continue;}
pc=21;continue;},21 => {{let value=(2.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[72]=self.m[arg_m1];self.m[73]=1.0_f64;
pc=23;continue;},23 => {if !((self.m[73]>0.0 && self.m[65]<=self.m[72]) || (self.m[73]<0.0 && self.m[65]>=self.m[72])) {pc=27;continue;}
pc=24;continue;},24 => {{let value=((((((((((-(self.m[arg_ax+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[69]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)])) * (self.m[arg_rcor+((((self.m[arg_inx+((((((self.m[65]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))) - (((self.m[arg_ay+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[69]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_bb+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[69]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_cx+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[69]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[arg_inx+((((((self.m[65]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) / (self.m[arg_cy+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[69]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((3.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[73];
pc=23;continue;},27 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[74]=self.m[arg_m];self.m[75]=1.0_f64;
pc=29;continue;},29 => {if !((self.m[75]>0.0 && self.m[65]<=self.m[74]) || (self.m[75]<0.0 && self.m[65]>=self.m[74])) {pc=34;continue;}
pc=30;continue;},30 => {{let value=self.m[arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=self.m[arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((3.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[75];
pc=29;continue;},34 => {self.m[69]+=self.m[71];
pc=20;continue;},36 => {if !(((self.m[arg_nblk]) == (1.0_f64))) {pc=38;continue;}
pc=37;continue;},37 => {pc=46;continue;},38 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[76]=self.m[arg_m2];self.m[77]=1.0_f64;
pc=40;continue;},40 => {if !((self.m[77]>0.0 && self.m[65]<=self.m[76]) || (self.m[77]<0.0 && self.m[65]>=self.m[76])) {pc=45;continue;}
pc=41;continue;},41 => {{let value=self.m[arg_rcor+((((((self.m[65]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rinv+((((self.m[59]) - (1.0_f64))*(1.0_f64)+((self.m[65]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=self.m[arg_rcor+((((((self.m[65]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_dummy1+((((self.m[59]) - (1.0_f64))*(1.0_f64)+((self.m[65]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[77];
pc=40;continue;},45 => {pc=53;continue;},46 => {{let value=(2.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[78]=self.m[arg_m1];self.m[79]=1.0_f64;
pc=48;continue;},48 => {if !((self.m[79]>0.0 && self.m[65]<=self.m[78]) || (self.m[79]<0.0 && self.m[65]>=self.m[78])) {pc=53;continue;}
pc=49;continue;},49 => {{let value=((((((((self.m[arg_ax+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[arg_inx+((((((self.m[65]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))) + (((self.m[arg_ay+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) + (((self.m[arg_bb+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) + (((self.m[arg_cx+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[arg_inx+((((((self.m[65]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_dummy1+((((self.m[59]) - (1.0_f64))*(1.0_f64)+((((self.m[65]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=self.m[arg_dummy1+((((self.m[59]) - (1.0_f64))*(1.0_f64)+((((self.m[65]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rinv+((((self.m[59]) - (1.0_f64))*(1.0_f64)+((((self.m[65]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[79];
pc=48;continue;},53 => {self.m[59]+=self.m[61];
pc=2;continue;},55 => {{let p0=arg_dummy1;let p1=arg_b1;let p2=arg_b2;let p3=arg_m2;self.matinv(p0,p1,p2,p3)};
if !(((self.m[arg_nblk]) == (1.0_f64))) {pc=69;continue;}
pc=57;continue;},57 => {{let value=(1.0_f64).trunc();let slot=62;self.m[slot] = value;}
self.m[80]=self.m[arg_m2];self.m[81]=1.0_f64;
pc=59;continue;},59 => {if !((self.m[81]>0.0 && self.m[62]<=self.m[80]) || (self.m[81]<0.0 && self.m[62]>=self.m[80])) {pc=68;continue;}
pc=60;continue;},60 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[82]=self.m[arg_m2];self.m[83]=1.0_f64;
pc=62;continue;},62 => {if !((self.m[83]>0.0 && self.m[65]<=self.m[82]) || (self.m[83]<0.0 && self.m[65]>=self.m[82])) {pc=66;continue;}
pc=63;continue;},63 => {{let value=self.m[arg_dummy1+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rinv+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[83];
pc=62;continue;},66 => {self.m[62]+=self.m[81];
pc=59;continue;},68 => {pc=97;continue;},69 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[84]=self.m[arg_m2];self.m[85]=1.0_f64;
pc=71;continue;},71 => {if !((self.m[85]>0.0 && self.m[65]<=self.m[84]) || (self.m[85]<0.0 && self.m[65]>=self.m[84])) {pc=86;continue;}
pc=72;continue;},72 => {{let value=(1.0_f64).trunc();let slot=62;self.m[slot] = value;}
self.m[86]=self.m[arg_m2];self.m[87]=1.0_f64;
pc=74;continue;},74 => {if !((self.m[87]>0.0 && self.m[62]<=self.m[86]) || (self.m[87]<0.0 && self.m[62]>=self.m[86])) {pc=84;continue;}
pc=75;continue;},75 => {{let value=0.0_f64;let slot=arg_rinv1+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=88;self.m[slot] = value;}
self.m[89]=self.m[arg_m2];self.m[90]=1.0_f64;
pc=78;continue;},78 => {if !((self.m[90]>0.0 && self.m[88]<=self.m[89]) || (self.m[90]<0.0 && self.m[88]>=self.m[89])) {pc=82;continue;}
pc=79;continue;},79 => {{let value=((self.m[arg_rinv1+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((self.m[arg_dummy1+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[88]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rinv+((((self.m[88]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_rinv1+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[88]+=self.m[90];
pc=78;continue;},82 => {self.m[62]+=self.m[87];
pc=74;continue;},84 => {self.m[65]+=self.m[85];
pc=71;continue;},86 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[91]=self.m[arg_m2];self.m[92]=1.0_f64;
pc=88;continue;},88 => {if !((self.m[92]>0.0 && self.m[65]<=self.m[91]) || (self.m[92]<0.0 && self.m[65]>=self.m[91])) {pc=97;continue;}
pc=89;continue;},89 => {{let value=(1.0_f64).trunc();let slot=62;self.m[slot] = value;}
self.m[93]=self.m[arg_m2];self.m[94]=1.0_f64;
pc=91;continue;},91 => {if !((self.m[94]>0.0 && self.m[62]<=self.m[93]) || (self.m[94]<0.0 && self.m[62]>=self.m[93])) {pc=95;continue;}
pc=92;continue;},92 => {{let value=self.m[arg_dummy1+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rinv+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((1.0_f64) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[62]+=self.m[94];
pc=91;continue;},95 => {self.m[65]+=self.m[92];
pc=88;continue;},97 => {if !(((self.m[arg_nblk]) == (1.0_f64))) {pc=99;continue;}
pc=98;continue;},98 => {pc=214;continue;},99 => {{let value=(2.0_f64).trunc();let slot=95;self.m[slot] = value;}
self.m[96]=self.m[arg_nblk];self.m[97]=1.0_f64;
pc=101;continue;},101 => {if !((self.m[97]>0.0 && self.m[95]<=self.m[96]) || (self.m[97]<0.0 && self.m[95]>=self.m[96])) {pc=214;continue;}
pc=102;continue;},102 => {{let value=(1.0_f64).trunc();let slot=59;self.m[slot] = value;}
self.m[98]=self.m[arg_m2];self.m[99]=1.0_f64;
pc=104;continue;},104 => {if !((self.m[99]>0.0 && self.m[59]<=self.m[98]) || (self.m[99]<0.0 && self.m[59]>=self.m[98])) {pc=170;continue;}
pc=105;continue;},105 => {{let value=(1.0_f64).trunc();let slot=62;self.m[slot] = value;}
self.m[100]=3.0_f64;self.m[101]=1.0_f64;
pc=107;continue;},107 => {if !((self.m[101]>0.0 && self.m[62]<=self.m[100]) || (self.m[101]<0.0 && self.m[62]>=self.m[100])) {pc=116;continue;}
pc=108;continue;},108 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[102]=self.m[arg_m];self.m[103]=1.0_f64;
pc=110;continue;},110 => {if !((self.m[103]>0.0 && self.m[65]<=self.m[102]) || (self.m[103]<0.0 && self.m[65]>=self.m[102])) {pc=114;continue;}
pc=111;continue;},111 => {{let value=0.0_f64;let slot=arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[103];
pc=110;continue;},114 => {self.m[62]+=self.m[101];
pc=107;continue;},116 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[104]=self.m[arg_m2];self.m[105]=1.0_f64;
pc=118;continue;},118 => {if !((self.m[105]>0.0 && self.m[65]<=self.m[104]) || (self.m[105]<0.0 && self.m[65]>=self.m[104])) {pc=122;continue;}
pc=119;continue;},119 => {{let value=self.m[arg_rinv1+((((self.m[59]) - (1.0_f64))*(1.0_f64)+((self.m[65]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((((self.m[95]) - (1.0_f64))) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rcor+((((((self.m[65]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[105];
pc=118;continue;},122 => {{let value=1.0_f64;let slot=arg_rcor+((((((self.m[59]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(self.m[arg_ie+((((((self.m[95]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]).trunc();let slot=106;self.m[slot] = value;}
{let value=(((self.m[arg_ie+((((self.m[95]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))).trunc();let slot=107;self.m[slot] = value;}
if !(((self.m[95]) < (self.m[arg_nblk]))) {pc=127;continue;}
pc=126;continue;},126 => {pc=128;continue;},127 => {{let value=(((self.m[107]) - (1.0_f64))).trunc();let slot=107;self.m[slot] = value;}
pc=128;continue;},128 => {{let value=(self.m[106]).trunc();let slot=69;self.m[slot] = value;}
self.m[108]=self.m[107];self.m[109]=1.0_f64;
pc=130;continue;},130 => {if !((self.m[109]>0.0 && self.m[69]<=self.m[108]) || (self.m[109]<0.0 && self.m[69]>=self.m[108])) {pc=146;continue;}
pc=131;continue;},131 => {{let value=(2.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[110]=self.m[arg_m1];self.m[111]=1.0_f64;
pc=133;continue;},133 => {if !((self.m[111]>0.0 && self.m[65]<=self.m[110]) || (self.m[111]<0.0 && self.m[65]>=self.m[110])) {pc=137;continue;}
pc=134;continue;},134 => {{let value=((((((((((-(self.m[arg_ax+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[69]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)])) * (self.m[arg_rcor+((((self.m[arg_inx+((((((self.m[65]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))) - (((self.m[arg_ay+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[69]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_bb+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[69]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_cx+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[69]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[arg_inx+((((((self.m[65]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) / (self.m[arg_cy+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[69]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((3.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[111];
pc=133;continue;},137 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[112]=self.m[arg_m];self.m[113]=1.0_f64;
pc=139;continue;},139 => {if !((self.m[113]>0.0 && self.m[65]<=self.m[112]) || (self.m[113]<0.0 && self.m[65]>=self.m[112])) {pc=144;continue;}
pc=140;continue;},140 => {{let value=self.m[arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=self.m[arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((3.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[113];
pc=139;continue;},144 => {self.m[69]+=self.m[109];
pc=130;continue;},146 => {if !(((self.m[95]) == (self.m[arg_nblk]))) {pc=148;continue;}
pc=147;continue;},147 => {pc=161;continue;},148 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[114]=self.m[arg_m2];self.m[115]=1.0_f64;
pc=150;continue;},150 => {if !((self.m[115]>0.0 && self.m[65]<=self.m[114]) || (self.m[115]<0.0 && self.m[65]>=self.m[114])) {pc=154;continue;}
pc=151;continue;},151 => {{let value=self.m[arg_rcor+((((((self.m[65]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rinv+((((self.m[59]) - (1.0_f64))*(1.0_f64)+((self.m[65]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((self.m[95]) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[115];
pc=150;continue;},154 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[116]=self.m[arg_m2];self.m[117]=1.0_f64;
pc=156;continue;},156 => {if !((self.m[117]>0.0 && self.m[65]<=self.m[116]) || (self.m[117]<0.0 && self.m[65]>=self.m[116])) {pc=160;continue;}
pc=157;continue;},157 => {{let value=self.m[arg_rcor+((((((self.m[65]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_dummy1+((((self.m[59]) - (1.0_f64))*(1.0_f64)+((self.m[65]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[117];
pc=156;continue;},160 => {pc=168;continue;},161 => {{let value=(2.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[118]=self.m[arg_m1];self.m[119]=1.0_f64;
pc=163;continue;},163 => {if !((self.m[119]>0.0 && self.m[65]<=self.m[118]) || (self.m[119]<0.0 && self.m[65]>=self.m[118])) {pc=168;continue;}
pc=164;continue;},164 => {{let value=((((((((self.m[arg_ax+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[arg_inx+((((((self.m[65]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))) + (((self.m[arg_ay+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) + (((self.m[arg_bb+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) + (((self.m[arg_cx+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[arg_inx+((((((self.m[65]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_dummy1+((((self.m[59]) - (1.0_f64))*(1.0_f64)+((((self.m[65]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=self.m[arg_dummy1+((((self.m[59]) - (1.0_f64))*(1.0_f64)+((((self.m[65]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rinv+((((self.m[59]) - (1.0_f64))*(1.0_f64)+((((self.m[65]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((self.m[arg_nblk]) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[119];
pc=163;continue;},168 => {self.m[59]+=self.m[99];
pc=104;continue;},170 => {{let p0=arg_dummy1;let p1=arg_b1;let p2=arg_b2;let p3=arg_m2;self.matinv(p0,p1,p2,p3)};
{let value=(1.0_f64).trunc();let slot=62;self.m[slot] = value;}
self.m[120]=self.m[arg_m2];self.m[121]=1.0_f64;
pc=173;continue;},173 => {if !((self.m[121]>0.0 && self.m[62]<=self.m[120]) || (self.m[121]<0.0 && self.m[62]>=self.m[120])) {pc=182;continue;}
pc=174;continue;},174 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[122]=self.m[arg_m2];self.m[123]=1.0_f64;
pc=176;continue;},176 => {if !((self.m[123]>0.0 && self.m[65]<=self.m[122]) || (self.m[123]<0.0 && self.m[65]>=self.m[122])) {pc=180;continue;}
pc=177;continue;},177 => {{let value=self.m[arg_dummy1+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rinv+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((self.m[arg_nblk]) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[123];
pc=176;continue;},180 => {self.m[62]+=self.m[121];
pc=173;continue;},182 => {if !(((self.m[95]) == (self.m[arg_nblk]))) {pc=184;continue;}
pc=183;continue;},183 => {pc=212;continue;},184 => {{let value=(1.0_f64).trunc();let slot=62;self.m[slot] = value;}
self.m[124]=self.m[arg_m2];self.m[125]=1.0_f64;
pc=186;continue;},186 => {if !((self.m[125]>0.0 && self.m[62]<=self.m[124]) || (self.m[125]<0.0 && self.m[62]>=self.m[124])) {pc=201;continue;}
pc=187;continue;},187 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[126]=self.m[arg_m2];self.m[127]=1.0_f64;
pc=189;continue;},189 => {if !((self.m[127]>0.0 && self.m[65]<=self.m[126]) || (self.m[127]<0.0 && self.m[65]>=self.m[126])) {pc=199;continue;}
pc=190;continue;},190 => {{let value=0.0_f64;let slot=arg_rinv1+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((self.m[95]) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=88;self.m[slot] = value;}
self.m[128]=self.m[arg_m2];self.m[129]=1.0_f64;
pc=193;continue;},193 => {if !((self.m[129]>0.0 && self.m[88]<=self.m[128]) || (self.m[129]<0.0 && self.m[88]>=self.m[128])) {pc=197;continue;}
pc=194;continue;},194 => {{let value=((self.m[arg_rinv1+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((self.m[95]) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((self.m[arg_dummy1+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[88]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rinv+((((self.m[88]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((self.m[95]) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_rinv1+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((self.m[95]) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[88]+=self.m[129];
pc=193;continue;},197 => {self.m[65]+=self.m[127];
pc=189;continue;},199 => {self.m[62]+=self.m[125];
pc=186;continue;},201 => {{let value=(1.0_f64).trunc();let slot=62;self.m[slot] = value;}
self.m[130]=self.m[arg_m2];self.m[131]=1.0_f64;
pc=203;continue;},203 => {if !((self.m[131]>0.0 && self.m[62]<=self.m[130]) || (self.m[131]<0.0 && self.m[62]>=self.m[130])) {pc=212;continue;}
pc=204;continue;},204 => {{let value=(1.0_f64).trunc();let slot=65;self.m[slot] = value;}
self.m[132]=self.m[arg_m2];self.m[133]=1.0_f64;
pc=206;continue;},206 => {if !((self.m[133]>0.0 && self.m[65]<=self.m[132]) || (self.m[133]<0.0 && self.m[65]>=self.m[132])) {pc=210;continue;}
pc=207;continue;},207 => {{let value=self.m[arg_dummy1+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rinv+((((self.m[65]) - (1.0_f64))*(1.0_f64)+((self.m[62]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((self.m[95]) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[65]+=self.m[133];
pc=206;continue;},210 => {self.m[62]+=self.m[131];
pc=203;continue;},212 => {self.m[95]+=self.m[97];
pc=101;continue;},214 => {return;},215 => {return;}, _=>unreachable!()}}}

pub fn bsm2(&mut self,arg_ax:usize,arg_ay:usize,arg_bb:usize,arg_cx:usize,arg_cy:usize,arg_rinv:usize,arg_rinv1:usize,arg_rcor:usize,arg_f:usize,arg_x:usize,arg_rtilda:usize,arg_error:usize,arg_sumf:usize,arg_is:usize,arg_ie:usize,arg_inx:usize,arg_m:usize,arg_n:usize,arg_m1:usize,arg_n1:usize,arg_m2:usize,arg_n2:usize,arg_nblk:usize,arg_nblk1:usize,arg_iout:usize,arg_mx:usize,arg_nx:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(1.0_f64).trunc();let slot=134;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=135;self.m[slot] = value;}
self.m[136]=5.0_f64;self.m[137]=1.0_f64;
pc=3;continue;},3 => {if !((self.m[137]>0.0 && self.m[135]<=self.m[136]) || (self.m[137]<0.0 && self.m[135]>=self.m[136])) {pc=236;continue;}
pc=4;continue;},4 => {if !(((self.m[arg_iout]) == (1.0_f64))) {pc=5;continue;}
pc=5;continue;},5 => {{let value=(self.m[134]).trunc();let slot=138;self.m[slot] = value;}
self.m[139]=self.m[arg_nblk];self.m[140]=1.0_f64;
pc=7;continue;},7 => {if !((self.m[140]>0.0 && self.m[138]<=self.m[139]) || (self.m[140]<0.0 && self.m[138]>=self.m[139])) {pc=100;continue;}
pc=8;continue;},8 => {{let value=(((self.m[arg_is+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]) + (1.0_f64))).trunc();let slot=141;self.m[slot] = value;}
{let value=(((self.m[arg_ie+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]) - (2.0_f64))).trunc();let slot=142;self.m[slot] = value;}
{let value=(self.m[141]).trunc();let slot=143;self.m[slot] = value;}
self.m[144]=self.m[142];self.m[145]=1.0_f64;
pc=12;continue;},12 => {if !((self.m[145]>0.0 && self.m[143]<=self.m[144]) || (self.m[145]<0.0 && self.m[143]>=self.m[144])) {pc=21;continue;}
pc=13;continue;},13 => {{let value=(2.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[147]=self.m[arg_m1];self.m[148]=1.0_f64;
pc=15;continue;},15 => {if !((self.m[148]>0.0 && self.m[146]<=self.m[147]) || (self.m[148]<0.0 && self.m[146]>=self.m[147])) {pc=19;continue;}
pc=16;continue;},16 => {{let value=((((((((((self.m[arg_f+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_ax+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_ay+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[143]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_bb+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_cx+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) / (self.m[arg_cy+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[143]) + (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[146]+=self.m[148];
pc=15;continue;},19 => {self.m[143]+=self.m[145];
pc=12;continue;},21 => {if !(((self.m[138]) == (self.m[arg_nblk]))) {pc=23;continue;}
pc=22;continue;},22 => {pc=98;continue;},23 => {{let value=(1.0_f64).trunc();let slot=149;self.m[slot] = value;}
self.m[150]=10.0_f64;self.m[151]=1.0_f64;
pc=25;continue;},25 => {if !((self.m[151]>0.0 && self.m[149]<=self.m[150]) || (self.m[151]<0.0 && self.m[149]>=self.m[150])) {pc=91;continue;}
pc=26;continue;},26 => {{let value=(((self.m[arg_ie+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))).trunc();let slot=152;self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[153]=self.m[arg_m1];self.m[154]=1.0_f64;
pc=29;continue;},29 => {if !((self.m[154]>0.0 && self.m[146]<=self.m[153]) || (self.m[154]<0.0 && self.m[146]>=self.m[153])) {pc=33;continue;}
pc=30;continue;},30 => {{let value=((self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[152]) + (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((((((((((self.m[arg_f+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_ax+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_ay+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[152]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_bb+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_cx+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) / (self.m[arg_cy+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_rtilda+((((((self.m[146]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[146]+=self.m[154];
pc=29;continue;},33 => {{let value=0.0_f64;let slot=155;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[156]=self.m[arg_m2];self.m[157]=1.0_f64;
pc=36;continue;},36 => {if !((self.m[157]>0.0 && self.m[146]<=self.m[156]) || (self.m[157]<0.0 && self.m[146]>=self.m[156])) {pc=40;continue;}
pc=37;continue;},37 => {{let value=((self.m[155]) + ((((self.m[arg_rtilda+((((self.m[146]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_cy+((((((self.m[146]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))).abs()));let slot=155;self.m[slot] = value;}
self.m[146]+=self.m[157];
pc=36;continue;},40 => {{let value=((self.m[155]) / (self.m[arg_sumf+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=158;self.m[slot] = value;}
if !(((self.m[arg_iout]) == (1.0_f64))) {pc=43;continue;}
pc=42;continue;},42 => {{let value=(((self.m[149]) - (1.0_f64))).trunc();let slot=159;self.m[slot] = value;}
pc=43;continue;},43 => {if !(((self.m[158]) <= (0.1_f64))) {pc=45;continue;}
pc=44;continue;},44 => {pc=91;continue;},45 => {{let value=(1.0_f64).trunc();let slot=143;self.m[slot] = value;}
self.m[160]=3.0_f64;self.m[161]=1.0_f64;
pc=47;continue;},47 => {if !((self.m[161]>0.0 && self.m[143]<=self.m[160]) || (self.m[161]<0.0 && self.m[143]>=self.m[160])) {pc=56;continue;}
pc=48;continue;},48 => {{let value=(1.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[162]=self.m[arg_m];self.m[163]=1.0_f64;
pc=50;continue;},50 => {if !((self.m[163]>0.0 && self.m[146]<=self.m[162]) || (self.m[163]<0.0 && self.m[146]>=self.m[162])) {pc=54;continue;}
pc=51;continue;},51 => {{let value=0.0_f64;let slot=arg_rcor+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[146]+=self.m[163];
pc=50;continue;},54 => {self.m[143]+=self.m[161];
pc=47;continue;},56 => {{let value=(1.0_f64).trunc();let slot=143;self.m[slot] = value;}
self.m[164]=self.m[arg_m2];self.m[165]=1.0_f64;
pc=58;continue;},58 => {if !((self.m[165]>0.0 && self.m[143]<=self.m[164]) || (self.m[165]<0.0 && self.m[143]>=self.m[164])) {pc=68;continue;}
pc=59;continue;},59 => {{let value=0.0_f64;let slot=arg_rcor+((((((self.m[143]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=152;self.m[slot] = value;}
self.m[166]=self.m[arg_m2];self.m[167]=1.0_f64;
pc=62;continue;},62 => {if !((self.m[167]>0.0 && self.m[152]<=self.m[166]) || (self.m[167]<0.0 && self.m[152]>=self.m[166])) {pc=66;continue;}
pc=63;continue;},63 => {{let value=((self.m[arg_rcor+((((((self.m[143]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((self.m[arg_rtilda+((((self.m[152]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_rinv+((((self.m[152]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((self.m[138]) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_rcor+((((((self.m[143]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[152]+=self.m[167];
pc=62;continue;},66 => {self.m[143]+=self.m[165];
pc=58;continue;},68 => {if !(((self.m[138]) == (1.0_f64))) {pc=70;continue;}
pc=69;continue;},69 => {pc=88;continue;},70 => {{let value=(2.0_f64).trunc();let slot=143;self.m[slot] = value;}
self.m[168]=self.m[arg_m1];self.m[169]=1.0_f64;
pc=72;continue;},72 => {if !((self.m[169]>0.0 && self.m[143]<=self.m[168]) || (self.m[169]<0.0 && self.m[143]>=self.m[168])) {pc=82;continue;}
pc=73;continue;},73 => {{let value=0.0_f64;let slot=arg_rcor+((((self.m[143]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=170;self.m[slot] = value;}
self.m[171]=self.m[arg_m1];self.m[172]=1.0_f64;
pc=76;continue;},76 => {if !((self.m[172]>0.0 && self.m[170]<=self.m[171]) || (self.m[172]<0.0 && self.m[170]>=self.m[171])) {pc=80;continue;}
pc=77;continue;},77 => {{let value=((self.m[arg_rcor+((((self.m[143]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((self.m[arg_rcor+((((self.m[170]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rinv1+((((((self.m[170]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((((self.m[143]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((((self.m[138]) - (1.0_f64))) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_rcor+((((self.m[143]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[170]+=self.m[172];
pc=76;continue;},80 => {self.m[143]+=self.m[169];
pc=72;continue;},82 => {{let value=(2.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[173]=self.m[arg_m1];self.m[174]=1.0_f64;
pc=84;continue;},84 => {if !((self.m[174]>0.0 && self.m[146]<=self.m[173]) || (self.m[174]<0.0 && self.m[146]>=self.m[173])) {pc=88;continue;}
pc=85;continue;},85 => {{let value=((self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[arg_is+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (self.m[arg_rcor+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[arg_is+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[146]+=self.m[174];
pc=84;continue;},88 => {{let p0=arg_ax;let p1=arg_ay;let p2=arg_bb;let p3=arg_cx;let p4=arg_cy;let p5=arg_x;let p6=arg_rcor;let p7=arg_is+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize);let p8=arg_ie+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize);let p9=138;let p10=arg_inx;let p11=arg_m;let p12=arg_n;let p13=arg_m1;let p14=arg_n1;let p15=arg_m2;let p16=arg_n2;let p17=arg_nblk;let p18=arg_nblk1;let p19=arg_mx;let p20=arg_nx;self.bsm3(p0,p1,p2,p3,p4,p5,p6,p7,p8,p9,p10,p11,p12,p13,p14,p15,p16,p17,p18,p19,p20)};
self.m[149]+=self.m[151];
pc=25;continue;},91 => {{let value=(((self.m[arg_ie+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))).trunc();let slot=152;self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[175]=self.m[arg_m1];self.m[176]=1.0_f64;
pc=94;continue;},94 => {if !((self.m[176]>0.0 && self.m[146]<=self.m[175]) || (self.m[176]<0.0 && self.m[146]>=self.m[175])) {pc=98;continue;}
pc=95;continue;},95 => {{let value=((((((((((self.m[arg_f+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_ax+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_ay+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[152]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_bb+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_cx+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) / (self.m[arg_cy+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[152]) + (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[146]+=self.m[176];
pc=94;continue;},98 => {self.m[138]+=self.m[140];
pc=7;continue;},100 => {if !(((self.m[arg_iout]) == (1.0_f64))) {pc=101;continue;}
pc=101;continue;},101 => {{let value=(1.0_f64).trunc();let slot=177;self.m[slot] = value;}
self.m[178]=self.m[arg_nblk];self.m[179]=1.0_f64;
pc=103;continue;},103 => {if !((self.m[179]>0.0 && self.m[177]<=self.m[178]) || (self.m[179]<0.0 && self.m[177]>=self.m[178])) {pc=204;continue;}
pc=104;continue;},104 => {{let value=(((((self.m[arg_nblk]) - (self.m[177]))) + (1.0_f64))).trunc();let slot=138;self.m[slot] = value;}
{let value=(((self.m[arg_is+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]) + (1.0_f64))).trunc();let slot=141;self.m[slot] = value;}
{let value=(((self.m[arg_ie+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]) - (2.0_f64))).trunc();let slot=142;self.m[slot] = value;}
{let value=(self.m[142]).trunc();let slot=143;self.m[slot] = value;}
if !(((self.m[138]) == (self.m[arg_nblk]))) {pc=110;continue;}
pc=109;continue;},109 => {pc=116;continue;},110 => {{let value=(2.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[180]=self.m[arg_m1];self.m[181]=1.0_f64;
pc=112;continue;},112 => {if !((self.m[181]>0.0 && self.m[146]<=self.m[180]) || (self.m[181]<0.0 && self.m[146]>=self.m[180])) {pc=116;continue;}
pc=113;continue;},113 => {{let value=((((((((((self.m[arg_f+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_ax+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_ay+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[143]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_bb+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_cx+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) / (self.m[arg_cy+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[143]) + (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[146]+=self.m[181];
pc=112;continue;},116 => {{let value=(1.0_f64).trunc();let slot=149;self.m[slot] = value;}
self.m[182]=20.0_f64;self.m[183]=1.0_f64;
pc=118;continue;},118 => {if !((self.m[183]>0.0 && self.m[149]<=self.m[182]) || (self.m[183]<0.0 && self.m[149]>=self.m[182])) {pc=202;continue;}
pc=119;continue;},119 => {if !(((self.m[138]) == (self.m[arg_nblk]))) {pc=121;continue;}
pc=120;continue;},120 => {pc=129;continue;},121 => {{let value=(((self.m[arg_ie+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))).trunc();let slot=152;self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[184]=self.m[arg_m1];self.m[185]=1.0_f64;
pc=124;continue;},124 => {if !((self.m[185]>0.0 && self.m[146]<=self.m[184]) || (self.m[185]<0.0 && self.m[146]>=self.m[184])) {pc=128;continue;}
pc=125;continue;},125 => {{let value=((self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[152]) + (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((((((((((self.m[arg_f+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_ax+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_ay+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[152]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_bb+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_cx+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) / (self.m[arg_cy+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_rtilda+((((((self.m[146]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[146]+=self.m[185];
pc=124;continue;},128 => {pc=135;continue;},129 => {{let value=(2.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[186]=self.m[arg_m1];self.m[187]=1.0_f64;
pc=131;continue;},131 => {if !((self.m[187]>0.0 && self.m[146]<=self.m[186]) || (self.m[187]<0.0 && self.m[146]>=self.m[186])) {pc=135;continue;}
pc=132;continue;},132 => {{let value=((self.m[arg_f+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((((((((self.m[arg_ax+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))) + (((self.m[arg_ay+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (2.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) + (((self.m[arg_bb+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) + (((self.m[arg_cx+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_n]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))));let slot=arg_rtilda+((((((self.m[146]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[146]+=self.m[187];
pc=131;continue;},135 => {{let value=0.0_f64;let slot=155;self.m[slot] = value;}
if !(((self.m[138]) == (self.m[arg_nblk]))) {pc=138;continue;}
pc=137;continue;},137 => {pc=145;continue;},138 => {{let value=(1.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[188]=self.m[arg_m2];self.m[189]=1.0_f64;
pc=140;continue;},140 => {if !((self.m[189]>0.0 && self.m[146]<=self.m[188]) || (self.m[189]<0.0 && self.m[146]>=self.m[188])) {pc=144;continue;}
pc=141;continue;},141 => {{let value=((self.m[155]) + ((((self.m[arg_rtilda+((((self.m[146]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_cy+((((((self.m[146]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))).abs()));let slot=155;self.m[slot] = value;}
self.m[146]+=self.m[189];
pc=140;continue;},144 => {pc=151;continue;},145 => {{let value=(1.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[190]=self.m[arg_m2];self.m[191]=1.0_f64;
pc=147;continue;},147 => {if !((self.m[191]>0.0 && self.m[146]<=self.m[190]) || (self.m[191]<0.0 && self.m[146]>=self.m[190])) {pc=151;continue;}
pc=148;continue;},148 => {{let value=((self.m[155]) + ((self.m[arg_rtilda+((((self.m[146]) - (1.0_f64))*(1.0_f64)) as usize)]).abs()));let slot=155;self.m[slot] = value;}
self.m[146]+=self.m[191];
pc=147;continue;},151 => {{let value=((self.m[155]) / (self.m[arg_sumf+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=158;self.m[slot] = value;}
if !(((self.m[arg_iout]) == (1.0_f64))) {pc=154;continue;}
pc=153;continue;},153 => {{let value=(((self.m[149]) - (1.0_f64))).trunc();let slot=159;self.m[slot] = value;}
pc=154;continue;},154 => {if !(((self.m[158]) <= (self.m[arg_error]))) {pc=156;continue;}
pc=155;continue;},155 => {pc=202;continue;},156 => {{let value=(1.0_f64).trunc();let slot=143;self.m[slot] = value;}
self.m[192]=3.0_f64;self.m[193]=1.0_f64;
pc=158;continue;},158 => {if !((self.m[193]>0.0 && self.m[143]<=self.m[192]) || (self.m[193]<0.0 && self.m[143]>=self.m[192])) {pc=167;continue;}
pc=159;continue;},159 => {{let value=(1.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[194]=self.m[arg_m];self.m[195]=1.0_f64;
pc=161;continue;},161 => {if !((self.m[195]>0.0 && self.m[146]<=self.m[194]) || (self.m[195]<0.0 && self.m[146]>=self.m[194])) {pc=165;continue;}
pc=162;continue;},162 => {{let value=0.0_f64;let slot=arg_rcor+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[146]+=self.m[195];
pc=161;continue;},165 => {self.m[143]+=self.m[193];
pc=158;continue;},167 => {{let value=(1.0_f64).trunc();let slot=143;self.m[slot] = value;}
self.m[196]=self.m[arg_m2];self.m[197]=1.0_f64;
pc=169;continue;},169 => {if !((self.m[197]>0.0 && self.m[143]<=self.m[196]) || (self.m[197]<0.0 && self.m[143]>=self.m[196])) {pc=179;continue;}
pc=170;continue;},170 => {{let value=0.0_f64;let slot=arg_rcor+((((((self.m[143]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=152;self.m[slot] = value;}
self.m[198]=self.m[arg_m2];self.m[199]=1.0_f64;
pc=173;continue;},173 => {if !((self.m[199]>0.0 && self.m[152]<=self.m[198]) || (self.m[199]<0.0 && self.m[152]>=self.m[198])) {pc=177;continue;}
pc=174;continue;},174 => {{let value=((self.m[arg_rcor+((((((self.m[143]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((self.m[arg_rtilda+((((self.m[152]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_rinv+((((self.m[152]) - (1.0_f64))*(1.0_f64)+((self.m[143]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((self.m[138]) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_rcor+((((((self.m[143]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[152]+=self.m[199];
pc=173;continue;},177 => {self.m[143]+=self.m[197];
pc=169;continue;},179 => {if !(((self.m[138]) == (1.0_f64))) {pc=181;continue;}
pc=180;continue;},180 => {pc=199;continue;},181 => {{let value=(2.0_f64).trunc();let slot=143;self.m[slot] = value;}
self.m[200]=self.m[arg_m1];self.m[201]=1.0_f64;
pc=183;continue;},183 => {if !((self.m[201]>0.0 && self.m[143]<=self.m[200]) || (self.m[201]<0.0 && self.m[143]>=self.m[200])) {pc=193;continue;}
pc=184;continue;},184 => {{let value=0.0_f64;let slot=arg_rcor+((((self.m[143]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=170;self.m[slot] = value;}
self.m[202]=self.m[arg_m1];self.m[203]=1.0_f64;
pc=187;continue;},187 => {if !((self.m[203]>0.0 && self.m[170]<=self.m[202]) || (self.m[203]<0.0 && self.m[170]>=self.m[202])) {pc=191;continue;}
pc=188;continue;},188 => {{let value=((self.m[arg_rcor+((((self.m[143]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (((self.m[arg_rcor+((((self.m[170]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rinv1+((((((self.m[170]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)+((((self.m[143]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))+((((self.m[138]) - (1.0_f64))) - (1.0_f64))*(((1.0_f64)*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))*(((((self.m[arg_m2]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_rcor+((((self.m[143]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[170]+=self.m[203];
pc=187;continue;},191 => {self.m[143]+=self.m[201];
pc=183;continue;},193 => {{let value=(2.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[204]=self.m[arg_m1];self.m[205]=1.0_f64;
pc=195;continue;},195 => {if !((self.m[205]>0.0 && self.m[146]<=self.m[204]) || (self.m[205]<0.0 && self.m[146]>=self.m[204])) {pc=199;continue;}
pc=196;continue;},196 => {{let value=((self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[arg_is+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (self.m[arg_rcor+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[arg_is+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[146]+=self.m[205];
pc=195;continue;},199 => {{let p0=arg_ax;let p1=arg_ay;let p2=arg_bb;let p3=arg_cx;let p4=arg_cy;let p5=arg_x;let p6=arg_rcor;let p7=arg_is+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize);let p8=arg_ie+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize);let p9=138;let p10=arg_inx;let p11=arg_m;let p12=arg_n;let p13=arg_m1;let p14=arg_n1;let p15=arg_m2;let p16=arg_n2;let p17=arg_nblk;let p18=arg_nblk1;let p19=arg_mx;let p20=arg_nx;self.bsm3(p0,p1,p2,p3,p4,p5,p6,p7,p8,p9,p10,p11,p12,p13,p14,p15,p16,p17,p18,p19,p20)};
self.m[149]+=self.m[183];
pc=118;continue;},202 => {self.m[177]+=self.m[179];
pc=103;continue;},204 => {if !(((self.m[arg_iout]) == (1.0_f64))) {pc=205;continue;}
pc=205;continue;},205 => {{let value=0.0_f64;let slot=206;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=138;self.m[slot] = value;}
self.m[207]=self.m[arg_nblk];self.m[208]=1.0_f64;
pc=208;continue;},208 => {if !((self.m[208]>0.0 && self.m[138]<=self.m[207]) || (self.m[208]<0.0 && self.m[138]>=self.m[207])) {pc=231;continue;}
pc=209;continue;},209 => {{let value=(((self.m[arg_is+((((self.m[138]) - (1.0_f64))*(1.0_f64)) as usize)]) + (1.0_f64))).trunc();let slot=152;self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[209]=self.m[arg_m1];self.m[210]=1.0_f64;
pc=212;continue;},212 => {if !((self.m[210]>0.0 && self.m[146]<=self.m[209]) || (self.m[210]<0.0 && self.m[146]>=self.m[209])) {pc=216;continue;}
pc=213;continue;},213 => {{let value=((self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[152]) + (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((((((((((self.m[arg_f+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_ax+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_ay+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((((self.m[152]) - (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_bb+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_cx+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_x+((((self.m[arg_inx+((((((self.m[146]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) / (self.m[arg_cy+((((self.m[146]) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))));let slot=arg_rtilda+((((((self.m[146]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[146]+=self.m[210];
pc=212;continue;},216 => {{let value=0.0_f64;let slot=155;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=146;self.m[slot] = value;}
self.m[211]=self.m[arg_m2];self.m[212]=1.0_f64;
pc=219;continue;},219 => {if !((self.m[212]>0.0 && self.m[146]<=self.m[211]) || (self.m[212]<0.0 && self.m[146]>=self.m[211])) {pc=223;continue;}
pc=220;continue;},220 => {{let value=((self.m[155]) + ((((self.m[arg_rtilda+((((self.m[146]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_cy+((((((self.m[146]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)+((self.m[152]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]))).abs()));let slot=155;self.m[slot] = value;}
self.m[146]+=self.m[212];
pc=219;continue;},223 => {if !(((self.m[138]) != (1.0_f64))) {pc=225;continue;}
pc=224;continue;},224 => {{let value=((self.m[155]) / (self.m[arg_sumf+((((((self.m[138]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=158;self.m[slot] = value;}
pc=225;continue;},225 => {if !(((self.m[138]) == (1.0_f64))) {pc=227;continue;}
pc=226;continue;},226 => {{let value=((self.m[155]) / (self.m[arg_sumf+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=158;self.m[slot] = value;}
pc=227;continue;},227 => {{let value=(self.m[206]).max(self.m[158]);let slot=206;self.m[slot] = value;}
if !(((self.m[arg_iout]) == (1.0_f64))) {pc=229;continue;}
pc=229;continue;},229 => {self.m[138]+=self.m[208];
pc=208;continue;},231 => {if !(((self.m[206]) <= (self.m[arg_error]))) {pc=233;continue;}
pc=232;continue;},232 => {pc=236;continue;},233 => {{let value=(2.0_f64).trunc();let slot=134;self.m[slot] = value;}
self.m[135]+=self.m[137];
pc=3;continue;},236 => {return;},237 => {return;}, _=>unreachable!()}}}

pub fn bsm3(&mut self,arg_ax:usize,arg_ay:usize,arg_bb:usize,arg_cx:usize,arg_cy:usize,arg_x:usize,arg_rcor:usize,arg_is:usize,arg_ie:usize,arg_nb:usize,arg_inx:usize,arg_m:usize,arg_n:usize,arg_m1:usize,arg_n1:usize,arg_m2:usize,arg_n2:usize,arg_nblk:usize,arg_nblk1:usize,arg_mx:usize,arg_nx:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(2.0_f64).trunc();let slot=213;self.m[slot] = value;}
self.m[214]=self.m[arg_m1];self.m[215]=1.0_f64;
pc=2;continue;},2 => {if !((self.m[215]>0.0 && self.m[213]<=self.m[214]) || (self.m[215]<0.0 && self.m[213]>=self.m[214])) {pc=6;continue;}
pc=3;continue;},3 => {{let value=((self.m[arg_x+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_is]) + (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (self.m[arg_rcor+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_x+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((((self.m[arg_is]) + (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[213]+=self.m[215];
pc=2;continue;},6 => {{let value=(((self.m[arg_is]) + (1.0_f64))).trunc();let slot=216;self.m[slot] = value;}
{let value=(((self.m[arg_ie]) - (2.0_f64))).trunc();let slot=217;self.m[slot] = value;}
{let value=(self.m[216]).trunc();let slot=218;self.m[slot] = value;}
self.m[219]=self.m[217];self.m[220]=1.0_f64;
pc=10;continue;},10 => {if !((self.m[220]>0.0 && self.m[218]<=self.m[219]) || (self.m[220]<0.0 && self.m[218]>=self.m[219])) {pc=27;continue;}
pc=11;continue;},11 => {{let value=(2.0_f64).trunc();let slot=213;self.m[slot] = value;}
self.m[221]=self.m[arg_m1];self.m[222]=1.0_f64;
pc=13;continue;},13 => {if !((self.m[222]>0.0 && self.m[213]<=self.m[221]) || (self.m[222]<0.0 && self.m[213]>=self.m[221])) {pc=17;continue;}
pc=14;continue;},14 => {{let value=((((((((((-(self.m[arg_ax+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((self.m[218]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)])) * (self.m[arg_rcor+((((self.m[arg_inx+((((((self.m[213]) - (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))) - (((self.m[arg_ay+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((self.m[218]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_bb+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((self.m[218]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) - (((self.m[arg_cx+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((self.m[218]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_rcor+((((self.m[arg_inx+((((((self.m[213]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]))))) / (self.m[arg_cy+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((self.m[218]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_rcor+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((3.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[213]+=self.m[222];
pc=13;continue;},17 => {{let value=(2.0_f64).trunc();let slot=213;self.m[slot] = value;}
self.m[223]=self.m[arg_m1];self.m[224]=1.0_f64;
pc=19;continue;},19 => {if !((self.m[224]>0.0 && self.m[213]<=self.m[223]) || (self.m[224]<0.0 && self.m[213]>=self.m[223])) {pc=25;continue;}
pc=20;continue;},20 => {{let value=((self.m[arg_x+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((((self.m[218]) + (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize)]) + (self.m[arg_rcor+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((3.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_x+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((((self.m[218]) + (1.0_f64))) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_mx]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=self.m[arg_rcor+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rcor+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((1.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=self.m[arg_rcor+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((3.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_rcor+((((self.m[213]) - (1.0_f64))*(1.0_f64)+((2.0_f64) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[213]+=self.m[224];
pc=19;continue;},25 => {self.m[218]+=self.m[220];
pc=10;continue;},27 => {return;},28 => {return;}, _=>unreachable!()}}}

pub fn matinv(&mut self,arg_b:usize,arg_b1:usize,arg_b2:usize,arg_m:usize){ let mut pc=0usize;loop {match pc {0 => {{let value=(((self.m[arg_m]) - (1.0_f64))).trunc();let slot=225;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=226;self.m[slot] = value;}
self.m[227]=self.m[225];self.m[228]=1.0_f64;
pc=3;continue;},3 => {if !((self.m[228]>0.0 && self.m[226]<=self.m[227]) || (self.m[228]<0.0 && self.m[226]>=self.m[227])) {pc=44;continue;}
pc=4;continue;},4 => {{let value=((1.0_f64) / (self.m[arg_b+((((self.m[226]) - (1.0_f64))*(1.0_f64)+((self.m[226]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_b1+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=1.0_f64;let slot=arg_b+((((self.m[226]) - (1.0_f64))*(1.0_f64)+((self.m[226]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=229;self.m[slot] = value;}
self.m[230]=self.m[arg_m];self.m[231]=1.0_f64;
pc=8;continue;},8 => {if !((self.m[231]>0.0 && self.m[229]<=self.m[230]) || (self.m[231]<0.0 && self.m[229]>=self.m[230])) {pc=12;continue;}
pc=9;continue;},9 => {{let value=((self.m[arg_b+((((self.m[226]) - (1.0_f64))*(1.0_f64)+((self.m[229]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_b1+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=arg_b+((((self.m[226]) - (1.0_f64))*(1.0_f64)+((self.m[229]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[229]+=self.m[231];
pc=8;continue;},12 => {{let value=(((self.m[226]) + (1.0_f64))).trunc();let slot=232;self.m[slot] = value;}
{let value=(self.m[232]).trunc();let slot=233;self.m[slot] = value;}
self.m[234]=self.m[arg_m];self.m[235]=1.0_f64;
pc=15;continue;},15 => {if !((self.m[235]>0.0 && self.m[233]<=self.m[234]) || (self.m[235]<0.0 && self.m[233]>=self.m[234])) {pc=19;continue;}
pc=16;continue;},16 => {{let value=self.m[arg_b+((((self.m[233]) - (1.0_f64))*(1.0_f64)+((self.m[226]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_b1+((((self.m[233]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[233]+=self.m[235];
pc=15;continue;},19 => {{let value=(self.m[232]).trunc();let slot=233;self.m[slot] = value;}
self.m[236]=self.m[arg_m];self.m[237]=1.0_f64;
pc=21;continue;},21 => {if !((self.m[237]>0.0 && self.m[233]<=self.m[236]) || (self.m[237]<0.0 && self.m[233]>=self.m[236])) {pc=25;continue;}
pc=22;continue;},22 => {{let value=0.0_f64;let slot=arg_b+((((self.m[233]) - (1.0_f64))*(1.0_f64)+((self.m[226]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[233]+=self.m[237];
pc=21;continue;},25 => {{let value=(1.0_f64).trunc();let slot=229;self.m[slot] = value;}
self.m[238]=self.m[arg_m];self.m[239]=1.0_f64;
pc=27;continue;},27 => {if !((self.m[239]>0.0 && self.m[229]<=self.m[238]) || (self.m[239]<0.0 && self.m[229]>=self.m[238])) {pc=31;continue;}
pc=28;continue;},28 => {{let value=self.m[arg_b+((((self.m[226]) - (1.0_f64))*(1.0_f64)+((self.m[229]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_b2+((((self.m[229]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[229]+=self.m[239];
pc=27;continue;},31 => {{let value=(self.m[232]).trunc();let slot=233;self.m[slot] = value;}
self.m[240]=self.m[arg_m];self.m[241]=1.0_f64;
pc=33;continue;},33 => {if !((self.m[241]>0.0 && self.m[233]<=self.m[240]) || (self.m[241]<0.0 && self.m[233]>=self.m[240])) {pc=42;continue;}
pc=34;continue;},34 => {{let value=(1.0_f64).trunc();let slot=229;self.m[slot] = value;}
self.m[242]=self.m[arg_m];self.m[243]=1.0_f64;
pc=36;continue;},36 => {if !((self.m[243]>0.0 && self.m[229]<=self.m[242]) || (self.m[243]<0.0 && self.m[229]>=self.m[242])) {pc=40;continue;}
pc=37;continue;},37 => {{let value=((self.m[arg_b+((((self.m[233]) - (1.0_f64))*(1.0_f64)+((self.m[229]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_b1+((((self.m[233]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_b2+((((self.m[229]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_b+((((self.m[233]) - (1.0_f64))*(1.0_f64)+((self.m[229]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[229]+=self.m[243];
pc=36;continue;},40 => {self.m[233]+=self.m[241];
pc=33;continue;},42 => {self.m[226]+=self.m[228];
pc=3;continue;},44 => {{let value=((1.0_f64) / (self.m[arg_b+((((self.m[arg_m]) - (1.0_f64))*(1.0_f64)+((self.m[arg_m]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]));let slot=arg_b1+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=1.0_f64;let slot=arg_b+((((self.m[arg_m]) - (1.0_f64))*(1.0_f64)+((self.m[arg_m]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=229;self.m[slot] = value;}
self.m[244]=self.m[arg_m];self.m[245]=1.0_f64;
pc=48;continue;},48 => {if !((self.m[245]>0.0 && self.m[229]<=self.m[244]) || (self.m[245]<0.0 && self.m[229]>=self.m[244])) {pc=52;continue;}
pc=49;continue;},49 => {{let value=((self.m[arg_b+((((self.m[arg_m]) - (1.0_f64))*(1.0_f64)+((self.m[229]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]) * (self.m[arg_b1+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=arg_b+((((self.m[arg_m]) - (1.0_f64))*(1.0_f64)+((self.m[229]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[229]+=self.m[245];
pc=48;continue;},52 => {{let value=(2.0_f64).trunc();let slot=226;self.m[slot] = value;}
self.m[246]=self.m[arg_m];self.m[247]=1.0_f64;
pc=54;continue;},54 => {if !((self.m[247]>0.0 && self.m[226]<=self.m[246]) || (self.m[247]<0.0 && self.m[226]>=self.m[246])) {pc=88;continue;}
pc=55;continue;},55 => {{let value=(1.0_f64).trunc();let slot=248;self.m[slot] = value;}
self.m[249]=self.m[226];self.m[250]=1.0_f64;
pc=57;continue;},57 => {if !((self.m[250]>0.0 && self.m[248]<=self.m[249]) || (self.m[250]<0.0 && self.m[248]>=self.m[249])) {pc=61;continue;}
pc=58;continue;},58 => {{let value=self.m[arg_b+((((self.m[248]) - (1.0_f64))*(1.0_f64)+((self.m[226]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_b1+((((self.m[248]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[248]+=self.m[250];
pc=57;continue;},61 => {{let value=(((self.m[226]) - (1.0_f64))).trunc();let slot=251;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=248;self.m[slot] = value;}
self.m[252]=self.m[251];self.m[253]=1.0_f64;
pc=64;continue;},64 => {if !((self.m[253]>0.0 && self.m[248]<=self.m[252]) || (self.m[253]<0.0 && self.m[248]>=self.m[252])) {pc=68;continue;}
pc=65;continue;},65 => {{let value=0.0_f64;let slot=arg_b+((((self.m[248]) - (1.0_f64))*(1.0_f64)+((self.m[226]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[248]+=self.m[253];
pc=64;continue;},68 => {{let value=(1.0_f64).trunc();let slot=229;self.m[slot] = value;}
self.m[254]=self.m[arg_m];self.m[255]=1.0_f64;
pc=70;continue;},70 => {if !((self.m[255]>0.0 && self.m[229]<=self.m[254]) || (self.m[255]<0.0 && self.m[229]>=self.m[254])) {pc=74;continue;}
pc=71;continue;},71 => {{let value=self.m[arg_b+((((self.m[226]) - (1.0_f64))*(1.0_f64)+((self.m[229]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)];let slot=arg_b2+((((self.m[229]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[229]+=self.m[255];
pc=70;continue;},74 => {{let value=(((self.m[226]) - (1.0_f64))).trunc();let slot=251;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=248;self.m[slot] = value;}
self.m[256]=self.m[251];self.m[257]=1.0_f64;
pc=77;continue;},77 => {if !((self.m[257]>0.0 && self.m[248]<=self.m[256]) || (self.m[257]<0.0 && self.m[248]>=self.m[256])) {pc=86;continue;}
pc=78;continue;},78 => {{let value=(1.0_f64).trunc();let slot=229;self.m[slot] = value;}
self.m[258]=self.m[arg_m];self.m[259]=1.0_f64;
pc=80;continue;},80 => {if !((self.m[259]>0.0 && self.m[229]<=self.m[258]) || (self.m[259]<0.0 && self.m[229]>=self.m[258])) {pc=84;continue;}
pc=81;continue;},81 => {{let value=((self.m[arg_b+((((self.m[248]) - (1.0_f64))*(1.0_f64)+((self.m[229]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize)]) - (((self.m[arg_b1+((((self.m[248]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[arg_b2+((((self.m[229]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_b+((((self.m[248]) - (1.0_f64))*(1.0_f64)+((self.m[229]) - (1.0_f64))*((1.0_f64)*(((((self.m[arg_m]) - (1.0_f64))) + (1.0_f64))))) as usize);self.m[slot] = value;}
self.m[229]+=self.m[259];
pc=80;continue;},84 => {self.m[248]+=self.m[257];
pc=77;continue;},86 => {self.m[226]+=self.m[247];
pc=54;continue;},88 => {return;},89 => {return;}, _=>unreachable!()}}}
}
