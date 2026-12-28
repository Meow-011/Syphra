import { expect, test } from "vitest";
import { imageSrc } from "./images";

test("only https pictures are asked of Syphra, with their address encoded", () => {
  const src = imageSrc("https://i.ytimg.com/vi/x/hqdefault.jpg?sqp=a&rs=b");
  expect(src).toMatch(/^(img:\/\/localhost|http:\/\/img\.localhost)\//);
  expect(decodeURIComponent(src!.slice(src!.lastIndexOf("/") + 1))).toBe(
    "https://i.ytimg.com/vi/x/hqdefault.jpg?sqp=a&rs=b",
  );
  // The address stays one path segment, whatever it holds.
  expect(src!.split("/")).toHaveLength(4);
});

test("anything else shows no picture", () => {
  for (const url of [null, undefined, "", "http://i.ytimg.com/a.jpg", "data:image/png;base64,AAAA", "file:///C:/a.jpg"]) {
    expect(imageSrc(url)).toBeNull();
  }
});
