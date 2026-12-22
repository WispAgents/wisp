// Builds the desktop app as a download, under the names the site, install.sh and the updater link to:
// wisp-mac-<arch>.dmg and .zip, wisp-windows-<arch>-setup.exe, wisp-linux-<arch>.AppImage and .deb,
// and the shell alone for npm, wisp-shell-<mac|windows>-<arch>.tar.gz (packShell).
// .github/workflows/tauri-package.yml runs it for every release (release.yml's desktop job).
//
//   node desktop/scripts/package.mjs [--target <triple>] [--out dist/tauri] [--shell native|tauri] [--features qa] [--skip-build]
//
// The app is the native one (apps/native, ADR-0227). Tauri's bundler packs it, with the id, names, icons, folders and
// installer hooks the app before it had: an update puts it in that one's place. `--shell tauri` packs the app before it
// (desktop/src-tauri; `--features` is for that one), should a release have to go back.
//
// Needs Rust and the workspace's npm install (the web build). The app holds the `wisp` binary Homebrew and npm ship
// (ADR-0013) with the web build beside it, nothing else: it runs `wisp serve` (apps/native/src/here.rs).
// WISP_BIN and WISP_WEB_DIR take a binary and a web build made elsewhere instead of building them here, WISP_NATIVE_BIN
// the native app.
// TAURI_CLI picks the CLI ("cargo tauri" here if you have it), MAC_SIGN_IDENTITY a
// Developer ID (ad hoc otherwise: Apple silicon runs nothing unsigned). With a Developer ID, the app and the dmg
// are also notarized and stapled, so a browser download opens without macOS's "can't verify" warning: that needs
// an App Store Connect API key, APPLE_API_KEY_PATH (the .p8), APPLE_API_KEY_ID and APPLE_API_ISSUER. Mac only:
// dmg and zip. Windows only: the installer. Linux only: the AppImage and the .deb, each built on its
// own arch (Tauri doesn't cross-compile WebKitGTK).

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { TARGETS, hostTarget } from './fetch-node.mjs';
import { DMG_LAYOUT, FINDER_CUSTOM_ICON_HEX, buildDmgDsStore } from './dmg-dsstore.mjs';

const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), '../..');
const SHELL = path.join(ROOT, 'desktop/src-tauri');
const NATIVE = path.join(ROOT, 'apps/native');
const STAGE = path.join(SHELL, 'stage'); // gitignored
export const CLI = '@tauri-apps/cli@2.12.4';
export const ENTITLEMENTS = path.join(ROOT, 'desktop/entitlements.mac.plist');
export const DMG_BG_1X = path.join(ROOT, 'desktop/dmg/background.png');
export const DMG_BG_2X = path.join(ROOT, 'desktop/dmg/background@2x.png');
export const DMG_ICON = path.join(ROOT, 'desktop/src-tauri/icons/icon.icns');

export const isMac = (triple) => triple.endsWith('apple-darwin');
export const isLinux = (triple) => triple.endsWith('linux-gnu');
export const archOf = (triple) => (triple.startsWith('aarch64') ? 'arm64' : 'x64');
export const isWindows = (triple) => triple.includes('windows');
// The shell alone, for a wisp from npm (bin/desktop-shell.js shellAsset() names them the same way):
// mac and windows. Linux's isn't made yet: npm on Linux opens a browser tab until it is.
export const shellArtefact = (triple) => `wisp-shell-${isMac(triple) ? 'mac' : isWindows(triple) ? 'windows' : 'linux'}-${archOf(triple)}.tar.gz`;
export const artefacts = (triple) => {
  const arch = archOf(triple);
  if (isMac(triple)) return [`wisp-mac-${arch}.dmg`, `wisp-mac-${arch}.zip`];
  if (isLinux(triple)) return [`wisp-linux-${arch}.AppImage`, `wisp-linux-${arch}.deb`];
  return [`wisp-windows-${arch}-setup.exe`];
};

// What goes in the app: the binary, and the web build where `wisp serve` looks for it (web/ beside the binary,
// crates/wisp/src/serve.rs web_dir).
export const binName = (triple) => (isWindows(triple) ? 'wisp.exe' : 'wisp');
export const appFiles = (triple) => [binName(triple), 'web'];

