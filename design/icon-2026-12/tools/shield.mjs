// ReVault's shield, refined: writes the src/sello-negro/ masters (Icon Composer layers, hinted
// 16/24/32 px icons, flat-only depth, the sidebar mark) from the geometry in shield-geo.mjs.
//   node design/icon-2026-12/tools/shield.mjs   then build.mjs
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { shield, slit } from "./shield-geo.mjs";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";
const SRC = join(dirname(fileURLToPath(import.meta.url)), "..", "src");
const SHAPE = {
  apex: 0.03,
  shoulderY: 0.135,
  lowY: 0.76,
  eA: 0.22,
  eS: [0.18, 0.2],
  eL: [0.28, 0.37],
  eB: 0.21,
};
const geom = (cx, top, h, slitW = 0.172, snap = null) => {
  const w = h * 0.852;
  const left = snap?.left ?? cx - w * slitW;
  return {
    w,
    sh: shield({ cx, top, h, w, ...SHAPE }),
    sl: slit({
      right: cx,
      left,
      top: snap?.top ?? top + h * 0.163,
      bottom: snap?.bottom ?? top + h * 0.818,
      r: snap?.r ?? w * 0.17,
      lean: snap?.lean ?? 0.2,
    }),
  };
};
const s = (hex) =>
  `srgb:${hex
    .match(/\w\w/g)
    .map((h) => (parseInt(h, 16) / 255).toFixed(5))
    .join(",")},1.00000`;
const V = {
  negro: {
    h: 749,
    slitW: 0.172,
    bg: ["131c18", "040706"],
    bgDark: ["0b100e", "020303"],
    glow: ".12",
    plate: ["16201c", "050807"],
  },
};
const GRAD = (id, units = "objectBoundingBox") =>
  `<linearGradient id="${id}" x1="1" y1="0" x2="0" y2="1"${units === "objectBoundingBox" ? "" : ` gradientUnits="${units}"`}><stop offset="0" stop-color="#1ff4a6"/><stop offset=".5" stop-color="#12d97d"/><stop offset="1" stop-color="#0cc574"/></linearGradient>`;
