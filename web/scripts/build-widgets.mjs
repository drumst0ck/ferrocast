/**
 * Build deterministic widget package zips into web/public/widgets from widgets/<slug>/.
 * Each archive keeps paths relative to the widget folder and uses fixed timestamps and sorted entries.
 */
import {
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { deflateRawSync } from 'node:zlib';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const SCRIPT_DIR = dirname(fileURLToPath(import.meta.url));
const WEB_ROOT = join(SCRIPT_DIR, '..');
const REPO_ROOT = join(WEB_ROOT, '..');
const FIXED_DOS_TIME = 0;
const FIXED_DOS_DATE = (20 << 9) | (1 << 5) | 1; // 2000-01-01 00:00:00

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

function crc32(buf) {
  let crc = 0xffffffff;
  for (let i = 0; i < buf.length; i++) crc = CRC_TABLE[(crc ^ buf[i]) & 0xff] ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}

/** Build a deterministic zip buffer from [{ name, data }] (paths use forward slashes). */
export function buildZip(files) {
  const entries = [...files].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  const localParts = [];
  const centralParts = [];
  let offset = 0;
  for (const file of entries) {
    const name = Buffer.from(file.name.replaceAll('\\', '/'), 'utf8');
    const data = Buffer.isBuffer(file.data) ? file.data : Buffer.from(file.data);
    const crc = crc32(data);
    const compressed = deflateRawSync(data, { level: 9 });
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0x0800, 6); // UTF-8 names
    local.writeUInt16LE(8, 8); // deflate
    local.writeUInt16LE(FIXED_DOS_TIME, 10);
    local.writeUInt16LE(FIXED_DOS_DATE, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(compressed.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(name.length, 26);
    local.writeUInt16LE(0, 28);
    localParts.push(local, name, compressed);

    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(0x0800, 8);
    central.writeUInt16LE(8, 10);
    central.writeUInt16LE(FIXED_DOS_TIME, 12);
    central.writeUInt16LE(FIXED_DOS_DATE, 14);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(compressed.length, 20);
    central.writeUInt32LE(data.length, 24);
    central.writeUInt16LE(name.length, 28);
    central.writeUInt16LE(0, 30); // extra
    central.writeUInt16LE(0, 32); // comment
    central.writeUInt16LE(0, 34); // disk
    central.writeUInt16LE(0, 36); // internal attrs
    central.writeUInt32LE((0o100644 << 16) >>> 0, 38); // regular file 0644
    central.writeUInt32LE(offset, 42);
    centralParts.push(central, name);
    offset += local.length + name.length + compressed.length;
  }
  const centralSize = centralParts.reduce((sum, b) => sum + b.length, 0);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(entries.length, 8);
  eocd.writeUInt16LE(entries.length, 10);
  eocd.writeUInt32LE(centralSize, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20);
  return Buffer.concat([...localParts, ...centralParts, eocd]);
}

function walkFiles(root, prefix = '') {
  const out = [];
  for (const entry of readdirSync(join(root, prefix), { withFileTypes: true })) {
    if (entry.name === '.DS_Store' || entry.name === 'node_modules' || entry.name === '.git') continue;
    const rel = prefix ? join(prefix, entry.name) : entry.name;
    if (entry.isDirectory()) out.push(...walkFiles(root, rel));
    else if (entry.isFile()) out.push(rel);
  }
  return out;
}

function readCatalog(path) {
  const parsed = JSON.parse(readFileSync(path, 'utf8'));
  const widgets = Array.isArray(parsed) ? parsed : parsed && parsed.widgets;
  if (!Array.isArray(widgets) || widgets.length === 0) throw new Error(`empty widget catalog: ${path}`);
  for (const w of widgets) {
    if (!w || typeof w.slug !== 'string' || typeof w.entry !== 'string') {
      throw new Error(`widget catalog entry needs slug and entry: ${path}`);
    }
  }
  return widgets;
}

export function buildWidgets({
  repoRoot = REPO_ROOT,
  widgetsRoot = join(repoRoot, 'widgets'),
  outDir = join(WEB_ROOT, 'public', 'widgets'),
  catalog = readCatalog(join(WEB_ROOT, 'src', 'data', 'widgets.json')),
} = {}) {
  mkdirSync(outDir, { recursive: true });
  const built = [];
  for (const widget of catalog) {
    const slug = widget.slug;
    const entryName = widget.entry;
    const dir = join(widgetsRoot, slug);
    if (!existsSync(dir) || !statSync(dir).isDirectory()) {
      throw new Error(`widget package folder missing: ${relative(repoRoot, dir)}`);
    }
    const pkgPath = join(dir, 'package.json');
    if (!existsSync(pkgPath)) throw new Error(`missing package.json in ${slug}`);
    const pkg = JSON.parse(readFileSync(pkgPath, 'utf8'));
    if (pkg.name !== slug) throw new Error(`${slug}: package.json name is "${pkg.name}"`);
    if (!Array.isArray(pkg.widgets) || !pkg.widgets.some((w) => w && w.name === entryName)) {
      throw new Error(`${slug}: package.json has no widget entry "${entryName}"`);
    }
    const entryPath = join(dir, `${entryName}.js`);
    if (!existsSync(entryPath)) throw new Error(`missing compiled widget entry: ${slug}/${entryName}.js`);
    if (!existsSync(join(dir, 'icon.png'))) throw new Error(`missing icon.png in ${slug}`);

    const names = walkFiles(dir).map((rel) => rel.split(sep).join('/')).sort();
    const entries = names.map((name) => ({ name, data: readFileSync(join(dir, name)) }));
    const zip = buildZip(entries);
    const zipPath = join(outDir, `${slug}.zip`);
    writeFileSync(zipPath, zip);
    const iconPath = join(outDir, `${slug}.png`);
    writeFileSync(iconPath, readFileSync(join(dir, 'icon.png')));
    built.push({ slug, entry: entryName, zipPath, zipBytes: zip.length, iconPath, entries: names });
  }
  return built;
}

const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  try {
    const built = buildWidgets();
    console.log(`[widgets] built ${built.length} packages in ${relative(process.cwd(), join(WEB_ROOT, 'public', 'widgets')) || '.'}`);
    for (const b of built) console.log(`[widgets] ${b.slug}.zip ${b.zipBytes} bytes (${b.entries.length} files)`);
  } catch (error) {
    console.error(`[widgets] ${error instanceof Error ? error.message : String(error)}`);
    process.exit(1);
  }
}