// What the native app loads by name on Linux, so no tool finds it in the program: the keyboard, the screen, the GPU.
export const LINUX_NEEDS = ['libxkbcommon0', 'libxkbcommon-x11-0', 'libwayland-client0', 'libvulkan1', 'mesa-vulkan-drivers'];

// A separate config, never tauri.conf.json: tauri-build fails on resources that aren't there, and
// cargo check, dev:tauri and qa/desktop-tauri.mjs have no stage/.
// Windows has no resources folder of its own (resource_dir is the exe's): `app` there would land in
// the install folder, PACKAGED in server/update.js wouldn't match it, and the app would call itself
// an npm install. root() in src/main.rs looks in resources/app. On Linux resource_dir is
// /usr/lib/wisp (under the AppImage's mount too), so resources/app there as well.
export function overlay(triple) {
  const mac = isMac(triple);
  const linux = isLinux(triple);
  return {
    bundle: {
      targets: mac ? ['app'] : linux ? ['appimage', 'deb'] : ['nsis'],
      resources: { 'stage/app/': mac ? 'app/' : 'resources/app/' },
      // %LOCALAPPDATA%, so the updater can replace it without admin rights.
      ...(mac || linux ? {} : { windows: { nsis: { installMode: 'currentUser', installerHooks: 'installer-hooks.nsh' } } }),
      // The menu entry and the package's section, as Electron's Linux builds had them.
      ...(linux ? { shortDescription: 'Run coding agents in parallel, read the report.', linux: { deb: { section: 'devel', depends: LINUX_NEEDS } } } : {}),
    },
  };
}

const cargoTarget = () => process.env.CARGO_TARGET_DIR || path.join(ROOT, 'target');

// The release binary for the target and the web build, unless WISP_BIN / WISP_WEB_DIR name ready ones.
export function buildWisp(triple) {
  if (!process.env.WISP_BIN) execFileSync('cargo', ['build', '--release', '--locked', '-p', 'wisp', '--target', triple], { cwd: ROOT, stdio: 'inherit' });
  if (!process.env.WISP_WEB_DIR) execFileSync('npm', ['run', 'build', '--workspace', '@wisp/web'], { cwd: ROOT, stdio: 'inherit', shell: process.platform === 'win32' });
}

export function stage(
  triple,
  { bin = process.env.WISP_BIN || path.join(cargoTarget(), triple, 'release', binName(triple)), web = process.env.WISP_WEB_DIR || path.join(ROOT, 'apps/web/dist') } = {},
  dest = path.join(STAGE, 'app'),
) {
  if (!fs.existsSync(bin)) throw new Error(`no wisp binary at ${bin}: cargo build --release -p wisp --target ${triple}, or set WISP_BIN`);
  if (!fs.existsSync(path.join(web, 'index.html'))) throw new Error(`no web build in ${web}: npm run build --workspace @wisp/web, or set WISP_WEB_DIR`);
  fs.rmSync(dest, { recursive: true, force: true });
  fs.mkdirSync(dest, { recursive: true });
  fs.copyFileSync(bin, path.join(dest, binName(triple)));
  fs.chmodSync(path.join(dest, binName(triple)), 0o755);
  fs.cpSync(web, path.join(dest, 'web'), { recursive: true, filter: (f) => !/[\\/]\.DS_Store$/.test(f) });
  return dest;
}

const shellTarget = () => process.env.CARGO_TARGET_DIR || path.join(SHELL, 'target');