for (const [name, p] of Object.entries(V)) {
  const dir = join(SRC, `sello-${name}`),
    assets = join(dir, "AppIcon.icon", "Assets");
  mkdirSync(assets, { recursive: true });
  const top = 512 - p.h / 2 + 8; // a touch low: the shield's mass sits in its upper half
  const g = geom(512, top, p.h, p.slitW);
  writeFileSync(
    join(assets, "0-glow.svg"),
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><defs><radialGradient id="b" cx="560" cy="420" r="560" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#10d87a" stop-opacity="${p.glow}"/><stop offset="1" stop-color="#10d87a" stop-opacity="0"/></radialGradient></defs><rect width="1024" height="1024" fill="url(#b)"/></svg>\n`,
  );
  writeFileSync(
    join(assets, "1-shield.svg"),
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><defs>${GRAD("g")}</defs><path fill="url(#g)" fill-rule="evenodd" d="${g.sh}${g.sl}"/></svg>\n`,
  );
  writeFileSync(
    join(assets, "2-slit.svg"),
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><defs><linearGradient id="d" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#0a1612"/><stop offset="1" stop-color="#020504"/></linearGradient></defs><path fill="url(#d)" d="${g.sl}"/></svg>\n`,
  );
  // flat-only depth (macOS adds its own): a soft shadow under the shield, a light edge on top
  writeFileSync(
    join(dir, "flat-under.svg"),
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><defs><filter id="s" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="22"/></filter></defs><path d="${g.sh}" transform="translate(0 18)" fill="#000" opacity=".45" filter="url(#s)"/></svg>\n`,
  );
  writeFileSync(
    join(dir, "flat-over.svg"),
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><defs><linearGradient id="h" x1="1" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".55"/><stop offset=".45" stop-color="#fff" stop-opacity=".06"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient><clipPath id="c"><path d="${g.sh}"/></clipPath></defs><path d="${g.sh}" fill="none" stroke="url(#h)" stroke-width="10" clip-path="url(#c)"/></svg>\n`,
  );
  const fill = (a, b) => ({
    "linear-gradient": [s(a), s(b)],
    orientation: { start: { x: 0.5, y: 0 }, stop: { x: 0.5, y: 1 } },
  });
  writeFileSync(
    join(dir, "AppIcon.icon", "icon.json"),
    JSON.stringify(
      {
        fill: fill(...p.bg),
        "fill-specializations": [{ appearance: "dark", value: fill(...p.bgDark) }],
        groups: [
          {
            name: "slit",
            layers: [{ "image-name": "2-slit.svg", name: "slit", glass: true }],
            shadow: { kind: "none", opacity: 0 },
            translucency: { enabled: false, value: 0 },
          },
          {
            name: "shield",
            layers: [{ "image-name": "1-shield.svg", name: "shield", glass: true }],
            shadow: { kind: "layer-color", opacity: 0.5 },
            translucency: { enabled: false, value: 0 },
          },
          {
            name: "glow",
            layers: [{ "image-name": "0-glow.svg", name: "glow", glass: false }],
            shadow: { kind: "none", opacity: 0 },
            translucency: { enabled: false, value: 0 },
            specular: false,
          },
        ],
        "supported-platforms": { squares: ["macOS"] },
      },
      null,
      2,
    ) + "\n",
  );
  // hand-hinted small sizes: vertical sides and the slit's straight edge on whole pixels
  const PX = {
    16: {
      plate: [0, 0, 16, 3.5],
      cx: 8,
      top: 2,
      h: 11.74,
      // 2.5 px slit: the most open one that still reads as the same door at 16 px
      slit: { left: 5.5, top: 4, bottom: 12, r: 1.2, lean: 0.12 },
    },
    20: {
      plate: [1, 1, 18, 4],
      cx: 10,
      top: 2.85,
      h: 14.08,
      slit: { left: 8, top: 5, bottom: 14.6, r: 1.5, lean: 0.14 },
    },
    24: {
      plate: [1, 1, 22, 5],
      cx: 12,
      top: 3.93,
      h: 16.43,
      slit: { left: 9, top: 6.2, bottom: 17.6, r: 1.9, lean: 0.16 },
    },
    32: {
      plate: [1, 1, 30, 7],
      cx: 16,
      top: 4.8,
      h: 21.13,
      slit: { left: 13, top: 8, bottom: 22.2, r: 2.4, lean: 0.17 },
    },
  };
  for (const [z, q] of Object.entries(PX)) {
    const k = geom(q.cx, q.top, q.h, p.slitW, q.slit);
    const [px, py, pw, pr] = q.plate,
      plate = `x="${px}" y="${py}" width="${pw}" height="${pw}" rx="${pr}"`;
    writeFileSync(
      join(dir, `px${z}.svg`),
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${z} ${z}"><defs><linearGradient id="f" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#${p.plate[0]}"/><stop offset="1" stop-color="#${p.plate[1]}"/></linearGradient>${GRAD("g")}</defs>
<rect ${plate} fill="url(#f)"/>
<path fill="url(#g)" fill-rule="evenodd" d="${k.sh}${k.sl}"/>
<rect x="${px + 0.5}" y="${py + 0.5}" width="${pw - 1}" height="${pw - 1}" rx="${pr - 0.5}" fill="none" stroke="#fff" stroke-opacity=".14"/>
</svg>
`,
    );
  }
  // the sidebar Seal: same geometry in the 64×72 box Seal.svelte uses (body + door as two paths)
  const m = geom(32, 2, 68, p.slitW);
  writeFileSync(
    join(dir, "mark.svg"),
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 72"><defs>${GRAD("g")}</defs>
<path class="seal-body" fill="url(#g)" d="${m.sh}"/>
<path class="door" fill="var(--seal-door, #0b100e)" d="${m.sl}"/>
</svg>
`,
  );
}
console.log("ok");
