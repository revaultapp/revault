import { afterEach, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import SignaturePad from "./SignaturePad.svelte";

HTMLCanvasElement.prototype.getContext = (() => null) as never;
HTMLCanvasElement.prototype.setPointerCapture = () => {};
HTMLCanvasElement.prototype.toDataURL = () => "data:ink";

let instance: ReturnType<typeof mount>;
afterEach(async () => {
  await unmount(instance);
  document.body.replaceChildren();
});

it("draws at the size the pad has when the first stroke starts, and keeps it while there is ink", () => {
  const onchange = vi.fn();
  // The pad is hidden at first, under the imported signature: it has no size.
  let [width, height] = [0, 0];
  const size = (get: () => number) => ({ configurable: true, get });
  instance = mount(SignaturePad, { target: document.body, props: { onchange, kept: null } });
  flushSync();
  const canvas = document.querySelector("canvas")!;
  Object.defineProperties(canvas, {
    clientWidth: size(() => width),
    clientHeight: size(() => height),
  });
  canvas.getBoundingClientRect = () => ({ left: 0, top: 0, width, height }) as DOMRect;
  const at = (type: string, x: number, y: number) => {
    const e = new MouseEvent(type, { clientX: x * width, clientY: y * height, bubbles: true });
    canvas.dispatchEvent(e);
    flushSync();
  };

  [width, height] = [320, 180];
  at("pointerdown", 0.25, 0.25);
  at("pointermove", 0.75, 0.75);
  at("pointerup", 0.75, 0.75);
  expect([canvas.width, canvas.height]).toEqual([320, 180]);
  const drawn = onchange.mock.lastCall![0].aspect;
  expect(drawn).toBeCloseTo((90 + 16) / (160 + 16));

  // A bigger window shows the same ink bigger: setting the size again would wipe it.
  [width, height] = [400, 225];
  at("pointerdown", 0.75, 0.75);
  at("pointerup", 0.75, 0.75);
  expect([canvas.width, canvas.height]).toEqual([320, 180]);
  expect(onchange.mock.lastCall![0].aspect).toBeCloseTo(drawn);
});
