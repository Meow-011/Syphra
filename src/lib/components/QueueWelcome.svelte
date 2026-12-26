<script lang="ts">
  // The queue before anything was downloaded: the picture straight on the page,
  // no box, like the link column beside it.
  import noDownloadsArt from "../../assets/brand/Syphra-No-downloads.svg";
  import Icon from "./Icon.svelte";
  import LitImage from "./LitImage.svelte";
</script>

<div class="welcome">
  <!-- Pointed at, a band of light crosses it, as over the logo in the top bar. -->
  <LitImage class="welcome-art" src={noDownloadsArt} alt="" width={1500} height={1500} />
  <p class="welcome-title">No downloads yet</p>
  <p class="welcome-text">Downloads you start show up here, with their progress.</p>
  <!-- Wide windows have the how-to beside the list instead. -->
  <p class="welcome-text narrow-only">Paste a link above, or drag one in from your browser.</p>
  <!-- Only while the status bar has no room for its own. -->
  <p class="welcome-rights"><Icon name="shield" size={13} /> Download only what you have the rights to</p>
</div>

<style>
  .welcome {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    /* More room below than above: the middle of the column reads a little low. */
    padding: 24px 24px 56px;
    text-align: center;
  }

  .welcome :global(.welcome-art) {
    width: min(260px, 70%);
    margin-bottom: 12px;
  }

  .welcome-title {
    font-size: 16px;
    font-weight: 600;
  }

  .welcome-text {
    max-width: 360px;
    color: var(--muted);
    font-size: 13.5px;
    line-height: 1.5;
  }

  .welcome-rights {
    display: none;
    align-items: center;
    gap: 6px;
    margin-top: 10px;
    color: var(--subtle);
    font-size: 12.5px;
  }

  .welcome-rights :global(svg) {
    flex: none;
  }

  /* The page's wide layout (the same width as in App.svelte). */
  @media (min-width: 1200px) {
    .narrow-only {
      display: none;
    }
  }

  /* The status bar drops its rights reminder at this width (StatusBar.svelte). */
  @media (max-width: 1100px) {
    .welcome-rights {
      display: flex;
    }
  }
</style>
