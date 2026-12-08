// Pure-JS macOS .DS_Store writer for the desktop DMG installer (BUD1 buddy allocator, bplist00, Alias v2).
// Runs headlessly without Finder or AppleScript so CI runners never flake on WindowServer or TCC permissions.

const MAC_EPOCH_OFFSET_SEC = 2082844800; // seconds between 1904-01-01 and 1970-01-01

// 32-byte com.apple.FinderInfo with kHasCustomIcon (0x0400 at byte 8) so Finder shows .VolumeIcon.icns.
export const FINDER_CUSTOM_ICON_HEX = '0000000000000000040000000000000000000000000000000000000000000000';

export const DMG_LAYOUT = {
  volName: 'wisp',
  width: 600,
  height: 340,
  titlebar: 28,
  windowX: 220,
  windowY: 200,
  iconSize: 120,
  textSize: 13,
  bgFolder: '.background',
  bgFile: 'background.tiff',
  // Matches the bottom edge of desktop/dmg/background.svg (#f1f1ef) so any titlebar-height variance blends cleanly.
  bgColor: [0.9451, 0.9451, 0.9373],
  icons: {
    'wisp.app': [162, 152],
    Applications: [438, 152],
  },
  hidden: ['.background', '.VolumeIcon.icns', '.fseventsd'],
};

const real = (value) => ({ __bplistReal: true, value });

function writeUIntBE(value, bytes) {
  const buf = Buffer.alloc(bytes);
  if (bytes === 1) buf.writeUInt8(value, 0);
  else if (bytes === 2) buf.writeUInt16BE(value, 0);
  else buf.writeUInt32BE(value, 0);
  return buf;
}

function writeBplistCount(markerHi, count) {
  if (count < 15) return Buffer.from([markerHi | count]);
  if (count < 256) return Buffer.from([markerHi | 0x0f, 0x10, count]);
  const buf = Buffer.alloc(4);
  buf[0] = markerHi | 0x0f;
  buf[1] = 0x11;
  buf.writeUInt16BE(count, 2);
  return buf;
}

function encodeBplistObject(obj, refSize) {
  if (typeof obj === 'boolean') return Buffer.from([obj ? 0x09 : 0x08]);
  if (typeof obj === 'number') {
    if (Number.isInteger(obj) && obj >= 0 && obj < 256) return Buffer.from([0x10, obj]);
    if (Number.isInteger(obj) && obj >= 0 && obj < 65536) {
      const b = Buffer.alloc(3);
      b[0] = 0x11;
      b.writeUInt16BE(obj, 1);
      return b;
    }
    const b = Buffer.alloc(9);
    b[0] = 0x23;
    b.writeDoubleBE(obj, 1);
    return b;
  }
  if (obj && obj.__bplistReal) {
    const b = Buffer.alloc(9);
    b[0] = 0x23;
    b.writeDoubleBE(obj.value, 1);
    return b;
  }
  if (typeof obj === 'string') {
    if (/^[\x00-\x7f]*$/.test(obj)) {
      const s = Buffer.from(obj, 'ascii');
      return Buffer.concat([writeBplistCount(0x50, s.length), s]);
    }
    const u16 = Buffer.alloc(obj.length * 2);
    for (let i = 0; i < obj.length; i++) u16.writeUInt16BE(obj.charCodeAt(i), i * 2);
    return Buffer.concat([writeBplistCount(0x60, obj.length), u16]);
  }
  if (Buffer.isBuffer(obj)) return Buffer.concat([writeBplistCount(0x40, obj.length), obj]);
  const n = obj.keys.length;
  const refs = Buffer.alloc(n * 2 * refSize);
  for (let i = 0; i < n; i++) {
    if (refSize === 1) {
      refs.writeUInt8(obj.keys[i], i);
      refs.writeUInt8(obj.vals[i], n + i);
    } else {
      refs.writeUInt16BE(obj.keys[i], i * 2);
      refs.writeUInt16BE(obj.vals[i], (n + i) * 2);
    }
  }
  return Buffer.concat([writeBplistCount(0xd0, n), refs]);
}

