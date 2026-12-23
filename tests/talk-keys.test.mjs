// The talk keys of the conversation window, with the key events that WebView2
// delivers on Windows. Run with: npm test
import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { watchKeys } from "../src/talkKeys.ts";

globalThis.window = new EventTarget();
let taps = [];
watchKeys(
  () => ({ staff: "ShiftLeft", patient: "ShiftRight" }),
  (side) => taps.push(side),
  () => {},
);
beforeEach(() => {
  window.dispatchEvent(new Event("blur"));
  taps = [];
});

const send = (type, init = {}) =>
  window.dispatchEvent(Object.assign(new Event(type), init));
const down = (init) => send("keydown", { location: 0, shiftKey: true, ...init });
const up = (init) => send("keyup", { location: 0, shiftKey: false, ...init });

const LEFT = { key: "Shift", code: "ShiftLeft", location: 1 };
const RIGHT = { key: "Shift", code: "ShiftRight", location: 2 };
// The right Shift in a text box, recorded on Windows 11 with the Korean input
// method: it has neither a code nor a side.
const NAMELESS = { key: "Shift", code: "" };
// Any key while an input method is using it.
const used = (key) => ({ ...key, key: "Process" });

test("each Shift key speaks for its own side", () => {
  down(LEFT);
  up(LEFT);
  down(RIGHT);
  up(RIGHT);
  assert.deepEqual(taps, ["staff", "patient"]);
});

test("the right Shift is known without its code", () => {
  for (const [first, last] of [
    [NAMELESS, NAMELESS],
    [NAMELESS, RIGHT],
    [used(NAMELESS), NAMELESS],
    [used(NAMELESS), used(NAMELESS)],
  ]) {
    taps = [];
    down(first);
    up(last);
    assert.deepEqual(taps, ["patient"], JSON.stringify([first, last]));
  }
});

test("a press that arrives twice while a syllable is composed is one tap", () => {
  // Recorded on Windows 11 with the Korean input method.
  down(used(RIGHT));
  down(NAMELESS);
  up(used(RIGHT));
  up(NAMELESS);
  assert.deepEqual(taps, ["patient"]);
  down(used(LEFT));
  down(LEFT);
  up(used(LEFT));
  up(LEFT);
  assert.deepEqual(taps, ["patient", "staff"]);
});

test("a key that repeats while it is held is one tap", () => {
  for (const key of [LEFT, NAMELESS]) {
    down(key);
    down({ ...key, repeat: true });
    down({ ...key, repeat: true });
    up(key);
  }
  assert.deepEqual(taps, ["staff", "patient"]);
});

test("a Shift used together with something else is not a tap", () => {
  // A capital letter or a double consonant.
  down(RIGHT);
  down({ key: "Process", code: "KeyR" });
  up({ key: "ㄲ", code: "KeyR", shiftKey: true });
  up(RIGHT);
  // Both Shift keys, and Ctrl + Shift.
  down(LEFT);
  down(RIGHT);
  up(RIGHT);
  up(LEFT);
  down({ ...LEFT, ctrlKey: true });
  up({ ...LEFT, ctrlKey: true });
  // Selecting text with Shift and a click, or scrolling sideways.
  for (const type of ["pointerdown", "wheel", "blur"]) {
    down(LEFT);
    send(type);
    up(LEFT);
  }
  assert.deepEqual(taps, []);
});

test("other keys without a code are not the right Shift", () => {
  // The Hangul key of some keyboards.
  down({ ...used(NAMELESS), shiftKey: false });
  up(used(NAMELESS));
  assert.deepEqual(taps, []);
});

test("the keys still work after a list or scroll bar kept the mouse release", () => {
  send("pointerdown");
  down(LEFT);
  up(LEFT);
  assert.deepEqual(taps, ["staff"]);
});
