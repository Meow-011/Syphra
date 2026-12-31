# Send to Syphra, the Firefox add-on

Sends the page you're on, or a link on it, to the link box of
[Syphra](https://github.com/Meow-011/Syphra). Syphra only puts the link in its
link box: nothing is fetched or downloaded until you choose to.

- **The toolbar button** sends the page you're on.
- **Right-click a link**, then **Send link to Syphra**.
- **Right-click a page**, or inside a video player from another site, then
  **Send page to Syphra**.

It needs Syphra 1.4.0 or later, which registers itself for `syphra://` links
when it's installed. The first time, Firefox asks whether the add-on may open
the link with Syphra, and you can always allow it.

The Chrome Web Store doesn't take add-ons for downloading from YouTube, so in
Chrome, Edge and other browsers there's a bookmarklet instead, in Syphra's
Settings › General (`src/lib/bookmarklet.ts`).

## How it works

Each link goes to Syphra as `syphra://add?url=<the link, encoded>`, which
`src-tauri/src/links.rs` takes. The add-on asks Firefox for only:

| Permission | What for |
|---|---|
| `activeTab` | The address of the tab you send from, and only when you click the button or one of its menu items |
| `menus` | The two right-click items |
| `scripting` | Opening the `syphra://` link from that page (below) |

It can't see a page until you use it there, keeps nothing, and sends nothing
anywhere but to Syphra (`data_collection_permissions`: none).

The page opens the link on the add-on's behalf. Firefox ignores a `syphra://`
link that an add-on opens itself, with `tabs.update` or from its own pages, and
asks about one opened with `tabs.create` on that new tab, out of sight. Opened
from the page, the question comes up on that tab, the page stays where it is,
and once the add-on is always allowed, there's no question at all. This was
checked in Firefox 162.

On a page that isn't on the web (its address doesn't start with http or
https), and on pages Firefox keeps add-ons off, such as its own and
addons.mozilla.org, the button shows **!** instead, with the reason in its
tooltip. Firefox takes it away when the tab goes to another page.

`icons/` holds Syphra's app icon (`src-tauri/icons`) at the sizes Firefox
uses.

## Working on it

- **Tests:** `npm test` runs `extension/test` with the window's unit tests,
  against a stand-in for Firefox's `browser` API.
- **Trying it:** in Firefox, open `about:debugging`, choose **This Firefox ›
  Load Temporary Add-on…**, and pick `extension/firefox/manifest.json`. It
  stays until Firefox closes. For a build of Syphra to get the links, see
  [Trying syphra:// links](../docs/DEVELOPMENT.md#trying-syphra-links).
- **Linting and packing:** check it the way addons.mozilla.org does, and make
  the file to upload there, with Mozilla's web-ext:

  ```sh
  npx web-ext lint --source-dir extension/firefox
  npx web-ext build --source-dir extension/firefox --artifacts-dir target/extension
  ```

The version in `manifest.json` is the add-on's own, apart from Syphra's: raise
it for each upload. Its ID (`browser_specific_settings.gecko.id`) can't change
once it's on addons.mozilla.org.
