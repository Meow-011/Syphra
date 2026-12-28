// The pictures from sites the window shows (thumbnails, channel pictures) come
// through Syphra, which fetches them through the proxy set in Syphra
// (src-tauri/src/images.rs), never straight from the sites: the CSP allows no
// other remote pictures.

/** Windows' webview reaches an app's own schemes as http://<scheme>.localhost. */
const HTTP_STYLE = typeof navigator !== "undefined" && /Windows|Android/.test(navigator.userAgent);

/** Where the window gets the picture at `url` from, or null when it can't be
 *  shown: only https pictures are. */
export function imageSrc(url: string | null | undefined): string | null {
  if (!url?.startsWith("https://")) return null;
  const path = encodeURIComponent(url);
  return HTTP_STYLE ? `http://img.localhost/${path}` : `img://localhost/${path}`;
}
