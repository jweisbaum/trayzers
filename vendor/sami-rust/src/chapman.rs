// Generated from SAMI2 Chapman routines; see tools/port_chapman.py.
#![allow(unused_parens,unused_variables,unused_mut,unreachable_code,dead_code,clippy::all)]
#[derive(Clone)] pub struct Chapman {m:Vec<f64>}
impl Default for Chapman {fn default()->Self{Self::new()}}
impl Chapman{
pub fn new()->Self{let mut m=vec![0.;432];m[4]=14175.0;m[5]=23552.0;m[6]=-3712.0;m[7]=41984.0;m[8]=-18160.0;m[9]=41984.0;m[10]=-3712.0;m[11]=23552.0;m[12]=7912.0;m[13]=14175.0;m[14]=23552.0;m[15]=-3712.0;m[16]=41984.0;m[17]=-18160.0;m[18]=41984.0;m[19]=-3712.0;m[20]=23552.0;m[21]=7912.0;m[22]=1.0;m[23]=0.24999985;m[24]=0.01562519;m[25]=0.00043393973;m[26]=6.8012343e-06;m[27]=6.5601736e-08;m[28]=5.9239791e-10;m[29]=0.39894228;m[30]=0.0498222;m[31]=0.031685484;m[32]=-0.083090918;m[33]=1.8119815;m[34]=-15.259477;m[35]=73.292025;m[36]=-171.82223;m[37]=153.44533;m[38]=1.0;m[39]=0.24999985;m[40]=0.01562519;m[41]=0.00043393973;m[42]=6.8012343e-06;m[43]=6.5601736e-08;m[44]=5.9239791e-10;m[45]=0.11593152;m[46]=0.27898274;m[47]=0.025249154;m[48]=0.00084587629;m[49]=1.4975897e-05;m[50]=1.5045213e-07;m[51]=2.2172596e-09;m[52]=1.2533141;m[53]=-0.15664716;m[54]=0.08758272;m[55]=-0.08499568;m[56]=0.09405952;m[57]=-0.0804928;m[58]=0.03405312;m[59]=0.5;m[60]=0.062499978;m[61]=0.0026041897;m[62]=5.4244512e-05;m[63]=6.7986797e-07;m[64]=5.4830314e-09;m[65]=4.1909957e-11;m[66]=0.39894228;m[67]=-0.1495509;m[68]=-0.050908781;m[69]=0.086379434;m[70]=-2.0399403;m[71]=16.929962;m[72]=-80.516146;m[73]=186.42422;m[74]=-164.27082;m[75]=1.0;m[76]=0.03860786;m[77]=-0.042049112;m[78]=-0.0028370152;m[79]=-7.4976641e-05;m[80]=-1.0781641e-06;m[81]=-1.144043e-08;m[82]=1.25331414;m[83]=0.46997238;m[84]=-0.1462248;m[85]=0.12034144;m[86]=-0.12485648;m[87]=0.10419648;m[88]=-0.0436768;m[89]=1.0;m[90]=8.5733287401;m[91]=18.059016973;m[92]=8.6347608925;m[93]=0.2677737343;m[94]=1.0;m[95]=9.5733223454;m[96]=25.6329561486;m[97]=21.0996530827;m[98]=3.9584969228;m[99]=1.0;m[100]=-0.25;m[101]=0.0555555556;m[102]=-0.010416666667;m[103]=0.0016666666667;m[104]=-0.00023148148148;m[105]=2.8344671202e-05;m[106]=-3.1001984127e-06;m[107]=3.0619243582e-07;m[108]=-2.7557319224e-08;Self{m}}
fn atm_chapman(&mut self,arg_x:usize,arg_chi0:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {{let value={self.m[110] = self.m[arg_x];let p0=110;self.m[111] = self.m[arg_chi0];let p1=111;self.atm8_chapman(p0,p1)};let slot=109;self.m[slot] = value;}
return self.m[109];},2 => {return self.m[109];}, _=>unreachable!()}}}

fn atm8_chapman(&mut self,arg_x:usize,arg_chi0:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {if !(((((((self.m[arg_x]) <= (0.0_f64))) || (((self.m[arg_chi0]) <= (0.0_f64))))) || (((self.m[arg_chi0]) >= (180.0_f64))))) {pc=3;continue;}
pc=1;continue;},1 => {{let value=1.0_f64;let slot=112;self.m[slot] = value;}
return self.m[112];},3 => {if !(((self.m[arg_chi0]) > (90.0_f64))) {pc=6;continue;}
pc=4;continue;},4 => {{let value=((180.0_f64) - (self.m[arg_chi0]));let slot=113;self.m[slot] = value;}
pc=7;continue;},6 => {{let value=self.m[arg_chi0];let slot=113;self.m[slot] = value;}
pc=7;continue;},7 => {if !(((self.m[arg_x]) < (36.0_f64))) {pc=10;continue;}
pc=8;continue;},8 => {{let value={let p0=arg_x;let p1=113;self.atm8_chap_deq(p0,p1)};let slot=112;self.m[slot] = value;}
pc=11;continue;},10 => {{let value={let p0=arg_x;let p1=113;self.atm8_chap_asy(p0,p1)};let slot=112;self.m[slot] = value;}
pc=11;continue;},11 => {if !(((self.m[arg_chi0]) > (90.0_f64))) {pc=13;continue;}
pc=12;continue;},12 => {{let value=((((((2.0_f64) * ((((((self.m[arg_x]) * (2.0_f64))) * (((((((90.0_f64) - (self.m[113]))) / (((2.0_f64) * (57.29577951308232_f64))))).sin()).powi((2.0_f64) as i32)))).exp()))) * ({self.m[114] = ((self.m[arg_x]) * ((((self.m[113]) / (57.29577951308232_f64))).sin()));let p0=114;self.atm8_chap_xk1(p0)}))) - (self.m[112]));let slot=112;self.m[slot] = value;}
pc=13;continue;},13 => {return self.m[112];},14 => {return self.m[112];}, _=>unreachable!()}}}

