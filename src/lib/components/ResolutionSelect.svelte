<script lang="ts" module>
  export interface Choice {
    value: number | null;
    label: string;
    /** Shown after the label, muted: the expected size, or the height actually picked. */
    hint?: string | null;
  }
</script>

<script lang="ts">
  import { tick } from "svelte";
  import Icon from "./Icon.svelte";

  let {
    value = $bindable(),
    choices,
    labelledby,
  }: {
    value: number | null;
    choices: Choice[];
    /** id of the visible label. */
    labelledby: string;
  } = $props();

  const id = $props.id();
  let open = $state(false);
  let active = $state(0);
  let root = $state<HTMLDivElement>();
  let button = $state<HTMLButtonElement>();
  let list = $state<HTMLUListElement>();

  const selectedIndex = $derived(Math.max(0, choices.findIndex((c) => c.value === value)));
  const selected = $derived(choices[selectedIndex]);

  async function show() {
    active = selectedIndex;
    open = true;
    await tick();
    list?.focus();
    reveal();
  }

  function hide(refocus: boolean) {
    if (!open) return;
    open = false;
    if (refocus) button?.focus();
  }

  function choose(index: number) {
    const choice = choices[index];
    if (choice) value = choice.value;
    hide(true);
  }

  function reveal() {
    (list?.children[active] as HTMLElement | undefined)?.scrollIntoView({ block: "nearest" });
  }

  function onButtonKey(event: KeyboardEvent) {
    if (["ArrowDown", "ArrowUp", "Enter", " "].includes(event.key)) {
      event.preventDefault();
      void show();
    }
  }

  function onListKey(event: KeyboardEvent) {
    switch (event.key) {
      case "ArrowDown":
        active = Math.min(choices.length - 1, active + 1);
        break;
      case "ArrowUp":
        active = Math.max(0, active - 1);
        break;
      case "Home":
        active = 0;
        break;
      case "End":
        active = choices.length - 1;
        break;
      case "Enter":
      case " ":
        choose(active);
        break;
      case "Escape":
        hide(true);
        break;
      case "Tab":
        hide(false);
        return;
      default:
        return;
    }
    event.preventDefault();
    reveal();
  }

  // A click anywhere else closes the list.
  $effect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      if (!root?.contains(event.target as Node)) hide(false);
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => document.removeEventListener("pointerdown", onPointerDown, true);
  });
</script>

<div class="select" bind:this={root}>
  <button
    type="button"
    class="trigger"
    bind:this={button}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-controls={open ? `${id}-list` : undefined}
    aria-labelledby="{labelledby} {id}-value"
    onclick={() => (open ? hide(true) : show())}
    onkeydown={onButtonKey}
  >
    <span id="{id}-value" class="value">{selected?.label ?? ""}</span>
    {#if selected?.hint}
      <span class="hint num">{selected.hint}</span>
    {/if}
    <Icon name="chevronDown" size={14} class="chev" />
  </button>

  {#if open}
    <ul
      id="{id}-list"
      class="list"
      role="listbox"
      tabindex="-1"
      aria-labelledby={labelledby}
      aria-activedescendant="{id}-opt-{active}"
      bind:this={list}
      onkeydown={onListKey}
    >
      {#each choices as choice, i (choice.value)}
        <li
          id="{id}-opt-{i}"
          role="option"
          tabindex="-1"
          aria-selected={i === selectedIndex}
          class={["option", { active: i === active, selected: i === selectedIndex }]}
          onpointerenter={() => (active = i)}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => choose(i)}
          onkeydown={onListKey}
        >
          <span class="label">{choice.label}</span>
          {#if choice.hint}
            <span class="hint num">{choice.hint}</span>
          {/if}
          <span class="mark">
            {#if i === selectedIndex}<Icon name="check" size={14} />{/if}
          </span>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .select {
    position: relative;
  }

  .trigger {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    height: 34px;
    padding: 0 10px 0 12px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--menu);
    font-size: 13px;
    cursor: pointer;
    white-space: nowrap;
    transition: border-color 0.12s;
  }

  .trigger:hover,
  .trigger[aria-expanded="true"] {
    border-color: var(--border-hover);
  }

  .value {
    font-weight: 600;
  }

  .hint {
    color: var(--muted);
  }

  .trigger :global(.chev) {
    color: var(--subtle);
    transition: transform 0.15s;
  }

  .trigger[aria-expanded="true"] :global(.chev) {
    transform: rotate(180deg);
  }

  .list {
    position: absolute;
    top: calc(100% + 4px);
    right: 0;
    z-index: 30;
    min-width: max(100%, 230px);
    max-height: 300px;
    overflow-y: auto;
    margin: 0;
    padding: 4px;
    list-style: none;
    border: 1px solid var(--border-strong);
    border-radius: 9px;
    background: var(--menu);
    outline: none;
  }

  .option {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 34px;
    padding: 0 8px 0 10px;
    border-radius: var(--radius-xs);
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
  }

  .option.active {
    background: var(--field-hover);
  }

  .option.selected .label {
    font-weight: 600;
  }

  .option .hint {
    margin-left: auto;
  }

  .mark {
    display: grid;
    place-items: center;
    width: 14px;
    color: var(--accent-text);
  }

  .label + .mark {
    margin-left: auto;
  }
</style>
