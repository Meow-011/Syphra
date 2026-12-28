<script lang="ts">
  // For clock.browser.test.ts: a relative time, the way the queue shows one.
  import { clock } from "../clock.svelte";
  import { formatWhen } from "../format";

  let { at }: { at: number } = $props();
</script>

<span data-testid="when">{formatWhen(at, clock.now)}</span>
