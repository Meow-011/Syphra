<script lang="ts">
  // A picture that a sharp band of light crosses once, left to right, when pointed
  // at, lighting its dots like LEDs: the same picture brightened, seen only through
  // the band. Give it a width with `class`; the height follows the picture.
  let {
    src,
    alt,
    width,
    height,
    class: className = "",
  }: { src: string; alt: string; width: number; height: number; class?: string } = $props();
</script>

<!-- Not draggable: dropped on the window, its address would be taken for a link. -->
<span class="lit-image {className}">
  <img {src} {alt} {width} {height} draggable="false" />
  <img class="lit" {src} alt="" {width} {height} draggable="false" aria-hidden="true" />
</span>

<style>
  .lit-image {
    position: relative;
    display: block;
  }

  img {
    display: block;
    width: 100%;
    height: auto;
  }

  /* The mask's hard stops make a band with clean edges, not a gradient: no blur,
     no glow. */
  .lit {
    position: absolute;
    inset: 0;
    height: 100%;
    filter: brightness(2.6);
    /* A fifth of the picture wide, parked just off its left end. */
    -webkit-mask-image: linear-gradient(90deg, transparent 46.67%, #000 46.67% 53.33%, transparent 53.33%);
    mask-image: linear-gradient(90deg, transparent 46.67%, #000 46.67% 53.33%, transparent 53.33%);
    -webkit-mask-size: 300% 100%;
    mask-size: 300% 100%;
    -webkit-mask-repeat: no-repeat;
    mask-repeat: no-repeat;
    -webkit-mask-position: 80% 0;
    mask-position: 80% 0;
    pointer-events: none;
  }

  .lit-image:hover .lit {
    animation: led-sweep 0.9s ease-in-out;
  }

  /* Ends just off the picture's right end. */
  @keyframes led-sweep {
    to {
      -webkit-mask-position: 20% 0;
      mask-position: 20% 0;
    }
  }

  /* Plays with system animations turned off too (app.css cuts them short),
     as the user asked: it is short and only follows the pointer. */
  @media (prefers-reduced-motion: reduce) {
    .lit-image:hover .lit {
      animation-duration: 0.9s !important;
    }
  }
</style>
