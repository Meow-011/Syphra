// The Firefox add-on (extension/firefox), its background script run against a
// stand-in for Firefox's `browser` API. What Firefox itself does with the
// syphra:// link is checked by hand (extension/README.md).
import { readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";

/** A tab Firefox keeps add-ons off, such as addons.mozilla.org. */
const KEPT_OFF = 99;
const calls = [];
const listeners = {};
const on = (name) => ({ addListener: (listener) => (listeners[name] = listener) });
globalThis.browser = {
  runtime: { onInstalled: on("installed") },
  menus: {
    removeAll: async () => void calls.push(["removeAll"]),
    create: (item) => void calls.push(["create", item]),
    onClicked: on("menu"),
  },
  action: {
    onClicked: on("action"),
    setBadgeText: async (details) => void calls.push(["badge", details]),
    setTitle: async (details) => void calls.push(["title", details]),
  },
  scripting: {
    executeScript: async (injection) => {
      if (injection.target.tabId === KEPT_OFF) throw new Error("Missing host permission for the tab");
      calls.push(["script", injection]);
      return [{ result: undefined }];
    },
  },
};
const { syphraLink } = await import("../firefox/background.js");

const WEB = ["http://*/*", "https://*/*"];
const VIDEO = "https://www.youtube.com/watch?v=jNQXAC9IVRw&t=42s";
const SENT_VIDEO = "syphra://add?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DjNQXAC9IVRw%26t%3D42s";

/** Runs the listener, and returns what it did once its promises settle. */
async function after(run) {
  calls.length = 0;
  await run();
  await new Promise((resolve) => setTimeout(resolve, 0));
  return [...calls];
}

/** Where the page of a tab went: the script the add-on ran in it, run on a stand-in page. */
function pageWentTo(done) {
  const script = done.find(([kind]) => kind === "script")?.[1];
  if (!script) return null;
  const page = { href: "https://example.org/page" };
  new Function("location", "args", `(${script.func})(...args)`)(page, script.args);
  return { tab: script.target.tabId, to: page.href };
}

describe("Firefox add-on", () => {
  test("the toolbar button sends the page, which opens the syphra:// link and stays", async () => {
    const done = await after(() => listeners.action({ id: 7, url: VIDEO }));
    expect(pageWentTo(done)).toEqual({ tab: 7, to: SENT_VIDEO });
    expect(done.some(([kind]) => kind === "badge")).toBe(false);
  });

  test("a page that isn't on the web isn't sent, and the button says why", async () => {
    for (const tab of [{ id: 8, url: "about:robots" }, { id: 8 }, { id: 8, url: "file:///C:/clip.mp4" }]) {
      const done = await after(() => listeners.action(tab));
      expect(pageWentTo(done)).toBeNull();
      expect(done).toEqual([
        ["badge", { tabId: 8, text: "!" }],
        ["title", { tabId: 8, title: "Syphra takes web pages only" }],
      ]);
    }
  });

  test("on a page Firefox keeps add-ons off, the button says so", async () => {
    const done = await after(() => listeners.action({ id: KEPT_OFF, url: "https://addons.mozilla.org/en-US/firefox/" }));
    expect(done).toEqual([
      ["badge", { tabId: KEPT_OFF, text: "!" }],
      ["title", { tabId: KEPT_OFF, title: "Firefox doesn't let add-ons work on this page" }],
    ]);
  });

  test("the right-click items are made anew, for links to web pages and on web pages", async () => {
    const done = await after(() => listeners.installed({ reason: "update" }));
    expect(done).toEqual([
      ["removeAll"],
      ["create", { id: "send-link", title: "Send link to Syphra", contexts: ["link"], targetUrlPatterns: WEB }],
      [
        "create",
        {
          id: "send-page",
          title: "Send page to Syphra",
          contexts: ["page", "frame", "video", "audio"],
          documentUrlPatterns: WEB,
        },
      ],
    ]);
  });

  test("Send link to Syphra sends the link; Send page to Syphra the page, or the frame's", async () => {
    const tab = { id: 3, url: "https://example.org/blog" };
    let done = await after(() =>
      listeners.menu({ menuItemId: "send-link", linkUrl: VIDEO, pageUrl: "https://example.org/blog" }, tab),
    );
    expect(pageWentTo(done)).toEqual({ tab: 3, to: SENT_VIDEO });
    done = await after(() =>
      listeners.menu(
        { menuItemId: "send-page", pageUrl: "https://example.org/blog", frameUrl: "https://player.vimeo.com/video/76979871" },
        tab,
      ),
    );
    expect(pageWentTo(done)?.to).toBe("syphra://add?url=https%3A%2F%2Fplayer.vimeo.com%2Fvideo%2F76979871");
    done = await after(() => listeners.menu({ menuItemId: "send-page", pageUrl: "https://example.org/blog" }, tab));
    expect(pageWentTo(done)?.to).toBe("syphra://add?url=https%3A%2F%2Fexample.org%2Fblog");
  });

  test("only a web link, and one Syphra takes in length, makes a syphra:// link", () => {
    expect(syphraLink(VIDEO)).toBe(SENT_VIDEO);
    for (const link of [undefined, "", "not a link", "javascript:alert(1)", "data:text/html,hi", "moz-extension://x/y"]) {
      expect(syphraLink(link)).toBeNull();
    }
    // 8 KiB in all, as links.rs takes (MAX_LENGTH): "syphra://add?url=" is 17
    // characters and "https://example.org/" 28 once encoded.
    const page = (letters) => "https://example.org/" + "a".repeat(letters);
    expect(syphraLink(page(8192 - 17 - 28))).toHaveLength(8192);
    expect(syphraLink(page(8192 - 17 - 28 + 1))).toBeNull();
  });

  test("the manifest asks for no more than it needs", () => {
    const manifest = JSON.parse(readFileSync(new URL("../firefox/manifest.json", import.meta.url), "utf8"));
    expect(manifest.manifest_version).toBe(3);
    expect(manifest.permissions).toEqual(["activeTab", "menus", "scripting"]);
    expect(manifest.host_permissions).toBeUndefined();
    expect(manifest.content_scripts).toBeUndefined();
    expect(manifest.browser_specific_settings.gecko).toEqual({
      id: "send-to-syphra@meow-011.github.io",
      strict_min_version: "142.0",
      data_collection_permissions: { required: ["none"] },
    });
  });
});
