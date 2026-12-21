// The field: a marsh at dusk, drawn in raw WebGL2. Every flower is a real commit of wisp's repo, planted in order
// along the river; the crew's spirits are its lights; the river's branches are git branches.
// home.js loads it after the page is up and hands it the crew; nothing on the page waits for it.

const T0 = performance.now();
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const lerp = (a, b, t) => a + (b - a) * t;
const ease = (t) => t * t * (3 - 2 * t);
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
const lightMq = matchMedia('(prefers-color-scheme: light)');
const isLight = () => lightMq.matches;
const LEN = 205; // the field's length: first commit at z=0, the latest at z=-LEN

/* ---------- the land, the same maths in JS and GLSL ---------- */
const BR = [[0, 1, 1], [-9, -46, -92], [8.5, -43, -98], [-18, -54, -101], [17.5, -50, -90]]; // offset, leaves at z, merges at z
const river0 = (z) => 4 * Math.sin(z * 0.035) + 1.3 * Math.sin(z * 0.09 + 1);
const chan = (i, z) => {
  const [o, a, b] = BR[i];
  if (!i) return river0(z);
  const w = ease(clamp((a - z) / 13)) * (1 - ease(clamp((b - z) / 13)));
  return river0(z) + w * (o + 0.9 * Math.sin(z * 0.16 + i * 2));
};
const riverD = (x, z) => {
  let d = 1e9;
  for (let i = 0; i < 5; i++) { const c = chan(i, z), k = (chan(i, z + 0.5) - c) * 2; d = Math.min(d, Math.abs(x - c) / Math.sqrt(1 + k * k)); }
  return d;
};
const hill = (x, z) => 0.9 * Math.sin(x * 0.07 + z * 0.045) + 0.5 * Math.sin(x * 0.15 - z * 0.09 + 2) + 0.7 + 7 * ease(clamp((Math.abs(x) - 26) / 60));
const height = (x, z) => lerp(-0.25, hill(x, z), ease(clamp((riverD(x, z) - 1.1) / 4.2)));

const LAND = `
const float W=1.15;
float r0(float z){return 4.*sin(z*.035)+1.3*sin(z*.09+1.);}
float es(float t){t=clamp(t,0.,1.);return t*t*(3.-2.*t);}
float ch(float z,float o,float a,float b,float i){float w=es((a-z)/13.)*(1.-es((b-z)/13.));return r0(z)+w*(o+.9*sin(z*.16+i*2.));}
float dd(float x,float a,float b){float k=(b-a)*2.;return abs(x-a)/sqrt(1.+k*k);}
float riverD(vec2 p){float z=p.y,y=z+.5;float d=dd(p.x,r0(z),r0(y));
 if(z<-38.&&z>-118.){
 ${BR.slice(1).map(([o, a, b], i) => `d=min(d,dd(p.x,ch(z,${o.toFixed(1)},${a.toFixed(1)},${b.toFixed(1)},${i + 1}.),ch(y,${o.toFixed(1)},${a.toFixed(1)},${b.toFixed(1)},${i + 1}.)));`).join('')}
 } return d;}
float hill(vec2 p){return .9*sin(p.x*.07+p.y*.045)+.5*sin(p.x*.15-p.y*.09+2.)+.7+7.*es((abs(p.x)-26.)/60.);}
float land(vec2 p,float d){return mix(-.25,hill(p),es((d-1.1)/4.2));}
float h21(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float ns(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h21(i),h21(i+vec2(1,0)),f.x),mix(h21(i+vec2(0,1)),h21(i+vec2(1,1)),f.x),f.y);}
float fbm(vec2 p){return ns(p)*.5+ns(p*2.03+7.)*.25+ns(p*4.1+3.)*.125+ns(p*8.2)*.0625;}
`;
const COMMON = `#version 300 es
precision highp float;
uniform mat4 VP;uniform vec3 cam;uniform float T,night,fogK,aspect;uniform vec3 Z,M,H,gA,gB,sunD,sunC;
uniform vec4 L[7];uniform vec3 LC[7];uniform vec4 mouse;
${LAND}
vec3 sky(vec3 d){float t=max(d.y,0.);vec3 c=mix(H,M,smoothstep(0.,.2,t));c=mix(c,Z,smoothstep(.12,.75,t));
 float s=max(dot(d,sunD),0.);c+=sunC*(pow(s,6.)*.22+pow(s,40.)*.3);return c;}
vec3 lights(vec3 p){vec3 a=vec3(0);for(int i=0;i<7;i++){vec3 v=L[i].xyz-p;a+=LC[i]*L[i].w/(1.+dot(v,v)*.42);}return a;}
vec3 fog(vec3 c,vec3 p){vec3 v=p-cam;float d=length(v);v/=d;float f=1.-exp(-pow(d*fogK,1.35));vec3 k=sky(normalize(vec3(v.x,.035,v.z)));return mix(c,k,f);}
`;
const FRAG_OUT = `out vec4 o;float dith(){return (h21(gl_FragCoord.xy)-.5)/200.;}vec3 tm(vec3 c){float m=max(max(c.r,c.g),max(c.b,.001));float k=m<.8?m:.8+.2*(1.-exp(-(m-.8)/.3));return mix(c*k/m,vec3(k),clamp((m-1.)*.3,0.,.45));}`;

const S_SKY = [`${COMMON}out vec2 q;void main(){q=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);gl_Position=vec4(q,.99999,1.);}`,
`${COMMON}in vec2 q;uniform mat3 R;uniform float tf;${FRAG_OUT}
float ridge(vec2 a,float f,float s){return ns(a*f+s)*.6+ns(a*f*2.7+s+4.)*.28+ns(a*f*7.+s+9.)*.09;}
void main(){vec3 d=normalize(R*vec3(q.x*aspect*tf,q.y*tf,-1.));vec3 c=sky(d);
 // stars
 if(night>.02&&d.y>.02){vec2 u=d.xz/(d.y+.55)*70.;vec2 g=floor(u);float r=h21(g);vec2 f=fract(u)-.5-(vec2(h21(g+3.),h21(g+9.))-.5)*.7;
  float tw=.65+.35*sin(T*1.7+r*60.);c+=vec3(.85,.95,1.)*smoothstep(.09,.0,length(f))*step(.86,r)*tw*night*smoothstep(.02,.3,d.y)*(.4+r);}
 // sun or moon
 float s=dot(d,sunD);float disc=smoothstep(.99915,.99935,s);vec3 dc=mix(vec3(1.95,1.72,1.3),vec3(.93,.97,.95),night);
 float cr=night>.5?ns(d.xy*90.)*.14:0.;c=mix(c,dc-cr,disc*clamp(length(sunC)*1.4,.35,1.));
 // long painted clouds
 vec2 a=normalize(d.xz);if(d.y>0.){float k0=fbm(a*2.2+vec2(T*.004,d.y*15.));float n=mix(fbm(a*3.1+vec2(d.y*17.+k0*1.3,T*.005+d.y*3.)),k0,.35);float cl=smoothstep(.46,.72,n)*smoothstep(.02,.12,d.y)*smoothstep(.62,.2,d.y);
  vec3 lit=mix(M*1.08,H*1.06+sunC*.18,smoothstep(.5,.0,d.y)*(.5+.5*max(s,0.)));c=mix(c,lit,cl*.55);}
 // far ridges, each paler with distance
 for(int i=0;i<3;i++){float f=float(i);float h=ridge(a,2.6+f*1.7,f*17.+3.)*(.135-f*.034)-.012;float e=smoothstep(.0016,-.0016,d.y-h);
  vec3 rc=mix(mix(H,M,.55),mix(gA,M,.32),(f+.7)/3.);rc=mix(rc,H,smoothstep(h,-.03,d.y)*.55);c=mix(c,rc,e);}
 o=vec4(tm(c)+dith(),1.);}`];

