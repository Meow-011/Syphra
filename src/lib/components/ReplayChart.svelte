<script lang="ts">
  import type { Chapter } from "../bindings/Chapter";
  import type { HeatPoint } from "../bindings/HeatPoint";
  import { formatClock } from "../format";

  let {
    points,
    duration,
    chapters = [],
  }: {
    /** YouTube's "most replayed" graph: stretches of the video, 1 = the most replayed. */
    points: HeatPoint[];
    /** Length of the video in seconds (the last stretch's end when unknown). */
    duration: number | null;
    chapters?: Chapter[];
  } = $props();

  const id = $props.id();

  // Bands, top to bottom (px): the peak's label, the plot, the time axis.
  const LABEL_BAND = 22;
  const PLOT = 76;
  const AXIS_BAND = 22;
  const HEIGHT = LABEL_BAND + PLOT + AXIS_BAND;
  const BASE = LABEL_BAND + PLOT;
  /** Axis steps in seconds; the first that leaves room between labels is used. */
  const STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 10800, 21600];

  let width = $state(0);

  const sorted = $derived([...points].sort((a, b) => a.start - b.start));
  const total = $derived(Math.max(duration ?? 0, sorted.at(-1)?.end ?? 0));
  const peak = $derived(sorted.reduce((best, p, i) => (p.value > sorted[best].value ? i : best), 0));

  const round = (n: number) => Math.round(n * 10) / 10;
  const xAt = (seconds: number) => (total > 0 ? round((seconds / total) * width) : 0);
  const yAt = (value: number) => round(BASE - value * PLOT);
  const mid = (p: HeatPoint) => (p.start + p.end) / 2;

  /**
   * A smooth line through the points that never bulges past them: monotone
   * cubic (Steffen), the same as d3's curveMonotoneX.
   */
  function curve(xs: number[], ys: number[]): string {
    const n = xs.length;
    const slopes = xs.slice(1).map((x, i) => {
      const h = x - xs[i];
      return h > 0 ? (ys[i + 1] - ys[i]) / h : 0;
    });
    const tangents = xs.map((x, i) => {
      if (i === 0 || i === n - 1) return 0;
      const s0 = slopes[i - 1];
      const s1 = slopes[i];
      const h0 = x - xs[i - 1];
      const h1 = xs[i + 1] - x;
      if (h0 + h1 <= 0) return 0;
      const p = (s0 * h1 + s1 * h0) / (h0 + h1);
      return (Math.sign(s0) + Math.sign(s1)) * Math.min(Math.abs(s0), Math.abs(s1), 0.5 * Math.abs(p));
    });
    // The ends are flat (see `line`), so a zero tangent there is exact.
    let d = `M${xs[0]},${ys[0]}`;
    for (let i = 0; i < n - 1; i++) {
      const dx = (xs[i + 1] - xs[i]) / 3;
      d += `C${round(xs[i] + dx)},${round(ys[i] + dx * tangents[i])},${round(xs[i + 1] - dx)},${round(ys[i + 1] - dx * tangents[i + 1])},${xs[i + 1]},${ys[i + 1]}`;
    }
    return d;
  }

  // Each stretch is drawn at its middle; the first and last are carried flat to
  // the video's start and end so the graph spans the whole timeline.
  const line = $derived.by(() => {
    if (width <= 0 || total <= 0 || sorted.length < 2) return "";
    const first = sorted[0];
    const last = sorted[sorted.length - 1];
    const xs = [xAt(first.start), ...sorted.map((p) => xAt(mid(p))), xAt(last.end)];
    const ys = [yAt(first.value), ...sorted.map((p) => yAt(p.value)), yAt(last.value)];
    return curve(xs, ys);
  });

  const area = $derived(
    line ? `${line}L${xAt(sorted[sorted.length - 1].end)},${BASE}L${xAt(sorted[0].start)},${BASE}Z` : "",
  );

  const ticks = $derived.by(() => {
    if (width <= 0 || total <= 0) return [];
    const room = Math.max(2, Math.floor(width / 84));
    const step = STEPS.find((s) => total / s < room) ?? Math.ceil(total / room / 3600) * 3600;
    const out: { seconds: number; x: number; anchor: "start" | "middle" | "end" }[] = [];
    for (let seconds = 0; seconds <= total + 0.001; seconds += step) {
      const x = xAt(seconds);
      out.push({ seconds, x, anchor: seconds === 0 ? "start" : x > width - 24 ? "end" : "middle" });
    }
    return out;
  });

  // ---- hover and keyboard: the crosshair snaps to the nearest stretch ----
  let active = $state<number | null>(null);

  function nearest(x: number): number {
    let best = 0;
    let distance = Infinity;
    sorted.forEach((p, i) => {
      const d = Math.abs(xAt(mid(p)) - x);
      if (d < distance) {
        distance = d;
        best = i;
      }
    });
    return best;
  }

  function onPointerMove(event: PointerEvent) {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    active = nearest(event.clientX - box.left);
  }

  function onKeyDown(event: KeyboardEvent) {
    const last = sorted.length - 1;
    const now = active ?? peak;
    const next =
      event.key === "ArrowRight" || event.key === "ArrowUp"
        ? Math.min(last, now + 1)
        : event.key === "ArrowLeft" || event.key === "ArrowDown"
          ? Math.max(0, now - 1)
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? last
              : null;
    if (next == null) return;
    event.preventDefault();
    active = next;
  }

  function percent(value: number): string {
    return `${Math.round(value * 100)}%`;
  }

  function rangeText(p: HeatPoint): string {
    return `${formatClock(p.start)}–${formatClock(p.end)}`;
  }

  function chapterAt(seconds: number): string | null {
    return chapters.find((c) => seconds >= c.start && seconds < c.end)?.title ?? null;
  }

  const shown = $derived(active ?? peak);
  const point = $derived(sorted[shown] as HeatPoint | undefined);
  const tip = $derived.by(() => {
    if (active == null || !point) return null;
    const x = xAt(mid(point));
    return {
      x,
      y: yAt(point.value),
      isPeak: active === peak,
      value: active === peak ? "Peak" : percent(point.value),
      range: rangeText(point),
      chapter: chapterAt(mid(point)),
      flip: x > width - 190,
    };
  });

  const peakPoint = $derived(sorted[peak] as HeatPoint | undefined);
  const peakX = $derived(peakPoint ? xAt(mid(peakPoint)) : 0);
  const peakAnchor = $derived(peakX < 64 ? "start" : peakX > width - 64 ? "end" : "middle");

  /** What a screen reader hears for the current position. */
  const spoken = $derived(
    point
      ? `${rangeText(point)}: ${shown === peak ? "the most replayed moment" : `${percent(point.value)} of the peak's replays`}`
      : "",
  );

  let tableOpen = $state(false);