// The native app, built and put where Tauri's own build would have put its program: `tauri bundle` packs what's there.
export function buildNative(triple) {
  const target = process.env.CARGO_TARGET_DIR || path.join(NATIVE, 'target');
  const exe = isWindows(triple) ? 'wisp-native.exe' : 'wisp-native';
  if (!process.env.WISP_NATIVE_BIN) execFileSync('cargo', ['build', '--release', '--locked', '--bin', 'wisp-native', '--target', triple], { cwd: NATIVE, stdio: 'inherit' });
  const from = process.env.WISP_NATIVE_BIN || path.join(target, triple, 'release', exe);
  if (!fs.existsSync(from)) throw new Error(`no native app at ${from}`);
  // the main program's name (tauri.conf.json productName): what `wisp desktop`, the installers and pinned icons start
  const to = path.join(shellTarget(), triple, 'release', binName(triple));
  fs.mkdirSync(path.dirname(to), { recursive: true });
  fs.rmSync(to, { force: true });
  fs.copyFileSync(from, to);
  fs.chmodSync(to, 0o755);
  return to;
}

function tauri(triple, config, features, native) {
  const words = (process.env.TAURI_CLI || `npx --yes ${CLI}`).split(' ');
  const what = native ? ['bundle'] : ['build'];
  const args = [...words.slice(1), ...what, '--ci', '--target', triple, '--config', config, ...(features ? ['--features', features] : [])];
  execFileSync(words[0], args, { cwd: SHELL, stdio: 'inherit', shell: process.platform === 'win32' });
}

const bundleDir = (triple) => path.join(shellTarget(), triple, 'release', 'bundle');
const run = (cmd, ...args) => execFileSync(cmd, args, { stdio: 'inherit' });
const captureOut = (cmd, ...args) => execFileSync(cmd, args, { encoding: 'utf8' });

// The server binary first, then the bundle around it: a signature seals what's inside. Tauri signs only its own
// binary, so the hardened runtime and the app's entitlements wouldn't reach `wisp` otherwise.
// Notarization refuses a signature without Apple's secure timestamp; an ad hoc one can't have it.
export function signArgs(file, identity = '-', entitlements = ENTITLEMENTS) {
  const timestamp = identity === '-' ? '--timestamp=none' : '--timestamp';
  return ['--force', '--options', 'runtime', timestamp, '--entitlements', entitlements, '--sign', identity, file];
}

// The App Store Connect API key notarytool signs in with, or null when the build is ad hoc. A Developer ID
// without the key is a mistake (a signed app that still warns), so it stops the build.
export function notaryKey(env = process.env) {
  const identity = env.MAC_SIGN_IDENTITY || '-';
  if (identity === '-') return null;
  const key = { path: env.APPLE_API_KEY_PATH, id: env.APPLE_API_KEY_ID, issuer: env.APPLE_API_ISSUER };
  const missing = Object.entries({ APPLE_API_KEY_PATH: key.path, APPLE_API_KEY_ID: key.id, APPLE_API_ISSUER: key.issuer })
    .filter(([, v]) => !v)
    .map(([k]) => k);
  if (missing.length) throw new Error(`MAC_SIGN_IDENTITY is a Developer ID but ${missing.join(', ')} isn't set: notarization needs them`);
  return key;
}

// notarytool exits 0 on a rejected submission too, so the verdict is read from its JSON; a rejection prints
// Apple's log (which file, which rule) before failing. Apple takes up to 45 minutes to answer, and a runner that
// drops off the network for a moment during that wait must not throw the whole build away (alpha.36's Mac job
// died 70 minutes in on one failed status poll), so the upload and the wait are separate calls, each tried again
// on a failure: a second wait on the same submission id costs nothing, and Apple never sees a second upload.
export function notarize(file, key, { exec = execFileSync, pause = sleep, tries = 5 } = {}) {
  const auth = ['--key', key.path, '--key-id', key.id, '--issuer', key.issuer];
  const name = path.basename(file);
  const submitted = JSON.parse(again(tries, pause, `uploading ${name}`, () =>
    exec('xcrun', ['notarytool', 'submit', file, ...auth, '--output-format', 'json'], { encoding: 'utf8' })));
  if (!submitted.id) throw new Error(`notarytool gave no submission id for ${name}: ${submitted.message ?? ''}`);
  const result = JSON.parse(again(tries, pause, `waiting on ${name} (${submitted.id})`, () =>
    verdict(() => exec('xcrun', ['notarytool', 'wait', submitted.id, ...auth, '--timeout', '45m', '--output-format', 'json'], { encoding: 'utf8' }))));
  if (result.status !== 'Accepted') {
    exec('xcrun', ['notarytool', 'log', submitted.id, ...auth], { stdio: 'inherit' });
    throw new Error(`notarization of ${name} ended ${result.status}: ${result.message ?? ''}`);
  }
  console.log(`notarized ${name} (${submitted.id})`);
}