const S_GROUND = [`${COMMON}in vec2 a;uniform vec2 C;out vec3 p;void main(){vec2 u=sign(a)*pow(abs(a),vec2(1.7))*150.+C;float d=riverD(u);p=vec3(u.x,land(u,d),u.y);gl_Position=VP*vec4(p,1.);}`,
`${COMMON}in vec3 p;uniform float trk;uniform float tz[5];uniform vec3 LT[5];const float BO[5]=float[5](${BR.map((b) => b[0].toFixed(1))});const float BA[5]=float[5](${BR.map((b) => b[1].toFixed(1))});const float BB[5]=float[5](${BR.map((b) => b[2].toFixed(1))});${FRAG_OUT}
void main(){float d=riverD(p.xz);float n=fbm(p.xz*.35),n2=fbm(p.xz*2.6);
 vec3 g=mix(gA*.62,mix(gA,gB,.42),clamp(n*1.1+n2*.55-.18,0.,1.));
 float dist=length(p-cam);g=mix(g,mix(gA,gB,.5+.3*n),smoothstep(20.,70.,dist));
 g+=g*lights(p)*2.6+lights(p)*.03;
 g=mix(g,gA*.5,smoothstep(W+.6,W,d)*.6);
 float w=smoothstep(W+.06,W-.06,d);
 if(w>0.){vec3 v=normalize(p-cam);vec2 q=p.xz*vec2(1.6,.8)+vec2(0,T*.55);
  vec2 q2=mat2(.8,.6,-.6,.8)*p.xz*1.1-vec2(T*.3,T*.2);vec2 nn=(vec2(ns(q)-ns(q+vec2(.5,0)),ns(q)-ns(q+vec2(0,.5)))+vec2(ns(q2)-ns(q2+vec2(.5,0)),ns(q2)-ns(q2+vec2(0,.5)))+.35*vec2(sin(q.y*5.+q2.x*3.),cos(q.x*4.+q2.y*3.))*.2)*.17*exp(-dist*.03);
  vec3 N=normalize(vec3(nn.x,1.,nn.y));vec3 r=reflect(v,N);r.y=abs(r.y);
  float fr=.42+.58*pow(1.-max(dot(-v,N),0.),3.);vec3 wc=mix(mix(gA,Z,.6)*.6,sky(r),fr);
  for(int i=0;i<7;i++){vec3 l=L[i].xyz-p;float dl=length(l);wc+=LC[i]*L[i].w*(pow(max(dot(r,l/dl),0.),70.)*1.6+.32/(1.+dl*dl*.6));}
  if(trk>.001){for(int i=0;i<5;i++){float c=i==0?r0(p.z):ch(p.z,BO[i],BA[i],BB[i],float(i));float on=smoothstep(W+.3,0.,abs(p.x-c));float gone=step(tz[i],p.z)*step(p.z,-38.);float tail=exp((tz[i]-p.z)*.055);wc+=trk*on*gone*LT[i]*(.25+1.1*tail);}wc+=trk*M*.35;}
  wc+=sunC*pow(max(dot(r,sunD),0.),180.)*1.2;
  float edge=smoothstep(W-.28,W-.02,d+ns(p.xz*3.+T*.3)*.12);wc=mix(wc,wc*1.12+H*.06,edge*.6);g=mix(g,wc,w);}
 o=vec4(tm(fog(g,p))+dith(),1.);}`];

const SWAY = `vec2 sway(vec2 b,float r){float g=ns(b*.09+vec2(T*.42,T*.13));float a=sin(T*(1.2+r*.7)+r*6.28+b.x*.4)*.12;return vec2(.62,.2)*(g*g*1.25+a-.12);}
vec2 push(vec3 b){vec2 v=b.xz-mouse.xz;float d=length(v)+.001;return v/d*exp(-d*d*.32)*.85*mouse.w;}`;
const S_GRASS = [`${COMMON}in vec2 a;in vec4 s;uniform vec2 C;uniform float S,hh,ww;uniform vec3 right;out float v;out vec3 p;out vec2 r;${SWAY}
void main(){vec2 b=mod(s.xy*S-C,S)-S*.5+C;float d=riverD(b);float y=land(b,d);
 vec2 e=abs(b-C)/(S*.5);float k=smoothstep(1.,.78,max(e.x,e.y))*smoothstep(W-.12,W+.3,d);
 float reed=smoothstep(W+2.4,W+.6,d);float pa=ns(b*.23);
 float h=hh*(.45+.75*s.z)*(.6+.75*pa)*(1.+reed*.55*s.w)*k;
 v=a.y;vec3 q=vec3(b.x,y,b.y);vec2 l=(vec2(cos(s.w*40.),sin(s.w*40.))*.28+sway(b,s.w)+push(q))*h*v*v;
 vec3 sd=normalize(right+vec3(cos(s.z*50.),0.,sin(s.z*50.))*.55);
 q+=vec3(l.x,h*v*(1.-.28*dot(l,l)/(h*h+.01)),l.y)+sd*a.x*ww*(1.-v*.92)*step(.001,k);p=q;r=vec2(s.w,pa);gl_Position=VP*vec4(q,1.);}`,
`${COMMON}in float v;in vec3 p;in vec2 r;${FRAG_OUT}
void main(){float hi=smoothstep(12.,34.,cam.y);vec3 g=mix(gA*.7,gB*(.72+.5*r.x),mix(v*v*.75+v*.25,.55+.3*v,hi));g=mix(g,g*vec3(1.22,1.02,.62),smoothstep(.45,.8,r.y)*.6);
 vec3 l=lights(p);g+=(g*3.4+.05)*l*(.25+v);vec3 e=normalize(p-cam);g+=(sunC*.55+H*.05)*gB*pow(v,2.)*(.25+pow(max(dot(e,sunD),0.),3.)*2.2)*exp(-length(p-cam)*.022);
 o=vec4(tm(fog(g,p))+dith(),1.);}`];

