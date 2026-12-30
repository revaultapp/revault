import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import { get, type Readable } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";

import { dictionaries } from "#lib/shared/i18n/index.ts";
import { activeTool, clearDropNews, dropNews } from "#lib/shared/nav.ts";
import OptimizePage from "./OptimizePage.svelte";
import * as compress from "./compress.ts";
import * as convert from "./convert.ts";
import type { PhotoFile } from "./photoBatch.ts";
import * as resize from "./resize.ts";

const drop = vi.hoisted(() => ({ listeners: new Set<(event: unknown) => void>() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), convertFileSrc: (p: string) => p }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    onDragDropEvent: async (listener: (event: unknown) => void) => {
      drop.listeners.add(listener);
      return () => drop.listeners.delete(listener);
    },
  }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn() }));

const STORES = { compress, convert, resize };
let instance: ReturnType<typeof mount> | undefined;

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(() => new Promise(() => {}));
});

afterEach(async () => {
  if (instance) await unmount(instance);
  instance = undefined;
  document.body.replaceChildren();
  for (const { clearFiles, outputDir } of Object.values(STORES)) {
    clearFiles();
    outputDir.set(null);
  }
  compress.stripGps.set(false);
  convert.targetFormat.set("Jpeg");
  vi.useRealTimers();
});

function render(tool: keyof typeof STORES) {
  activeTool.set(tool);
  instance = mount(OptimizePage, { target: document.body });
  flushSync();
}

const photo = (name: string, more: object = {}) => ({
  path: `/trip/${name}`,
  name,
  size: 100,
  status: "pending" as const,
  sourceFormat: "JPG",
  ...more,
});
const text = (el: Element | null | undefined) => el?.textContent?.replace(/\s+/g, " ").trim();
const button = (label: string) =>
  [...document.querySelectorAll<HTMLButtonElement>("button")].find((b) => text(b) === label);
const panel = () => text(document.querySelector(".lit"));
const rows = () => [...document.querySelectorAll(".file-row")].map(text);
async function dropFiles(...paths: string[]) {
  await Promise.resolve(); // the listener of the phase that has just begun
  for (const listener of [...drop.listeners]) listener({ payload: { type: "drop", paths } });
  flushSync();
}
const COMMANDS = {
  compress: "compress_images",
  convert: "convert_images",
  resize: "resize_images",
};
/** Answers the batch: every photo becomes `<name>_new.jpg`, of 40 bytes, unless `answers` says so. */
function answerBatch(answers: Record<string, object> = {}) {
  vi.mocked(invoke).mockImplementation((async (command: string, args: { paths: string[] }) =>
    Object.values(COMMANDS).includes(command)
      ? args.paths.map((path) => ({
          input_path: path,
          output_path: path.replace(".jpg", "_new.jpg"),
          original_size: 100,
          compressed_size: 40,
          resized_size: 40,
          original_width: 6000,
          original_height: 4000,
          new_width: 1080,
          new_height: 720,
          already_optimal: false,
          error: null,
          ...answers[path],
        }))
      : new Promise(() => {})) as never);
}
async function run() {
  document.querySelector<HTMLButtonElement>(".action-btn")!.click();
  flushSync();
  expect(document.querySelector(".cancel-btn")).not.toBeNull();
  await vi.waitFor(() => expect(document.querySelector(".cancel-btn")).toBeNull());
  flushSync();
}

it("a sentence of a change ends with the new value in every language, for the narrow rows", () => {
  for (const dictionary of Object.values(dictionaries))
    expect(dictionary.tools.fromTo).toMatch(/ \{to\}$/);
});

describe("the tool selector", () => {
  it("keeps the focus while the arrows change the tool under it", () => {
    render("compress");
    const radio = document.querySelector<HTMLElement>("[role=radio][aria-checked=true]")!;
    radio.focus();
    radio.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    flushSync();
    expect(get(activeTool)).toBe("convert");
    expect(document.activeElement?.isConnected).toBe(true);
    expect(text(document.activeElement)).toBe("Convert");
    expect(panel()).toContain("Change the format of your photos");
  });
});

