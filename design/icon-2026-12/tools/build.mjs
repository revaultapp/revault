// Regenerates every platform asset of one or more icon candidates from their SVG masters.
//
//   node design/icon-2026-12/tools/build.mjs [candidate ...]     (default: every folder in src/)
//
// Sources per candidate, in src/<candidate>/:
//   AppIcon.icon/   Icon Composer document (icon.json + Assets/*.svg): the master. macOS 26+ uses it
//                   as is; every other platform is composited from the same layers.
//   px16.svg        hand-hinted 16 px icon (plate included), for the 16 px slot.
//   px20.svg        hand-hinted 20 px icon (Windows title bar at 125 %).
//   px24.svg        hand-hinted 24 px icon (Windows taskbar at 100 %).
//   px32.svg        hand-hinted 32 px icon, for 30-36 px.
//   flat-under.svg, flat-over.svg   optional depth for the flat (non-macOS-26) assets only.
// Output in out/<candidate>/ (gitignored): tauri/ (drop-in for src-tauri/icons), static/favicon.png,
// preview/ (Apple's renders of every appearance). Needs macOS with Xcode 26+ (ictool, iconutil) and
// Google Chrome (headless rasteriser). No npm dependencies.
import { execFileSync } from "node:child_process";
import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { launch } from "./chrome.mjs";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const ICTOOL =
  process.env.ICTOOL ??
  "/Applications/Xcode.app/Contents/Applications/Icon Composer.app/Contents/Executables/ictool";
const APPEARANCES = ["Default", "Dark", "ClearLight", "ClearDark", "TintedLight", "TintedDark"];

// ---------- geometry ----------

// Continuous-corner squircle (superellipse, n = 5) inscribed in the box, as an SVG path.
export function squircle(x, y, size, n = 5, steps = 360) {
  const r = size / 2,
    cx = x + r,
    cy = y + r,
    pts = [];
  for (let i = 0; i < steps; i++) {
    const t = (i / steps) * 2 * Math.PI,
      c = Math.cos(t),
      s = Math.sin(t);
    pts.push(
      `${(cx + r * Math.sign(c) * Math.abs(c) ** (2 / n)).toFixed(2)},${(cy + r * Math.sign(s) * Math.abs(s) ** (2 / n)).toFixed(2)}`,
    );
  }
  return `M${pts.join("L")}Z`;
}

// ---------- compositing the Icon Composer layers into one flat SVG ----------

const hex = (c) => {
  const [space, rgba] = c.split(":");
  if (space !== "srgb" && space !== "extended-srgb")
    throw new Error(`colour space ${space} not supported, use srgb`);
  const [r, g, b, a] = rgba.split(",").map(Number);
  const h = [r, g, b]
    .map((v) =>
      Math.round(Math.min(1, Math.max(0, v)) * 255)
        .toString(16)
        .padStart(2, "0"),
    )
    .join("");
  return { color: `#${h}`, opacity: a };
};

function fillDefs(fill, id) {
  if (fill.solid) {
    const { color, opacity } = hex(fill.solid);
    return { defs: "", paint: color, opacity };
  }
  const [from, to] = fill["linear-gradient"].map(hex);
  const o = fill.orientation ?? { start: { x: 0.5, y: 0 }, stop: { x: 0.5, y: 1 } };
  return {
    defs: `<linearGradient id="${id}" x1="${o.start.x}" y1="${o.start.y}" x2="${o.stop.x}" y2="${o.stop.y}"><stop offset="0" stop-color="${from.color}" stop-opacity="${from.opacity}"/><stop offset="1" stop-color="${to.color}" stop-opacity="${to.opacity}"/></linearGradient>`,
    paint: `url(#${id})`,
    opacity: 1,
  };
}