// commit stalks (s = x, z, seed, type) and their flowers
const PICK = `uniform float hot,lit,upto;uniform vec3 TC[7];
vec3 tip(vec4 s,out vec3 b,out float h,out vec2 l){float d=riverD(s.xy);b=vec3(s.x,land(s.xy,d),s.y);h=1.15+1.25*s.z;l=(sway(s.xy,s.z)*.6+push(b)*.4+vec2(cos(s.z*90.),sin(s.z*90.))*.16)*h;return b+vec3(l.x,h*.97,l.y);}`;
const S_STALK = [`${COMMON}in vec2 a;in vec4 s;uniform vec3 right;out float v;out vec3 p;flat out float k;${SWAY}${PICK}
void main(){vec3 b;float h;vec2 l;tip(s,b,h,l);v=a.y;k=float(gl_InstanceID)==hot?1.:0.;float dist=length(b-cam);
 vec3 q=b+vec3(l.x*v*v,h*.97*v,l.y*v*v)+right*a.x*(.012+dist*.0006)*(1.+k*1.6);p=q;gl_Position=VP*vec4(q,1.);}`,
`${COMMON}in float v;in vec3 p;flat in float k;${FRAG_OUT}
void main(){vec3 g=mix(gA,gB*.95,v);g+=(g*3.+.05)*lights(p)*(.3+v);g=mix(g,vec3(1.,.95,.8),k*(.35+.65*v));o=vec4(tm(fog(g,p))+dith(),1.);}`];
const S_BUD = [`${COMMON}in vec2 a;in vec4 s;uniform vec3 right,up;out vec2 u;out vec3 p,c;flat out float k,sd;${SWAY}${PICK}
void main(){vec3 b;float h;vec2 l;vec3 t=tip(s,b,h,l);k=float(gl_InstanceID)==hot?1.:0.;sd=s.z;u=a*1.0;float dist=length(t-cam);
 float R=(.115+.06*fract(s.z*7.))*(1.+k*1.1)+dist*.0016;R*=smoothstep(130.,95.,dist);
 vec3 f=normalize(cam-t);vec3 U=normalize(mix(up,vec3(0,1,0),.4));p=t+right*a.x*R+U*a.y*R;c=TC[int(s.w)];gl_Position=VP*vec4(p,1.);}`,
`${COMMON}in vec2 u;in vec3 p,c;flat in float k,sd;${FRAG_OUT}
void main(){float r=length(u),a=atan(u.y,u.x)+sd*6.28;float n=5.+floor(sd*3.99);float pe=.62+.36*abs(cos(a*n*.5));
 if(r>pe)discard;vec3 g=c*(.62+.5*r);g=mix(g,vec3(1.,.86,.45),smoothstep(.27,.2,r));
 g=g*mix(1.,.3,night)+g*min(lights(p),vec3(1.1))*mix(.5,1.25,night);g+=c*night*.42*smoothstep(1.,.1,r);g=mix(g,vec3(1.,.97,.88)*(.8+.4*c),k*.7);
 o=vec4(tm(mix(fog(g,p),g,.35*night+.6*k))+dith(),1.);}`];

const S_SPRITE = [`${COMMON}in vec2 a;in vec4 s;in vec4 m;uniform vec3 right,up;out vec2 u;out vec4 q;out vec3 p;
void main(){p=s.xyz+(right*a.x+up*a.y)*s.w;u=a*.5+.5;q=m;gl_Position=VP*vec4(p,1.);}`,
`${COMMON}in vec2 u;in vec4 q;in vec3 p;uniform sampler2D tx;uniform float mode;${FRAG_OUT}
void main(){ if(mode<.5){vec2 t=vec2((q.x+u.x)/8.,(q.y+1.-u.y)/2.);vec4 c=texture(tx,t);if(c.a<.01)discard;c.rgb*=mix(1.,.94,night);o=c*q.z;}
 else{float r=length(u-.5)*2.;float g=pow(max(1.-r,0.),mode>1.5?2.6:2.3);o=vec4(q.xyz*g*q.w,0.);} }`];

/* ---------- a day in the marsh: one palette per scene ---------- */
const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
const P = (Z, M, H, gA, gB, sun, sc, night, fogK, lamp) => ({ Z: hex(Z), M: hex(M), H: hex(H), gA: hex(gA), gB: hex(gB), sun, sunC: hex(sc), night, fogK, lamp });
// sun = [azimuth, elevation]
const DAY = {
  dark: [
    P('#0a2233', '#235061', '#e98f64', '#0d2322', '#4d7a55', [0.42, 0.045], '#ff9a5c', 0.22, 0.0125, 1.0),
    P('#081c2b', '#1b4152', '#b8705f', '#0a1d1e', '#3b664d', [0.55, 0.0], '#c06048', 0.45, 0.0125, 1.25),
    P('#061521', '#12333f', '#3c6a70', '#0a1f1f', '#2d5747', [0.6, 0.3], '#20404a', 0.7, 0.004, 1.7),
    P('#030b14', '#0a2230', '#1b4650', '#061414', '#1f4540', [0.3, 0.27], '#3d6a70', 1.0, 0.0125, 1.9),
    P('#17394e', '#4f7f8a', '#e9ab84', '#0f2a26', '#5b8557', [0.35, 0.03], '#ffa870', 0.25, 0.013, 1.0),
    P('#174a62', '#4c8490', '#ffbd86', '#17372c', '#87a55b', [Math.PI + 0.42, 0.06], '#ff9c50', 0, 0.0062, 0.45),
  ],
  light: [
    P('#7fbccb', '#cbe5dd', '#fff0cd', '#2c5a3d', '#a6c265', [0.42, 0.26], '#a8874a', 0, 0.0095, 0.35),
    P('#79b0c2', '#d9dfc4', '#ffd79a', '#2c5439', '#aab957', [0.55, 0.15], '#b8823c', 0, 0.0105, 0.5),
    P('#6b9fb0', '#cfd3b0', '#ffc27c', '#2a5538', '#94ad56', [0.6, 0.3], '#b07a40', 0, 0.0035, 0.8),
    P('#081a2a', '#143a4a', '#3f7478', '#0a1f1e', '#2c5b4c', [0.3, 0.27], '#4a7a7c', 1, 0.0125, 1.9),
    P('#8dbccb', '#e6dccb', '#ffc9a0', '#2b553c', '#a0b862', [0.35, 0.06], '#c08050', 0, 0.0125, 0.6),
    P('#86c2d0', '#d6ebdf', '#fff0cb', '#2f5f3e', '#b2c968', [Math.PI + 0.42, 0.17], '#9a7a44', 0, 0.0075, 0.3),
  ],
};
const TYPES = ['#ffb347', '#38cfae', '#f1efe0', '#a9b8ff', '#d9a3c4', '#ff6f59', '#6cc4ff'];

// where you stand in each scene: x, y, z, yaw, pitch, fov
const CAM = [[0, 2.2, 9, 0, 0.185, 46], [0, 2.3, -15, -0.06, 0.09, 44], [-13.5, 46, -48, 0, -1.12, 46], [-1.5, 2.7, -118, 0.05, 0.2, 46], [2.6, 2.9, -149, -0.12, 0.075, 40], [0, 12, -LEN - 9, Math.PI, 0.05, 50]];

const PH = [0.1, 0.03, 0.16, 0.06, -0.075, 0]; // a phone tilts its head, so the words keep the sky

/* ---------- gl plumbing ---------- */
const cv = $('#field');
const gl = cv.getContext('webgl2', { antialias: true, alpha: false, powerPreference: 'high-performance' });
let CREW = [], spiritSvg = null;