// Runs `call` until it returns, up to `tries` times, pausing 30 s, 60 s, ... between them; the last error stands.
function again(tries, pause, what, call) {
  for (let i = 1; ; i++) {
    try {
      return call();
    } catch (err) {
      if (i >= tries) throw err;
      console.warn(`${what} failed (try ${i} of ${tries}), trying again: ${String(err instanceof Error ? err.message : err).split('\n')[0]}`);
      pause(30_000 * i);
    }
  }
}

// A wait that exits non-zero but printed Apple's verdict (a rejection) is an answer, not a dropped connection,
// so it is not tried again.
function verdict(call) {
  try {
    return call();
  } catch (err) {
    const out = err && typeof err === 'object' && 'stdout' in err ? String(err.stdout ?? '') : '';
    try {
      if (JSON.parse(out).status) return out;
    } catch {
      // no JSON verdict: a network or tool failure, tried again
    }
    throw err;
  }
}

function sleep(ms) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}

export function dirBytes(dir) {
  let total = 0;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    if (entry.isSymbolicLink()) continue;
    total += entry.isDirectory() ? dirBytes(p) : fs.lstatSync(p).size;
  }
  return total;
}

// hdiutil -fs APFS -srcfolder without -size underestimates APFS metadata overhead around ~80 MiB bundles and exits 1
// (ENOSPC); ULMO compresses unused headroom to ~0 bytes. Retry handles transient Spotlight / diskimages-help locks.
export const dmgSizeMb = (bytes) => Math.max(128, Math.ceil(bytes / (1024 * 1024)) + 64);

const pause = (ms) => {
  if (ms > 0) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
};

// Stages the Retina background TIFF and volume icon inside the DMG source folder before hdiutil packs it.
export function stageDmgAssets(room, { exec = run } = {}) {
  const bgDir = path.join(room, DMG_LAYOUT.bgFolder);
  fs.mkdirSync(bgDir, { recursive: true });
  exec('tiffutil', '-cathidpicheck', DMG_BG_1X, DMG_BG_2X, '-out', path.join(bgDir, DMG_LAYOUT.bgFile));
  fs.copyFileSync(DMG_ICON, path.join(room, '.VolumeIcon.icns'));
}

// Foundation NSURL minimal bookmark (pBBk) for Finder's background picture; runs without Finder/GUI/TCC.
export function createBgBookmark(bgPath, { capture = captureOut } = {}) {
  const script = [
    'ObjC.import("Foundation");',
    `const url = $.NSURL.fileURLWithPath(${JSON.stringify(bgPath)});`,
    'const err = Ref();',
    // NSURLBookmarkCreationMinimalBookmark (512) | NSURLBookmarkCreationWithoutImplicitSecurityScope (1 << 29)
    'const data = url.bookmarkDataWithOptionsIncludingResourceValuesForKeysRelativeToURLError(512 | (1 << 29), $(), $(), err);',
    'if (!data || data.isNil()) throw new Error("bookmarkData failed");',
    'data.base64EncodedStringWithOptions(0).js;',
  ].join(' ');
  const b64 = capture('osascript', '-l', 'JavaScript', '-e', script).trim();
  return b64 ? Buffer.from(b64, 'base64') : null;
}

function detachVolume(mnt, exec) {
  try {
    exec('hdiutil', 'detach', mnt);
  } catch {
    exec('hdiutil', 'detach', mnt, '-force');
  }
}

