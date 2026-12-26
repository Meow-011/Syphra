<script lang="ts">
  import type { Preset } from "../bindings/Preset";
  import { presetOptions } from "../messages";
  import Icon from "./Icon.svelte";

  let { value = $bindable(), describedby }: { value: Preset; describedby?: string } = $props();

  const id = $props.id();
</script>

<!-- Native radios: arrow keys move between formats, as in any radio group. -->
<div class="segments" role="radiogroup" aria-label="รูปแบบไฟล์" aria-describedby={describedby}>
  {#each presetOptions as option (option.id)}
    <label class={["segment", { selected: value === option.id }]}>
      <input type="radio" name="{id}-preset" class="sr-only" value={option.id} bind:group={value} />
      <Icon name={option.audio ? "music" : "video"} size={15} class="icon" />
      <span>{option.short}</span>
    </label>
  {/each}
</div>

<style>
  .segments {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--well);
  }

  .segment {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 32px;
    padding: 0 12px;
    border: 1px solid transparent;
    border-radius: 7px;
    color: var(--muted);
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
    transition:
      color 0.12s,
      background-color 0.12s;
  }

  .segment:hover {
    color: var(--text);
  }

  .segment.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--text);
    font-weight: 600;
  }

  .segment.selected :global(.icon) {
    color: var(--accent-text);
  }

  .segment:has(:focus-visible) {
    outline: 2px solid var(--accent-text);
    outline-offset: 2px;
  }
</style>