export function encodeBplist(root) {
  const stringIds = new Map();
  const list = [];
  const add = (val) => {
    if (typeof val === 'string') {
      const existing = stringIds.get(val);
      if (existing !== undefined) return existing;
      const id = list.length;
      list.push(val);
      stringIds.set(val, id);
      return id;
    }
    const id = list.length;
    if (val && typeof val === 'object' && !Buffer.isBuffer(val) && !val.__bplistReal) {
      const node = { keys: [], vals: [] };
      list.push(node);
      for (const [k, v] of Object.entries(val)) {
        node.keys.push(add(k));
        node.vals.push(add(v));
      }
      return id;
    }
    list.push(val);
    return id;
  };
  add(root);

  const refSize = list.length < 256 ? 1 : 2;
  const chunks = [Buffer.from('bplist00', 'ascii')];
  const offsets = [];
  let offset = 8;
  for (const obj of list) {
    offsets.push(offset);
    const encoded = encodeBplistObject(obj, refSize);
    chunks.push(encoded);
    offset += encoded.length;
  }
  const offSize = offset < 256 ? 1 : offset < 65536 ? 2 : 4;
  chunks.push(Buffer.concat(offsets.map((o) => writeUIntBE(o, offSize))));
  const trailer = Buffer.alloc(32);
  trailer[6] = offSize;
  trailer[7] = refSize;
  trailer.writeBigUInt64BE(BigInt(list.length), 8);
  trailer.writeBigUInt64BE(0n, 16);
  trailer.writeBigUInt64BE(BigInt(offset), 24);
  chunks.push(trailer);
  return Buffer.concat(chunks);
}

function utf16WithCount(str) {
  const buf = Buffer.alloc(2 + str.length * 2);
  buf.writeUInt16BE(str.length, 0);
  for (let i = 0; i < str.length; i++) buf.writeUInt16BE(str.charCodeAt(i), 2 + i * 2);
  return buf;
}

export function encodeAlias({ volName, folderName, fileName, volCreatedMs = 0, fileCreatedMs = 0 }) {
  const macSec = (ms) => (ms ? (Math.floor(ms / 1000) + MAC_EPOCH_OFFSET_SEC) >>> 0 : 0);
  const extras = [];
  const pushTag = (tag, data) => {
    const hdr = Buffer.alloc(4);
    hdr.writeInt16BE(tag, 0);
    hdr.writeUInt16BE(data.length, 2);
    extras.push(hdr, data, data.length % 2 === 1 ? Buffer.from([0]) : Buffer.alloc(0));
  };
  pushTag(0, Buffer.from(folderName, 'utf8'));
  pushTag(2, Buffer.from(`/:Volumes:${volName}:${folderName}:${fileName}`, 'utf8'));
  pushTag(14, utf16WithCount(fileName));
  pushTag(15, utf16WithCount(volName));
  pushTag(18, Buffer.from(`/${folderName}/${fileName}`, 'utf8'));
  pushTag(19, Buffer.from(`/Volumes/${volName}`, 'utf8'));
  pushTag(-1, Buffer.alloc(0));

  const extrasBuf = Buffer.concat(extras);
  const hdr = Buffer.alloc(150);
  hdr.writeUInt16BE(150 + extrasBuf.length, 4);
  hdr.writeUInt16BE(2, 6); // Alias v2
  const vn = Buffer.from(volName.slice(0, 27), 'utf8');
  hdr.writeUInt8(vn.length, 10);
  vn.copy(hdr, 11);
  hdr.writeUInt32BE(macSec(volCreatedMs), 38);
  hdr.write('BD', 42, 'ascii');
  hdr.writeUInt16BE(1, 44);
  hdr.writeUInt32BE(0xffffffff, 46);
  const fn = Buffer.from(fileName.slice(0, 63), 'utf8');
  hdr.writeUInt8(fn.length, 50);
  fn.copy(hdr, 51);
  hdr.writeUInt32BE(0xffffffff, 114);
  hdr.writeUInt32BE(macSec(fileCreatedMs), 118);
  hdr.writeInt16BE(-1, 130);
  hdr.writeInt16BE(-1, 132);
  hdr.writeUInt32BE(0x00000e02, 134);
  hdr.write('cu', 138, 'ascii'); // APFS volume filesystem id
  return Buffer.concat([hdr, extrasBuf]);
}

function encodeRecord(r) {
  const nameBuf = Buffer.alloc(4 + r.name.length * 2);
  nameBuf.writeUInt32BE(r.name.length, 0);
  for (let i = 0; i < r.name.length; i++) nameBuf.writeUInt16BE(r.name.charCodeAt(i), 4 + i * 2);
  const meta = Buffer.from(r.type + r.dataType, 'ascii');
  if (r.dataType === 'blob') {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(r.value.length, 0);
    return Buffer.concat([nameBuf, meta, len, r.value]);
  }
  if (r.dataType === 'type') return Buffer.concat([nameBuf, meta, Buffer.from(r.value, 'ascii')]);
  const num = Buffer.alloc(4);
  num.writeUInt32BE(r.value, 0);
  return Buffer.concat([nameBuf, meta, num]);
}

