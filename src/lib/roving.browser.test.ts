import { afterEach, expect, test } from "vitest";
import { userEvent } from "vitest/browser";
import { roving } from "./roving";

let cleanup: (() => void) | void;

afterEach(() => {
  cleanup?.();
  document.body.replaceChildren();
});

/** A radio group of buttons that choose themselves when clicked, as Settings' are. */
function group(names: string[], options: Parameters<typeof roving>[0] = { role: "radio" }) {
  const box = document.createElement("div");
  box.setAttribute("role", "radiogroup");
  const buttons = names.map((name, i) => {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = name;
    button.setAttribute("role", "radio");
    button.setAttribute("aria-checked", String(i === 1));
    button.addEventListener("click", () => {
      for (const b of buttons) b.setAttribute("aria-checked", String(b === button));
    });
    box.append(button);
    return button;
  });
  document.body.append(box);
  cleanup = roving(options)(box);
  return buttons;
}

const chosen = (buttons: HTMLButtonElement[]) => buttons.find((b) => b.getAttribute("aria-checked") === "true")?.textContent;

test("Tab reaches only the chosen button", () => {
  const [a, b, c] = group(["Low", "Medium", "High"]);
  expect([a.tabIndex, b.tabIndex, c.tabIndex]).toEqual([-1, 0, -1]);
});

test("the arrow keys, Home and End move and choose, round the ends", async () => {
  const buttons = group(["Low", "Medium", "High"]);
  buttons[1].focus();

  await userEvent.keyboard("{ArrowRight}");
  expect(document.activeElement).toBe(buttons[2]);
  expect(chosen(buttons)).toBe("High");

  await userEvent.keyboard("{ArrowDown}");
  expect(chosen(buttons)).toBe("Low");

  await userEvent.keyboard("{ArrowUp}");
  expect(chosen(buttons)).toBe("High");

  await userEvent.keyboard("{Home}");
  expect(document.activeElement).toBe(buttons[0]);
  expect(chosen(buttons)).toBe("Low");

  await userEvent.keyboard("{End}");
  expect(chosen(buttons)).toBe("High");
  // The tab stop follows the choice.
  await expect.poll(() => buttons.map((b) => b.tabIndex)).toEqual([-1, -1, 0]);
});

test("a disabled button is skipped", async () => {
  const buttons = group(["Low", "Medium", "High"]);
  buttons[2].disabled = true;
  buttons[1].focus();
  await userEvent.keyboard("{ArrowRight}");
  expect(chosen(buttons)).toBe("Low");
});

test("without select, the arrows only move, and Space chooses", async () => {
  const buttons = group(["Off", "Browser", "File"], { role: "radio", select: false });
  buttons[1].focus();

  await userEvent.keyboard("{ArrowRight}");
  expect(document.activeElement).toBe(buttons[2]);
  expect(chosen(buttons)).toBe("Browser");

  await userEvent.keyboard(" ");
  expect(chosen(buttons)).toBe("File");
});

test("keys with Ctrl or Alt are left alone", async () => {
  const buttons = group(["Low", "Medium", "High"]);
  buttons[1].focus();
  await userEvent.keyboard("{Control>}{ArrowRight}{/Control}");
  expect(document.activeElement).toBe(buttons[1]);
  expect(chosen(buttons)).toBe("Medium");
});
