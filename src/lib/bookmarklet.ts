/**
 * A bookmark that sends the page it's clicked on to Syphra's link box, as a
 * syphra://add?url=<page> link (src-tauri/src/links.rs), the same link the
 * Firefox add-on sends. Browsers run a bookmarklet whatever the page's Content
 * Security Policy allows: it works on YouTube, which allows no such script.
 */
export const BOOKMARKLET = "javascript:void(location.href='syphra://add?url='+encodeURIComponent(location.href))";
