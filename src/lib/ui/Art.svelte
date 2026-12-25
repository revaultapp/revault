<script lang="ts">
  // ReVault's spot illustrations: one set of scenes built from the app's own shapes (photo cards,
  // the shield, the hidden-data tags), painted through the --art-* tokens in app.css.
  // Every illustration in the app goes through this component, so the set can be swapped in one place.
  import { isMac } from "#lib/shared/platform.ts";
  import Seal from "./Seal.svelte";

  let {
    kind = "",
    pct = 0,
    spin = false,
  }: { kind?: string; pct?: number; spin?: boolean } = $props();
  const uid = $props.id();

  const PIN =
    "M20 10c0 4.99-5.54 10.19-7.4 11.8a1 1 0 0 1-1.2 0C9.54 20.19 4 14.99 4 10a8 8 0 0 1 16 0";
  const PHONE = "M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2Z M11 18h2";
  const CAL =
    "M5 4h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Z M16 2v4 M8 2v4 M3 10h18";
  const SPARK =
    "M0 -9 C1.2 -2.4 2.4 -1.2 9 0 C2.4 1.2 1.2 2.4 0 9 C-1.2 2.4 -2.4 1.2 -9 0 C-2.4 -1.2 -1.2 -2.4 0 -9Z";

  // A disc blurred by 14px, sampled from its edge outwards: [distance to the edge, opacity].
  const GLOW = [
    [-42, 1],
    [-28, 0.97],
    [-21, 0.917],
    [-14, 0.815],
    [-7, 0.656],
    [0, 0.462],
    [7, 0.278],
    [14, 0.139],
    [21, 0.057],
    [28, 0.019],
    [42, 0],
  ];
</script>