export function encodeDsStore(records) {
  const sorted = [...records].sort((a, b) => {
    const an = a.name.toLowerCase();
    const bn = b.name.toLowerCase();
    if (an !== bn) return an < bn ? -1 : 1;
    return a.type < b.type ? -1 : a.type > b.type ? 1 : 0;
  });
  const leafHead = Buffer.alloc(8);
  leafHead.writeUInt32BE(0, 0); // P = 0 (leaf node)
  leafHead.writeUInt32BE(sorted.length, 4);
  const leafRaw = Buffer.concat([leafHead, ...sorted.map(encodeRecord)]);
  const leafSize = Math.max(4096, 1 << Math.ceil(Math.log2(leafRaw.length)));
  const leafBlock = Buffer.alloc(leafSize);
  leafRaw.copy(leafBlock);

  const dsdbBlock = Buffer.alloc(32);
  dsdbBlock.writeUInt32BE(2, 0); // rootNodeBlockId
  dsdbBlock.writeUInt32BE(0, 4); // levels = 0 (root is a leaf)
  dsdbBlock.writeUInt32BE(sorted.length, 8);
  dsdbBlock.writeUInt32BE(1, 12); // numNodes
  dsdbBlock.writeUInt32BE(0x1000, 16);

  const rootSize = 2048;
  const rootOff = 0x0800;
  const dsdbOff = 0x0020;
  const leafOff = Math.max(0x1000, leafSize);
  const rootBlock = Buffer.alloc(rootSize);
  rootBlock.writeUInt32BE(3, 0);
  rootBlock.writeUInt32BE(rootOff | Math.log2(rootSize), 8);
  rootBlock.writeUInt32BE(dsdbOff | 5, 12);
  rootBlock.writeUInt32BE(leafOff | Math.log2(leafSize), 16);
  let pos = 8 + 256 * 4;
  rootBlock.writeUInt32BE(1, pos);
  pos += 4;
  rootBlock.writeUInt8(4, pos++);
  rootBlock.write('DSDB', pos, 'ascii');
  pos += 4;
  rootBlock.writeUInt32BE(1, pos);

  const out = Buffer.alloc(4 + leafOff + leafSize);
  out.writeUInt32BE(1, 0);
  out.write('Bud1', 4, 'ascii');
  out.writeUInt32BE(rootOff, 8);
  out.writeUInt32BE(rootSize, 12);
  out.writeUInt32BE(rootOff, 16);
  dsdbBlock.copy(out, 4 + dsdbOff);
  rootBlock.copy(out, 4 + rootOff);
  leafBlock.copy(out, 4 + leafOff);
  return out;
}

function encodeIloc(x, y) {
  const b = Buffer.alloc(16);
  b.writeUInt32BE(x, 0);
  b.writeUInt32BE(y, 4);
  b.writeUInt32BE(0xffffffff, 8);
  b.writeUInt32BE(0xffff0000, 12);
  return b;
}

export function buildDmgDsStore({ volCreatedMs = 0, fileCreatedMs = 0, bookmark = null, layout = DMG_LAYOUT } = {}) {
  const [r, g, b] = layout.bgColor;
  const bwsp = encodeBplist({
    ContainerShowSidebar: false,
    ShowPathbar: false,
    ShowSidebar: false,
    ShowStatusBar: false,
    ShowTabView: false,
    ShowToolbar: false,
    SidebarWidth: 0,
    WindowBounds: `{{${layout.windowX}, ${layout.windowY}}, {${layout.width}, ${layout.height + layout.titlebar}}}`,
  });
  const alias = encodeAlias({
    volName: layout.volName,
    folderName: layout.bgFolder,
    fileName: layout.bgFile,
    volCreatedMs,
    fileCreatedMs,
  });
  const icvp = encodeBplist({
    arrangeBy: 'none',
    backgroundColorBlue: real(b),
    backgroundColorGreen: real(g),
    backgroundColorRed: real(r),
    backgroundImageAlias: alias,
    backgroundType: 2,
    gridOffsetX: real(0),
    gridOffsetY: real(0),
    gridSpacing: real(100),
    iconSize: real(layout.iconSize),
    labelOnBottom: true,
    showIconPreview: true,
    showItemInfo: false,
    textSize: real(layout.textSize),
    viewOptionsVersion: 1,
  });
  const records = [
    { name: '.', type: 'bwsp', dataType: 'blob', value: bwsp },
    { name: '.', type: 'icvp', dataType: 'blob', value: icvp },
    { name: '.', type: 'vSrn', dataType: 'long', value: 1 },
    { name: '.', type: 'vstl', dataType: 'type', value: 'icnv' },
  ];
  if (bookmark) records.push({ name: '.', type: 'pBBk', dataType: 'blob', value: bookmark });
  for (const [name, [x, y]] of Object.entries(layout.icons)) {
    records.push({ name, type: 'Iloc', dataType: 'blob', value: encodeIloc(x, y) });
  }
  layout.hidden.forEach((name, i) => {
    records.push({ name, type: 'Iloc', dataType: 'blob', value: encodeIloc(160 + i * 140, 1000) });
  });
  return encodeDsStore(records);
}