function program([vs, fs], attrs) {
  const p = gl.createProgram();
  for (const [t, s] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) { const o = gl.createShader(t); gl.shaderSource(o, s); gl.compileShader(o); gl.attachShader(p, o); p['s' + t] = o; }
  attrs.forEach((n, i) => gl.bindAttribLocation(p, i, n));
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error((gl.getShaderInfoLog(p['s' + gl.VERTEX_SHADER]) || '') + (gl.getShaderInfoLog(p['s' + gl.FRAGMENT_SHADER]) || '') + gl.getProgramInfoLog(p));
  const u = {}; const n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS);
  for (let i = 0; i < n; i++) { const a = gl.getActiveUniform(p, i); u[a.name.replace('[0]', '')] = gl.getUniformLocation(p, a.name); }
  return { p, u };
}
const buf = (data, use = gl.STATIC_DRAW, t = gl.ARRAY_BUFFER) => { const b = gl.createBuffer(); gl.bindBuffer(t, b); gl.bufferData(t, data, use); return b; };
function vao(list, idx) {
  const v = gl.createVertexArray(); gl.bindVertexArray(v);
  list.forEach(([b, size, div], i) => { gl.bindBuffer(gl.ARRAY_BUFFER, b); gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, size, gl.FLOAT, false, 0, 0); if (div) gl.vertexAttribDivisor(i, div); });
  if (idx) gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, idx);
  gl.bindVertexArray(null); return v;
}
const rng = (s) => () => { s |= 0; s = (s + 0x6d2b79f5) | 0; let t = Math.imul(s ^ (s >>> 15), 1 | s); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };

