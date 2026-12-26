<script lang="ts">
  import navbarLogo from "../../assets/brand/Syphra-logo-navbar.svg";
  import { ui } from "../ui.svelte";
  import Icon from "./Icon.svelte";
  import LitImage from "./LitImage.svelte";
  import StatusButton from "./StatusButton.svelte";
</script>

<header class="topbar">
  <div class="bar">
    <h1 class="brand">
      <LitImage class="brand-logo" src={navbarLogo} alt="Syphra" width={176} height={44} />
    </h1>
    <div class="top-actions">
      <StatusButton />
      <button
        type="button"
        class="btn btn-ghost btn-icon settings-button"
        onclick={() => ui.openSettings("general")}
        title="Settings"
        aria-label="Settings"
      >
        <Icon name="sliders" size={18} />
      </button>
    </div>
  </div>
</header>

<style>
  .topbar {
    flex: none;
    height: 52px;
    border-bottom: 1px solid var(--hairline);
  }

  /* Lines the logo and buttons up with the page below (--page: App.svelte). */
  .bar {
    height: 100%;
    max-width: var(--page);
    margin: 0 auto;
    padding: 0 20px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  /* The logo's artwork has a little room on its left; the margin lines the
     artwork itself up with the page below. */
  .brand {
    flex: none;
    display: flex;
    margin-left: -5px;
  }

  .brand :global(.brand-logo) {
    width: 176px;
  }

  .top-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  /* Blood red like the scrollbars, brighter when touched. */
  .settings-button {
    color: var(--blood);
  }

  .settings-button:hover:not(:disabled) {
    color: var(--blood-hover);
  }

  .settings-button:active:not(:disabled) {
    color: var(--blood-active);
  }

  @media (max-width: 820px) {
    .bar {
      padding-left: 16px;
      padding-right: 16px;
    }
  }
</style>
