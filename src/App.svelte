<script lang="ts">
  // The window: the top bar, the link column and the queue, the status bar, and
  // the dialogs. What the link column does lives in lib/compose.svelte.ts; the
  // window's keys, wheel, right-click and paste in lib/window-input.ts.
  import { onMount, tick } from "svelte";
  import { api, toSyphraError } from "./lib/api";
  import { app } from "./lib/app.svelte";
  import ConsentDialog from "./lib/components/ConsentDialog.svelte";
  import ContextMenu from "./lib/components/ContextMenu.svelte";
  import DependencyNotice from "./lib/components/DependencyNotice.svelte";
  import DropZone from "./lib/components/DropZone.svelte";
  import ErrorBox from "./lib/components/ErrorBox.svelte";
  import IntroPanel from "./lib/components/IntroPanel.svelte";
  import JobList from "./lib/components/JobList.svelte";
  import LinkBar from "./lib/components/LinkBar.svelte";
  import Preview from "./lib/components/Preview.svelte";
  import SettingsDialog from "./lib/components/SettingsDialog.svelte";
  import StatusBar from "./lib/components/StatusBar.svelte";
  import TopBar from "./lib/components/TopBar.svelte";
  import { compose } from "./lib/compose.svelte";
  import { disk } from "./lib/disk.svelte";
  import { jobs } from "./lib/jobs.svelte";
  import { settings } from "./lib/settings.svelte";
  import { tools } from "./lib/tools.svelte";
  import { onShortcut, onWindowContextMenu, onWindowPaste, onZoomWheel } from "./lib/window-input";

  function onWindowFocus() {
    void compose.suggestFromClipboard();
    // A drive may have been plugged in or filled up meanwhile.
    void disk.refresh();
    compose.recheckRecordingPlace();
  }

  onMount(() => {
    void (async () => {
      await settings.load();
      if (settings.value) {
        compose.init();
        disk.start();
        await tick();
        compose.input?.focus();
        void compose.suggestFromClipboard();
        // From the browser: one that started Syphra comes at once.
        void api.subscribeLinks((link) => compose.receiveLink(link)).catch(() => {});
      }
      await tools.refresh();
      if (settings.value?.checkUpdatesOnStart) {
        void tools.checkUpdates(false);
        void app.checkForUpdate(false);
      }
    })();
    void jobs.init().catch((error) => (jobs.error = toSyphraError(error)));
    void app.load();
    // Not passive: it has to stop the page from scrolling while zooming.
    window.addEventListener("wheel", onZoomWheel, { passive: false });
    return () => window.removeEventListener("wheel", onZoomWheel);
  });
</script>

<svelte:window
  onfocus={onWindowFocus}
  onkeydown={onShortcut}
  oncontextmenu={onWindowContextMenu}
  onpaste={onWindowPaste}
/>

<div class="app">
  <TopBar />

  <main>
    <!-- Wide windows: this column and the queue sit side by side and scroll separately. -->
    <div class="compose">
      {#if tools.error}
        <ErrorBox error={tools.error} label="Couldn't check tools" />
      {:else if tools.report}
        <DependencyNotice />
      {/if}

      {#if !settings.value}
        {#if settings.error}
          <ErrorBox error={settings.error} label="Couldn't open settings" />
        {/if}
      {:else if compose.options}
        <LinkBar />
        {#if compose.showCard}
          <Preview />
        {:else}
          <div class="intro-slot">
            <IntroPanel
              options={compose.options}
              folderError={compose.folderError}
              onChooseFolder={() => compose.chooseFolder()}
            />
          </div>
        {/if}
      {/if}
    </div>

    <div class="queue">
      <JobList />
    </div>
  </main>

  <StatusBar />
  <!-- Read out by screen readers: a download finished or failed. In here, not after
       the app, where its 1px box would make the page scroll. -->
  <p class="sr-only" aria-live="polite">{jobs.announcement}</p>
</div>

<DropZone />
<SettingsDialog />
<ContextMenu />
<ConsentDialog bind:open={compose.consentOpen} onAccept={() => compose.acceptConsent()} />

<style>
  .app {
    /* Width of the page: one centered column, or two columns on wide windows. */
    --page: 920px;
    /* The window itself never scrolls. What is between the top bar and the
       status bar does, so no scrollbar runs past the two bars. */
    height: 100vh;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  main {
    flex: 1;
    min-height: 0;
    width: 100%;
    max-width: var(--page);
    margin: 0 auto;
    padding: 18px 20px 24px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  /* Positioned, so the visually hidden labels and inputs in here (.sr-only, placed
     absolutely) are laid out inside the scroll box. Otherwise they belong to the
     window, and one below the fold makes the whole window scroll. */
  .compose,
  .queue {
    position: relative;
  }

  .compose {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  /* The getting-started panel only fills the link column of the wide layout. */
  .intro-slot {
    display: none;
  }

  /* Narrow windows: a rule between the link column and the queue under it. */
  .queue {
    padding-top: 14px;
    border-top: 1px solid var(--hairline);
  }

  /* ---- narrow windows: one column, scrolling between the two bars ---- */

  @media (width < 1200px) {
    /* The scroll box spans the window, so its scrollbar runs down the window's
       edge. The side padding centres the page in it, the scrollbar's 12px coming
       out of the right side, so the cards still line up with the top bar. That
       leaves at least 8px on the right: room for a focus ring, and for the close
       buttons that reach 4px past the edge. No padding at the top: the queue's
       tab bar sticks there, and padding would leave a gap above it. */
    main {
      --side: max(20px, calc((100% - var(--page)) / 2 + 20px));
      max-width: none;
      padding: 0 calc(var(--side) - 12px) 24px var(--side);
      overflow-y: auto;
      scrollbar-gutter: stable;
      /* A row scrolled into view stops below the tab bar, not under it. */
      scroll-padding-top: 48px;
    }

    .compose {
      padding-top: 18px;
    }
  }

  /* ---- wide windows: link column on the left, queue on the right ---- */

  @media (min-width: 1200px) {
    .app {
      --page: 1920px;
    }

    /* The queue's scrollbar sits at the window's edge, so no padding on the right. */
    main {
      display: grid;
      /* +20px: the column also holds the room before its scrollbar. */
      grid-template-columns: clamp(540px, calc(46vw + 20px), 960px) minmax(0, 1fr);
      grid-template-rows: minmax(0, 1fr);
      /* None: the middle scrollbar sits right against the rule. */
      column-gap: 0;
      padding-top: 0;
      padding-right: 0;
      padding-bottom: 0;
    }

    .compose,
    .queue {
      min-height: 0;
      overflow-y: auto;
      scrollbar-gutter: stable;
    }

    /* Room between the link column and its scrollbar, the one in the middle.
       The 6px on the left, taken back by the margin, keeps the focus ring of
       a control at the column's edge from being cut off by the scroll box.
       The 24px at the bottom is where the download bar sticks (DownloadDock). */
    .compose {
      margin-left: -6px;
      padding: 18px 20px 24px 6px;
    }

    /* A rule between the columns. On the right, 8px plus the 12px scrollbar
       makes the page's usual 20px, so the cards line up with the top bar. */
    .queue {
      /* Room above the list; its sticky tab bar covers rows scrolled under it. */
      --queue-top: 18px;
      padding: 0 8px 24px 24px;
      border-top: 0;
      border-left: 1px solid var(--hairline);
      /* A new row scrolled into view stops below the tab bar, not under it. */
      scroll-padding-top: 48px;
    }

    .intro-slot {
      display: block;
    }
  }
</style>