describe("the pictures of the rows", () => {
  const LOTS = 200;
  let made: (() => void)[];
  beforeEach(() => {
    made = [];
    vi.mocked(invoke).mockImplementation(
      ((command: string) =>
        new Promise((ready) => {
          if (command === "generate_thumbnail") made.push(() => ready("data:,"));
        })) as never,
    );
    compress.files.set(Array.from({ length: LOTS }, (_, i) => photo(`${i}.jpg`)) as never);
  });
  /** Lets the ones under way finish, again and again, as the engine does. */
  const finish = async () => {
    for (let i = 0; i < 2 * LOTS; i++) {
      made.forEach((ready) => ready());
      await Promise.resolve();
    }
  };

  it("are no longer made once the person goes to another page", async () => {
    render("compress");
    await vi.waitFor(() => expect(made.length).toBeGreaterThan(0));
    const underWay = made.length;
    await unmount(instance!);
    instance = undefined;
    await finish();
    expect(made).toHaveLength(underWay);
  });

  it("are no longer made for the photos taken off the list, and are if they come back", async () => {
    render("compress");
    await vi.waitFor(() => expect(made.length).toBeGreaterThan(0));
    const underWay = made.length;
    compress.clearFiles();
    flushSync();
    await finish();
    expect(made).toHaveLength(underWay);

    compress.files.set([photo(`${LOTS - 1}.jpg`)] as never);
    flushSync();
    await vi.waitFor(() => expect(made).toHaveLength(underWay + 1));
  });
});

describe("what comes from Home", () => {
  it("offers to analyze a folder on the empty Compress, and nowhere else", () => {
    render("compress");
    const scan = () => document.body.textContent!.includes("Analyze a folder");
    expect(scan()).toBe(true);
    activeTool.set("resize");
    flushSync();
    expect(scan()).toBe(false);
    compress.files.set([photo("a.jpg")]);
    activeTool.set("compress");
    flushSync();
    expect(scan()).toBe(false);
  });

  it("says over the list what waits in other pages after a drop on Home", () => {
    dropNews.set({ video: ["/a.mov", "/b.mov"], pdf: [], unopened: [] });
    compress.files.set([photo("a.jpg")]);
    render("compress");
    const notice = () => document.querySelector(".files .notice");
    expect(text(notice())).toContain("2 videos are waiting for you in Video.");
    button("Got it")!.focus();
    button("Got it")!.click();
    flushSync();
    expect(notice()).toBeNull();
    expect(document.activeElement).toBe(document.querySelector(".files h2"));
  });
});

