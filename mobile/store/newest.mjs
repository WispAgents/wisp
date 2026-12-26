// Prints the newest build people in early access can install from TestFlight, as the iPhone app reads it (ADR-0258):
// {"build": 412, "url": "https://testflight.apple.com/join/…"}. Only one Apple's beta review let out counts, so nobody is
// told of a build TestFlight doesn't have yet. env: asc.mjs's, and GROUP (default "Early access").
import { fileURLToPath } from 'node:url';
import { BUNDLE, api } from './asc.mjs';

const GROUP = process.env.GROUP || 'Early access';

// `builds` is App Store Connect's answer, each build's review state in `included`.
export function newest(builds, url) {
  const out = new Set((builds.included ?? []).filter((x) => x.type === 'buildBetaDetails' && x.attributes.externalBuildState === 'IN_BETA_TESTING').map((x) => x.id));
  const all = (builds.data ?? []).filter((b) => out.has(b.relationships.buildBetaDetail.data?.id)).map((b) => Number(b.attributes.version));
  return all.length ? { build: Math.max(...all), url } : null;
}

async function read(path) {
  const r = await api(path);
  if (r.status !== 200) throw new Error(`${path.split('?')[0]}: ${r.status} ${JSON.stringify(r.json.errors ?? r.json)}`);
  return r.json;
}

async function main() {
  const app = (await read(`/v1/apps?filter[bundleId]=${BUNDLE}`)).data?.[0];
  if (!app) throw new Error(`no App Store Connect app for ${BUNDLE}`);
  const groups = (await read(`/v1/betaGroups?filter[app]=${app.id}&fields[betaGroups]=name,isInternalGroup,publicLink`)).data ?? [];
  const group = groups.find((g) => g.attributes.name === GROUP && !g.attributes.isInternalGroup);
  const url = group?.attributes.publicLink;
  if (!url) throw new Error(`no external TestFlight group named ${GROUP} with a public link`);
  const found = newest(await read(`/v1/builds?filter[app]=${app.id}&filter[betaGroups]=${group.id}&filter[expired]=false&include=buildBetaDetail&sort=-uploadedDate&limit=20`), url);
  if (!found) throw new Error(`${GROUP} has no build to install`);
  console.log(JSON.stringify(found));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await main();