<!-- WebKit has no CSS filter inside an SVG (webkit.org/b/246106), so the glow is a gradient. macOS
     keeps the plain disc it has always shown. -->
{#snippet halo(cx: number, cy: number, r: number)}
  {#if isMac}
    <circle class="halo" {cx} {cy} {r} />
  {:else}
    <radialGradient id="{uid}-halo" gradientUnits="userSpaceOnUse" {cx} {cy} r={r + 42}>
      {#each GLOW as [d, opacity] (d)}
        <stop class="halo" offset={(r + d) / (r + 42)} stop-opacity={opacity} />
      {/each}
    </radialGradient>
    <circle {cx} {cy} r={r + 42} fill="url(#{uid}-halo)" />
  {/if}
{/snippet}

{#snippet photo(id: string, x: number, y: number, w: number, h: number, tone: string, rot = 0)}
  {@const p = Math.max(5, Math.round(w * 0.07))}
  {@const r = Math.round(w * 0.1)}
  <g class="photo tone-{tone}" transform="translate({x} {y}) rotate({rot} {w / 2} {h / 2})">
    <rect class="ph-shadow" x="4" y="5" width={w} height={h} rx={r} />
    <rect class="ph-card" width={w} height={h} rx={r} />
    <clipPath id="{uid}-{id}">
      <rect x={p} y={p} width={w - 2 * p} height={h - 2 * p} rx={Math.max(2, r - p / 2)} />
    </clipPath>
    <g clip-path="url(#{uid}-{id})">
      <rect class="ph-sky" x={p} y={p} width={w - 2 * p} height={h - 2 * p} />
      <circle class="ph-sun" cx={w * 0.7} cy={h * 0.34} r={w * 0.08} />
      <path
        class="ph-hill2"
        d="M0 {h * 0.78} Q{w * 0.3} {h * 0.46} {w * 0.58} {h * 0.7} T{w} {h * 0.62} V{h} H0Z"
      />
      <path
        class="ph-hill1"
        d="M0 {h * 0.86} Q{w * 0.24} {h * 0.6} {w * 0.46} {h * 0.84} T{w} {h * 0.8} V{h} H0Z"
      />
    </g>
    <rect class="ph-frame" width={w} height={h} rx={r} />
  </g>
{/snippet}

{#snippet badge(cx: number, cy: number, d: string, cls: string)}
  <g class="badge {cls}" transform="translate({cx} {cy})">
    <circle class="badge-shadow" cx="2.5" cy="3" r="17" />
    <circle class="badge-bg" r="17" />
    <path class="badge-ico" {d} transform="translate(-9 -9) scale(0.75)" />
  </g>
{/snippet}

{#snippet sparks(list: number[][])}
  {#each list as [x, y, s], i (i)}
    <path class="spark" d={SPARK} transform="translate({x} {y}) scale({s})" />
  {/each}
{/snippet}

<div class="art" data-kind={kind}>
  {#if kind === "optimize" || kind === "compress" || kind === "convert" || kind === "resize"}
    <svg viewBox="0 0 240 160" aria-hidden="true">
      {@render halo(120, 84, 74)}
      {@render photo("big", 18, 30, 116, 88, "a", -4)}
      <path class="arrow" d="M120 46 C150 24 182 30 192 58" />
      <path class="arrow-head" d="M184 54 L193 61 L197 50" />
      {#if kind === "resize"}
        {@render photo("small", 152, 74, 70, 52, "a", 3)}
        <rect class="handles" x="148" y="70" width="78" height="60" rx="6" />
      {:else}
        {@render photo("small", 158, 78, 62, 46, kind === "convert" ? "b" : "a", 3)}
        <g class="tag" transform="translate(166 132)">
          <rect class="tag-bg" x="-2" y="-12" width="58" height="22" rx="11" />
          <text class="tag-text" x="27" y="3" text-anchor="middle">
            {kind === "convert" ? "WEBP" : "−64 %"}
          </text>
        </g>
      {/if}
      {@render sparks([
        [208, 34, 0.8],
        [30, 136, 0.6],
        [226, 104, 0.5],
      ])}
    </svg>
  {:else if kind === "privacy"}
    <svg viewBox="0 0 240 160" aria-hidden="true">
      {@render halo(104, 84, 72)}
      {@render photo("p", 34, 34, 120, 92, "b", -3)}
      <path class="leash" d="M150 56 C166 50 172 42 182 36" />
      <path class="leash" d="M154 82 C170 82 178 82 192 82" />
      <path class="leash" d="M150 108 C164 116 170 122 180 128" />
      {@render badge(194, 32, PIN, "b-pin")}
      {@render badge(206, 82, PHONE, "b-phone")}
      {@render badge(192, 132, CAL, "b-cal")}
      <g transform="translate(20 104)"><Seal size={34} variant="door" glow /></g>
      {@render sparks([
        [224, 116, 0.55],
        [18, 30, 0.6],
      ])}
    </svg>
  {:else if kind === "duplicates" || kind === "nodup"}
    <svg viewBox="0 0 240 160" aria-hidden="true">
      {@render halo(120, 84, 72)}
      {#if kind === "duplicates"}
        {@render photo("d1", 46, 40, 104, 78, "c", -10)}
        {@render photo("d2", 70, 34, 104, 78, "c", -1)}
      {/if}
      {@render photo("d3", 94, 40, 104, 78, "c", 8)}
      {#if kind === "duplicates"}
        <g class="tag" transform="translate(152 128)">
          <rect class="tag-bg" x="0" y="-12" width="44" height="22" rx="11" />
          <text class="tag-text" x="22" y="3" text-anchor="middle">×3</text>
        </g>
      {:else}
        <g transform="translate(176 104)"><Seal size={36} variant="check" /></g>
      {/if}
      {@render sparks([
        [40, 36, 0.7],
        [214, 40, 0.55],
      ])}
    </svg>
  {:else if kind === "welcome" || kind === "hero"}
    <svg viewBox="0 0 240 160" aria-hidden="true" class:quiet={kind === "hero"}>
      {@render halo(120, 80, 78)}
      <circle class="orbit" cx="120" cy="80" r="62" />
      {#if kind === "welcome"}
        {@render photo("w1", 26, 26, 58, 44, "a", -8)}
        {@render photo("w2", 160, 22, 54, 40, "b", 7)}
        {@render photo("w3", 168, 104, 50, 38, "c", -5)}
      {/if}
      <g class="hero-seal" transform="translate(96 46)"><Seal size={48} variant="door" glow /></g>
      {@render sparks([
        [64, 120, 0.7],
        [204, 82, 0.5],
        [92, 22, 0.45],
      ])}
    </svg>
  {:else if kind === "done"}
    <svg viewBox="0 0 120 120" aria-hidden="true">
      {@render halo(60, 62, 50)}
      <circle class="stamp-ring" cx="60" cy="62" r="44" />
      <g transform="translate(33 30)"><Seal size={54} variant="check" glow /></g>
      {@render sparks([
        [18, 30, 0.6],
        [104, 22, 0.75],
        [104, 96, 0.5],
        [14, 92, 0.45],
      ])}
    </svg>
  {:else if kind === "progress"}
    <svg viewBox="0 0 120 120" aria-hidden="true">
      <g class="ring" class:spin>
        <circle class="track" cx="60" cy="60" r="50" />
        <circle
          class="fill"
          cx="60"
          cy="60"
          r="50"
          pathLength="100"
          stroke-dasharray="{pct} 100"
          transform="rotate(-90 60 60)"
        />
      </g>
      <g transform="translate(40 36)"><Seal size={40} variant="door" /></g>
    </svg>
  {:else}
    <svg viewBox="0 0 240 160" aria-hidden="true">
      {@render halo(120, 84, 70)}
      {@render photo("g", 66, 36, 108, 82, "a", -3)}
    </svg>
  {/if}
</div>

<style>
  .art {
    width: 100%;
    height: 100%;
  }

  svg {
    display: block;
    width: 100%;
    height: 100%;
    overflow: visible;
  }

  .ph-card {
    fill: var(--art-card);
  }

  .ph-shadow,
  .badge-shadow {
    fill: transparent;
  }

  .ph-frame {
    fill: none;
    stroke: var(--art-line);
    stroke-width: 1.4;
    filter: drop-shadow(0 0 6px rgba(16, 216, 122, 0.35));
  }

  .tone-a .ph-sky {
    fill: var(--art-sky-a);
  }

  .tone-b .ph-sky {
    fill: var(--art-sky-b);
  }

  .tone-c .ph-sky {
    fill: var(--art-sky-c);
  }

  .ph-sun {
    fill: var(--art-sun);
  }

  .ph-hill1 {
    fill: var(--art-hill-1);
  }

  .ph-hill2 {
    fill: var(--art-hill-2);
  }

  .halo {
    fill: var(--art-halo);
    stop-color: var(--art-halo);
  }

  .orbit {
    fill: none;
    stroke: var(--art-orbit);
    stroke-width: 1.5;
    stroke-dasharray: 2 6;
    stroke-linecap: round;
  }

  .arrow,
  .leash {
    fill: none;
    stroke: var(--art-arrow);
    stroke-width: 1.6;
    stroke-dasharray: 1 6;
    stroke-linecap: round;
  }

  .arrow-head {
    fill: none;
    stroke: var(--art-arrow);
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .handles {
    fill: none;
    stroke: var(--art-accent);
    stroke-width: 2;
    stroke-dasharray: 6 5;
  }

  .tag-bg {
    fill: var(--accent);
  }

  .tag-text {
    fill: var(--text-on-accent);
    font-size: 12px;
    font-weight: 800;
    letter-spacing: -0.01em;
  }

  .badge-bg {
    fill: var(--art-badge);
    stroke: var(--art-line);
    stroke-width: 1.4;
  }

  .badge-ico {
    fill: none;
    stroke: var(--art-badge-ink);
    stroke-width: 2.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .spark {
    fill: var(--art-spark);
  }

  .stamp-ring {
    fill: none;
    stroke: var(--art-ring);
    stroke-width: 2;
    stroke-dasharray: 3 5;
  }

  .track {
    fill: none;
    stroke: var(--art-track);
    stroke-width: 8;
  }

  .fill {
    fill: none;
    stroke: var(--accent);
    stroke-width: 8;
    stroke-linecap: round;
    filter: drop-shadow(0 0 6px rgba(16, 216, 122, 0.8));
  }

  /* Progress without a figure yet: the ring turns, the shield in its centre stays still.
     Under reduced motion the global rule stops it; the label still says the run is going. */
  .ring.spin {
    transform-box: fill-box;
    transform-origin: center;
    animation: spin 1.1s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .quiet .halo {
    fill: rgba(16, 216, 122, 0.18);
    stop-color: rgba(16, 216, 122, 0.18);
  }
</style>
