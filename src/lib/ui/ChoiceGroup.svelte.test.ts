import { afterEach, describe, expect, it } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import ChoiceGroup from "./ChoiceGroup.svelte";

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
});

describe("ChoiceGroup", () => {
  it("is a radiogroup the arrow keys move through, with one tab stop", () => {
    const props = $state({
      label: "Quality",
      options: [
        { value: "a", label: "A", hint: "first" },
        { value: "b", label: "B", hint: "second" },
        { value: "c", label: "C", hint: "third" },
      ],
      value: "b",
      onchange: (v: string) => (props.value = v),
    });
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(ChoiceGroup, { target, props }));
    flushSync();

    const radios = [...target.querySelectorAll<HTMLButtonElement>("[role=radio]")];
    expect(target.querySelector("[role=radiogroup]")?.getAttribute("aria-labelledby")).toBe(
      target.querySelector(".group-label")?.id,
    );
    expect(radios.map((r) => r.tabIndex)).toEqual([-1, 0, -1]);
    const hints = () => [...target.querySelectorAll("small")].map((s) => s.textContent);
    expect(hints()).toEqual(["second"]);

    radios[1].dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    flushSync();
    expect(props.value).toBe("c");
    expect(hints()).toEqual(["third"]);
    expect(document.activeElement).toBe(radios[2]);
    expect(radios[2].getAttribute("aria-checked")).toBe("true");

    radios[2].dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    flushSync();
    expect(props.value).toBe("a");

    radios[0].dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
    flushSync();
    expect(props.value).toBe("c");
  });
});