function buildStyledDmg(room, dmg, size, { exec, capture }) {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'wisp-dmg-work-'));
  const rw = path.join(work, 'rw.dmg');
  const mnt = path.join(work, 'mnt');
  fs.mkdirSync(mnt, { recursive: true });
  let mounted = false;
  try {
    exec('hdiutil', 'create', '-ov', '-volname', DMG_LAYOUT.volName, '-fs', 'APFS', '-format', 'UDRW', '-size', size, '-srcfolder', room, rw);
    exec('hdiutil', 'attach', '-nobrowse', '-noverify', '-readwrite', '-mountpoint', mnt, rw);
    mounted = true;
    exec('xattr', '-wx', 'com.apple.FinderInfo', FINDER_CUSTOM_ICON_HEX, mnt);
    const bgPath = path.join(mnt, DMG_LAYOUT.bgFolder, DMG_LAYOUT.bgFile);
    const volCreatedMs = fs.statSync(mnt).birthtimeMs;
    const fileCreatedMs = fs.existsSync(bgPath) ? fs.statSync(bgPath).birthtimeMs : volCreatedMs;
    const bookmark = createBgBookmark(bgPath, { capture });
    fs.writeFileSync(path.join(mnt, '.DS_Store'), buildDmgDsStore({ volCreatedMs, fileCreatedMs, bookmark }));
    detachVolume(mnt, exec);
    mounted = false;
    exec('hdiutil', 'convert', rw, '-format', 'ULMO', '-ov', '-o', dmg);
  } finally {
    if (mounted) {
      try {
        detachVolume(mnt, exec);
      } catch {
        // best-effort cleanup before retrying or throwing
      }
    }
    fs.rmSync(work, { recursive: true, force: true });
  }
}

export function createDmg(room, dmg, { exec = run, capture = captureOut, tries = 3, delayMs = 5000 } = {}) {
  const size = `${dmgSizeMb(dirBytes(room))}m`;
  for (let attempt = 1; attempt <= tries; attempt++) {
    fs.rmSync(dmg, { force: true });
    try {
      buildStyledDmg(room, dmg, size, { exec, capture });
      return;
    } catch (err) {
      if (attempt === tries) throw err;
      console.warn(`hdiutil DMG build failed (attempt ${attempt}/${tries}, size ${size}); retrying in ${delayMs}ms`);
      pause(delayMs);
    }
  }
}

function packMac(triple, out) {
  const app = path.join(bundleDir(triple), 'macos', 'wisp.app');
  const identity = process.env.MAC_SIGN_IDENTITY || '-';
  run('codesign', ...signArgs(path.join(app, 'Contents/Resources/app/wisp'), identity));
  run('codesign', ...signArgs(app, identity));
  run('codesign', '--verify', '--strict', '--verbose=1', app);
  const key = notaryKey();
  const [dmg, zip] = artefacts(triple).map((f) => path.join(out, f));
  // ditto: keeps wisp's executable bit, and wisp.app at the top of the zip.
  const zipApp = () => {
    fs.rmSync(zip, { force: true });
    run('ditto', '-c', '-k', '--sequesterRsrc', '--keepParent', app, zip);
  };
  zipApp();
  if (key) {
    // Apple takes the zip, and the ticket is stapled to the app itself, so it opens offline too; the zip is
    // made again around the stapled app (the zip is what install.sh, Homebrew and the updater fetch).
    notarize(zip, key);
    run('xcrun', 'stapler', 'staple', app);
    zipApp();
  }
  const room = fs.mkdtempSync(path.join(os.tmpdir(), 'wisp-dmg-'));
  try {
    run('ditto', app, path.join(room, 'wisp.app'));
    fs.symlinkSync('/Applications', path.join(room, 'Applications'));
    stageDmgAssets(room);
    createDmg(room, dmg);
  } finally {
    fs.rmSync(room, { recursive: true, force: true });
  }
  if (key) {
    // The dmg is what a browser downloads (and quarantines): signed, notarized and stapled in its own right.
    run('codesign', '--force', '--timestamp', '--sign', process.env.MAC_SIGN_IDENTITY, dmg);
    notarize(dmg, key);
    run('xcrun', 'stapler', 'staple', dmg);
    run('spctl', '--assess', '--type', 'open', '--context', 'context:primary-signature', '--verbose=2', dmg);
    run('spctl', '--assess', '--type', 'execute', '--verbose=2', app);
  }
}