fn atm8_chap_asy(&mut self,arg_x:usize,arg_chi0:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {if !(((((self.m[arg_x]) <= (0.0_f64))) || (((self.m[arg_chi0]) <= (0.0_f64))))) {pc=8;continue;}
pc=1;continue;},1 => {{let value=(0.0_f64).trunc();let slot=115;self.m[slot] = value;}
self.m[116]=3.0_f64;self.m[117]=1.0_f64;
pc=3;continue;},3 => {if !((self.m[117]>0.0 && self.m[115]<=self.m[116]) || (self.m[117]<0.0 && self.m[115]>=self.m[116])) {pc=7;continue;}
pc=4;continue;},4 => {{let value=1.0_f64;let slot=0+((((self.m[115]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[115]+=self.m[117];
pc=3;continue;},7 => {pc=35;continue;},8 => {{let value=(((self.m[arg_chi0]) / (57.29577951308232_f64))).sin();let slot=118;self.m[slot] = value;}
{let value=((1.0_f64) + (self.m[118]));let slot=119;self.m[slot] = value;}
{let value=(self.m[arg_x]).sqrt();let slot=120;self.m[slot] = value;}
{let value=((self.m[120]) * ((((2.0_f64) * (((((((90.0_f64) - (self.m[arg_chi0]))) / (((2.0_f64) * (57.29577951308232_f64))))).sin()).powi((2.0_f64) as i32)))).sqrt()));let slot=121;self.m[slot] = value;}
{let value=((1.0_f64) / ((self.m[119]).sqrt()));let slot=122+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[122+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]) / (self.m[119]));let slot=126;self.m[slot] = value;}
{let value=((self.m[126]) * (((0.5_f64) + (self.m[118]))));let slot=122+((((1.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[126]) / (self.m[119]));let slot=126;self.m[slot] = value;}
{let value=((-(self.m[126])) * (((0.125_f64) + (((0.5_f64) * (self.m[118]))))));let slot=122+((((2.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[126]) / (self.m[119]));let slot=126;self.m[slot] = value;}
{let value=((self.m[126]) * (((0.0625_f64) + (((0.375_f64) * (self.m[118]))))));let slot=122+((((3.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let p0=121;let p1=127;self.atm8_chap_gd3(p0,p1)};
{let value=((2.0_f64) * (self.m[120]));let slot=126;self.m[slot] = value;}
{let value=(0.0_f64).trunc();let slot=131;self.m[slot] = value;}
self.m[132]=3.0_f64;self.m[133]=1.0_f64;
pc=23;continue;},23 => {if !((self.m[133]>0.0 && self.m[131]<=self.m[132]) || (self.m[133]<0.0 && self.m[131]>=self.m[132])) {pc=28;continue;}
pc=24;continue;},24 => {{let value=((self.m[126]) * (self.m[127+((((self.m[131]) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=134+((((self.m[131]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((self.m[126]) / (self.m[arg_x]));let slot=126;self.m[slot] = value;}
self.m[131]+=self.m[133];
pc=23;continue;},28 => {{let value=((self.m[122+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[134+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=0+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=115;self.m[slot] = value;}
self.m[138]=3.0_f64;self.m[139]=1.0_f64;
pc=31;continue;},31 => {if !((self.m[139]>0.0 && self.m[115]<=self.m[138]) || (self.m[139]<0.0 && self.m[115]>=self.m[138])) {pc=35;continue;}
pc=32;continue;},32 => {{let value=((self.m[0+((((((self.m[115]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)) as usize)]) + (((self.m[122+((((self.m[115]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[134+((((self.m[115]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=0+((((self.m[115]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[115]+=self.m[139];
pc=31;continue;},35 => {{let value=self.m[0+((((3.0_f64) - (0.0_f64))*(1.0_f64)) as usize)];let slot=140;self.m[slot] = value;}
return self.m[140];},37 => {return self.m[140];}, _=>unreachable!()}}}

fn atm8_chap_deq(&mut self,arg_x:usize,arg_chi0:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {if !(((((self.m[arg_x]) <= (0.0_f64))) || (((self.m[arg_chi0]) <= (0.0_f64))))) {pc=2;continue;}
pc=1;continue;},1 => {pc=9;continue;},2 => {{let value=((self.m[arg_x]) * ((((self.m[arg_chi0]) / (57.29577951308232_f64))).sin()));let slot=141;self.m[slot] = value;}
{let value={let p0=arg_x;let p1=arg_chi0;self.atm8_chap_yi0(p0,p1)};let slot=2;self.m[slot] = value;}
{let value={let p0=arg_x;let p1=arg_chi0;self.atm8_chap_yk0(p0,p1)};let slot=3;self.m[slot] = value;}
{let value={let p0=141;self.atm8_chap_xi1(p0)};let slot=0;self.m[slot] = value;}
{let value={let p0=141;self.atm8_chap_xk1(p0)};let slot=1;self.m[slot] = value;}
{let value=((((self.m[0]) * (self.m[3]))) + (((self.m[1]) * (self.m[2]))));let slot=142;self.m[slot] = value;}
pc=10;continue;},9 => {{let value=1.0_f64;let slot=142;self.m[slot] = value;}
pc=10;continue;},10 => {return self.m[142];},11 => {return self.m[142];}, _=>unreachable!()}}}

fn atm_chap_num(&mut self,arg_x:usize,arg_chi0:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {if !(((((((self.m[arg_chi0]) <= (0.0_f64))) || (((self.m[arg_chi0]) > (90.0_f64))))) || (((self.m[arg_x]) <= (0.0_f64))))) {pc=3;continue;}
pc=1;continue;},1 => {{let value=1.0_f64;let slot=143;self.m[slot] = value;}
return self.m[143];},3 => {{let value=self.m[arg_x];let slot=144;self.m[slot] = value;}
{let value=((self.m[arg_chi0]) / (57.29577951308232_f64));let slot=145;self.m[slot] = value;}
{let value=(self.m[145]).sin();let slot=146;self.m[slot] = value;}
{let value=(((((self.m[144]) / (((self.m[144]) + (28.0_f64))))) * (self.m[146]))).asin();let slot=147;self.m[slot] = value;}
{let value=((((self.m[145]) - (self.m[147]))) / (((65.0_f64) - (1.0_f64))));let slot=148;self.m[slot] = value;}
{let value=0.0_f64;let slot=149;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=150;self.m[slot] = value;}
self.m[151]=65.0_f64;self.m[152]=1.0_f64;
pc=11;continue;},11 => {if !((self.m[152]>0.0 && self.m[150]<=self.m[151]) || (self.m[152]<0.0 && self.m[150]>=self.m[151])) {pc=27;continue;}
pc=12;continue;},12 => {{let value=((((-(((self.m[150]) - (1.0_f64)))) * (self.m[148]))) + (self.m[145]));let slot=153;self.m[slot] = value;}
if !(((((self.m[150]) == (1.0_f64))) || (((self.m[arg_x]) <= (0.0_f64))))) {pc=16;continue;}
pc=14;continue;},14 => {{let value=((1.0_f64) / (((1.0_f64) + ((self.m[153]).cos()))));let slot=154;self.m[slot] = value;}
pc=20;continue;},16 => {if !(((self.m[153]) <= (0.0_f64))) {pc=19;continue;}
pc=17;continue;},17 => {{let value=0.0_f64;let slot=154;self.m[slot] = value;}
pc=20;continue;},19 => {{let value=(((((-(self.m[144])) * (((((self.m[146]) / ((self.m[153]).sin()))) - (1.0_f64))))).exp()) / (((1.0_f64) + ((self.m[153]).cos()))));let slot=154;self.m[slot] = value;}
pc=20;continue;},20 => {if !(((((self.m[150]) == (1.0_f64))) || (((self.m[150]) == (65.0_f64))))) {pc=23;continue;}
pc=21;continue;},21 => {{let value=((self.m[4+((((8.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]) / (2.0_f64));let slot=155;self.m[slot] = value;}
pc=24;continue;},23 => {{let value=self.m[4+(((((((((self.m[150]) - (2.0_f64))) % (8.0_f64)) + (1.0_f64))) - (0.0_f64))*(1.0_f64)) as usize)];let slot=155;self.m[slot] = value;}
pc=24;continue;},24 => {{let value=((self.m[149]) + (((self.m[155]) * (self.m[154]))));let slot=149;self.m[slot] = value;}
self.m[150]+=self.m[152];
pc=11;continue;},27 => {{let value=((1.0_f64) + (((((((((self.m[144]) * (self.m[146]))) * (self.m[149]))) * (self.m[148]))) / (self.m[4+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=143;self.m[slot] = value;}
return self.m[143];},29 => {return self.m[143];}, _=>unreachable!()}}}

fn atm8_chap_num(&mut self,arg_x:usize,arg_chi0:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {if !(((((((self.m[arg_chi0]) <= (0.0_f64))) || (((self.m[arg_chi0]) > (90.0_f64))))) || (((self.m[arg_x]) <= (0.0_f64))))) {pc=3;continue;}
pc=1;continue;},1 => {{let value=1.0_f64;let slot=156;self.m[slot] = value;}
return self.m[156];},3 => {{let value=((self.m[arg_chi0]) / (57.29577951308232_f64));let slot=157;self.m[slot] = value;}
{let value=(self.m[157]).sin();let slot=158;self.m[slot] = value;}
{let value=(((((self.m[arg_x]) / (((self.m[arg_x]) + (45.0_f64))))) * (self.m[158]))).asin();let slot=159;self.m[slot] = value;}
{let value=((((self.m[157]) - (self.m[159]))) / (((601.0_f64) - (1.0_f64))));let slot=160;self.m[slot] = value;}
{let value=0.0_f64;let slot=161;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=162;self.m[slot] = value;}
self.m[163]=601.0_f64;self.m[164]=1.0_f64;
pc=10;continue;},10 => {if !((self.m[164]>0.0 && self.m[162]<=self.m[163]) || (self.m[164]<0.0 && self.m[162]>=self.m[163])) {pc=26;continue;}
pc=11;continue;},11 => {{let value=((((-(((self.m[162]) - (1.0_f64)))) * (self.m[160]))) + (self.m[157]));let slot=165;self.m[slot] = value;}
if !(((((self.m[162]) == (1.0_f64))) || (((self.m[arg_x]) <= (0.0_f64))))) {pc=15;continue;}
pc=13;continue;},13 => {{let value=((1.0_f64) / (((1.0_f64) + ((self.m[165]).cos()))));let slot=166;self.m[slot] = value;}
pc=19;continue;},15 => {if !(((self.m[165]) <= (0.0_f64))) {pc=18;continue;}
pc=16;continue;},16 => {{let value=0.0_f64;let slot=166;self.m[slot] = value;}
pc=19;continue;},18 => {{let value=(((((-(self.m[arg_x])) * (((((self.m[158]) / ((self.m[165]).sin()))) - (1.0_f64))))).exp()) / (((1.0_f64) + ((self.m[165]).cos()))));let slot=166;self.m[slot] = value;}
pc=19;continue;},19 => {if !(((((self.m[162]) == (1.0_f64))) || (((self.m[162]) == (601.0_f64))))) {pc=22;continue;}
pc=20;continue;},20 => {{let value=((self.m[13+((((8.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]) / (2.0_f64));let slot=167;self.m[slot] = value;}
pc=23;continue;},22 => {{let value=self.m[13+(((((((((self.m[162]) - (2.0_f64))) % (8.0_f64)) + (1.0_f64))) - (0.0_f64))*(1.0_f64)) as usize)];let slot=167;self.m[slot] = value;}
pc=23;continue;},23 => {{let value=((self.m[161]) + (((self.m[167]) * (self.m[166]))));let slot=161;self.m[slot] = value;}
self.m[162]+=self.m[164];
pc=10;continue;},26 => {{let value=((1.0_f64) + (((((((((self.m[arg_x]) * (self.m[158]))) * (self.m[161]))) * (self.m[160]))) / (self.m[13+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=156;self.m[slot] = value;}
return self.m[156];},28 => {return self.m[156];}, _=>unreachable!()}}}

fn atm8_chap_yi0(&mut self,arg_x:usize,arg_chi0:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {{let value=((((90.0_f64) - (self.m[arg_chi0]))) / (((2.0_f64) * (57.29577951308232_f64))));let slot=168;self.m[slot] = value;}
{let value=(self.m[168]).sin();let slot=169;self.m[slot] = value;}
{let value=(self.m[168]).cos();let slot=170;self.m[slot] = value;}
{let value=(((self.m[arg_chi0]) / (57.29577951308232_f64))).sin();let slot=171;self.m[slot] = value;}
{let value=(((self.m[arg_chi0]) / (57.29577951308232_f64))).cos();let slot=172;self.m[slot] = value;}
{let value=((2.0_f64) * ((self.m[169]).powi((2.0_f64) as i32)));let slot=173;self.m[slot] = value;}
{let value=((self.m[arg_x]) * (self.m[171]));let slot=174;self.m[slot] = value;}
if !(((self.m[174]) <= (0.0_f64))) {pc=10;continue;}
pc=8;continue;},8 => {{let value=1.0_f64;let slot=175;self.m[slot] = value;}
pc=44;continue;},10 => {if !(((self.m[174]) < (3.75_f64))) {pc=35;continue;}
pc=11;continue;},11 => {{let value=((3.75_f64) / (self.m[171]));let slot=176;self.m[slot] = value;}
{let p0=arg_x;let p1=176;let p2=177;self.atm8_chap_gg06(p0,p1,p2)};
if !(((self.m[arg_x]) <= (1.0_f64))) {pc=16;continue;}
pc=14;continue;},14 => {{let value=1.0_f64;let slot=184;self.m[slot] = value;}
pc=17;continue;},16 => {{let value=((1.0_f64) / (self.m[arg_x]));let slot=184;self.m[slot] = value;}
pc=17;continue;},17 => {{let value=(((self.m[171]) / (self.m[184]))).powi((2.0_f64) as i32);let slot=185;self.m[slot] = value;}
{let value=((self.m[22+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[177+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=186;self.m[slot] = value;}
{let value=(5.0_f64).trunc();let slot=187;self.m[slot] = value;}
self.m[188]=0.0_f64;self.m[189]=-(1.0_f64);
pc=21;continue;},21 => {if !((self.m[189]>0.0 && self.m[187]<=self.m[188]) || (self.m[189]<0.0 && self.m[187]>=self.m[188])) {pc=25;continue;}
pc=22;continue;},22 => {{let value=((((self.m[186]) * (self.m[185]))) + (((self.m[22+((((self.m[187]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[177+((((self.m[187]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=186;self.m[slot] = value;}
self.m[187]+=self.m[189];
pc=21;continue;},25 => {{self.m[190] = ((self.m[176]) * (self.m[173]));let p0=190;let p1=191;self.atm8_chap_gq85(p0,p1)};
{let value=((self.m[29+((((8.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[191+((((8.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=200;self.m[slot] = value;}
{let value=(7.0_f64).trunc();let slot=201;self.m[slot] = value;}
self.m[202]=0.0_f64;self.m[203]=-(1.0_f64);
pc=29;continue;},29 => {if !((self.m[203]>0.0 && self.m[201]<=self.m[202]) || (self.m[203]<0.0 && self.m[201]>=self.m[202])) {pc=33;continue;}
pc=30;continue;},30 => {{let value=((((self.m[200]) / (3.75_f64))) + (((self.m[29+((((self.m[201]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[191+((((self.m[201]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=200;self.m[slot] = value;}
self.m[201]+=self.m[203];
pc=29;continue;},33 => {{let value=(((((((-(self.m[174])).exp()) * (self.m[172]))) * (self.m[186]))) + ((((((((((((self.m[arg_x]) - (self.m[176]))) * (self.m[173]))).exp()) * (self.m[200]))) * (self.m[170]))) * ((((2.0_f64) / (self.m[171]))).sqrt()))));let slot=175;self.m[slot] = value;}
pc=44;continue;},35 => {{self.m[204] = ((self.m[arg_x]) * (self.m[173]));let p0=204;let p1=191;self.atm8_chap_gq85(p0,p1)};
{let value=((self.m[29+((((8.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[191+((((8.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=186;self.m[slot] = value;}
{let value=(7.0_f64).trunc();let slot=201;self.m[slot] = value;}
self.m[205]=0.0_f64;self.m[206]=-(1.0_f64);
pc=39;continue;},39 => {if !((self.m[206]>0.0 && self.m[201]<=self.m[205]) || (self.m[206]<0.0 && self.m[201]>=self.m[205])) {pc=43;continue;}
pc=40;continue;},40 => {{let value=((((self.m[186]) / (self.m[174]))) + (((self.m[29+((((self.m[201]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[191+((((self.m[201]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=186;self.m[slot] = value;}
self.m[201]+=self.m[206];
pc=39;continue;},43 => {{let value=((((self.m[186]) * (self.m[170]))) * ((((2.0_f64) / (self.m[171]))).sqrt()));let slot=175;self.m[slot] = value;}
pc=44;continue;},44 => {return self.m[175];},45 => {return self.m[175];}, _=>unreachable!()}}}

fn atm8_chap_yk0(&mut self,arg_x:usize,arg_chi0:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {{let value=((((90.0_f64) - (self.m[arg_chi0]))) / (((2.0_f64) * (57.29577951308232_f64))));let slot=207;self.m[slot] = value;}
{let value=(self.m[207]).sin();let slot=208;self.m[slot] = value;}
{let value=(self.m[207]).cos();let slot=209;self.m[slot] = value;}
{let value=(((self.m[arg_chi0]) / (57.29577951308232_f64))).sin();let slot=210;self.m[slot] = value;}
{let value=((1.0_f64) + (self.m[210]));let slot=211;self.m[slot] = value;}
{let value=(((2.0_f64) * (self.m[207]))).sin();let slot=212;self.m[slot] = value;}
{let value=((self.m[arg_x]) * (self.m[210]));let slot=213;self.m[slot] = value;}
{let value=((self.m[arg_x]) * (self.m[211]));let slot=214;self.m[slot] = value;}
if !(((self.m[213]) <= (0.0_f64))) {pc=11;continue;}
pc=9;continue;},9 => {{let value=0.0_f64;let slot=215;self.m[slot] = value;}
pc=47;continue;},11 => {if !(((self.m[213]) < (2.0_f64))) {pc=38;continue;}
pc=12;continue;},12 => {{let value=((2.0_f64) / (self.m[210]));let slot=216;self.m[slot] = value;}
{let p0=arg_x;let p1=216;let p2=217;let p3=224;self.atm8_chap_gfg06(p0,p1,p2,p3)};
if !(((self.m[arg_x]) <= (1.0_f64))) {pc=17;continue;}
pc=15;continue;},15 => {{let value=1.0_f64;let slot=231;self.m[slot] = value;}
pc=18;continue;},17 => {{let value=((1.0_f64) / (self.m[arg_x]));let slot=231;self.m[slot] = value;}
pc=18;continue;},18 => {{let value=(self.m[210]).ln();let slot=232;self.m[slot] = value;}
{let value=(((self.m[210]) / (self.m[231]))).powi((2.0_f64) as i32);let slot=233;self.m[slot] = value;}
{let value=((((-(self.m[38+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)])) * (self.m[217+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))) + (((((((-(self.m[232])) * (self.m[38+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))) + (self.m[45+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))) * (self.m[224+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=234;self.m[slot] = value;}
{let value=(5.0_f64).trunc();let slot=235;self.m[slot] = value;}
self.m[236]=0.0_f64;self.m[237]=-(1.0_f64);
pc=23;continue;},23 => {if !((self.m[237]>0.0 && self.m[235]<=self.m[236]) || (self.m[237]<0.0 && self.m[235]>=self.m[236])) {pc=27;continue;}
pc=24;continue;},24 => {{let value=((((((self.m[234]) * (self.m[233]))) - (((self.m[38+((((self.m[235]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[217+((((self.m[235]) - (0.0_f64))*(1.0_f64)) as usize)]))))) + (((((((-(self.m[232])) * (self.m[38+((((self.m[235]) - (0.0_f64))*(1.0_f64)) as usize)]))) + (self.m[45+((((self.m[235]) - (0.0_f64))*(1.0_f64)) as usize)]))) * (self.m[224+((((self.m[235]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=234;self.m[slot] = value;}
self.m[235]+=self.m[237];
pc=23;continue;},27 => {{self.m[238] = ((self.m[216]) * (self.m[211]));let p0=238;let p1=239;self.atm8_chap_gq85(p0,p1)};
{let value=((self.m[52+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[239+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=248;self.m[slot] = value;}
{let value=(5.0_f64).trunc();let slot=235;self.m[slot] = value;}
self.m[249]=0.0_f64;self.m[250]=-(1.0_f64);
pc=31;continue;},31 => {if !((self.m[250]>0.0 && self.m[235]<=self.m[249]) || (self.m[250]<0.0 && self.m[235]>=self.m[249])) {pc=35;continue;}
pc=32;continue;},32 => {{let value=((((self.m[248]) * (0.5_f64))) + (((self.m[52+((((self.m[235]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[239+((((self.m[235]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=248;self.m[slot] = value;}
self.m[235]+=self.m[250];
pc=31;continue;},35 => {{let value=((self.m[234]) + ((((((((((self.m[arg_x]) - (self.m[216]))) - (2.0_f64))).exp()) * (self.m[248]))) / ((((self.m[210]) * (self.m[211]))).sqrt()))));let slot=234;self.m[slot] = value;}
{let value=((((((self.m[234]) * ((self.m[213]).exp()))) * (self.m[213]))) * (self.m[212]));let slot=215;self.m[slot] = value;}
pc=47;continue;},38 => {{let p0=214;let p1=239;self.atm8_chap_gq85(p0,p1)};
{let value=((self.m[52+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[239+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=234;self.m[slot] = value;}
{let value=(5.0_f64).trunc();let slot=235;self.m[slot] = value;}
self.m[251]=0.0_f64;self.m[252]=-(1.0_f64);
pc=42;continue;},42 => {if !((self.m[252]>0.0 && self.m[235]<=self.m[251]) || (self.m[252]<0.0 && self.m[235]>=self.m[251])) {pc=46;continue;}
pc=43;continue;},43 => {{let value=((((self.m[234]) / (self.m[213]))) + (((self.m[52+((((self.m[235]) - (0.0_f64))*(1.0_f64)) as usize)]) * (self.m[239+((((self.m[235]) - (0.0_f64))*(1.0_f64)) as usize)]))));let slot=234;self.m[slot] = value;}
self.m[235]+=self.m[252];
pc=42;continue;},46 => {{let value=((((((self.m[234]) * (self.m[208]))) * ((((2.0_f64) * (self.m[210]))).sqrt()))) * (self.m[arg_x]));let slot=215;self.m[slot] = value;}
pc=47;continue;},47 => {return self.m[215];},48 => {return self.m[215];}, _=>unreachable!()}}}

fn atm8_chap_xi1(&mut self,arg_z:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {if !(((self.m[arg_z]) < (0.0_f64))) {pc=3;continue;}
pc=1;continue;},1 => {{let value=-(self.m[arg_z]);let slot=253;self.m[slot] = value;}
pc=8;continue;},3 => {if !(((self.m[arg_z]) == (0.0_f64))) {pc=7;continue;}
pc=4;continue;},4 => {{let value=0.0_f64;let slot=254;self.m[slot] = value;}
return self.m[254];},6 => {pc=8;continue;},7 => {{let value=self.m[arg_z];let slot=253;self.m[slot] = value;}
pc=8;continue;},8 => {if !(((self.m[253]) < (3.75_f64))) {pc=19;continue;}
pc=9;continue;},9 => {{let value=((self.m[arg_z]) * (self.m[arg_z]));let slot=255;self.m[slot] = value;}
{let value=self.m[59+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)];let slot=256;self.m[slot] = value;}
{let value=(5.0_f64).trunc();let slot=257;self.m[slot] = value;}
self.m[258]=0.0_f64;self.m[259]=-(1.0_f64);
pc=13;continue;},13 => {if !((self.m[259]>0.0 && self.m[257]<=self.m[258]) || (self.m[259]<0.0 && self.m[257]>=self.m[258])) {pc=17;continue;}
pc=14;continue;},14 => {{let value=((((self.m[256]) * (self.m[255]))) + (self.m[59+((((self.m[257]) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=256;self.m[slot] = value;}
self.m[257]+=self.m[259];
pc=13;continue;},17 => {{let value=((((self.m[arg_z]) * ((-(self.m[253])).exp()))) * (self.m[256]));let slot=254;self.m[slot] = value;}
pc=27;continue;},19 => {{let value=self.m[66+((((8.0_f64) - (0.0_f64))*(1.0_f64)) as usize)];let slot=256;self.m[slot] = value;}
{let value=(7.0_f64).trunc();let slot=257;self.m[slot] = value;}
self.m[260]=0.0_f64;self.m[261]=-(1.0_f64);
pc=22;continue;},22 => {if !((self.m[261]>0.0 && self.m[257]<=self.m[260]) || (self.m[261]<0.0 && self.m[257]>=self.m[260])) {pc=26;continue;}
pc=23;continue;},23 => {{let value=((((self.m[256]) / (self.m[253]))) + (self.m[66+((((self.m[257]) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=256;self.m[slot] = value;}
self.m[257]+=self.m[261];
pc=22;continue;},26 => {{let value=((((self.m[256]) * ((self.m[253]).sqrt()))) / (self.m[arg_z]));let slot=254;self.m[slot] = value;}
pc=27;continue;},27 => {return self.m[254];},28 => {return self.m[254];}, _=>unreachable!()}}}

fn atm8_chap_xk1(&mut self,arg_z:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {if !(((self.m[arg_z]) <= (0.0_f64))) {pc=3;continue;}
pc=1;continue;},1 => {{let value=1.0_f64;let slot=262;self.m[slot] = value;}
pc=23;continue;},3 => {if !(((self.m[arg_z]) < (2.0_f64))) {pc=15;continue;}
pc=4;continue;},4 => {{let value=(self.m[arg_z]).exp();let slot=263;self.m[slot] = value;}
{let value=((self.m[arg_z]) * (self.m[arg_z]));let slot=264;self.m[slot] = value;}
{let value=self.m[75+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)];let slot=265;self.m[slot] = value;}
{let value=(5.0_f64).trunc();let slot=266;self.m[slot] = value;}
self.m[267]=0.0_f64;self.m[268]=-(1.0_f64);
pc=9;continue;},9 => {if !((self.m[268]>0.0 && self.m[266]<=self.m[267]) || (self.m[268]<0.0 && self.m[266]>=self.m[267])) {pc=13;continue;}
pc=10;continue;},10 => {{let value=((((self.m[265]) * (self.m[264]))) + (self.m[75+((((self.m[266]) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=265;self.m[slot] = value;}
self.m[266]+=self.m[268];
pc=9;continue;},13 => {{let value=((self.m[263]) * (((self.m[265]) + (((((((self.m[arg_z]) * ((((self.m[arg_z]) / (2.0_f64))).ln()))) * ({let p0=arg_z;self.atm8_chap_xi1(p0)}))) * (self.m[263]))))));let slot=262;self.m[slot] = value;}
pc=23;continue;},15 => {{let value=self.m[82+((((6.0_f64) - (0.0_f64))*(1.0_f64)) as usize)];let slot=265;self.m[slot] = value;}
{let value=(5.0_f64).trunc();let slot=266;self.m[slot] = value;}
self.m[269]=0.0_f64;self.m[270]=-(1.0_f64);
pc=18;continue;},18 => {if !((self.m[270]>0.0 && self.m[266]<=self.m[269]) || (self.m[270]<0.0 && self.m[266]>=self.m[269])) {pc=22;continue;}
pc=19;continue;},19 => {{let value=((((self.m[265]) / (self.m[arg_z]))) + (self.m[82+((((self.m[266]) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=265;self.m[slot] = value;}
self.m[266]+=self.m[270];
pc=18;continue;},22 => {{let value=((self.m[265]) * ((self.m[arg_z]).sqrt()));let slot=262;self.m[slot] = value;}
pc=23;continue;},23 => {return self.m[262];},24 => {return self.m[262];}, _=>unreachable!()}}}

fn atm8_chap_xerfc(&mut self,arg_x:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {{let value=((1.0_f64) / (((1.0_f64) + (((0.5_f64) * (self.m[arg_x]))))));let slot=271;self.m[slot] = value;}
{let value=((self.m[271]) * ((((-(1.26551223_f64)) + (((self.m[271]) * (((1.00002368_f64) + (((self.m[271]) * (((0.37409196_f64) + (((self.m[271]) * (((0.09678418_f64) + (((self.m[271]) * (((-(0.18628806_f64)) + (((self.m[271]) * (((0.27886807_f64) + (((self.m[271]) * (((-(1.13520398_f64)) + (((self.m[271]) * (((1.48851587_f64) + (((self.m[271]) * (((-(0.82215223_f64)) + (((self.m[271]) * (0.17087277_f64))))))))))))))))))))))))))))))))))))).exp()));let slot=272;self.m[slot] = value;}
return self.m[272];},3 => {return self.m[272];}, _=>unreachable!()}}}

fn atm8_chap_zxe1(&mut self,arg_x:usize)->f64{ let mut pc=0usize;loop {match pc {0 => {if !(((self.m[arg_x]) <= (0.0_f64))) {pc=3;continue;}
pc=1;continue;},1 => {{let value=0.0_f64;let slot=273;self.m[slot] = value;}
pc=23;continue;},3 => {if !(((self.m[arg_x]) <= (1.0_f64))) {pc=13;continue;}
pc=4;continue;},4 => {{let value=self.m[99+((((10.0_f64) - (1.0_f64))*(1.0_f64)) as usize)];let slot=274;self.m[slot] = value;}
{let value=(9.0_f64).trunc();let slot=275;self.m[slot] = value;}
self.m[276]=1.0_f64;self.m[277]=-(1.0_f64);
pc=7;continue;},7 => {if !((self.m[277]>0.0 && self.m[275]<=self.m[276]) || (self.m[277]<0.0 && self.m[275]>=self.m[276])) {pc=11;continue;}
pc=8;continue;},8 => {{let value=((((self.m[274]) * (self.m[arg_x]))) + (self.m[99+((((self.m[275]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=274;self.m[slot] = value;}
self.m[275]+=self.m[277];
pc=7;continue;},11 => {{let value=((((self.m[arg_x]) * ((self.m[arg_x]).exp()))) * (((((((self.m[arg_x]) * (self.m[274]))) - ((self.m[arg_x]).ln()))) - (0.5772156649015329_f64))));let slot=273;self.m[slot] = value;}
pc=23;continue;},13 => {{let value=self.m[89+((((4.0_f64) - (0.0_f64))*(1.0_f64)) as usize)];let slot=278;self.m[slot] = value;}
{let value=self.m[94+((((4.0_f64) - (0.0_f64))*(1.0_f64)) as usize)];let slot=279;self.m[slot] = value;}
{let value=(3.0_f64).trunc();let slot=275;self.m[slot] = value;}
self.m[280]=0.0_f64;self.m[281]=-(1.0_f64);
pc=17;continue;},17 => {if !((self.m[281]>0.0 && self.m[275]<=self.m[280]) || (self.m[281]<0.0 && self.m[275]>=self.m[280])) {pc=22;continue;}
pc=18;continue;},18 => {{let value=((((self.m[278]) / (self.m[arg_x]))) + (self.m[89+((((self.m[275]) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=278;self.m[slot] = value;}
{let value=((((self.m[279]) / (self.m[arg_x]))) + (self.m[94+((((self.m[275]) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=279;self.m[slot] = value;}
self.m[275]+=self.m[281];
pc=17;continue;},22 => {{let value=((self.m[278]) / (self.m[279]));let slot=273;self.m[slot] = value;}
pc=23;continue;},23 => {return self.m[273];},24 => {return self.m[273];}, _=>unreachable!()}}}

fn atm8_chap_gd3(&mut self,arg_z:usize,arg_dn:usize){ let mut pc=0usize;loop {match pc {0 => {if !(((self.m[arg_z]) <= (0.0_f64))) {pc=9;continue;}
pc=1;continue;},1 => {{let value=((1.772453850905516_f64) / (2.0_f64));let slot=arg_dn+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=282;self.m[slot] = value;}
self.m[283]=3.0_f64;self.m[284]=1.0_f64;
pc=4;continue;},4 => {if !((self.m[284]>0.0 && self.m[282]<=self.m[283]) || (self.m[284]<0.0 && self.m[282]>=self.m[283])) {pc=8;continue;}
pc=5;continue;},5 => {{let value=((((self.m[282]) - (0.5_f64))) * (self.m[arg_dn+((((((self.m[282]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=arg_dn+((((self.m[282]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[282]+=self.m[284];
pc=4;continue;},8 => {return;},9 => {{let value=((self.m[arg_z]) * (self.m[arg_z]));let slot=285;self.m[slot] = value;}
if !(((self.m[arg_z]) >= (7.0_f64))) {pc=12;continue;}
pc=11;continue;},11 => {{let value=((1.0_f64) / (self.m[285]));let slot=286;self.m[slot] = value;}
pc=12;continue;},12 => {if !(((self.m[arg_z]) < (14.0_f64))) {pc=21;continue;}
pc=13;continue;},13 => {{let value=((self.m[285]) * (self.m[285]));let slot=287;self.m[slot] = value;}
{let value=((1.772453850905516_f64) * ({let p0=arg_z;self.atm8_chap_xerfc(p0)}));let slot=288+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((0.5_f64) * (self.m[288+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))) + (self.m[arg_z]));let slot=288+((((1.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((1.5_f64) * (self.m[288+((((1.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))) + (((self.m[arg_z]) * (self.m[285]))));let slot=288+((((2.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((0.5_f64) * (self.m[288+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]));let slot=arg_dn+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((0.5_f64) * (((self.m[288+((((1.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]) - (((self.m[285]) * (self.m[288+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))))));let slot=arg_dn+((((1.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((0.5_f64) * (((((self.m[288+((((2.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]) - (((((2.0_f64) * (self.m[285]))) * (self.m[288+((((1.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))))) + (((self.m[287]) * (self.m[288+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))))));let slot=arg_dn+((((2.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=24;continue;},21 => {{let value=((((1.0_f64) + (((self.m[286]) * (((-(0.5_f64)) + (((self.m[286]) * (((0.75_f64) + (((self.m[286]) * (((-(1.875_f64)) + (((self.m[286]) * (6.5625_f64))))))))))))))))) / (((2.0_f64) * (self.m[arg_z]))));let slot=arg_dn+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((1.0_f64) + (((self.m[286]) * (((-(1.0_f64)) + (((self.m[286]) * (((2.25_f64) + (((self.m[286]) * (((-(7.5_f64)) + (((self.m[286]) * (32.8125_f64))))))))))))))))) / (((2.0_f64) * (self.m[arg_z]))));let slot=arg_dn+((((1.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((2.0_f64) + (((self.m[286]) * (((-(3.0_f64)) + (((self.m[286]) * (((9.0_f64) + (((self.m[286]) * (((-(37.5_f64)) + (((self.m[286]) * (196.875_f64))))))))))))))))) / (((2.0_f64) * (self.m[arg_z]))));let slot=arg_dn+((((2.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=24;continue;},24 => {if !(((self.m[arg_z]) < (7.0_f64))) {pc=29;continue;}
pc=25;continue;},25 => {{let value=((self.m[287]) * (self.m[285]));let slot=292;self.m[slot] = value;}
{let value=((((2.5_f64) * (self.m[288+((((2.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))) + (((self.m[arg_z]) * (self.m[287]))));let slot=288+((((3.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((0.5_f64) * (((((((self.m[288+((((3.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]) - (((((3.0_f64) * (self.m[285]))) * (self.m[288+((((2.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))))) + (((((3.0_f64) * (self.m[287]))) * (self.m[288+((((1.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))))) - (((self.m[292]) * (self.m[288+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize)]))))));let slot=arg_dn+((((3.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=30;continue;},29 => {{let value=((((6.0_f64) + (((self.m[286]) * (((-(12.0_f64)) + (((self.m[286]) * (((45.0_f64) + (((self.m[286]) * (((-(225.0_f64)) + (((self.m[286]) * (1378.125_f64))))))))))))))))) / (((2.0_f64) * (self.m[arg_z]))));let slot=arg_dn+((((3.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=30;continue;},30 => {return;},31 => {return;}, _=>unreachable!()}}}

fn atm8_chap_gfg06(&mut self,arg_x:usize,arg_z:usize,arg_gf06:usize,arg_gg06:usize){ let mut pc=0usize;loop {match pc {0 => {{let p0=arg_x;let p1=arg_x;let p2=293;self.atm8_chap_gh13(p0,p1,p2)};
{let p0=arg_x;let p1=arg_z;let p2=306;self.atm8_chap_gh13(p0,p1,p2)};
if !(((self.m[arg_x]) <= (1.0_f64))) {pc=5;continue;}
pc=3;continue;},3 => {{let value=1.0_f64;let slot=319;self.m[slot] = value;}
pc=6;continue;},5 => {{let value=((1.0_f64) / (self.m[arg_x]));let slot=319;self.m[slot] = value;}
pc=6;continue;},6 => {{let value=0.0_f64;let slot=320+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[293+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]) - (self.m[306+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize)]))) * (self.m[319]));let slot=320+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=1.0_f64;let slot=333+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=self.m[319];let slot=333+((((2.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(2.0_f64).trunc();let slot=346;self.m[slot] = value;}
self.m[347]=12.0_f64;self.m[348]=1.0_f64;
pc=12;continue;},12 => {if !((self.m[348]>0.0 && self.m[346]<=self.m[347]) || (self.m[348]<0.0 && self.m[346]>=self.m[347])) {pc=17;continue;}
pc=13;continue;},13 => {{let value=((self.m[319]) * (((((((self.m[346]) * (self.m[320+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[293+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]))) - (self.m[306+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=320+((((((self.m[346]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=((((self.m[346]) * (self.m[319]))) * (self.m[333+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=333+((((((self.m[346]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[346]+=self.m[348];
pc=12;continue;},17 => {if !(((self.m[arg_x]) > (0.0_f64))) {pc=20;continue;}
pc=18;continue;},18 => {{let value=(({let p0=arg_x;self.atm8_chap_zxe1(p0)}) / (self.m[arg_x]));let slot=349;self.m[slot] = value;}
{let value=(self.m[arg_x]).ln();let slot=350;self.m[slot] = value;}
pc=20;continue;},20 => {if !(((self.m[arg_z]) > (0.0_f64))) {pc=23;continue;}
pc=21;continue;},21 => {{let value=(((((((self.m[arg_x]) - (self.m[arg_z]))).exp()) * ({let p0=arg_z;self.atm8_chap_zxe1(p0)}))) / (self.m[arg_z]));let slot=351;self.m[slot] = value;}
{let value=(self.m[arg_z]).ln();let slot=352;self.m[slot] = value;}
pc=23;continue;},23 => {{let value=(0.0_f64).trunc();let slot=353;self.m[slot] = value;}
self.m[354]=6.0_f64;self.m[355]=1.0_f64;
pc=25;continue;},25 => {if !((self.m[355]>0.0 && self.m[353]<=self.m[354]) || (self.m[355]<0.0 && self.m[353]>=self.m[354])) {pc=38;continue;}
pc=26;continue;},26 => {{let value=(((((2.0_f64) * (self.m[353]))) + (1.0_f64))).trunc();let slot=346;self.m[slot] = value;}
if !(((self.m[arg_x]) <= (0.0_f64))) {pc=30;continue;}
pc=28;continue;},28 => {{let value=((((-(0.5772156649015329_f64)) * (self.m[333+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[320+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=arg_gf06+((((self.m[353]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=31;continue;},30 => {{let value=((((((self.m[350]) * (self.m[293+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (((self.m[333+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[349]))))) + (self.m[320+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=arg_gf06+((((self.m[353]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=31;continue;},31 => {if !(((self.m[arg_z]) <= (0.0_f64))) {pc=34;continue;}
pc=32;continue;},32 => {{let value=((self.m[arg_gf06+((((self.m[353]) - (0.0_f64))*(1.0_f64)) as usize)]) + (((0.5772156649015329_f64) * (self.m[333+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]))));let slot=arg_gf06+((((self.m[353]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=35;continue;},34 => {{let value=((self.m[arg_gf06+((((self.m[353]) - (0.0_f64))*(1.0_f64)) as usize)]) - (((((self.m[352]) * (self.m[306+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (((self.m[333+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]) * (self.m[351]))))));let slot=arg_gf06+((((self.m[353]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
pc=35;continue;},35 => {{let value=((self.m[293+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]) - (self.m[306+((((self.m[346]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=arg_gg06+((((self.m[353]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[353]+=self.m[355];
pc=25;continue;},38 => {return;},39 => {return;}, _=>unreachable!()}}}

fn atm8_chap_gg06(&mut self,arg_x:usize,arg_z:usize,arg_gg06:usize){ let mut pc=0usize;loop {match pc {0 => {{let p0=arg_x;let p1=arg_x;let p2=356;self.atm8_chap_gh13(p0,p1,p2)};
{let p0=arg_x;let p1=arg_z;let p2=369;self.atm8_chap_gh13(p0,p1,p2)};
{let value=(0.0_f64).trunc();let slot=382;self.m[slot] = value;}
self.m[383]=6.0_f64;self.m[384]=1.0_f64;
pc=4;continue;},4 => {if !((self.m[384]>0.0 && self.m[382]<=self.m[383]) || (self.m[384]<0.0 && self.m[382]>=self.m[383])) {pc=8;continue;}
pc=5;continue;},5 => {{let value=((self.m[356+((((((((2.0_f64) * (self.m[382]))) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) - (self.m[369+((((((((2.0_f64) * (self.m[382]))) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=arg_gg06+((((self.m[382]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[382]+=self.m[384];
pc=4;continue;},8 => {return;},9 => {return;}, _=>unreachable!()}}}

fn atm8_chap_gh13(&mut self,arg_x:usize,arg_z:usize,arg_gh13:usize){ let mut pc=0usize;loop {match pc {0 => {if !(((self.m[arg_z]) <= (0.0_f64))) {pc=9;continue;}
pc=1;continue;},1 => {{let value=1.0_f64;let slot=arg_gh13+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=385;self.m[slot] = value;}
self.m[386]=12.0_f64;self.m[387]=1.0_f64;
pc=4;continue;},4 => {if !((self.m[387]>0.0 && self.m[385]<=self.m[386]) || (self.m[387]<0.0 && self.m[385]>=self.m[386])) {pc=8;continue;}
pc=5;continue;},5 => {{let value=((self.m[385]) * (self.m[arg_gh13+((((self.m[385]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=arg_gh13+((((((self.m[385]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[385]+=self.m[387];
pc=4;continue;},8 => {return;},9 => {if !(((self.m[arg_x]) <= (1.0_f64))) {pc=12;continue;}
pc=10;continue;},10 => {{let value=1.0_f64;let slot=388;self.m[slot] = value;}
pc=13;continue;},12 => {{let value=((1.0_f64) / (self.m[arg_x]));let slot=388;self.m[slot] = value;}
pc=13;continue;},13 => {{let value=((self.m[388]) * (self.m[arg_z]));let slot=389;self.m[slot] = value;}
{let value=(((self.m[arg_x]) - (self.m[arg_z]))).exp();let slot=390;self.m[slot] = value;}
{let value=(((((self.m[arg_x]) - (self.m[arg_z]))) + (((12.0_f64) * ((self.m[389]).ln()))))).exp();let slot=391+((((12.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(11.0_f64).trunc();let slot=385;self.m[slot] = value;}
self.m[403]=1.0_f64;self.m[404]=-(1.0_f64);
pc=18;continue;},18 => {if !((self.m[404]>0.0 && self.m[385]<=self.m[403]) || (self.m[404]<0.0 && self.m[385]>=self.m[403])) {pc=22;continue;}
pc=19;continue;},19 => {{let value=((self.m[391+((((((self.m[385]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize)]) / (self.m[389]));let slot=391+((((self.m[385]) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[385]+=self.m[404];
pc=18;continue;},22 => {{let value=self.m[390];let slot=arg_gh13+((((1.0_f64) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=385;self.m[slot] = value;}
self.m[405]=12.0_f64;self.m[406]=1.0_f64;
pc=25;continue;},25 => {if !((self.m[406]>0.0 && self.m[385]<=self.m[405]) || (self.m[406]<0.0 && self.m[385]>=self.m[405])) {pc=29;continue;}
pc=26;continue;},26 => {{let value=((((((self.m[388]) * (self.m[385]))) * (self.m[arg_gh13+((((self.m[385]) - (1.0_f64))*(1.0_f64)) as usize)]))) + (self.m[391+((((self.m[385]) - (1.0_f64))*(1.0_f64)) as usize)]));let slot=arg_gh13+((((((self.m[385]) + (1.0_f64))) - (1.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[385]+=self.m[406];
pc=25;continue;},29 => {return;},30 => {return;}, _=>unreachable!()}}}

fn atm8_chap_gq85(&mut self,arg_x:usize,arg_qn:usize){ let mut pc=0usize;loop {match pc {0 => {if !(((self.m[arg_x]) <= (0.0_f64))) {pc=9;continue;}
pc=1;continue;},1 => {{let value=1.772453850905516_f64;let slot=arg_qn+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=407;self.m[slot] = value;}
self.m[408]=8.0_f64;self.m[409]=1.0_f64;
pc=4;continue;},4 => {if !((self.m[409]>0.0 && self.m[407]<=self.m[408]) || (self.m[409]<0.0 && self.m[407]>=self.m[408])) {pc=8;continue;}
pc=5;continue;},5 => {{let value=0.0_f64;let slot=arg_qn+((((self.m[407]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[407]+=self.m[409];
pc=4;continue;},8 => {return;},9 => {{let value=(self.m[arg_x]).sqrt();let slot=410;self.m[slot] = value;}
if !(((self.m[arg_x]) < (2.0_f64))) {pc=19;continue;}
pc=11;continue;},11 => {{let value=((1.772453850905516_f64) * ({let p0=410;self.atm8_chap_xerfc(p0)}));let slot=arg_qn+((((0.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=411;self.m[slot] = value;}
self.m[412]=8.0_f64;self.m[413]=1.0_f64;
pc=14;continue;},14 => {if !((self.m[413]>0.0 && self.m[411]<=self.m[412]) || (self.m[413]<0.0 && self.m[411]>=self.m[412])) {pc=18;continue;}
pc=15;continue;},15 => {{let value=((((((((-(self.m[410])) * (self.m[arg_qn+((((((self.m[411]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)) as usize)]))) + (1.0_f64))) * (self.m[410]))) / (((self.m[411]) - (0.5_f64))));let slot=arg_qn+((((self.m[411]) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[411]+=self.m[413];
pc=14;continue;},18 => {pc=53;continue;},19 => {{let value=0.0_f64;let slot=414;self.m[slot] = value;}
{let value=1.0_f64;let slot=415;self.m[slot] = value;}
{let value=self.m[arg_x];let slot=416;self.m[slot] = value;}
{let value=0.0_f64;let slot=417;self.m[slot] = value;}
{let value=1.0_f64;let slot=418;self.m[slot] = value;}
{let value=1.0_f64;let slot=419;self.m[slot] = value;}
{let value=(1.0_f64).trunc();let slot=411;self.m[slot] = value;}
self.m[420]=100.0_f64;self.m[421]=1.0_f64;
pc=27;continue;},27 => {if !((self.m[421]>0.0 && self.m[411]<=self.m[420]) || (self.m[421]<0.0 && self.m[411]>=self.m[420])) {pc=46;continue;}
pc=28;continue;},28 => {{let value=self.m[411];let slot=422;self.m[slot] = value;}
{let value=((self.m[422]) + (7.5_f64));let slot=423;self.m[slot] = value;}
{let value=((((self.m[416]) + (((self.m[415]) * (self.m[423]))))) * (self.m[419]));let slot=415;self.m[slot] = value;}
{let value=((((self.m[418]) + (((self.m[417]) * (self.m[423]))))) * (self.m[419]));let slot=417;self.m[slot] = value;}
{let value=((self.m[422]) * (self.m[419]));let slot=424;self.m[slot] = value;}
{let value=((((self.m[arg_x]) * (self.m[415]))) + (((self.m[424]) * (self.m[416]))));let slot=416;self.m[slot] = value;}
{let value=((((self.m[arg_x]) * (self.m[417]))) + (((self.m[424]) * (self.m[418]))));let slot=418;self.m[slot] = value;}
{let value=((1.0_f64) / (self.m[416]));let slot=419;self.m[slot] = value;}
{let value=((self.m[418]) * (self.m[419]));let slot=425;self.m[slot] = value;}
{let value=((self.m[425]) * (3e-09_f64));let slot=426;self.m[slot] = value;}
{let value=((self.m[425]) - (self.m[414]));let slot=427;self.m[slot] = value;}
if !(((self.m[426]) < (0.0_f64))) {pc=41;continue;}
pc=40;continue;},40 => {{let value=-(self.m[426]);let slot=426;self.m[slot] = value;}
pc=41;continue;},41 => {if !(((((self.m[427]) >= (-(self.m[426])))) && (((self.m[427]) <= (self.m[426]))))) {pc=43;continue;}
pc=42;continue;},42 => {pc=46;continue;},43 => {{let value=self.m[425];let slot=414;self.m[slot] = value;}
self.m[411]+=self.m[421];
pc=27;continue;},46 => {{let value=((self.m[425]) * (self.m[410]));let slot=arg_qn+((((8.0_f64) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
{let value=(8.0_f64).trunc();let slot=411;self.m[slot] = value;}
self.m[428]=1.0_f64;self.m[429]=-(1.0_f64);
pc=49;continue;},49 => {if !((self.m[429]>0.0 && self.m[411]<=self.m[428]) || (self.m[429]<0.0 && self.m[411]>=self.m[428])) {pc=53;continue;}
pc=50;continue;},50 => {{let value=((((((((((-(self.m[411])) + (0.5_f64))) * (self.m[arg_qn+((((self.m[411]) - (0.0_f64))*(1.0_f64)) as usize)]))) / (self.m[410]))) + (1.0_f64))) / (self.m[410]));let slot=arg_qn+((((((self.m[411]) - (1.0_f64))) - (0.0_f64))*(1.0_f64)) as usize);self.m[slot] = value;}
self.m[411]+=self.m[429];
pc=49;continue;},53 => {return;},54 => {return;}, _=>unreachable!()}}}
pub fn evaluate(&mut self,x:f64,zenith_deg:f64)->Result<f64,crate::chemistry::InvalidState>{
 if !x.is_finite() || x<0. || !zenith_deg.is_finite() || !(0. ..180.).contains(&zenith_deg) {
 return Err(crate::chemistry::InvalidState("invalid Chapman argument"));}
 self.m[430]=x;self.m[431]=zenith_deg;
 let value=self.atm8_chapman(430,431);
 if !value.is_finite() || value<0.{return Err(crate::chemistry::InvalidState("Chapman overflow"));}
 Ok(value)
}
}