describe("compress", () => {
  it("debounces bursts of setting changes into one preview, and says what it would save", async () => {
    vi.useFakeTimers();
    vi.mocked(invoke).mockImplementation((async (command: string) =>
      command === "preview_compress"
        ? {
            total_original_bytes: 412e6,
            sample_results: [{ original_size: 100, compressed_size: 24, may_increase: false }],
          }
        : []) as never);
    compress.files.set([photo("a.jpg")]);
    render("compress");
    expect(panel()).toContain("Trying it on a few photos.");
    for (const preset of ["Smallest", "HighQuality", "Balanced"] as const) {
      compress.qualityPreset.set(preset);
      flushSync();
    }
    await vi.advanceTimersByTimeAsync(300);
    flushSync();
    const previews = vi.mocked(invoke).mock.calls.filter(([c]) => c === "preview_compress");
    expect(previews).toHaveLength(1);
    expect(panel()).toContain("−76 %");
    expect(panel()).toContain("From 412 MB to 98.9 MB");
  });

  it("marks the figure of the older settings while it works out the new one, and says both", async () => {
    vi.useFakeTimers();
    const answers: ((size: number) => void)[] = [];
    vi.mocked(invoke).mockImplementation(
      ((command: string) =>
        new Promise((answer) => {
          if (command === "preview_compress")
            answers.push((compressed_size) =>
              answer({
                total_original_bytes: 412e6,
                sample_results: [{ original_size: 100, compressed_size }],
              }),
            );
        })) as never,
    );
    const settle = async (ms = 0) => {
      await vi.advanceTimersByTimeAsync(ms);
      flushSync();
    };
    const heard = () => [...document.querySelectorAll("[role=status]")].map(text).join(" ").trim();
    const waiting = () => document.querySelector(".panel .meter.waiting") !== null;
    compress.files.set([photo("a.jpg")]);
    render("compress");
    await settle(300);
    answers[0](24);
    await settle();
    expect(panel()).toContain("−76 % From 412 MB to 98.9 MB");
    expect(waiting()).toBe(false);
    expect(heard()).toBe("Estimated saving: −76 %");

    compress.qualityPreset.set("Smallest");
    flushSync(); // at once, not when it is sent
    expect(panel()).toContain("−76 % Trying it on a few photos.");
    expect(panel()).not.toContain("98.9 MB");
    expect(waiting()).toBe(true);
    expect(heard()).toBe("Trying it on a few photos.");

    await settle(300);
    answers[1](10);
    await settle();
    expect(panel()).toContain("−90 % From 412 MB to 41.2 MB");
    expect(waiting()).toBe(false);
    expect(heard()).toBe("Estimated saving: −90 %");
    compress.qualityPreset.set("Balanced");
  });

  it("tries one setting at a time, and after a slow one only the last that was asked for", async () => {
    vi.useFakeTimers();
    const answers: (() => void)[] = [];
    vi.mocked(invoke).mockImplementation(
      ((command: string) =>
        new Promise((answer) => {
          if (command === "preview_compress")
            answers.push(() => answer({ total_original_bytes: 0, sample_results: [] }));
        })) as never,
    );
    compress.files.set([photo("a.jpg")]);
    render("compress");
    for (const format of ["Avif", "Webp", "Avif", "Jpeg"] as const) {
      compress.format.set(format);
      await vi.advanceTimersByTimeAsync(1000);
    }
    const sent = () =>
      vi
        .mocked(invoke)
        .mock.calls.filter(([c]) => c === "preview_compress")
        .map(([, args]) => (args as { format: string }).format);
    expect(sent()).toEqual(["Avif"]);

    answers[0]();
    await vi.advanceTimersByTimeAsync(0);
    expect(sent()).toEqual(["Avif", "Jpeg"]);
    answers[1]();
    await vi.advanceTimersByTimeAsync(0);
    compress.format.set(null);
  });

  it("warns only of photos that would grow, not of those that stay the same", async () => {
    vi.useFakeTimers();
    const sample = (compressed_size: number) => ({
      original_size: 100,
      compressed_size,
      may_increase: compressed_size >= 100,
    });
    let samples = [sample(100), sample(50)];
    vi.mocked(invoke).mockImplementation((async (command: string) =>
      command === "preview_compress"
        ? { total_original_bytes: 200, sample_results: samples }
        : []) as never);
    compress.files.set([photo("a.jpg"), photo("b.jpg")]);
    render("compress");
    await vi.advanceTimersByTimeAsync(300);
    flushSync();
    expect(panel()).toContain("−25 %");
    expect(panel()).not.toContain("may grow");

    samples = [sample(120), sample(50)];
    compress.qualityPreset.set("HighQuality");
    flushSync();
    await vi.advanceTimersByTimeAsync(300);
    flushSync();
    expect(panel()).toContain("1 file may grow");
    compress.qualityPreset.set("Balanced");
  });

  it("does not promise the smallest format: Automatic keeps the photo's own", () => {
    compress.format.set(null);
    render("compress");
    expect(document.querySelector(".settings")!.textContent).toContain(
      "The photo’s own, if possible",
    );
  });

  it("estimates nothing for a list that waits behind another tool", async () => {
    vi.useFakeTimers();
    compress.files.set([photo("a.jpg")]);
    render("compress");
    activeTool.set("convert");
    flushSync();
    await vi.advanceTimersByTimeAsync(300);
    expect(vi.mocked(invoke).mock.calls.map(([c]) => c)).not.toContain("preview_compress");
  });

  it("offers quality as three choices the arrow keys move through, and explains the chosen one", () => {
    compress.qualityPreset.set("Balanced");
    compress.files.set([photo("a.jpg")]);
    render("compress");
    const radios = [...document.querySelectorAll<HTMLButtonElement>(".choice-group [role=radio]")];
    expect(radios.map(text)).toEqual([
      "High quality",
      "Balanced The best mix of size and quality.",
      "Smallest",
    ]);
    radios[1].dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    expect(get(compress.qualityPreset)).toBe("Smallest");
    expect(text(document.querySelector(".action-btn"))).toBe("Compress 1 photo");
  });

  it("tells each result by its row, the total and where the copies are", async () => {
    compress.files.set(["a", "bigger", "same", "fine", "bad"].map((n) => photo(`${n}.jpg`)));
    compress.stripGps.set(true);
    render("compress");
    answerBatch({
      "/trip/bigger.jpg": { compressed_size: 120 },
      "/trip/same.jpg": { compressed_size: 100 },
      "/trip/fine.jpg": { compressed_size: 100, already_optimal: true },
      "/trip/bad.jpg": { error: "the file is damaged" },
    });
    await run();
    expect(rows()).toEqual([
      "a.jpg From 100 B to 40 B Compare −60%",
      "bigger.jpg Larger: from 100 B to 120 B Compare",
      "same.jpg Same size: 100 B Compare",
      "fine.jpg 100 B Compare Already fine",
      "bad.jpg Couldn’t do it: the file is damaged Remove",
    ]);
    expect(document.querySelector('[aria-label="Compare a.jpg"]')).not.toBeNull();
    expect(text(document.querySelector(".files h2"))).toBe("4 done, 1 failed");
    expect(panel()).toContain("Done 40 B less From 400 B to 360 B");
    expect(text(document.querySelector("[role=status]"))).toBe("Done. 4 done, 1 failed. 40 B less");
    expect(document.body.textContent).toContain("a_new.jpg");
    expect(document.body.textContent).toContain("Location removed");
  });

  it.each([
    { size: 130, says: "It now takes more space From 100 B to 130 B" },
    { size: 100, says: "It was already fine It stays as it was." },
  ])("speaks of one photo as one: $says", async ({ size, says }) => {
    compress.files.set([photo("a.jpg")]);
    render("compress");
    answerBatch({ "/trip/a.jpg": { compressed_size: size } });
    await run();
    expect(panel()).toContain(says);
  });

  it("does not call a heavier result a saving, nor fine", async () => {
    compress.files.set([photo("a.jpg"), photo("b.jpg")]);
    render("compress");
    answerBatch({ "/trip/a.jpg": { compressed_size: 170 } });
    await run();
    expect(panel()).toContain("They now take more space From 200 B to 210 B");
  });

  it("says that the folder to save in is not there without the system's own words", async () => {
    compress.files.set([photo("a.jpg")]);
    render("compress");
    const error = "Invalid output dir '/usb/Fotos': No such file or directory (os error 2)";
    answerBatch({ "/trip/a.jpg": { error } });
    await run();
    expect(rows()).toEqual([
      "a.jpg Couldn’t do it: The folder “Fotos” can’t be found. Choose another one. Remove",
    ]);
  });

  it("offers to try again, not a result, when the only photo failed", async () => {
    compress.files.set([photo("a.jpg")]);
    render("compress");
    answerBatch({ "/trip/a.jpg": { error: "cannot open" } });
    await run();
    expect(text(document.querySelector(".files h2"))).toBe("0 done, 1 failed");
    expect(text(document.querySelector(".action-btn"))).toBe("Compress 1 photo");
    expect(button("Show files")).toBeUndefined();
  });

  it("goes on offering the job while a photo is left", () => {
    compress.files.set([photo("a.jpg", { status: "done", outputSize: 40 }), photo("b.jpg")]);
    render("compress");
    expect(document.querySelector(".action-btn")).not.toBeNull();
    expect(text(document.querySelector(".files h2"))).toBe("1 of 2 done");
  });
});

