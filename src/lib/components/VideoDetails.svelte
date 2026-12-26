<script lang="ts" module>
  /** Open or closed as the user last left it, while the app runs; null until then. */
  let remembered: boolean | null = null;
</script>

<script lang="ts">
  import type { VideoInfo } from "../bindings/VideoInfo";
  import { formatAge, formatBitrate, formatClock, formatCount, formatDay, formatFps } from "../format";
  import { availabilityText, channelsText, codecName, heightText, languageName, plural } from "../messages";
  import Icon from "./Icon.svelte";
  import ReplayChart from "./ReplayChart.svelte";

  let {
    video,
    onClip,
  }: {
    video: VideoInfo;
    /** Sets the download to one part of the video (a chapter). */
    onClip?: (start: number, end: number) => void;
  } = $props();

  const id = $props.id();
  const CHAPTERS_SHOWN = 8;
  const LANGS_SHOWN = 12;

  // Open beside the queue on wide windows; closed above it on narrow ones.
  let open = $state(remembered ?? window.matchMedia("(min-width: 1200px)").matches);

  function toggle() {
    open = !open;
    remembered = open;
  }

  // ---- facts ----
  interface Fact {
    label: string;
    value: string;
    sub?: string;
    title?: string;
  }

  // The channel, and the rounded counts, are on the video card above.
  const facts = $derived.by((): Fact[] => {
    const out: Fact[] = [];
    if (video.published) {
      out.push({ label: "Published", value: formatDay(video.published), sub: formatAge(video.published) ?? undefined });
    }
    if (video.viewCount != null) out.push({ label: "Views", value: formatCount(video.viewCount) });
    if (video.likeCount != null) out.push({ label: "Likes", value: formatCount(video.likeCount) });
    if (video.dislikeCount != null) out.push({ label: "Dislikes", value: formatCount(video.dislikeCount) });
    if (video.commentCount != null) out.push({ label: "Comments", value: formatCount(video.commentCount) });
    if (video.liveStatus === "was_live") out.push({ label: "Type", value: "Live stream recording" });
    if (video.categories.length) {
      out.push({ label: plural(video.categories.length, "Category", "Categories"), value: video.categories.join(", ") });
    }
    if (video.language) out.push({ label: "Language", value: languageName(video.language) });
    if (video.ageLimit) out.push({ label: "Age limit", value: `${video.ageLimit}+` });
    const availability = availabilityText(video.availability);
    if (availability) out.push({ label: "Availability", value: availability });
    if (video.license) {
      out.push({
        label: "License",
        value: video.license.label,
        sub: video.license.reusable ? "Reuse allowed" : undefined,
        title: video.license.raw,
      });
    }
    return out;
  });

  // ---- music ----
  const music = $derived.by((): Fact[] => {
    const m = video.music;
    if (!m) return [];
    const out: Fact[] = [];
    if (m.track) out.push({ label: "Song", value: m.track });
    if (m.artists.length) out.push({ label: plural(m.artists.length, "Artist"), value: m.artists.join(", ") });
    if (m.album) out.push({ label: "Album", value: m.album });
    if (m.releaseYear) out.push({ label: "Released", value: String(m.releaseYear) });
    if (m.genres.length) out.push({ label: plural(m.genres.length, "Genre"), value: m.genres.join(", ") });
    return out;
  });

  const replays = $derived(video.heatmap.length > 1);

  // ---- description ----
  let descOpen = $state(false);
  let descLong = $state(false);
  let descEl = $state<HTMLElement>();

  // "Show more" only when the text is cut; measured again when the width changes.
  $effect(() => {
    const el = descEl;
    if (!el) return;
    const measure = () => {
      if (!descOpen) descLong = el.scrollHeight > el.clientHeight + 1;
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  });

  // ---- chapters ----
  let allChapters = $state(false);
  const chapters = $derived(allChapters ? video.chapters : video.chapters.slice(0, CHAPTERS_SHOWN));

  // ---- formats, subtitles ----
  const anyAudioLanguage = $derived(video.audioOffers.some((a) => a.language));

  function languages(codes: string[]): { text: string; title?: string } {
    const names = codes.map(languageName);
    if (names.length <= LANGS_SHOWN) return { text: names.join(", ") };
    const rest = names.length - LANGS_SHOWN;
    return { text: `${names.slice(0, LANGS_SHOWN).join(", ")} and ${rest} more`, title: names.join(", ") };
  }

  const subtitles = $derived(video.subtitleLangs.length ? languages(video.subtitleLangs) : null);
  const captions = $derived(video.autoCaptionLangs.length ? languages(video.autoCaptionLangs) : null);

  /** What the closed card holds, so it's worth opening. */
  const summary = $derived(
    [
      music.length ? "Music" : null,
      video.description ? "Description" : null,
      replays ? "Most replayed" : null,
      video.chapters.length ? `${video.chapters.length} ${plural(video.chapters.length, "chapter")}` : null,
      video.videoOffers.length || video.audioOffers.length ? "Formats" : null,
      subtitles || captions ? "Subtitles" : null,
      video.tags.length ? `${video.tags.length} ${plural(video.tags.length, "tag")}` : null,
    ]
      .filter(Boolean)
      .join(" · "),
  );

  const empty = $derived(!facts.length && !summary);
</script>

{#if !empty}
  <section class="details" aria-labelledby="{id}-title">
    <h2 class="head">
      <button type="button" class="head-button" aria-expanded={open} aria-controls="{id}-body" onclick={toggle}>
        <Icon name="info" size={16} class="head-icon" />
        <span id="{id}-title" class="head-title">About this video</span>
        {#if !open && summary}
          <span class="head-summary">{summary}</span>
        {/if}
        <Icon name="chevronDown" size={14} class={open ? "chev open" : "chev"} />
      </button>
    </h2>

    {#if open}
      <div id="{id}-body" class="body">
        {#if facts.length}
          <dl class="facts">
            {#each facts as fact (fact.label)}
              <div class="fact">
                <dt>{fact.label}</dt>
                <dd title={fact.title}>
                  <span class="value num">{fact.value}</span>
                  {#if fact.sub}<span class="sub num">{fact.sub}</span>{/if}
                </dd>
              </div>
            {/each}
          </dl>
        {/if}

        {#if music.length}
          <section class="block" aria-labelledby="{id}-music">
            <h3 id="{id}-music"><Icon name="disc" size={14} class="h3-icon" /> Music</h3>
            <dl class="facts">
              {#each music as fact (fact.label)}
                <div class="fact">
                  <dt>{fact.label}</dt>
                  <dd title={fact.value}><span class="value">{fact.value}</span></dd>
                </div>
              {/each}
            </dl>
          </section>
        {/if}

        {#if video.description}
          <section class="block" aria-labelledby="{id}-desc">
            <h3 id="{id}-desc">Description</h3>
            <p class={["description", { clamped: !descOpen }]} bind:this={descEl}>{video.description}</p>
            {#if descLong}
              <button
                type="button"
                class="text-link more"
                aria-expanded={descOpen}
                onclick={() => (descOpen = !descOpen)}
              >
                {descOpen ? "Show less" : "Show more"}
              </button>
            {/if}
          </section>
        {/if}

        {#if replays}
          <section class="block" aria-labelledby="{id}-replays">
            <h3 id="{id}-replays"><Icon name="activity" size={14} class="h3-icon" /> Most replayed</h3>
            <ReplayChart points={video.heatmap} duration={video.duration} chapters={video.chapters} />
          </section>
        {/if}

        {#if video.chapters.length}
          <section class="block" aria-labelledby="{id}-chapters">
            <h3 id="{id}-chapters">
              Chapters <span class="count num">{video.chapters.length}</span>
            </h3>
            <ol class="chapters">
              {#each chapters as chapter, i (i)}
                <li>
                  <span class="at num">{formatClock(chapter.start)}</span>
                  <span class="chapter-title" title={chapter.title}>{chapter.title}</span>
                  <span class="length num">{formatClock(chapter.end - chapter.start)}</span>
                  {#if onClip}
                    <button
                      type="button"
                      class="btn btn-ghost btn-icon clip"
                      title="Download only this chapter"
                      aria-label="Download only the chapter “{chapter.title}”"
                      onclick={() => onClip(chapter.start, chapter.end)}
                    >
                      <Icon name="scissors" size={14} />
                    </button>
                  {/if}
                </li>
              {/each}
            </ol>
            {#if video.chapters.length > CHAPTERS_SHOWN}
              <button
                type="button"
                class="text-link more"
                aria-expanded={allChapters}
                onclick={() => (allChapters = !allChapters)}
              >
                {allChapters ? "Show fewer chapters" : `Show all ${video.chapters.length} chapters`}
              </button>
            {/if}
          </section>
        {/if}

        {#if video.videoOffers.length || video.audioOffers.length}
          <section class="block" aria-labelledby="{id}-formats">
            <h3 id="{id}-formats">Formats on offer</h3>
            <div class="offers">
              {#if video.videoOffers.length}
                <table class="offer">
                  <caption>Video</caption>
                  <thead>
                    <tr>
                      <th scope="col">Resolution</th>
                      <th scope="col">Frame rate</th>
                      <th scope="col">Codecs</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each video.videoOffers as offer (offer.height)}
                      <tr>
                        <td class="num">
                          {heightText(offer.height)}
                          {#if offer.hdr}<span class="hdr">HDR</span>{/if}
                        </td>
                        <td class="num">{offer.fps ? formatFps(offer.fps) : "–"}</td>
                        <td>{offer.codecs.map(codecName).join(", ") || "–"}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              {/if}
              {#if video.audioOffers.length}
                <table class="offer">
                  <caption>Audio</caption>
                  <thead>
                    <tr>
                      <th scope="col">Codec</th>
                      <th scope="col">Bitrate</th>
                      <th scope="col">Channels</th>
                      {#if anyAudioLanguage}<th scope="col">Language</th>{/if}
                    </tr>
                  </thead>
                  <tbody>
                    {#each video.audioOffers as offer (`${offer.codec}/${offer.language}`)}
                      <tr>
                        <td>{codecName(offer.codec)}</td>
                        <td class="num">{offer.bitrate ? formatBitrate(offer.bitrate) : "–"}</td>
                        <td>{offer.channels ? channelsText(offer.channels) : "–"}</td>
                        {#if anyAudioLanguage}
                          <td>{offer.language ? languageName(offer.language) : "–"}</td>
                        {/if}
                      </tr>
                    {/each}
                  </tbody>
                </table>
              {/if}
            </div>
            <p class="note">What the site offers. Syphra picks the best match for the format and resolution chosen above.</p>
          </section>
        {/if}

        {#if subtitles || captions}
          <section class="block" aria-labelledby="{id}-subs">
            <h3 id="{id}-subs">Subtitles</h3>
            <dl class="pairs">
              {#if subtitles}
                <div>
                  <dt>Regular</dt>
                  <dd title={subtitles.title}>{subtitles.text}</dd>
                </div>
              {/if}
              {#if captions}
                <div>
                  <dt>Automatic</dt>
                  <dd title={captions.title}>{captions.text}</dd>
                </div>
              {/if}
            </dl>
          </section>
        {/if}

        {#if video.tags.length}
          <section class="block" aria-labelledby="{id}-tags">
            <h3 id="{id}-tags">Tags</h3>
            <ul class="tags">
              {#each video.tags as tag (tag)}
                <li class="chip">{tag}</li>
              {/each}
            </ul>
          </section>
        {/if}
      </div>
    {/if}
  </section>
{/if}

<style>
  /* On the page under the download row: a rule above it, no box. */
  .details {
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--hairline);
  }

  .head {
    font-size: inherit;
    font-weight: inherit;
  }

  .head-button {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 0;
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
  }

  /* No box to light up: the summary and the arrow brighten instead. */
  .head-button:hover .head-summary {
    color: var(--text-2);
  }

  .head-button:hover :global(.chev) {
    color: var(--text);
  }

  .head-button :global(.head-icon) {
    flex: none;
    color: var(--accent-text);
  }

  .head-title {
    flex: none;
    font-size: 15px;
    font-weight: 600;
  }

  .head-summary {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
    font-size: 13px;
  }

  .head-button :global(.chev) {
    flex: none;
    margin-left: auto;
    color: var(--subtle);
    transition: transform 0.15s;
  }

  .head-button :global(.chev.open) {
    transform: rotate(180deg);
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding: 4px 0 8px;
  }

  /* ---- facts: label over value, as many columns as fit ---- */

  .facts {
    margin: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 14px 18px;
  }

  .fact {
    min-width: 0;
  }

  dt {
    color: var(--muted);
    font-size: 12px;
  }

  .fact dd {
    margin: 2px 0 0;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .value {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }

  .sub {
    color: var(--muted);
    font-size: 12.5px;
  }

  /* ---- sections ---- */

  .block {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 16px;
    border-top: 1px solid var(--hairline);
  }

  /* A section at the very top needs no rule above it. */
  .block:first-child {
    padding-top: 0;
    border-top: 0;
  }

  h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    font-weight: 600;
  }

  h3 :global(.h3-icon) {
    flex: none;
    margin-right: -2px;
    color: var(--muted);
  }

  .count {
    padding: 0 6px;
    border-radius: 5px;
    background: var(--field);
    color: var(--muted);
    font-size: 12px;
    font-weight: 500;
    line-height: 18px;
  }

  .description {
    color: var(--text-2);
    font-size: 13px;
    white-space: pre-line;
    overflow-wrap: anywhere;
    /* Links and text in it can be copied. */
    user-select: text;
  }

  .description.clamped {
    display: -webkit-box;
    -webkit-line-clamp: 6;
    line-clamp: 6;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .more {
    align-self: flex-start;
    font-size: 13px;
  }

  /* ---- chapters ---- */

  .chapters {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }

  .chapters li {
    display: grid;
    grid-template-columns: 64px minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 12px;
    min-height: 34px;
    padding: 0 2px 0 8px;
    border-radius: var(--radius-xs);
    font-size: 13px;
  }

  .chapters li:hover {
    background: var(--row-on);
  }

  .at {
    color: var(--accent-text);
  }

  .chapter-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .length {
    color: var(--muted);
  }

  .clip {
    width: 30px;
    height: 30px;
    color: var(--muted);
  }

  /* ---- formats ---- */

  .offers {
    display: flex;
    flex-wrap: wrap;
    gap: 12px 28px;
  }

  .offer {
    flex: 1 1 260px;
    border-collapse: collapse;
    font-size: 13px;
  }

  caption {
    padding-bottom: 4px;
    color: var(--text);
    font-weight: 500;
    text-align: left;
  }

  th {
    padding: 4px 12px 4px 0;
    border-bottom: 1px solid var(--hairline);
    color: var(--muted);
    font-size: 12px;
    font-weight: 400;
    text-align: left;
  }

  td {
    padding: 4px 12px 4px 0;
    border-bottom: 1px solid var(--divider);
    color: var(--text-2);
    white-space: nowrap;
  }

  tr:last-child td {
    border-bottom: 0;
  }

  .hdr {
    margin-left: 4px;
    padding: 0 5px;
    border-radius: 4px;
    background: var(--accent-soft);
    color: var(--accent-text);
    font-size: 11px;
    font-weight: 600;
  }

  .note {
    color: var(--muted);
    font-size: 12.5px;
  }

  /* ---- subtitles ---- */

  .pairs {
    margin: 0;
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 6px 18px;
    font-size: 13px;
  }

  .pairs > div {
    display: contents;
  }

  .pairs dt {
    font-size: 13px;
  }

  .pairs dd {
    margin: 0;
    color: var(--text-2);
  }

  /* ---- tags ---- */

  .tags {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .tags .chip {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
