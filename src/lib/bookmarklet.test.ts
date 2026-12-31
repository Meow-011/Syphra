import { describe, expect, test } from "vitest";
import { BOOKMARKLET } from "./bookmarklet";

/** Where a page goes when the bookmarklet is clicked on it. */
function clickedOn(href: string): string {
  const page = { href };
  new Function("location", BOOKMARKLET.slice("javascript:".length))(page);
  return page.href;
}

describe("bookmarklet", () => {
  test("sends the page as a syphra:// link to add it", () => {
    expect(BOOKMARKLET.startsWith("javascript:")).toBe(true);
    // The same link the Firefox add-on sends (extension/test/firefox.test.js).
    expect(clickedOn("https://www.youtube.com/watch?v=jNQXAC9IVRw&t=42s")).toBe(
      "syphra://add?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DjNQXAC9IVRw%26t%3D42s",
    );
  });

  test("pastes as a bookmark's address unchanged", () => {
    // No spaces or line breaks, which some browsers rewrite in an address.
    expect(BOOKMARKLET).not.toMatch(/\s/);
  });
});
