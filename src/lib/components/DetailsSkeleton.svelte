<!-- While details are fetched: the shape of the video card (picture, title, channel, numbers). -->
<div class="skeleton" role="status" aria-label="Fetching details">
  <div class="sk-thumb"></div>
  <div class="sk-line wide"></div>
  <div class="sk-channel">
    <div class="sk-avatar"></div>
    <div class="sk-lines">
      <div class="sk-line"></div>
      <div class="sk-line short"></div>
    </div>
  </div>
  <div class="sk-line stats"></div>
</div>

<style>
  .skeleton {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .sk-thumb,
  .sk-line,
  .sk-avatar {
    border-radius: var(--radius-sm);
    background: var(--field);
    animation: pulse 1.4s ease-in-out infinite;
  }

  .sk-thumb {
    width: min(100%, calc(60vh * 16 / 9));
    margin-inline: auto;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius);
  }

  .sk-channel {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .sk-avatar {
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: 50%;
  }

  .sk-lines {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .sk-line {
    width: 40%;
    height: 13px;
  }

  .sk-line.wide {
    width: 75%;
    height: 20px;
  }

  .sk-line.short {
    width: 24%;
  }

  .sk-line.stats {
    width: 55%;
  }

  @keyframes pulse {
    50% {
      opacity: 0.45;
    }
  }
</style>
