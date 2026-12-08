// The Mac DMG installer styling (desktop/scripts/dmg-dsstore.mjs, desktop/scripts/package.mjs): pure-JS .DS_Store
// layout, Retina background staging, custom volume icon flag, and headless UDRW -> ULMO packaging with cleanup.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
// @ts-expect-error: a plain .mjs build script, no types
import { DMG_LAYOUT, FINDER_CUSTOM_ICON_HEX, buildDmgDsStore, encodeAlias, encodeBplist } from '../../desktop/scripts/dmg-dsstore.mjs';
// @ts-expect-error: a plain .mjs build script, no types
import { DMG_BG_1X, DMG_BG_2X, DMG_ICON, createDmg, stageDmgAssets } from '../../desktop/scripts/package.mjs';

interface DsRecord {
  name: string;
  type: string;
  dataType: string;
  value: Buffer | string | number;
}

// Minimal BUD1 reader to verify our emitted .DS_Store is structurally valid on every OS.
function readDsStore(data: Buffer): DsRecord[] {
  assert.equal(data.readUInt32BE(0), 1);
  assert.equal(data.subarray(4, 8).toString('ascii'), 'Bud1');
  const rootOff = data.readUInt32BE(8);
  const rootSize = data.readUInt32BE(12);
  assert.equal(data.readUInt32BE(16), rootOff);
  const buf = data.subarray(4);
  const root = buf.subarray(rootOff, rootOff + rootSize);
  const numBlocks = root.readUInt32BE(0);
  const blocks: Array<[number, number]> = [];
  for (let i = 0; i < numBlocks; i++) {
    const entry = root.readUInt32BE(8 + i * 4);
    blocks.push([entry & ~0x1f, 1 << (entry & 0x1f)]);
  }
  const tocPos = 8 + Math.ceil(numBlocks / 256) * 256 * 4;
  assert.equal(root.readUInt32BE(tocPos), 1);
  const tocNameLen = root.readUInt8(tocPos + 4);
  assert.equal(root.subarray(tocPos + 5, tocPos + 5 + tocNameLen).toString('ascii'), 'DSDB');
  const dsdbId = root.readUInt32BE(tocPos + 5 + tocNameLen);
  const [dsdbOff, dsdbSize] = blocks[dsdbId]!;
  const dsdb = buf.subarray(dsdbOff, dsdbOff + dsdbSize);
  const rootNodeId = dsdb.readUInt32BE(0);
  const [leafOff, leafSize] = blocks[rootNodeId]!;
  const leaf = buf.subarray(leafOff, leafOff + leafSize);
  assert.equal(leaf.readUInt32BE(0), 0); // leaf node
  const count = leaf.readUInt32BE(4);
  const records: DsRecord[] = [];
  let pos = 8;
  for (let i = 0; i < count; i++) {
    const nlen = leaf.readUInt32BE(pos);
    pos += 4;
    let name = '';
    for (let j = 0; j < nlen; j++) name += String.fromCharCode(leaf.readUInt16BE(pos + j * 2));
    pos += nlen * 2;
    const type = leaf.subarray(pos, pos + 4).toString('ascii');
    const dataType = leaf.subarray(pos + 4, pos + 8).toString('ascii');
    pos += 8;
    let value: Buffer | string | number;
    if (dataType === 'blob') {
      const len = leaf.readUInt32BE(pos);
      pos += 4;
      value = leaf.subarray(pos, pos + len);
      pos += len;
    } else if (dataType === 'type') {
      value = leaf.subarray(pos, pos + 4).toString('ascii');
      pos += 4;
    } else {
      value = leaf.readUInt32BE(pos);
      pos += 4;
    }
    records.push({ name, type, dataType, value });
  }
  return records;
}