describe("convert", () => {
  it("lights one action only, even with a network picked", () => {
    convert.files.set([photo("a.png")]);
    convert.selectedPlatforms.set(["youtube"]);
    render("convert");
    expect(document.querySelector(".social-export-btn")?.classList).toContain("btn-ghost");
    expect(document.querySelectorAll(".btn-primary")).toHaveLength(1);
  });

  it("shows the networks when asked, and exports only once one is chosen", () => {
    convert.files.set([photo("a.png")]);
    render("convert");
    expect(document.body.textContent).not.toContain("TikTok");
    button("Choose networks")!.click();
    flushSync();
    expect(document.querySelector(".social-export-btn")).toBeNull();
    button("TikTok 1080 × 1920")!.click();
    flushSync();
    expect(text(document.querySelector(".social-export-btn"))).toBe("Export to 1 network");
    expect(button("TikTok 1080 × 1920")!.getAttribute("aria-pressed")).toBe("true");
  });

  it("does not say JPEG of copies that kept their own format", async () => {
    convert.files.set([photo("a.jpg")]);
    convert.selectedPlatforms.set(["youtube"]);
    render("convert");
    answerBatch({ "/trip/a.jpg": { output_path: "/trip/a_youtube.webp" } });
    document.querySelector<HTMLButtonElement>(".social-export-btn")!.click();
    await vi.waitFor(() => expect(get(convert.phase)).toBe("done"));
    flushSync();
    expect(panel()).toContain("Your copies are ready");
    expect(rows()[0]).toContain("From JPEG to WebP");
    expect(document.body.textContent).toContain(
      "In the same folder, with a new name. For example:",
    );
  });

  it("does not give one ending for the names when there are several networks", async () => {
    convert.files.set([photo("a.jpg")]);
    convert.selectedPlatforms.set(["youtube", "tiktok"]);
    render("convert");
    answerBatch();
    document.querySelector<HTMLButtonElement>(".social-export-btn")!.click();
    await vi.waitFor(() => expect(get(convert.phase)).toBe("done"));
    flushSync();
    expect(document.body.textContent).toContain(
      "In the same folder, one per network. For example:",
    );
  });

  it("recommends JPEG for HEIC photos until it is chosen or dismissed", () => {
    convert.files.set([photo("a.heic", { sourceFormat: "HEIC" })]);
    render("convert");
    const notice = () => document.querySelector(".notice");
    expect(notice()).toBeNull();
    convert.targetFormat.set("Webp");
    flushSync();
    expect(text(notice())).toContain("There are HEIC photos");
    button("Got it")!.focus();
    button("Got it")!.click();
    flushSync();
    expect(notice()).toBeNull();
    expect(document.activeElement).toBe(document.querySelector(".files h2"));
  });
});

