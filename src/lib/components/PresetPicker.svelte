<script lang="ts">
  import type { Preset } from "../bindings/Preset";
  import { presetOptions } from "../messages";
  import Icon from "./Icon.svelte";

  let { value = $bindable() }: { value: Preset } = $props();
</script>

<div class="presets" role="radiogroup" aria-label="รูปแบบไฟล์">
  {#each presetOptions as option (option.id)}
    <label class={["preset", { selected: value === option.id }]}>
      <input type="radio" name="preset" class="sr-only" value={option.id} bind:group={value} />
      <span class="icon"><Icon name={option.audio ? "music" : "video"} size={18} /></span>
      <span class="text">
        <span class="title">{option.title}</span>
        <span class="detail">{option.detail}</span>
      </span>
    </label>
  {/each}
</div>

<style>
  .presets {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .preset {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface);
    cursor: pointer;
    transition:
      border-color 0.15s,
      background-color 0.15s;
  }

  .preset:hover {
    border-color: var(--border-strong);
  }

  .preset.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .preset:has(:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .icon {
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 8px;
    background: var(--surface-2);
    color: var(--muted);
  }

  .selected .icon {
    background: var(--accent);
    color: var(--on-accent);
  }

  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title {
    font-weight: 600;
  }

  .detail {
    color: var(--muted);
    font-size: 12px;
  }
</style>