test('dmg_assets_exist_and_dsstore_encodes_valid_bud1_with_app_left_of_applications', () => {
  assert.ok(fs.existsSync(DMG_BG_1X));
  assert.ok(fs.existsSync(DMG_BG_2X));
  assert.ok(fs.existsSync(DMG_ICON));

  const bookmark = Buffer.from('book-fake-bookmark');
  const raw: Buffer = buildDmgDsStore({ volCreatedMs: 1700000000000, fileCreatedMs: 1700000000000, bookmark });
  const records = readDsStore(raw);

  // Records must be strictly sorted by (lowercase name, type) for Finder's B-tree lookup.
  for (let i = 1; i < records.length; i++) {
    const prev = records[i - 1]!;
    const curr = records[i]!;
    const pn = prev.name.toLowerCase();
    const cn = curr.name.toLowerCase();
    assert.ok(pn < cn || (pn === cn && prev.type < curr.type), `out of order: ${prev.name}/${prev.type} vs ${curr.name}/${curr.type}`);
  }

  const find = (name: string, type: string) => records.find((r) => r.name === name && r.type === type);
  const bwsp = find('.', 'bwsp')?.value as Buffer;
  const icvp = find('.', 'icvp')?.value as Buffer;
  assert.equal(bwsp.subarray(0, 8).toString('ascii'), 'bplist00');
  assert.equal(icvp.subarray(0, 8).toString('ascii'), 'bplist00');
  assert.ok(bwsp.includes(Buffer.from(`{{${DMG_LAYOUT.windowX}, ${DMG_LAYOUT.windowY}}, {${DMG_LAYOUT.width}, ${DMG_LAYOUT.height + DMG_LAYOUT.titlebar}}}`, 'ascii')));
  assert.equal(find('.', 'vstl')?.value, 'icnv');
  assert.deepEqual(find('.', 'pBBk')?.value, bookmark);

  const appLoc = find('wisp.app', 'Iloc')?.value as Buffer;
  const appsLoc = find('Applications', 'Iloc')?.value as Buffer;
  assert.ok(appLoc.readUInt32BE(0) < appsLoc.readUInt32BE(0), 'wisp.app should sit left of Applications');
  assert.equal(appLoc.readUInt32BE(4), appsLoc.readUInt32BE(4), 'icons should align horizontally');
});

test('alias_v2_and_bplist_encode_expected_headers_and_paths', () => {
  const alias: Buffer = encodeAlias({ volName: 'wisp', folderName: '.background', fileName: 'background.tiff' });
  assert.equal(alias.readUInt16BE(4), alias.length);
  assert.equal(alias.readUInt16BE(6), 2);
  assert.ok(alias.includes(Buffer.from('/.background/background.tiff', 'utf8')));
  assert.ok(alias.includes(Buffer.from('/Volumes/wisp', 'utf8')));

  const bp: Buffer = encodeBplist({ ShowToolbar: false, SidebarWidth: 0, WindowBounds: '{{0, 0}, {600, 368}}' });
  assert.equal(bp.subarray(0, 8).toString('ascii'), 'bplist00');
  assert.ok(bp.length > 40);
});

test('stageDmgAssets_and_createDmg_run_headless_udrw_style_convert_flow_and_detach_on_error', () => {
  const room = fs.mkdtempSync(path.join(os.tmpdir(), 'wisp-dmg-test-'));
  const out = path.join(room, 'out.dmg');
  try {
    const calls: string[][] = [];
    const exec = (cmd: string, ...args: string[]) => {
      calls.push([cmd, ...args]);
    };
    stageDmgAssets(room, { exec });
    assert.deepEqual(calls[0]?.slice(0, 4), ['tiffutil', '-cathidpicheck', DMG_BG_1X, DMG_BG_2X]);
    assert.ok(fs.existsSync(path.join(room, '.VolumeIcon.icns')));

    calls.length = 0;
    const capture = (cmd: string, ...args: string[]) => {
      calls.push([cmd, ...args]);
      return Buffer.from('book-data').toString('base64');
    };
    createDmg(room, out, { exec, capture, tries: 1, delayMs: 0 });
    assert.equal(calls[0]?.[0], 'hdiutil');
    assert.equal(calls[0]?.[1], 'create');
    assert.ok(calls[0]?.includes('UDRW'));
    assert.equal(calls[1]?.[0], 'hdiutil');
    assert.equal(calls[1]?.[1], 'attach');
    assert.ok(calls[1]?.includes('-nobrowse'));
    assert.deepEqual(calls[2]?.slice(0, 4), ['xattr', '-wx', 'com.apple.FinderInfo', FINDER_CUSTOM_ICON_HEX]);
    assert.equal(calls[3]?.[0], 'osascript');
    assert.equal(calls[4]?.[0], 'hdiutil');
    assert.equal(calls[4]?.[1], 'detach');
    assert.equal(calls[5]?.[0], 'hdiutil');
    assert.equal(calls[5]?.[1], 'convert');
    assert.ok(calls[5]?.includes('ULMO'));

    // Failure after attach still detaches the volume before propagating.
    calls.length = 0;
    assert.throws(
      () =>
        createDmg(room, out, {
          exec: (cmd: string, ...args: string[]) => {
            calls.push([cmd, ...args]);
            if (cmd === 'xattr') throw new Error('xattr failed');
          },
          capture,
          tries: 1,
          delayMs: 0,
        }),
      /xattr failed/,
    );
    assert.ok(calls.some((c) => c[0] === 'hdiutil' && c[1] === 'detach'));
  } finally {
    fs.rmSync(room, { recursive: true, force: true });
  }
});
