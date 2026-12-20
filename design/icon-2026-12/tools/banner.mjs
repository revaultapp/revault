// Renders the README hero (.github/assets/banner.png, 2560x1280) with the current app icon.
//   node design/icon-2026-12/tools/banner.mjs      (after build.mjs; needs pnpm install for the font)
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { launch } from "./chrome.mjs";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const REPO = join(ROOT, "..", "..");
const FONT = join(
  REPO,
  "node_modules/@fontsource-variable/plus-jakarta-sans/files/plus-jakarta-sans-latin-wght-normal.woff2",
);
const ICON = join(ROOT, "out/sello-negro/tauri/icon.png"); // the plate has a 1/16 margin: 256 px -> 224 px tile

const html = `<!doctype html><style>
@font-face{font-family:J;src:url(file://${FONT})}
body{margin:0;width:2560px;height:1280px;display:grid;place-content:center;justify-items:center;gap:64px;
background:radial-gradient(46% 62% at 50% 50%,#0f3a26,#0c1511 55%,#0b0d0c);font-family:J;-webkit-font-smoothing:antialiased}
.row{display:flex;align-items:center;gap:44px}img{width:256px;height:256px;display:block}
h1{margin:0;font-size:196px;font-weight:800;letter-spacing:-.03em;color:#fff;line-height:1}
p{margin:0;font-size:68px;font-weight:400;letter-spacing:-.01em;color:#b6bdbf}b{font-weight:800;color:#10d87a}
</style><div class="row"><img src="file://${ICON}"><h1>ReVault</h1></div><p>Optimize your photos and videos — <b>never uploaded.</b></p>`;

const tmp = join(ROOT, "out", "banner.html");
writeFileSync(tmp, html);
const chrome = await launch();
try {
  writeFileSync(
    join(REPO, ".github/assets/banner.png"),
    await chrome.shot(`file://${tmp}`, 2560, 1280, 1),
  );
} finally {
  await chrome.close();
}
console.log("banner ok");