// The inner markup of an asset SVG, with its ids prefixed so several can share one document.
function inline(svgText, prefix) {
  const inner = svgText.replace(/^[\s\S]*?<svg\b[^>]*>/, "").replace(/<\/svg>\s*$/, "");
  return inner
    .replace(/\bid="([^"]+)"/g, `id="${prefix}$1"`)
    .replace(/url\(#([^)]+)\)/g, `url(#${prefix}$1)`);
}

// Full-bleed, unmasked 1024 artwork: background fill + every visible layer, back to front.
export function composite(iconDir, appearance = "light") {
  const doc = JSON.parse(readFileSync(join(iconDir, "icon.json"), "utf8"));
  const spec = (doc["fill-specializations"] ?? []).find((s) => s.appearance === appearance);
  const bg = fillDefs(spec?.value ?? doc.fill, "bg");
  let body = "";
  [...doc.groups].reverse().forEach((g, gi) => {
    if (g.hidden) return;
    let layers = "";
    [...g.layers].reverse().forEach((l, li) => {
      if (l.hidden) return;
      const svg = readFileSync(join(iconDir, "Assets", l["image-name"]), "utf8");
      layers += `<g opacity="${l.opacity ?? 1}">${inline(svg, `g${gi}l${li}-`)}</g>`;
    });
    body += `<g opacity="${g.opacity ?? 1}">${layers}</g>`;
  });
  // Optional flat-only depth beside the .icon (macOS draws its own glass): under and over the layers.
  const extra = (f) => {
    const file = join(iconDir, "..", f);
    return existsSync(file) ? inline(readFileSync(file, "utf8"), `${f.slice(5, -4)}-`) : "";
  };
  return `<defs>${bg.defs}</defs><rect width="1024" height="1024" fill="${bg.paint}" opacity="${bg.opacity}"/>${extra("flat-under.svg")}${body}${extra("flat-over.svg")}`;
}

// The artwork masked to a squircle that leaves `inset` px of the 1024 canvas free on each side.
// `shadow` adds the soft drop shadow of the pre-Liquid-Glass macOS grid.
export function plate(art, inset, { shadow = false } = {}) {
  const size = 1024 - 2 * inset,
    k = size / 1024,
    path = squircle(inset, inset, size);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><defs>
<clipPath id="m"><path d="${path}"/></clipPath>
<linearGradient id="edge" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".22"/><stop offset=".25" stop-color="#fff" stop-opacity=".04"/><stop offset="1" stop-color="#fff" stop-opacity=".08"/></linearGradient>
<filter id="sh" x="-10%" y="-10%" width="120%" height="130%"><feGaussianBlur stdDeviation="${10 * k}"/></filter></defs>
${shadow ? `<path d="${path}" transform="translate(0 ${10 * k})" fill="#000" opacity=".3" filter="url(#sh)"/>` : ""}
<g clip-path="url(#m)"><g transform="translate(${inset} ${inset}) scale(${k})">${art}</g></g>
<path d="${path}" fill="none" stroke="url(#edge)" stroke-width="${Math.max(2, 4 * k)}" clip-path="url(#m)"/>
</svg>`;
}

// ---------- packers ----------

function ico(pngs) {
  // PNG-compressed ICO entries (Vista+): 6-byte header, 16-byte directory entries, then the PNGs.
  const head = Buffer.alloc(6 + 16 * pngs.length);
  head.writeUInt16LE(0, 0);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(pngs.length, 4);
  let offset = head.length;
  pngs.forEach(({ size, data }, i) => {
    const e = 6 + 16 * i;
    head.writeUInt8(size >= 256 ? 0 : size, e);
    head.writeUInt8(size >= 256 ? 0 : size, e + 1);
    head.writeUInt16LE(1, e + 4);
    head.writeUInt16LE(32, e + 6);
    head.writeUInt32LE(data.length, e + 8);
    head.writeUInt32LE(offset, e + 12);
    offset += data.length;
  });
  return Buffer.concat([head, ...pngs.map((p) => p.data)]);
}

const pngSize = (buf) => [buf.readUInt32BE(16), buf.readUInt32BE(20)];

// ---------- build ----------

async function build(name, chrome) {
  const src = join(ROOT, "src", name),
    out = join(ROOT, "out", name);
  const iconDir = join(src, "AppIcon.icon");
  rmSync(out, { recursive: true, force: true });
  const dir = (...p) => (mkdirSync(join(out, ...p), { recursive: true }), join(out, ...p));
  const png = (svg, px, file) => chrome.svg(svg, px, file);
  const read = (f) => readFileSync(join(src, f), "utf8");
  const [px16, px20, px24, px32] = ["px16.svg", "px20.svg", "px24.svg", "px32.svg"].map(read);

  const art = composite(iconDir);
  const preview = dir("preview");
  writeFileSync(
    join(preview, "flat.svg"),
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">${art}</svg>`,
  );

  // Apple's own renders of the .icon (every appearance, and the dock/Finder sizes), for review.
  const ictool = (rendition, z, file) => {
    execFileSync(ICTOOL, [
      iconDir,
      "--export-image",
      "--output-file",
      file,
      "--platform",
      "macOS",
      "--rendition",
      rendition,
      "--width",
      `${z}`,
      "--height",
      `${z}`,
      "--scale",
      "1",
    ]);
    return chrome.png8(file, z);
  };
  for (const r of APPEARANCES) await ictool(r, 1024, join(preview, `liquid-glass-${r}.png`));
  for (const z of [16, 32, 64, 128, 256, 512])
    await ictool("Default", z, join(preview, `liquid-glass-Default-${z}.png`));

  const tauri = dir("tauri");
  cpSync(iconDir, join(tauri, "AppIcon.icon"), { recursive: true });

  // macOS 13-25 (.icns, CFBundleIconFile): the classic grid (824 px squircle on 1024, soft shadow);
  // the 16 and 32 px frames are the hand-hinted masters instead of a scaled-down plate.
  const iconset = join(out, "icon.iconset");
  mkdirSync(iconset);
  const macPlate = plate(art, 100, { shadow: true });
  const macFrame = (z) => (z === 16 ? px16 : z === 32 ? px32 : macPlate);
  for (const z of [16, 32, 128, 256, 512]) {
    await png(macFrame(z), z, join(iconset, `icon_${z}x${z}.png`));
    await png(macFrame(z * 2), z * 2, join(iconset, `icon_${z}x${z}@2x.png`));
  }
  execFileSync("iconutil", ["-c", "icns", iconset, "-o", join(tauri, "icon.icns")]);
  rmSync(iconset, { recursive: true });

  // Windows and Linux: the squircle plate with a 1/16 margin; 16-32 px from the hinted masters.
  const wide = plate(art, 64);
  const sized = (z, file) =>
    png(z <= 16 ? px16 : z <= 20 ? px20 : z <= 24 ? px24 : z <= 36 ? px32 : wide, z, file);
  const entries = [];
  for (const z of [16, 20, 24, 32, 40, 48, 64, 96, 128, 256])
    entries.push({ size: z, data: await sized(z) });
  writeFileSync(join(tauri, "icon.ico"), ico(entries));
  for (const [file, z] of [
    ["32x32.png", 32],
    ["64x64.png", 64],
    ["128x128.png", 128],
    ["128x128@2x.png", 256],
    ["icon.png", 512],
  ])
    await sized(z, join(tauri, file));

  // The web app's tab icon (src/app.html -> static/favicon.png).
  await sized(64, join(dir("static"), "favicon.png"));

  // Self-check: every ICO frame is the size it claims, and the .icns holds all ten frames.
  for (const e of entries) {
    const [w, h] = pngSize(e.data);
    if (w !== e.size || h !== e.size) throw new Error(`${name}: ico ${e.size} rendered ${w}x${h}`);
  }
  const check = join(out, "check.iconset");
  execFileSync("iconutil", ["-c", "iconset", join(tauri, "icon.icns"), "-o", check]);
  const frames = readdirSync(check).length;
  rmSync(check, { recursive: true });
  if (frames !== 10) throw new Error(`${name}: icns has ${frames} frames, expected 10`);
  console.log(`${name}: ok`);
}

// Run only when invoked directly (mocks.mjs imports the geometry helpers).
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const names = process.argv.slice(2);
  const all = readdirSync(join(ROOT, "src")).filter((d) =>
    existsSync(join(ROOT, "src", d, "AppIcon.icon")),
  );
  const chrome = await launch();
  try {
    for (const n of names.length ? names : all) await build(n, chrome);
  } finally {
    await chrome.close();
  }
}
