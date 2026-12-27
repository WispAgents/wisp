// Three ways to draw a sandbox with an agent in it. own(svg, prefix): a drawing's gradients get ids of their own.
import { CREW, spiritSvg } from '../../../docs/assets/field/spirits.js';
const PLACES = [['AWS', 'triage'], ['Google Cloud', 'docs'], ['Azure', 'nightly'], ['Cloudflare', 'bench'], ['Vercel', 'spare'], ['Docker', 'blob.teal.happy.smile.beanie']];
const who = (name, x, y, w) => spiritSvg(name.includes('.') ? name : CREW.find((c) => c.name === name).code).replaceAll('id="g', 'id="box-g').replaceAll('url(#g', 'url(#box-g').replace('width="256" height="256"', `class="who" x="${x}" y="${y}" width="${w}" height="${w * 68 / 64}"`);
const svg = (vb, body) => `<svg viewBox="${vb}" aria-hidden="true">${body}</svg>`;
const list = (kind, draw) => `<ul class="boxes ${kind}">${PLACES.map(([n, s], i) => `<li>${draw(n, s, i)}</li>`).join('')}</ul>`;

// a sandbox: boards the colour of the page's buttons, sand inside, something to play with, the name on the front
const DUNE = ['M22 80C48 62 72 68 94 64S140 66 158 80', 'M22 80C42 68 62 60 88 65S138 60 158 80', 'M22 80C50 60 76 69 100 66S142 69 158 80'];
const castle = (x) => `<path class="wet" d="M${x} 86v-17h4v3h4v-3h5v3h4v-3h4v17z"/><path class="wet door" d="M${x + 8} 86v-5a2.5 2.5 0 0 1 5 0v5z"/>`;
const pail = (x) => `<path d="M${x + 2} 70q8-13 16 0" fill="none" stroke="#7c3f2c" stroke-width="1.6"/><path d="M${x} 69h20l-3 18h-14z" fill="#e0694b"/><path d="M${x} 69h20l-.7 4h-18.600z" fill="#f08b6c"/>`;
const flag = (x) => `<path class="wet" d="M${x - 9} 87q9-15 20 0z"/><path d="M${x} 79V52" stroke="#5b4a33" stroke-width="1.800" stroke-linecap="round"/><path d="M${x + 1} 52l14 5-14 5z" fill="#2fb39f"/>`;
const TOY = [castle(130), pail(22), flag(140), pail(134), castle(26), flag(30)];
const crate = (n, s, i) => `<div class="crate">${svg('0 -6 180 154', `<path class="back" d="M32 56H148V82H32Z"/><path class="side" d="M32 56 8 88V92H32ZM148 56 172 88V92H148Z"/><path class="sand" d="${DUNE[i % 3]}L172 92H8Z"/><ellipse class="shade" cx="${90}" cy="81" rx="33" ry="5"/>${who(s, 48, 1, 84)}${TOY[i]}<path class="sand front" d="M8 93C24 85 40 86 58 80S122 76 140 83 162 88 172 93Z"/><rect class="board" x="5" y="92" width="170" height="56" rx="6"/><path class="edge" d="M5 98H175"/><rect class="rim" x="0" y="87" width="180" height="10" rx="5"/>`)}<b>${n}</b></div>`;

// a window onto the hero's field: its sky, a dune, one flower
const FLOWER = ['#f0a63c', '#e8a8bb', '#fff6dc', '#f0a63c', '#c9a7ea', '#e8a8bb'];
const field = (n, s, i) => `${svg('0 0 170 190', `<defs><linearGradient id="sky${i}" x1="0" y1="0" x2="0" y2="1"><stop class="s0" offset="0"/><stop class="s1" offset=".75"/></linearGradient><clipPath id="win${i}"><rect width="170" height="190" rx="16"/></clipPath></defs><g clip-path="url(#win${i})"><rect width="170" height="190" fill="url(#sky${i})"/><circle class="sun" cx="${[132, 40, 120, 48, 136, 36][i]}" cy="${[44, 52, 36, 40, 58, 46][i]}" r="15"/><path class="far" d="M0 138C40 118 80 146 170 ${[118, 130, 122, 134, 116, 128][i]}V190H0Z"/>${who(s, 41, 62, 88)}<path class="near" d="M0 152C50 ${[140, 150, 144, 138, 148, 142][i]} 110 158 170 146V190H0Z"/><path class="stem" d="M${[26, 142, 24, 146, 28, 140][i]} 172v-26"/><circle cx="${[26, 142, 24, 146, 28, 140][i]}" cy="142" r="6.5" fill="${FLOWER[i]}"/><circle cx="${[26, 142, 24, 146, 28, 140][i]}" cy="142" r="2.4" fill="#8a5a18"/></g>`)}<b>${n}</b>`;

// a computer of its own
const mac = (n, s) => `${svg('0 0 170 160', `<rect class="case" x="6" y="4" width="158" height="118" rx="14"/><rect class="glass" x="15" y="13" width="140" height="92" rx="7"/><circle class="led" cx="148" cy="113.5" r="2.5"/><path class="case" d="M70 122h30l5 26H65z"/><rect class="case" x="48" y="146" width="74" height="9" rx="4.5"/>${who(s, 50, 27, 70)}`)}<b>${n}</b>`;

export const BOXES = { d: list('crates', crate), e: list('fields', field), f: list('macs', mac) };