describe("resize", () => {
  it("fills the size from a ready-made one, and flags what it would enlarge", () => {
    resize.files.set([
      photo("big.jpg", { originalWidth: 6000, originalHeight: 4000 }),
      photo("small.jpg", { originalWidth: 800, originalHeight: 600 }),
    ]);
    render("resize");
    button("Instagram portrait 1080 × 1350")!.click();
    flushSync();
    const inputs = [...document.querySelectorAll<HTMLInputElement>("input")];
    expect(inputs.map((i) => i.value)).toEqual(["1080", "1350"]);
    expect(rows()).toEqual([
      "big.jpg From 6000 × 4000 to 1080 × 720 Remove",
      "small.jpg From 800 × 600 to 1080 × 810 Remove Will be enlarged",
    ]);
    expect(document.body.textContent).toContain("1 will be enlarged and may look blurry");
  });

  it("says which sizes work and holds the button while one does not", () => {
    resize.files.set([photo("a.jpg", { originalWidth: 800, originalHeight: 600 })]);
    render("resize");
    const input = document.querySelector<HTMLInputElement>("input")!;
    input.value = "0";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
    expect(text(document.querySelector("[role=alert]"))).toBe("From 1 to 8192");
    expect(document.querySelector<HTMLButtonElement>(".action-btn")!.disabled).toBe(true);
    resize.width.set(1920);
  });
});

it.each([
  { window: "low", matches: true, place: "first" },
  { window: "roomy", matches: false, place: "last" },
])("a $window window has Remove location $place among the settings", ({ matches, place }) => {
  const real = window.matchMedia;
  window.matchMedia = ((query: string) => ({
    ...real(query),
    addEventListener: () => {},
    removeEventListener: () => {},
    matches: matches && query.includes("max-height"),
  })) as never;
  try {
    render("compress");
    const cards = [...document.querySelectorAll(".settings > .card")];
    const at = cards.findIndex((c) => c.querySelector("[role=switch]"));
    expect(at).toBe(place === "first" ? 0 : cards.length - 1);
  } finally {
    window.matchMedia = real;
  }
});

