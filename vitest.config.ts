import { playwright } from "@vitest/browser-playwright";
import { defineConfig, mergeConfig } from "vitest/config";
import viteConfig from "./vite.config";

// Two kinds of tests, both run by `npm test`:
// - unit: `*.test.ts`, plain TypeScript in Node, and the Firefox add-on's
//   `extension/**/*.test.js`.
// - browser: `*.browser.test.ts`, components rendered in headless Chromium and
//   driven through Playwright. Its clicks and keys are real input events, the
//   kind a person makes, so they catch what scripted `el.click()` calls miss
//   (a handler's preventDefault() undoing a checkbox, for one). First run
//   `npx playwright install --only-shell chromium`.
// CI runs the browser tests in WebKit too: Syphra's window is WebKit on macOS
// and Linux (Chromium, as WebView2, only on Windows). Locally, set
// SYPHRA_TEST_WEBKIT=1 after `npx playwright install webkit` to do the same.
const webkit = !!process.env.CI || !!process.env.SYPHRA_TEST_WEBKIT;

export default mergeConfig(
  viteConfig,
  defineConfig({
    test: {
      projects: [
        {
          extends: true,
          test: {
            name: "unit",
            include: ["src/**/*.test.ts", "extension/**/*.test.js"],
            exclude: ["src/**/*.browser.test.ts"],
            environment: "node",
          },
        },
        {
          extends: true,
          test: {
            name: "browser",
            include: ["src/**/*.browser.test.ts"],
            browser: {
              enabled: true,
              provider: playwright(),
              headless: true,
              instances: [{ browser: "chromium" }, ...(webkit ? [{ browser: "webkit" as const }] : [])],
            },
          },
        },
      ],
    },
  }),
);
