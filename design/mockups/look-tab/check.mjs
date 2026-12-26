import { THEMES } from './themes.js'
const l=(h)=>{const f=(i)=>{const x=parseInt(h.slice(i,i+2),16)/255;return x<=.04045?x/12.92:((x+.055)/1.055)**2.4};return .2126*f(1)+.7152*f(3)+.0722*f(5)}
const r=(a,b)=>{const[x,y]=[l(a),l(b)].sort((p,q)=>q-p);return (x+.05)/(y+.05)}
let n=0,bad=0
for(const [k,t] of Object.entries(THEMES)) for(const m of ['light','dark']){const p=t[m];let min=99
 const c=(f,b)=>{n++;const v=r(p[f],p[b]);min=Math.min(min,v);if(v<4.5){bad++;console.log(k,m,f,'on',b,v.toFixed(2))}}
 for(const b of ['bg','side','up','hov']) for(const f of ['ink','mut','ask','run','fin','bad']) c(f,b)
 c('on','main');console.log(k.padEnd(11),m.padEnd(6),'lowest',min.toFixed(2))}
console.log(n,'pairs,',bad,'under 4.5:1');process.exitCode=bad?1:0