describe.each(["compress", "convert", "resize"] as const)("%s, from end to end", (tool) => {
  const store = STORES[tool];
  const add = (...names: string[]) => store.files.set(names.map((n) => photo(n)) as never);
  const paths = () => get(store.files as Readable<PhotoFile[]>).map((f) => f.path);

  it("shows the finished files, says when it cannot, and starts again with other photos", async () => {
    add("a.jpg");
    render(tool);
    answerBatch();
    await run();
    expect(document.querySelector(".path")?.textContent).toBe("a_new.jpg");
    button("Show files")!.click();
    expect(revealItemInDir).toHaveBeenLastCalledWith("/trip/a_new.jpg");
    vi.mocked(revealItemInDir).mockRejectedValueOnce("it is gone");
    button("Show files")!.click();
    await vi.waitFor(() =>
      expect(text(document.querySelector(".lit [role=alert]"))).toBe("it is gone"),
    );
    vi.mocked(revealItemInDir).mockRejectedValueOnce("No such file or directory (os error 2)");
    button("Show files")!.click();
    await vi.waitFor(() =>
      expect(text(document.querySelector(".lit [role=alert]"))).toBe("“a_new.jpg” can’t be found."),
    );
    button("Other photos")!.click();
    flushSync();
    expect(paths()).toEqual([]);
    expect(button("Choose photos")).toBeDefined();
  });

  it("runs the finished photos again with other settings, the failed one too", async () => {
    add("a.jpg", "b.jpg");
    render(tool);
    answerBatch({ "/trip/b.jpg": { error: "the disk is full" } });
    await run();
    expect(document.querySelector(".settings [role=switch]")).toBeNull();

    button("With other settings")!.click();
    flushSync();
    expect(paths()).toEqual(["/trip/a.jpg", "/trip/b.jpg"]);
    expect(document.querySelector(".settings [role=switch]")).not.toBeNull();
    expect(button("Add more")).toBeDefined();
    // As if they had never run: no result, no error, no file to show.
    expect(document.querySelector(".file-row.failed")).toBeNull();
    expect(button("Show files")).toBeUndefined();

    answerBatch();
    await run();
    const sent = vi.mocked(invoke).mock.calls.filter(([c]) => c === COMMANDS[tool]);
    expect(sent.at(-1)![1]).toMatchObject({ paths: ["/trip/a.jpg", "/trip/b.jpg"] });
    expect(text(document.querySelector(".files h2"))).toBe("2 photos");
  });

  it("still shows the files of a run that a cancel cut short", async () => {
    store.files.set([
      photo("a.jpg", { status: "error", error: "damaged", outputPath: "/trip/old.jpg" }),
      photo("b.jpg", { status: "done", outputSize: 1, outputPath: "/trip/b_new.jpg" }),
      photo("c.jpg", { status: "cancelled" }),
    ] as never);
    render(tool);
    expect(document.querySelector(".action-btn")).not.toBeNull();
    expect(button("Show files")!.classList).toContain("btn-ghost");
    button("Show files")!.click();
    expect(revealItemInDir).toHaveBeenLastCalledWith("/trip/b_new.jpg");
  });

  it("leaves behind the word on a wrong format when the tool changes", async () => {
    const other = tool === "compress" ? "convert" : "compress";
    add("a.jpg");
    STORES[other].files.set([photo("z.jpg")] as never);
    render(tool);
    await dropFiles("/trip/notes.txt");
    const alert = () => document.querySelector(".files [role=alert]");
    expect(alert()).not.toBeNull();
    activeTool.set(other);
    flushSync();
    expect(alert()).toBeNull();
  });

  it("adds the photos dropped on the list, and says which formats work for the rest", async () => {
    add("a.jpg");
    render(tool);
    await dropFiles("/trip/b.jpg", "/trip/notes.txt");
    expect(paths()).toEqual(["/trip/a.jpg", "/trip/b.jpg"]);
    expect(text(document.querySelector(".files [role=alert]"))).toContain("These do: JPEG, PNG");
  });

  it("says what it left out of the first drop too, on the empty list", async () => {
    render(tool);
    await dropFiles("/trip/a.jpg", "/trip/notes.txt");
    expect(paths()).toEqual(["/trip/a.jpg"]);
    await Promise.resolve();
    flushSync();
    expect(text(document.querySelector(".files [role=alert]"))).toContain("These do: JPEG, PNG");
  });

  it("does not lose the keyboard when a word on a drop is put away", async () => {
    add("a.jpg");
    render(tool);
    await dropFiles("/trip/notes.txt");
    button("Got it")!.focus();
    button("Got it")!.click();
    flushSync();
    expect(document.querySelector(".files [role=alert]")).toBeNull();
    expect(document.activeElement).toBe(document.querySelector(".files h2"));
  });

  it("takes no drop while it works, and starts a new list over a finished one", async () => {
    add("a.jpg");
    render(tool);
    document.querySelector<HTMLButtonElement>(".action-btn")!.click();
    flushSync();
    await dropFiles("/trip/b.jpg");
    expect(paths()).toEqual(["/trip/a.jpg"]);

    store.files.set([photo("a.jpg", { status: "done", outputSize: 1 })] as never);
    ({
      compress: compress.isCompressing,
      convert: convert.isConverting,
      resize: resize.isResizing,
    })[tool].set(false);
    flushSync();
    await dropFiles("/trip/b.jpg", "/trip/notes.txt");
    expect(paths()).toEqual(["/trip/b.jpg"]);
    // The new list keeps the word on what it left out.
    await Promise.resolve();
    flushSync();
    expect(document.querySelector(".files [role=alert]")).not.toBeNull();
  });

  it("gives the focus to the heading when the button that was pressed goes away", async () => {
    add("a.jpg");
    render(tool);
    answerBatch();
    document.querySelector<HTMLButtonElement>(".action-btn")!.focus();
    await run();
    expect(document.activeElement).toBe(document.querySelector(".files h2"));
  });
});