function packWindows(triple, out) {
  const dir = path.join(bundleDir(triple), 'nsis');
  const built = fs.readdirSync(dir).find((f) => f.endsWith('-setup.exe'));
  if (!built) throw new Error(`no installer in ${dir}`);
  fs.copyFileSync(path.join(dir, built), path.join(out, artefacts(triple)[0]));
}

// The same build without wisp's files: wisp.app on a Mac, the bare binary elsewhere (Windows has WebView2, the
// resources were the installer's files). A wisp from npm runs it with its own binary (WISP_BIN). On a Mac the
// bundle's signature sealed what's gone, so it's signed again.
const tarBin = () => (process.platform === 'win32' ? path.join(process.env.SystemRoot, 'System32/tar.exe') : 'tar');
export function packShell(triple, out) {
  const room = fs.mkdtempSync(path.join(os.tmpdir(), 'wisp-shell-'));
  try {
    let inside;
    if (isMac(triple)) {
      inside = 'wisp.app';
      run('ditto', path.join(bundleDir(triple), 'macos', 'wisp.app'), path.join(room, inside));
      for (const dir of ['app']) fs.rmSync(path.join(room, inside, 'Contents/Resources', dir), { recursive: true, force: true });
      run('codesign', ...signArgs(path.join(room, inside), process.env.MAC_SIGN_IDENTITY || '-'));
      run('codesign', '--verify', '--strict', '--verbose=1', path.join(room, inside));
    } else {
      inside = isWindows(triple) ? 'wisp.exe' : 'wisp';
      fs.copyFileSync(path.join(path.dirname(bundleDir(triple)), inside), path.join(room, inside));
      fs.chmodSync(path.join(room, inside), 0o755);
    }
    const file = path.join(out, shellArtefact(triple));
    fs.rmSync(file, { force: true });
    // System32's bsdtar on Windows (Git Bash's GNU tar takes C:\ for a host name). COPYFILE_DISABLE:
    // no ._ files for macOS's extended attributes.
    execFileSync(tarBin(), ['-czf', file, inside], { cwd: room, stdio: 'inherit', env: { ...process.env, COPYFILE_DISABLE: '1' } });
    return file;
  } finally {
    fs.rmSync(room, { recursive: true, force: true });
  }
}

// Tauri's own names carry the version and its arch words (amd64, aarch64): ours carry neither.
function packLinux(triple, out) {
  const [image, deb] = artefacts(triple);
  for (const [kind, ext, name] of [
    ['appimage', '.AppImage', image],
    ['deb', '.deb', deb],
  ]) {
    const dir = path.join(bundleDir(triple), kind);
    const built = fs.readdirSync(dir).find((f) => f.endsWith(ext));
    if (!built) throw new Error(`no ${ext} in ${dir}`);
    fs.copyFileSync(path.join(dir, built), path.join(out, name));
    if (kind === 'appimage') fs.chmodSync(path.join(out, name), 0o755);
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const arg = (name, fallback) => {
    const i = process.argv.indexOf(name);
    return i > 0 ? process.argv[i + 1] : fallback;
  };
  const triple = arg('--target', hostTarget());
  const out = path.resolve(arg('--out', path.join(ROOT, 'dist/tauri')));
  if (!TARGETS[triple]) throw new Error(`no Tauri packaging for ${triple}`);
  fs.mkdirSync(out, { recursive: true });
  if (!process.argv.includes('--skip-build')) {
    buildWisp(triple);
    stage(triple);
    const config = path.join(STAGE, 'tauri.conf.json');
    fs.writeFileSync(config, JSON.stringify(overlay(triple), null, 2));
    const native = arg('--shell', 'native') !== 'tauri';
    if (native) buildNative(triple);
    tauri(triple, config, arg('--features'), native);
  }
  (isMac(triple) ? packMac : isLinux(triple) ? packLinux : packWindows)(triple, out);
  if (!isLinux(triple)) packShell(triple, out);
  for (const f of artefacts(triple)) console.log(`${f}  ${fs.statSync(path.join(out, f)).size} bytes`);
  if (!isLinux(triple)) console.log(`${shellArtefact(triple)}  ${fs.statSync(path.join(out, shellArtefact(triple))).size} bytes  (the shell alone)`);
}
