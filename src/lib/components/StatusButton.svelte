<script lang="ts" module>
  // The hearts of src/assets/brand/Syphra-Tools-ready.svg, pixel for pixel: a
  // heart is 7×6 pixels (K outline, W highlight, R red, S shade) and six sit in
  // a row, two pixels apart. Drawn here instead of showing the file, so each
  // heart can empty out or move on its own, and stay sharp at any display scale.
  const HEART = [".KK.KK.", "KWRKRSK", "KRRRRSK", ".KRRSK.", "..KSK..", "...K..."];
  const COUNT = 6;
  /** 7 pixels of heart, then 2 of space. */
  const PITCH = 9;
  const WIDTH = COUNT * PITCH - 2;
  const SLOTS = Array.from({ length: COUNT }, (_, i) => i);
  const TONES = { K: "outline", W: "light", R: "red", S: "shade" };
  /** One path per colour: a 1×1 square for each of its pixels. */
  const SHAPES = Object.entries(TONES).map(([code, tone]) => ({
    tone,
    d: HEART.flatMap((row, y) => [...row].map((c, x) => (c === code ? `M${x} ${y}h1v1h-1z` : ""))).join(""),
  }));
</script>

<script lang="ts">
  import { devicePixelRatio } from "svelte/reactivity/window";
  import type { Tool } from "../bindings/Tool";
  import { toolText } from "../messages";
  import { tools } from "../tools.svelte";

  let { onOpen }: { onOpen: () => void } = $props();

  type Level = "ok" | "warn" | "error" | "busy";
  const ORDER: Tool[] = ["ytDlp", "ffmpeg", "deno"];

  const current = $derived.by((): { level: Level; text: string } => {
    const report = tools.report;
    if (tools.installing) {
      return { level: "busy", text: `Installing ${toolText[tools.installing.tool].name}` };
    }
    if (!report) {
      return tools.error
        ? { level: "error", text: "Couldn't check tools" }
        : { level: "busy", text: "Checking tools" };
    }
    const required = tools.missing.filter((t) => t !== "deno");
    if (required.length) return { level: "error", text: `Missing ${required.map((t) => toolText[t].name).join(", ")}` };
    if (report.ytDlpOutdated) return { level: "warn", text: "yt-dlp is out of date" };
    if (tools.missing.includes("deno")) return { level: "warn", text: "Deno not found" };
    if (tools.outdated.length) return { level: "warn", text: "Tool updates available" };
    return { level: "ok", text: "Tools ready" };
  });

  /** Full hearts, as in a game: all when ready, half for a warning, none for an error. */
  const full = $derived(current.level === "warn" ? COUNT / 2 : current.level === "error" ? 0 : COUNT);

  // Each pixel of the art covers a whole number of screen pixels (about 2.5 CSS
  // px), so the hearts stay sharp at 100%, 125%, 150% display scaling and so on.
  const px = $derived.by(() => {
    const dpr = devicePixelRatio.current ?? 1;
    return Math.max(2, Math.round(2.5 * dpr)) / dpr;
  });

  const details = $derived.by(() => {
    if (!tools.report) return "";
    return ORDER.map((tool) => {
      const s = tools.status(tool);
      const name = toolText[tool].name;
      if (!s?.found) return `${name}: not found`;
      const newer = tools.update(tool)?.updateAvailable ? " · update available" : "";
      return `${name} ${s.version ?? ""}${newer}`.trim();
    }).join("\n");
  });
</script>

<!-- When all is well the hearts say so on their own; anything else is spelled out beside them. -->
<button
  type="button"
  class={["status", current.level]}
  onclick={onOpen}
  aria-label={current.text}
  title={[current.text, details, "Click for details"].filter(Boolean).join("\n")}
>
  <svg
    class="hearts"
    viewBox="0 0 {WIDTH} {HEART.length}"
    width={WIDTH * px}
    height={HEART.length * px}
    shape-rendering="crispEdges"
    aria-hidden="true"
  >
    {#each SLOTS as i (i)}
      <g transform="translate({i * PITCH} 0)">
        <g class={["heart", { lost: i >= full }]} style:--i={i}>
          {#each SHAPES as shape (shape.tone)}
            <path class={shape.tone} d={shape.d} />
          {/each}
        </g>
      </g>
    {/each}
  </svg>
  {#if current.level !== "ok"}
    <span class="label">{current.text}</span>
  {/if}
</button>

<style>
  /* Only the hearts, and words when something needs doing: no box, not even
     when pointed at. The rounded corners are for the keyboard focus ring. */
  .status {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    height: 36px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--muted);
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
    transition: color 0.12s;
  }

  .status:hover {
    color: var(--text);
  }

  .error {
    color: var(--text-2);
  }

  .hearts {
    display: block;
    flex: none;
    /* A hopping heart reaches past the row's box. */
    overflow: visible;
  }

  /* The art's own colours. */
  .outline {
    fill: #000000;
  }

  .light {
    fill: #f3faf9;
  }

  .red {
    fill: #d63a33;
  }

  .shade {
    fill: #651d1d;
  }

  /* A lost heart: grey where it was red. */
  .lost .light {
    fill: #4a4a52;
  }

  .lost .red {
    fill: #34343b;
  }

  .lost .shade {
    fill: #26262b;
  }

  .heart {
    transform-box: fill-box;
    transform-origin: center;
  }

  /* Pointing at them: a wave runs through the full hearts, left to right, each
     hopping one pixel of the art and beating once. */
  .status:not(.busy):hover .heart:not(.lost) {
    animation: wave 0.5s ease-out;
    animation-delay: calc(var(--i) * 70ms);
  }

  /* Checking or installing: the wave keeps running. */
  .busy .heart {
    animation: wave-on 1.3s ease-in-out infinite;
    animation-delay: calc(var(--i) * 0.1s);
  }

  /* In the art's own units: 1px is one pixel of the heart. */
  @keyframes wave {
    0%,
    100% {
      transform: translateY(0) scale(1);
    }
    35% {
      transform: translateY(-1px) scale(1.18);
    }
    70% {
      transform: translateY(0) scale(0.97);
    }
  }

  @keyframes wave-on {
    0%,
    40%,
    100% {
      transform: translateY(0) scale(1);
    }
    14% {
      transform: translateY(-1px) scale(1.18);
    }
    28% {
      transform: translateY(0) scale(0.97);
    }
  }

  /* Animations turned off in the system (Windows: Animation effects), which
     app.css answers by cutting every animation short. The wave on pointing
     still plays, as the user asked: it is short and only follows the pointer.
     The endless one while working stops, and the hearts dim instead. */
  @media (prefers-reduced-motion: reduce) {
    .status:not(.busy):hover .heart:not(.lost) {
      animation-duration: 0.5s !important;
    }

    .busy .heart {
      animation: none;
    }

    .busy .hearts {
      opacity: 0.5;
    }
  }
</style>
