<script lang="ts">
  import Button from "#lib/ui/Button.svelte";
  import { InkPad, type Point } from "./sign.svelte.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    /** Called after each stroke with the trimmed ink as a PNG data URL, or null when cleared. */
    onchange: (sig: { url: string; aspect: number } | null) => void;
    /** The signature in use, shown until a new one is drawn: the pad comes and goes with the PDF. */
    kept: { url: string } | null;
  }
  let { onchange, kept }: Props = $props();

  const pad = new InkPad();
  let canvas: HTMLCanvasElement;

  function ctx() {
    return canvas.getContext("2d");
  }

  function point(e: PointerEvent): Point {
    const r = canvas.getBoundingClientRect();
    return {
      x: ((e.clientX - r.left) * canvas.width) / r.width,
      y: ((e.clientY - r.top) * canvas.height) / r.height,
    };
  }

  function draw([a, b]: [Point, Point]) {
    const c = ctx();
    if (!c) return;
    // Document ink, not UI chrome: stays dark in both themes, like pen on paper.
    c.strokeStyle = "#14213d";
    c.lineWidth = 2.5 * (window.devicePixelRatio || 1);
    c.lineCap = "round";
    c.lineJoin = "round";
    c.beginPath();
    c.moveTo(a.x, a.y);
    c.lineTo(b.x, b.y);
    c.stroke();
  }

  function onpointerdown(e: PointerEvent) {
    canvas.setPointerCapture(e.pointerId);
    // The size it has now, at device resolution so strokes stay crisp on HiDPI screens: it may have
    // been hidden, or the window another size. With ink it stays, since setting it wipes the canvas.
    if (pad.empty) {
      const dpr = window.devicePixelRatio || 1;
      canvas.width = Math.round(canvas.clientWidth * dpr);
      canvas.height = Math.round(canvas.clientHeight * dpr);
    }
    draw(pad.down(point(e)));
  }

  function onpointermove(e: PointerEvent) {
    const segment = pad.move(point(e));
    if (segment) draw(segment);
  }

  function onpointerup() {
    pad.up();
    const box = pad.bounds(8, canvas.width, canvas.height);
    if (!box || box.w < 1 || box.h < 1) return;
    const out = document.createElement("canvas");
    out.width = box.w;
    out.height = box.h;
    out.getContext("2d")?.drawImage(canvas, box.x, box.y, box.w, box.h, 0, 0, box.w, box.h);
    onchange({ url: out.toDataURL("image/png"), aspect: box.h / box.w });
  }

  function clear() {
    pad.clear();
    ctx()?.clearRect(0, 0, canvas.width, canvas.height);
    onchange(null);
  }
</script>

<div class="pad">
  <canvas
    bind:this={canvas}
    aria-label={t("pdf.signPadLabel")}
    {onpointerdown}
    {onpointermove}
    {onpointerup}
    onpointercancel={onpointerup}
  ></canvas>
  {#if pad.empty && kept}<img src={kept.url} alt="" draggable="false" />{/if}
  <Button variant="ghost" size="sm" disabled={pad.empty && !kept} onclick={clear}>
    {t("pdf.signClear")}
  </Button>
</div>

<style>
  .pad {
    position: relative;
  }

  /* Paper, in both themes: the ink is dark. */
  canvas {
    display: block;
    width: 100%;
    /* The same shape in every window, so the ink never stretches. */
    aspect-ratio: 16 / 9;
    border-radius: var(--radius-lg);
    background: var(--paper);
    box-shadow: var(--well-shadow);
    cursor: crosshair;
    touch-action: none;
  }

  img {
    position: absolute;
    inset: 12px;
    width: calc(100% - 24px);
    height: calc(100% - 24px);
    object-fit: contain;
    pointer-events: none;
  }

  .pad :global(button) {
    position: absolute;
    right: 8px;
    bottom: 8px;
    background: var(--bg-solid); /* the usual one lets the paper through, and its words with it */
  }

  .pad :global(button:disabled) {
    visibility: hidden;
  }
</style>
