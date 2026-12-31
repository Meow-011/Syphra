// Send to Syphra. The toolbar button sends the page you're on to Syphra, and
// the right-click items send the page or a link on it. Each goes as a
// syphra://add?url=<link> link, which Syphra only puts in its link box
// (src-tauri/src/links.rs), so nothing is downloaded until you start it there.
// The add-on keeps nothing, and sends nothing anywhere but to Syphra.

const ADD = "syphra://add?url=";
/** The longest syphra:// link Syphra takes (MAX_LENGTH in links.rs). */
const MAX_LENGTH = 8 * 1024;
/** Only web pages, and links to them, can be sent. */
const WEB = ["http://*/*", "https://*/*"];

/**
 * The syphra:// link that sends `link` to Syphra, or null for one Syphra
 * wouldn't take: not a web page's address, or too long.
 * @param {string | undefined} link
 * @returns {string | null}
 */
export function syphraLink(link) {
  if (!link || !URL.canParse(link)) return null;
  const { protocol } = new URL(link);
  if (protocol !== "http:" && protocol !== "https:") return null;
  const sent = ADD + encodeURIComponent(link);
  return sent.length <= MAX_LENGTH ? sent : null;
}

/**
 * Hands `link` to Syphra through the page of `tab`. The page opens the
 * syphra:// link on the add-on's behalf: Firefox then asks, on that tab,
 * whether the add-on may open it with Syphra (or doesn't, once always
 * allowed), and the page stays where it is. Firefox ignores a syphra:// link
 * that the add-on opens itself, with tabs.update or from its own page, and
 * asks about one from tabs.create on that new tab.
 * @param {{ id?: number }} tab
 * @param {string | undefined} link
 */
async function send(tab, link) {
  const sent = syphraLink(link);
  if (!sent) return refuse(tab, "Syphra takes web pages only");
  try {
    await browser.scripting.executeScript({
      target: { tabId: tab.id },
      func: (url) => {
        location.href = url;
      },
      args: [sent],
    });
  } catch {
    // Firefox keeps add-ons off some pages: its own, and addons.mozilla.org.
    await refuse(tab, "Firefox doesn't let add-ons work on this page");
  }
}

/**
 * Shows on the button why nothing was sent. Firefox clears it when the tab
 * goes to another page.
 * @param {{ id?: number }} tab
 * @param {string} why
 */
async function refuse(tab, why) {
  await browser.action.setBadgeText({ tabId: tab.id, text: "!" });
  await browser.action.setTitle({ tabId: tab.id, title: why });
}

// Firefox can keep the items made before (it does across a reinstall), so
// they're made anew each time.
browser.runtime.onInstalled.addListener(async () => {
  await browser.menus.removeAll();
  browser.menus.create({
    id: "send-link",
    title: "Send link to Syphra",
    contexts: ["link"],
    targetUrlPatterns: WEB,
  });
  browser.menus.create({
    id: "send-page",
    title: "Send page to Syphra",
    contexts: ["page", "frame", "video", "audio"],
    documentUrlPatterns: WEB,
  });
});

browser.menus.onClicked.addListener((info, tab) => {
  if (!tab) return;
  if (info.menuItemId === "send-link") void send(tab, info.linkUrl);
  // Inside a frame, such as a video player on another site's page, the
  // frame's page is the one meant.
  else if (info.menuItemId === "send-page") void send(tab, info.frameUrl ?? info.pageUrl);
});

browser.action.onClicked.addListener((tab) => void send(tab, tab.url));