/** Draws the field on #field. `data` is the commits' address. Rejects when this browser can't (home.js shows a plain sky). */
export async function start(crew, svg, data) {
  if (!gl) throw new Error('no WebGL2');
  CREW = crew; spiritSvg = svg;
  cv.addEventListener('webglcontextlost', () => document.documentElement.classList.add('no-gl'));
  const small = Math.min(innerWidth, innerHeight) < 620;
  const pSky = program(S_SKY, []), pGround = program(S_GROUND, ['a']), pGrass = program(S_GRASS, ['a', 's']);
  const pStalk = program(S_STALK, ['a', 's']), pBud = program(S_BUD, ['a', 's']), pSpr = program(S_SPRITE, ['a', 's', 'm']);
  const rand = rng(7);

  const GN = small ? 110 : 170; const gv = []; const gi = [];
  for (let j = 0; j <= GN; j++) for (let i = 0; i <= GN; i++) gv.push((i / GN) * 2 - 1, (j / GN) * 2 - 1);
  for (let j = 0; j < GN; j++) for (let i = 0; i < GN; i++) { const a = j * (GN + 1) + i; gi.push(a, a + 1, a + GN + 1, a + 1, a + GN + 2, a + GN + 1); }
  const vGround = vao([[buf(new Float32Array(gv)), 2]], buf(new Uint32Array(gi), gl.STATIC_DRAW, gl.ELEMENT_ARRAY_BUFFER));
  const strip = (n) => { const o = []; for (let i = 0; i < n; i++) o.push(-1, i / n, 1, i / n); o.push(0, 1); return buf(new Float32Array(o)); };
  const seeds = (n) => { const f = new Float32Array(n * 4); for (let i = 0; i < f.length; i++) f[i] = rand(); return buf(f); };
  const N1 = small ? 15000 : 46000, N2 = small ? 12000 : 34000;
  const vNear = vao([[strip(4), 2], [seeds(N1), 4, 1]]), vFar = vao([[strip(2), 2], [seeds(N2), 4, 1]]);

  /* spirits, two frames each: eyes open, eyes shut */
  const atlas = document.createElement('canvas'); atlas.width = 2048; atlas.height = 512; const ax = atlas.getContext('2d');
  await Promise.all(CREW.flatMap((c, i) => [0, 1].map((shut) => new Promise((ok) => { const im = new Image(); im.onload = () => { ax.drawImage(im, i * 256 + 8, shut * 256 + 8, 240, 240); ok(); }; im.onerror = ok; im.src = 'data:image/svg+xml,' + encodeURIComponent(spiritSvg(c.code, shut === 1)); }))));
  const tx = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, tx); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, atlas); gl.generateMipmap(gl.TEXTURE_2D);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  const quad = buf(new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]));
  const NF = small ? 70 : 170, NS = 8 + 8 + NF + 1;
  const sA = new Float32Array(NS * 4), sM = new Float32Array(NS * 4); const bA = buf(sA, gl.DYNAMIC_DRAW), bM = buf(sM, gl.DYNAMIC_DRAW);
  const vSpr = vao([[quad, 2], [bA, 4, 1], [bM, 4, 1]]);
  const flies = Array.from({ length: NF }, () => [rand(), rand(), rand(), rand()]);

  /* the commits */
  let commits = [], cs = new Float32Array(0), vStalk = null, vBud = null, tips = null;
  fetch(data).then((r) => (r.ok ? r.json() : Promise.reject(new Error(`the field's commits: ${r.status}`)))).then((d) => {
    commits = d; const n = d.length; cs = new Float32Array(n * 4); tips = new Float32Array(n * 3); const r = rng(42);
    for (let i = 0; i < n; i++) {
      let x = 0, z = 0, k = 0;
      do { z = 3 - (i / n) * LEN + (r() - 0.5) * 5; const g = (r() + r() + r() - 1.5) / 1.5; x = river0(z) + g * 24 + Math.sign(g) * 1.2; } while ((riverD(x, z) < 1.7 || (z > -3 && x < -3) || CAM.some((c, j) => j !== 2 && Math.hypot(x - c[0], z - c[2]) < 5.2)) && ++k < 60);
      const s = r(); cs.set([x, z, s, d[i][3]], i * 4); tips.set([x, height(x, z) + (1.15 + 1.25 * s) * 0.97, z], i * 3);
    }
    const b = buf(cs); vStalk = vao([[strip(3), 2], [b, 4, 1]]); vBud = vao([[quad, 2], [b, 4, 1]]);
    document.documentElement.classList.add('planted'); let c0 = Math.floor(n * 0.76); while (c0 < n - 1 && words(d[c0][2]).length > 60) c0++; choose(c0);
  }).catch(() => {}); // no commits: grass, river and spirits, and the page says the rest

  /* ---------- scroll → s, the scene you're in (0…5) ---------- */
  const scenes = $$('[data-scene]'); let marks = []; let W = 0, Hh = 0, dpr = 1, q = 1;
  const measure = () => {
    W = innerWidth; Hh = innerHeight; dpr = Math.min(devicePixelRatio || 1, small ? 1.6 : 1.5) * q;
    cv.width = Math.round(W * dpr); cv.height = Math.round(Hh * dpr);
    marks = scenes.map((e) => { const r = e.getBoundingClientRect(); const top = r.top + scrollY; return [top, top + Math.max(0, r.height - Hh)]; });
  };
  measure(); addEventListener('resize', measure); document.fonts?.ready.then(measure);
  const where = () => { // rests on a scene while its text is pinned, travels between
    const y = scrollY; let s = 0;
    for (let i = 0; i < marks.length; i++) {
      const [a, b] = marks[i]; if (y >= a) s = i; if (y > b && i + 1 < marks.length) s = i + clamp((y - b) / (marks[i + 1][0] - b));
      if (y >= a && y <= b) s = i;
    }
    return s;
  };

  /* ---------- the pointer is a light too ---------- */
  const ptr = { x: 0.68, y: 0.7, on: 0, sx: 0.68, sy: 0.7, px: -1, py: -1, moved: 0 };
  addEventListener('pointermove', (e) => { ptr.x = e.clientX / W; ptr.y = e.clientY / Hh; ptr.px = e.clientX; ptr.py = e.clientY; ptr.on = 1; ptr.moved = 1; ptr.ui = !!e.target.closest?.('a,button,.solid,.panel,header,dialog'); }, { passive: true });
  addEventListener('pointerdown', (e) => { if (e.pointerType === 'touch') { ptr.px = e.clientX; ptr.py = e.clientY; ptr.on = 1; ptr.ui = !!e.target.closest?.('a,button,.solid,.panel,header,dialog'); } }, { passive: true }); // a first tap names the flower, a second opens it
  document.addEventListener('pointerleave', () => { ptr.on = 0; hover(-1); });
  let hot = -1, picked = -1; const tipEl = $('#tip');
  const TNAME = ['Feature', 'Fix', 'Docs', 'Tests', 'Upkeep', 'Speed', 'Refactor'];
  const nice = (d) => new Date(d + 'T12:00').toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' });
  const words = (s) => s.replace(/^[a-z]+(\([^)]*\))?!?:\s*/i, '').replace(/\s*\(#\d+\)\s*$/, '');
  function hover(i) {
    if (i === hot) return; hot = i;
    if (i < 0) { tipEl.hidden = true; document.body.style.cursor = ''; return; }
    const c = commits[i]; tipEl.hidden = false; document.body.style.cursor = 'pointer';
    tipEl.style.setProperty('--c', TYPES[c[3]]); $('b', tipEl).textContent = words(c[2]);
    $('span', tipEl).textContent = `${TNAME[c[3]]}, ${nice(c[1])}${c[4] ? ', written with an agent' : ''}`; chime(c[3], i);
  }
  addEventListener('click', (e) => { if (hot < 0 || e.target.closest('a,button,.panel,.solid,header,dialog')) return; if (Math.round(S) === 4) { mine = true; choose(hot); } else open(`https://github.com/WispAgents/wisp/commit/${commits[hot][0]}`, '_blank', 'noopener'); });
  function choose(i) {
    picked = i; const c = commits[i]; const p = $('#blame'); if (!p || !c) return;
    p.style.setProperty('--c', TYPES[c[3]]); $('.b-cmd', p).textContent = `wisp blame ${c[0]}`; $('.b-what', p).textContent = words(c[2]);
    $('.b-when', p).textContent = `${nice(c[1])}, change ${(i + 1).toLocaleString('en')} of ${commits.length.toLocaleString('en')}`;
    $('.b-who', p).textContent = c[4] ? 'Written with an agent' : 'No agent named on it'; $('.b-link', p).href = `https://github.com/WispAgents/wisp/commit/${c[0]}`;
  }
  let mine = false;
  const pickNear = () => { const near = []; for (let i = 0; i < commits.length; i++) { const v = scr[i]; const L0 = words(commits[i][2]).length; if (v && i !== picked && L0 > 18 && L0 < 78 && v[0] > W * (small ? 0.15 : 0.56) && v[0] < W * 0.9 && v[1] > Hh * 0.3 && v[1] < Hh * (small ? 0.545 : 0.8) && v[2] < (small ? 30 : 16)) near.push(i); } if (near.length) { choose(near[Math.floor(Math.random() * near.length)]); return true; } return false; };
  $('#another')?.addEventListener('click', () => { mine = true; if (pickNear()) chime(commits[picked][3], picked); });

  /* ---------- sound, off until asked: wind, and a bell per flower ---------- */
  let ac = null, wind = null;
  $('#sound')?.addEventListener('click', (e) => {
    const b = e.currentTarget; const on = b.getAttribute('aria-pressed') !== 'true'; b.setAttribute('aria-pressed', on); b.textContent = on ? 'Sound on' : 'Sound off';
    if (on && !ac) {
      ac = new AudioContext(); const n = ac.createBuffer(1, ac.sampleRate * 4, ac.sampleRate); const d = n.getChannelData(0); let l = 0; for (let i = 0; i < d.length; i++) { l = l * 0.985 + (Math.random() * 2 - 1) * 0.015; d[i] = l * 6; }
      for (let i = 0; i < 4000; i++) { const k = i / 4000; d[i] = d[i] * k + d[d.length - 4000 + i] * (1 - k); }
      const src = ac.createBufferSource(); src.buffer = n; src.loop = true; src.loopEnd = 4 - 4000 / ac.sampleRate; const f = ac.createBiquadFilter(); f.type = 'lowpass'; f.frequency.value = 520; wind = ac.createGain(); wind.gain.value = 0; src.connect(f).connect(wind).connect(ac.destination); src.start();
      const lfo = ac.createOscillator(); lfo.frequency.value = 0.09; const lg = ac.createGain(); lg.gain.value = 240; lfo.connect(lg).connect(f.frequency); lfo.start();
    }
    if (ac) { ac.resume(); wind.gain.linearRampToValueAtTime(on ? 0.16 : 0, ac.currentTime + 0.8); ac.on = on; }
  });
  function chime(t, i) {
    if (!ac?.on) return; const sc = [0, 2, 4, 7, 9, 12, 14]; const f = 392 * 2 ** ((sc[t] + (i % 2) * 12) / 12); const g = ac.createGain(); const n = ac.currentTime;
    g.gain.setValueAtTime(0, n); g.gain.linearRampToValueAtTime(0.06, n + 0.008); g.gain.exponentialRampToValueAtTime(0.0001, n + 1.6); g.connect(ac.destination);
    for (const [m, v] of [[1, 1], [2.76, 0.25]]) { const o = ac.createOscillator(); const og = ac.createGain(); og.gain.value = v; o.frequency.value = f * m; o.connect(og).connect(g); o.start(n); o.stop(n + 1.7); }
  }

  /* ---------- the crew: who's declared, and where each stands in each scene ---------- */
  const on = CREW.map((c) => (c.on ? 1 : 0)); const amt = CREW.map(() => 0); const hop = CREW.map(() => 0);
  addEventListener('crew', (e) => { on[e.detail.i] = e.detail.on ? 1 : 0; if (e.detail.on) hop[e.detail.i] = 1; });
  const HERO = [[2.3, 2.7, -4.5, 1.25], [5.9, 3.6, -8, 1.2], [4.0, 1.75, -1.2, 0.85], [9.6, 4.2, -9, 1.15], [-1.6, 1.9, -13, 1.1], [6.6, 2.35, -2.5, 0.72], [1.2, 4.6, -19, 1.1], [13.4, 6.4, -18, 1.2]];
  const P_HERO = [[-1.5, 2.0, -2.5, 0.95], [1.9, 2.9, -5, 1.0], [0.75, 1.5, 0.6, 0.6], [4.0, 5.0, -15, 1.0], [-4.4, 3.4, -14, 1.0], [2.3, 1.5, 0.4, 0.5], [0.2, 4.1, -15, 0.95], [-2.6, 5.6, -22, 1.0]];
  const P_DECL = [[-1.5, 3.9, -25.5], [0.5, 3.8, -24.8], [1.9, 5.0, -26.5], [-0.6, 5.7, -28], [-2.4, 6.0, -29], [1.0, 6.6, -29.5]];
  const DECL = [[0.1, 3.0, -25.5], [2.3, 2.5, -24.6], [4.5, 3.5, -26], [1.7, 4.7, -28], [3.9, 1.9, -24], [0.9, 1.7, -23.6], [-1.6, 4.9, -30], [6.4, 5.2, -30]];
  const NIGHT = [[-5.6, 1.7, -129], [2.6, 2.0, -128.5], [0.2, 2.4, -134], [-10, 1.8, -134], [-8.5, 2.2, -139], [9.5, 2.4, -142], [-2, 2.2, -150], [13, 3, -150]];
  const TRACK = [[0, 0, 0], [6.6, 3.3, -164], [-4, 2.2, -168], [4.6, 4.6, -172], [-9, 3, -170], [1.5, 3.4, -176], [11.5, 4.2, -170], [-14, 4, -178]];
  let tall = false; const taskT = CREW.map((_, i) => i * 0.19);
  const at = [0, 0, 0, 1];
  function place(i, k, t, sx) {
    if (k === 0) { if (tall) return P_HERO[i]; const h = HERO[i]; return [h[0] * lerp(0.7, 1, sx), h[1], h[2], h[3]]; }
    if (k === 1) { const d = tall && P_DECL[i] ? P_DECL[i] : DECL[i]; return [d[0], d[1], d[2], tall ? 0.8 : 0.92]; }
    if (k === 2) { const c = i % 5; const u = still ? [0.5, 0.2, 0.66, 0.78, 0.34][c] : (taskT[i] + t * (0.016 + c * 0.0017)) % 1; const z = lerp(-44, -104, u); return [chan(c, z), 2.2, z, i < 5 ? 2.0 : 0]; }
    if (k === 3) { const n = NIGHT[i]; const w = still ? 0 : t * 0.35 + i * 2; return [n[0] * lerp(0.45, 1, sx) + Math.sin(w) * 1.3, height(n[0], n[2]) + n[1], n[2] + Math.cos(w * 0.8) * 1.1, 0.95]; }
    if (k === 4) { if (!i && tips && picked >= 0) { const j = picked * 3; return [tips[j] - 0.75, tips[j + 1] + 0.5, tips[j + 2] - 0.2, 0.62]; } const n = TRACK[i]; return [n[0] * lerp(0.5, 1, sx), n[1], n[2], 0.85]; }
    const o = (i - 3.5) * 1.75 * lerp(0.42, 1, sx); return [-o, 9.6 + Math.sin(i * 1.7) * 0.35 + (small ? -0.4 : 0), -LEN + 4.5 + Math.abs(i - 3.5) * 0.35, 0.8];
  }

  /* ---------- frame ---------- */
  const mul = (a, b) => { const o = new Float32Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) { let s = 0; for (let k = 0; k < 4; k++) s += a[k * 4 + r] * b[c * 4 + k]; o[c * 4 + r] = s; } return o; };
  let S = where(), last = performance.now(), slow = 0, fast = 0, lum = -1; const scr = []; let VP = null, cam = null, m3 = null;
  const labels = $$('#lanes li'); const clock = $('#clock'); const dateEl = $('#date'); const thread = $('#thread path');
  const proj = (x, y, z) => { const w = VP[3] * x + VP[7] * y + VP[11] * z + VP[15]; return [((VP[0] * x + VP[4] * y + VP[8] * z + VP[12]) / w * 0.5 + 0.5) * W, (0.5 - (VP[1] * x + VP[5] * y + VP[9] * z + VP[13]) / w * 0.5) * Hh, w]; };
  let themeL = isLight(); const reTheme = () => { themeL = isLight(); lum = -1; }; reTheme(); lightMq.addEventListener('change', reTheme);

  function setU(pr, pal, C) {
    gl.useProgram(pr.p); const u = pr.u; gl.uniformMatrix4fv(u.VP, false, VP); gl.uniform3fv(u.cam, cam); gl.uniform1f(u.T, pal.T); gl.uniform1f(u.night, pal.night); gl.uniform1f(u.fogK, pal.fogK); gl.uniform1f(u.aspect, W / Hh);
    for (const k of ['Z', 'M', 'H', 'gA', 'gB', 'sunC', 'sunD']) if (u[k]) gl.uniform3fv(u[k], pal[k]);
    if (u.L) gl.uniform4fv(u.L, pal.L); if (u.LC) gl.uniform3fv(u.LC, pal.LC); if (u.mouse) gl.uniform4fv(u.mouse, pal.mouse);
    if (u.right) gl.uniform3fv(u.right, m3.r); if (u.up) gl.uniform3fv(u.up, m3.u); if (u.C) gl.uniform2fv(u.C, C);
    if (u.hot) gl.uniform1f(u.hot, hot >= 0 ? hot : Math.round(S) === 4 ? picked : -1); if (u.TC) gl.uniform3fv(u.TC, TYPES.flatMap(hex));
  }

  function frame(now) {
    requestAnimationFrame(frame);
    if (document.hidden || scrollY > marks.at(-1)[1] + Hh * 1.05) { last = now; return; }
    const dt = Math.min(0.05, (now - last) / 1000); const raw = now - last; last = now;
    if (raw > 27) slow++; else fast++; if (slow + fast > 70) { if (slow > 45 && q > 0.55) { q *= 0.82; measure(); } slow = fast = 0; } // too slow here? draw fewer pixels
    const target = where(); S += (target - S) * (still ? 1 : 1 - Math.exp(-dt * 5.5)); if (Math.abs(target - S) < 0.0004) S = target;
    const t = still ? 12 : (now - T0) / 1000; const k = Math.min(4, Math.floor(S)); const f = ease(S - k);
    const asp = W / Hh; tall = asp < 0.8; const sx = clamp((asp - 0.45) / 1.0);

    // camera
    const a = CAM[k], b = CAM[k + 1]; const g = a.map((v, i) => lerp(v, b[i], f));
    if (k === 1 || k === 2) g[1] = lerp(a[1], b[1], k === 1 ? f * f : 1 - (1 - f) * (1 - f)); // rise late, land early
    ptr.sx += (ptr.x - ptr.sx) * 0.05; ptr.sy += (ptr.y - ptr.sy) * 0.05;
    const par = still ? 0 : 1; g[3] += (ptr.sx - 0.5) * 0.07 * par; g[4] -= (ptr.sy - 0.5) * 0.035 * par; g[0] += Math.sin(t * 0.21) * 0.12 * par; g[1] += Math.sin(t * 0.33) * 0.05 * par;
    if (tall) g[4] += lerp(PH[k], PH[k + 1], f);
    g[1] = Math.max(g[1], height(g[0], g[2]) + 1.15);
    if (asp < 1) { const m = 1 - Math.min(1, Math.abs(S - 2)); g[0] += 13.5 * m; g[1] += 24 * m; g[2] += 12 * m; }
    const [x, y, z, yaw, pit] = g; const fov = (asp < 1 ? g[5] * lerp(1.42, 1, clamp((asp - 0.45) / 0.55)) : g[5]) * Math.PI / 180;
    const cp = Math.cos(pit), D = [Math.sin(yaw) * cp, Math.sin(pit), -Math.cos(yaw) * cp], Rr = [Math.cos(yaw), 0, Math.sin(yaw)]; const U = [Rr[1] * D[2] - Rr[2] * D[1], Rr[2] * D[0] - Rr[0] * D[2], Rr[0] * D[1] - Rr[1] * D[0]];
    cam = [x, y, z]; m3 = { r: Rr, u: U }; const tf = Math.tan(fov / 2); const nn = 0.15, ff = 420;
    const V = new Float32Array([Rr[0], U[0], -D[0], 0, Rr[1], U[1], -D[1], 0, Rr[2], U[2], -D[2], 0, -(Rr[0] * x + Rr[2] * z), -(U[0] * x + U[1] * y + U[2] * z), D[0] * x + D[1] * y + D[2] * z, 1]);
    const Pm = new Float32Array([1 / (tf * asp), 0, 0, 0, 0, 1 / tf, 0, 0, 0, 0, (ff + nn) / (nn - ff), -1, 0, 0, (2 * ff * nn) / (nn - ff), 0]);
    VP = mul(Pm, V);

    // the hour
    const pa = DAY[themeL ? 'light' : 'dark']; const A = pa[k], B = pa[k + 1]; const pal = { T: t };
    for (const n of ['Z', 'M', 'H', 'gA', 'gB', 'sunC']) pal[n] = A[n].map((v, i) => lerp(v, B[n][i], f));
    for (const n of ['night', 'fogK', 'lamp']) pal[n] = lerp(A[n], B[n], f);
    const far = (n) => (tall && n === 3 ? 0.9 : pa[n].sun[0]); const az = lerp(far(k), far(k + 1), f), el = lerp(A.sun[1], B.sun[1], f) - Math.sin(f * Math.PI) * 0.12; pal.sunD = [Math.sin(az) * Math.cos(el), Math.sin(el), -Math.cos(az) * Math.cos(el)];

    // spirits
    const L = new Float32Array(28), LC = new Float32Array(21); let n = 0; const pos = [];
    for (let i = 0; i < 8; i++) {
      const s = clamp(S + (S % 1 > 0.001 && S % 1 < 0.999 ? (3 - i) * 0.018 : 0), 0, 5); const kk = Math.min(4, Math.floor(s)); const e = ease(s - kk);
      const p0 = place(i, kk, t, sx), p1 = place(i, kk + 1, t, sx); const p = p0.map((v, j) => lerp(v, p1[j], e)); p[1] += Math.sin(e * Math.PI) * 1.4;
      const want = lerp(kk === 1 ? on[i] : 1, kk + 1 === 1 ? on[i] : 1, e); amt[i] += (want - amt[i]) * (1 - Math.exp(-dt * 7)); hop[i] *= Math.exp(-dt * 2.2);
      p[1] += Math.sin(t * 1.25 + i * 1.9) * 0.16 + Math.abs(Math.sin(hop[i] * 9)) * hop[i] * 0.9;
      const r = p[3] * amt[i] * (1 + hop[i] * 0.25); pos.push([p[0], p[1], p[2], r]);
      const blink = (t * 0.8 + i * 1.37) % 4.1 < 0.13; sA.set([p[0], p[1], p[2], r], i * 4); sM.set([i, blink && !still ? 1 : 0, clamp(amt[i] * 1.5), 0], i * 4);
      const c = CREW[i].rgb; sA.set([p[0], p[1], p[2], r * (3.4 + pal.lamp * 1.3)], (8 + i) * 4); sM.set([...c, (0.1 + 0.3 * pal.lamp * 0.62) * amt[i]], (8 + i) * 4);
    }
    // the six nearest light the grass; the seventh light is you
    pos.map((p, i) => [Math.hypot(p[0] - x, p[1] - y, p[2] - z), i]).sort((u, v) => u[0] - v[0]).slice(0, 6).forEach(([, i], j) => { const p = pos[i]; L.set([p[0], p[1], p[2], p[3] * pal.lamp * 1.5], j * 4); LC.set(CREW[i].rgb, j * 3); });
    const nx = (ptr.sx * 2 - 1) * tf * asp, ny = (1 - ptr.sy * 2) * tf; const rd = [Rr[0] * nx + U[0] * ny + D[0], U[1] * ny + D[1], Rr[2] * nx + U[2] * ny + D[2]]; let tt = rd[1] < -0.02 ? (0.9 - y) / rd[1] : 14; tt = clamp(tt, 3, y > 15 ? 80 : 16);
    const mp = [x + rd[0] * tt, y + rd[1] * tt, z + rd[2] * tt]; if (y < 15) mp[1] = Math.max(height(mp[0], mp[2]) + 1.1, Math.min(mp[1], 3)); const mo = (small ? 0 : 1) * (ptr.moved ? 1 : 0.35);
    L.set([mp[0], mp[1], mp[2], pal.lamp * 0.85 * mo], 24); LC.set([1, 0.86, 0.6], 18); pal.mouse = [mp[0], mp[1], mp[2], mo * (y < 15 ? 1 : 0)]; pal.L = L; pal.LC = LC;
    // fireflies
    n = 16; for (const q4 of flies) { const w = t * (0.2 + q4[2] * 0.3); const R0 = y > 15 ? 34 : 17; const bx = x + D[0] * 14 + (((q4[0] * 60 - x) % 60 + 90) % 60 - 30) * (R0 / 30) + Math.sin(w + q4[3] * 9) * 0.9; const bz = z + D[2] * 14 + (((q4[1] * 60 - z) % 60 + 90) % 60 - 30) * (R0 / 30) + Math.cos(w * 1.3 + q4[0] * 9) * 0.9; const by = height(bx, bz) + 0.5 + q4[2] * 2.6 + Math.sin(w * 2) * 0.3; const gl0 = Math.max(0, Math.sin(t * (0.6 + q4[3]) + q4[0] * 30)); sA.set([bx, by, bz, 0.09 + 0.05 * q4[3]], n * 4); sM.set([1, 0.86, 0.5, gl0 * lerp(0.35, 1.2, pal.night)], n * 4); n++; }
    sA.set([mp[0], mp[1], mp[2], 1.5], n * 4); sM.set([1, 0.86, 0.6, 0.28 * pal.lamp * mo * (ptr.moved ? 1 : 0)], n * 4); n++;

    // draw
    gl.viewport(0, 0, cv.width, cv.height); gl.depthMask(true); gl.clear(gl.DEPTH_BUFFER_BIT); gl.disable(gl.BLEND); gl.disable(gl.DEPTH_TEST);
    const C = [x + D[0] * 15, z + D[2] * 15]; setU(pSky, pal, C); gl.uniformMatrix3fv(pSky.u.R, false, [...Rr, ...U, -D[0], -D[1], -D[2]]); gl.uniform1f(pSky.u.tf, tf); gl.bindVertexArray(vEmpty); gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL);
    setU(pGround, pal, C); gl.uniform1f(pGround.u.trk, clamp(1 - Math.abs(S - 2) * 1.6)); gl.uniform1fv(pGround.u.tz, pos.slice(0, 5).map((p) => p[2])); gl.uniform3fv(pGround.u.LT, CREW.slice(0, 5).flatMap((c) => c.rgb)); gl.bindVertexArray(vGround); gl.drawElements(gl.TRIANGLES, gi.length, gl.UNSIGNED_INT, 0);
    const high = clamp((y - 6) / 22);
    setU(pGrass, pal, C); const gu = pGrass.u; const fr = q < 0.7 ? 0.55 : 1;
    if (high < 1) { gl.uniform1f(gu.S, 40); gl.uniform1f(gu.hh, 0.95 * (1 - high)); gl.uniform1f(gu.ww, 0.026); gl.bindVertexArray(vNear); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 9, Math.round(N1 * fr)); }
    gl.uniform2fv(gu.C, [x + D[0] * 50 * (1 - high) + D[0] * 10, z + D[2] * 50 * (1 - high) + D[2] * 10]); gl.uniform1f(gu.S, lerp(125, 100, high)); gl.uniform1f(gu.hh, 1.15); gl.uniform1f(gu.ww, 0.085); gl.bindVertexArray(vFar); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 5, Math.round(N2 * fr));
    if (vStalk) { const cnt = commits.length; setU(pStalk, pal, C); gl.bindVertexArray(vStalk); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 7, cnt); setU(pBud, pal, C); gl.bindVertexArray(vBud); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, cnt); }
    gl.bindBuffer(gl.ARRAY_BUFFER, bA); gl.bufferSubData(gl.ARRAY_BUFFER, 0, sA); gl.bindBuffer(gl.ARRAY_BUFFER, bM); gl.bufferSubData(gl.ARRAY_BUFFER, 0, sM);
    gl.enable(gl.BLEND); gl.depthMask(false); setU(pSpr, pal, C); gl.bindVertexArray(vSpr); gl.bindTexture(gl.TEXTURE_2D, tx);
    const range = (from, cnt) => { gl.bindBuffer(gl.ARRAY_BUFFER, bA); gl.vertexAttribPointer(1, 4, gl.FLOAT, false, 0, from * 16); gl.bindBuffer(gl.ARRAY_BUFFER, bM); gl.vertexAttribPointer(2, 4, gl.FLOAT, false, 0, from * 16); gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, cnt); };
    gl.blendFunc(gl.ONE, gl.ONE); if (y > 12) gl.disable(gl.DEPTH_TEST); gl.uniform1f(pSpr.u.mode, 1); range(8, 8); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.uniform1f(pSpr.u.mode, 0); range(0, 8); gl.blendFunc(gl.ONE, gl.ONE); gl.uniform1f(pSpr.u.mode, 2); range(16, NF + 1); gl.enable(gl.DEPTH_TEST);

    /* ---------- what the page says about it ---------- */
    const lz = pal.Z.map((v, i) => (v + pal.M[i] * 1.4) / 2.4); const l = lz[0] * 0.3 + lz[1] * 0.59 + lz[2] * 0.11; const nowDark = l < 0.52 ? 1 : 0; if (nowDark !== lum) { lum = nowDark; document.documentElement.dataset.sky = nowDark ? 'dark' : 'light'; }
    if (tips) {
      const near = S < 4.6; const ui = ptr.ui || !ptr.on; let best = -1, bd = 26 * 26;
      for (let i = 0; i < commits.length; i++) { const j = i * 3; const dz = (tips[j + 2] - z) * D[2] + (tips[j] - x) * D[0] + (tips[j + 1] - y) * D[1]; if (dz < 1.5 || dz > (y > 6 ? 90 : 30)) { scr[i] = null; continue; } const v = proj(tips[j], tips[j + 1], tips[j + 2]); scr[i] = v; if (!ui) { const e = (v[0] - ptr.px) ** 2 + (v[1] - ptr.py) ** 2; if (e < bd) { bd = e; best = i; } } }
      hover(ui || !near && y > 40 ? -1 : best); if (hot >= 0 && scr[hot]) { const r = tipEl.offsetWidth; const [hx, hy] = scr[hot]; tipEl.style.transform = `translate(${clamp(hx + 18, 8, W - r - 8)}px,${Math.max(72, hy - tipEl.offsetHeight - 12)}px)`; }
      const date = commits[Math.round(clamp((3 - (z + D[2] * 9)) / LEN) * (commits.length - 1))]; if (dateEl && dateEl.dataset.d !== date[1]) { dateEl.dataset.d = date[1]; dateEl.textContent = nice(date[1]); }
      if (S > 3.93 && S < 4.05 && !mine) mine = pickNear(); const tr = clamp(1 - Math.abs(S - 4) * 5); const box = $('#blame'); if (thread) { thread.style.opacity = tr; if (tr > 0 && scr[picked] && box) { const r = box.getBoundingClientRect(); const [hx, hy] = scr[picked]; const below = r.top > hy; const x0 = below ? clamp(hx, r.left + 20, r.right - 20) : r.right, y0 = below ? r.top : r.top + 40; thread.setAttribute('d', below ? `M${x0} ${y0}C${x0} ${y0 - 60} ${hx} ${hy + 70} ${hx} ${hy}` : `M${x0} ${y0}C${lerp(x0, hx, 0.5)} ${y0} ${lerp(x0, hx, 0.5)} ${hy} ${hx} ${hy}`); } else if (tr > 0) thread.style.opacity = 0; }
    }
    const la = clamp(1 - Math.abs(S - 2) * 3.2); labels.forEach((el, i) => { const p = pos[i]; const v = proj(p[0], p[1], p[2]); const left = small ? v[0] > W * 0.5 : i === 2 || i === 4; el.style.opacity = la * clamp((v[1] - 90) / 60) * clamp((Hh - 110 - v[1]) / 50) * (small ? clamp((v[1] - Hh * 0.36) / 40) : 1); const R1 = (p[3] / tf / v[2]) * Hh * 0.5 + 6; el.style.transform = `translate(${left ? Math.max(8, v[0] - R1 - el.offsetWidth) : Math.min(W - 8 - el.offsetWidth, v[0] + R1)}px,${v[1] - 24}px)`; });
    if (clock) { const e = clamp((scrollY - marks[3][0] + Hh * 0.35) / (marks[3][1] - marks[3][0] + Hh * 0.5)); const m = Math.round(lerp(23 * 60 + 48, 30 * 60 + 5, e)) % 1440; const tx2 = `${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`; if (clock.textContent !== tx2) clock.textContent = tx2; $$('#log li').forEach((li) => { const lm = +li.dataset.m; li.classList.toggle('in', (m < 700 ? m + 1440 : m) >= lm); }); }
  }
  const vEmpty = gl.createVertexArray(); requestAnimationFrame((n) => { frame(n); document.documentElement.classList.add('ready'); });
}
