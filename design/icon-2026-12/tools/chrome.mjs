// Headless Chrome over CDP: renders SVG/HTML to PNG without ever opening a window.
// Node 22+ (global fetch + WebSocket), no npm dependencies.
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export async function launch() {
  const prof = mkdtempSync(join(tmpdir(), "rv-icon-"));
  const proc = spawn(
    CHROME,
    [
      "--headless=new",
      // Port 0: Chrome picks a free port and writes it to DevToolsActivePort, so parallel runs
      // never attach to someone else's browser.
      "--remote-debugging-port=0",
      `--user-data-dir=${prof}`,
      "--no-first-run",
      "--hide-scrollbars",
      "--allow-file-access-from-files",
      "--force-color-profile=srgb",
      "about:blank",
    ],
    { stdio: "ignore" },
  );
  let wsUrl;
  for (let i = 0; i < 150 && !wsUrl; i++) {
    try {
      const [port, path] = readFileSync(join(prof, "DevToolsActivePort"), "utf8").split("\n");
      if (path) wsUrl = `ws://127.0.0.1:${port}${path}`;
    } catch {
      /* not written yet */
    }
    if (!wsUrl) await sleep(100);
  }
  if (!wsUrl) throw new Error("Chrome did not start");
  const ws = new WebSocket(wsUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0;
  const pend = new Map();
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (d.id && pend.has(d.id)) {
      pend.get(d.id)(d);
      pend.delete(d.id);
    }
  };
  const send = (method, params = {}, sessionId) =>
    new Promise((res, rej) => {
      const i = ++id;
      pend.set(i, (d) =>
        d.error ? rej(new Error(`${method}: ${d.error.message}`)) : res(d.result),
      );
      ws.send(JSON.stringify({ id: i, method, params, sessionId }));
    });
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  const { sessionId: s } = await send("Target.attachToTarget", { targetId, flatten: true });
  await send("Page.enable", {}, s);
  await send(
    "Emulation.setDefaultBackgroundColorOverride",
    { color: { r: 0, g: 0, b: 0, a: 0 } },
    s,
  );

  // Renders a URL (file:// or data:) at w×h CSS px and device scale `scale`; returns PNG bytes.
  async function shot(url, w, h, scale = 1) {
    await send(
      "Emulation.setDeviceMetricsOverride",
      { width: w, height: h, deviceScaleFactor: scale, mobile: false },
      s,
    );
    await send("Page.navigate", { url }, s);
    await send(
      "Runtime.evaluate",
      {
        expression:
          "new Promise(r=>{const go=()=>Promise.all([...document.images].map(i=>i.decode().catch(()=>{}))).then(()=>document.fonts.ready).then(()=>requestAnimationFrame(()=>requestAnimationFrame(r)));document.readyState==='complete'?go():addEventListener('load',go)})",
        awaitPromise: true,
      },
      s,
    );
    const { data } = await send(
      "Page.captureScreenshot",
      { format: "png", clip: { x: 0, y: 0, width: w, height: h, scale: 1 } },
      s,
    );
    return Buffer.from(data, "base64");
  }

  // An SVG document rendered to an exact pixel size (the SVG scales to fill it).
  async function svg(svgText, px, out) {
    const tmp = join(prof, `r${++id}.html`);
    const sized = svgText.replace(
      /<svg\b/,
      `<svg width="${px}" height="${px}" style="display:block"`,
    );
    writeFileSync(tmp, `<!doctype html><html><body style="margin:0">${sized}</body></html>`);
    const png = await shot(`file://${tmp}`, px, px);
    if (out) writeFileSync(out, png);
    return png;
  }

  // Re-encodes a PNG in place as 8-bit sRGB (ictool writes 16-bit PNGs, 4x heavier).
  async function png8(file, px) {
    const tmp = join(prof, `r${++id}.html`);
    writeFileSync(
      tmp,
      `<!doctype html><html><body style="margin:0"><img src="file://${file}" width="${px}" height="${px}" style="display:block"></body></html>`,
    );
    writeFileSync(file, await shot(`file://${tmp}`, px, px));
  }

  async function close() {
    ws.close();
    proc.kill("SIGKILL");
    await sleep(200);
    rmSync(prof, { recursive: true, force: true });
  }
  return { shot, svg, png8, close };
}