</script>

<div class="replays" bind:clientWidth={width}>
  {#if line && peakPoint}
    <div
      class="plot"
      role="slider"
      tabindex="0"
      aria-label="Most replayed moments"
      aria-valuemin={0}
      aria-valuemax={sorted.length - 1}
      aria-valuenow={shown}
      aria-valuetext={spoken}
      aria-describedby="{id}-note"
      onpointermove={onPointerMove}
      onpointerleave={() => (active = null)}
      onkeydown={onKeyDown}
      onfocus={() => {
        if (active == null) active = peak;
      }}
      onblur={() => (active = null)}
    >
      <svg width={width} height={HEIGHT} viewBox="0 0 {width} {HEIGHT}" aria-hidden="true">
        <path class="area" d={area} />
        <line class="baseline" x1="0" x2={width} y1={BASE + 0.5} y2={BASE + 0.5} />
        <path class="line" d={line} />
        {#if tip}
          <line class="cross" x1={tip.x} x2={tip.x} y1={LABEL_BAND - 6} y2={BASE} />
          <circle class="dot" cx={tip.x} cy={tip.y} r="5" />
        {:else}
          <circle class="dot" cx={peakX} cy={yAt(peakPoint.value)} r="5" />
        {/if}
        {#each ticks as tick (tick.seconds)}
          <text class="tick num" x={tick.x} y={HEIGHT - 5} text-anchor={tick.anchor}>{formatClock(tick.seconds)}</text>
        {/each}
      </svg>

      {#if tip}
        <div class={["tip", { flip: tip.flip }]} style:--x="{tip.x}px">
          <p><strong class="num">{tip.value}</strong> {tip.isPeak ? "most replayed" : "of the peak"}</p>
          <p class="num">{tip.range}</p>
          {#if tip.chapter}<p class="tip-chapter">{tip.chapter}</p>{/if}
        </div>
      {:else}
        <span class={["peak-label", "num", peakAnchor]} style:--x="{peakX}px">
          Peak · {formatClock(peakPoint.start)}
        </span>
      {/if}
    </div>
  {/if}

  <div class="foot">
    <p id="{id}-note" class="note">How often viewers replay each moment, compared with the most replayed one.</p>
    <button
      type="button"
      class="text-link"
      aria-expanded={tableOpen}
      aria-controls="{id}-table"
      onclick={() => (tableOpen = !tableOpen)}
    >
      {tableOpen ? "Hide table" : "Show as table"}
    </button>
  </div>

  {#if tableOpen}
    <div class="table-wrap" id="{id}-table">
      <table>
        <caption class="sr-only">Replays at each moment, compared with the most replayed one</caption>
        <thead>
          <tr>
            <th scope="col">Moment</th>
            <th scope="col">Replays</th>
            {#if chapters.length}<th scope="col">Chapter</th>{/if}
          </tr>
        </thead>
        <tbody>
          {#each sorted as p, i (i)}
            <tr class={[{ peak: i === peak }]}>
              <td class="num">{rangeText(p)}</td>
              <td class="num">{i === peak ? "100% (peak)" : percent(p.value)}</td>
              {#if chapters.length}<td class="chapter">{chapterAt(mid(p)) ?? "–"}</td>{/if}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .replays {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .plot {
    position: relative;
    border-radius: var(--radius-xs);
    cursor: crosshair;
    touch-action: pan-y;
  }

  svg {
    display: block;
    max-width: 100%;
    overflow: visible;
  }

  /* One series: the accent line over a 10% wash of it. */
  .area {
    fill: var(--accent);
    fill-opacity: 0.1;
  }

  .line {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-linejoin: round;
    stroke-linecap: round;
  }

  .baseline {
    stroke: var(--border-strong);
    stroke-width: 1;
  }

  .cross {
    stroke: var(--subtle);
    stroke-width: 1;
  }

  /* 8px marker with a 2px ring in the page's colour. */
  .dot {
    fill: var(--accent);
    stroke: var(--bg);
    stroke-width: 2;
  }

  .tick {
    fill: var(--muted);
    font-size: 11.5px;
  }

  .peak-label {
    position: absolute;
    top: 0;
    left: var(--x);
    transform: translateX(-50%);
    color: var(--text-2);
    font-size: 12px;
    font-weight: 500;
    line-height: 16px;
    white-space: nowrap;
    pointer-events: none;
  }

  .peak-label.start {
    transform: translateX(-6px);
  }

  .peak-label.end {
    transform: translateX(calc(-100% + 6px));
  }

  .tip {
    position: absolute;
    top: 0;
    left: calc(var(--x) + 12px);
    max-width: 220px;
    padding: 6px 10px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--field);
    color: var(--muted);
    font-size: 12px;
    line-height: 1.45;
    pointer-events: none;
  }

  .tip.flip {
    transform: translateX(calc(-100% - 24px));
  }

  .tip strong {
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
  }

  .tip-chapter {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-2);
  }

  .foot {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 6px 16px;
    flex-wrap: wrap;
  }

  .note {
    color: var(--muted);
    font-size: 12.5px;
  }

  .foot .text-link {
    font-size: 12.5px;
  }

  .table-wrap {
    max-height: 240px;
    overflow: auto;
    border: 1px solid var(--hairline);
    border-radius: var(--radius-sm);
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12.5px;
  }

  th {
    position: sticky;
    top: 0;
    padding: 6px 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--bg);
    color: var(--muted);
    font-weight: 400;
    text-align: left;
  }

  td {
    padding: 4px 12px;
    border-bottom: 1px solid var(--divider);
    color: var(--text-2);
    white-space: nowrap;
  }

  tr:last-child td {
    border-bottom: 0;
  }

  tr.peak td {
    color: var(--text);
    font-weight: 600;
  }

  td.chapter {
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  @media (forced-colors: active) {
    .line {
      stroke: CanvasText;
    }

    .area {
      fill: none;
    }

    .dot {
      fill: Highlight;
      stroke: Canvas;
    }

    .cross {
      stroke: Highlight;
    }

    .tick {
      fill: CanvasText;
    }
  }
</style>
