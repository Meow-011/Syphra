<script lang="ts">
  // A thin bar that fills as work goes on. Without a percent, a short piece
  // slides across it instead.
  let {
    percent,
    label,
    paused = false,
  }: {
    percent: number | null;
    /** Makes it a progress bar for screen readers, with this name. Leave it out
     *  when text beside the bar already says how far along it is. */
    label?: string;
    /** Stopped where it is: the filled part turns grey. */
    paused?: boolean;
  } = $props();
</script>

<div
  class={["bar", { indeterminate: percent == null, paused }]}
  role={label ? "progressbar" : undefined}
  aria-label={label}
  aria-valuemin={label ? 0 : undefined}
  aria-valuemax={label ? 100 : undefined}
  aria-valuenow={label ? (percent ?? undefined) : undefined}
>
  <div class="fill" style:width={percent != null ? `${percent}%` : null}></div>
</div>

<style>
  .bar {
    position: relative;
    height: 4px;
    border-radius: 2px;
    background: var(--bar-track);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    width: 0;
    background: var(--accent);
    transition: width 0.2s linear;
  }

  .paused .fill {
    background: var(--bar-paused);
  }

  .indeterminate .fill {
    position: absolute;
    width: 30%;
    animation: slide 1.4s ease-in-out infinite;
  }

  @keyframes slide {
    from {
      left: -30%;
    }
    to {
      left: 100%;
    }
  }
</style>
