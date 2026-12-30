import { get, writable } from "svelte/store";
import type { Readable, Writable } from "svelte/store";
import { getLocale, t } from "./locale.svelte.ts";

function persistedStore<T>(key: string, value: T): Writable<T> {
  const store = writable<T>(value);
  store.subscribe((v) => {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(key, JSON.stringify(v));
    }
  });
  return store;
}

function readPersisted<T>(key: string, fallback: T, validate?: (v: unknown) => boolean): T {
  const stored = typeof localStorage !== "undefined" ? localStorage.getItem(key) : null;
  if (stored === null) return fallback;
  try {
    const parsed: unknown = JSON.parse(stored);
    return validate === undefined || validate(parsed) ? (parsed as T) : fallback;
  } catch {
    // Corrupt localStorage must never blank-screen the app: persisted() runs
    // at module eval, before any error boundary could exist.
    return fallback;
  }
}

/**
 * `validate` rejects stale persisted values (e.g. an enum variant that no
 * longer exists after a refactor) so they fall back to `initial` instead of
 * reaching the IPC boundary and dying as a serde error.
 */
/** Allowlist validator for `persisted`: accepts only the listed values. */
export const oneOf =
  (...values: readonly unknown[]) =>
  (v: unknown) =>
    values.includes(v);
export const isStringOrNull = (v: unknown) => v === null || typeof v === "string";
export const isBoolean = (v: unknown) => typeof v === "boolean";

export function persisted<T>(
  key: string,
  initial: T,
  validate?: (v: unknown) => boolean,
): Writable<T> {
  return persistedStore<T>(key, readPersisted(key, initial, validate));
}

/**
 * Like `persisted`, but a global default (e.g. from Settings) both seeds the
 * store and tracks it live: whenever `globalDefault` emits a non-null value,
 * the store is set to it immediately — no app restart. Null (= "remember
 * last use") never touches the store: at init it falls back to the persisted
 * value or `fallback`, and later null emissions are no-ops. Tool-page writes
 * persist to `key` as normal and never write back to the global.
 *
 * Assumes `globalDefault` hydrates synchronously at module eval (true for
 * localStorage-backed stores) — the skip-first below relies on nothing
 * changing between get() and subscribe(). The subscription is deliberately
 * never torn down: both sides are module-level singletons that live for the
 * app's lifetime, so there is no teardown point. Don't add bookkeeping.
 */
export function persistedWithGlobalDefault<T>(
  key: string,
  fallback: T,
  globalDefault: Readable<T | null>,
  validate?: (v: unknown) => boolean,
): Writable<T> {
  const initialGlobal = get(globalDefault);
  const store = persistedStore<T>(
    key,
    initialGlobal !== null ? initialGlobal : readPersisted(key, fallback, validate),
  );
  // subscribe() fires synchronously with the current value, which duplicates
  // the get() above — skip it to avoid a redundant set/localStorage rewrite.
  let first = true;
  globalDefault.subscribe((v) => {
    if (first) {
      first = false;
      return;
    }
    if (v !== null && get(store) !== v) store.set(v);
  });
  return store;
}

const BYTE_UNITS = ["B", "KB", "MB", "GB", "TB"];

// Decimal (SI) units, like Finder and GNOME Files: 1 MB = 1,000,000 bytes.
export function formatBytes(bytes: number, locale: string = getLocale(), maxDecimals = 2): string {
  if (!Number.isFinite(bytes) || bytes === 0) return "0 B";
  if (bytes < 0) return `-${formatBytes(-bytes, locale, maxDecimals)}`;
  const fractionDigits = (unit: number) =>
    unit === 0 ? 0 : Math.min(unit < 3 ? 1 : 2, maxDecimals);
  let i = Math.max(0, Math.min(Math.floor(Math.log10(bytes) / 3), BYTE_UNITS.length - 1));
  // Rounding can reach 1000 (999,950 B -> "1,000 KB"): step up to the next unit instead.
  if (i < BYTE_UNITS.length - 1 && Number((bytes / 1000 ** i).toFixed(fractionDigits(i))) >= 1000)
    i++;
  return `${new Intl.NumberFormat(locale, { maximumFractionDigits: fractionDigits(i) }).format(bytes / 1000 ** i)} ${BYTE_UNITS[i]}`;
}

const nameOf = (path: string) => path.split(/[\\/]/).findLast(Boolean) ?? path;

/** What the engine says when the folder to save in or the file to open is not there (moved, or a
 *  disk unplugged), in the person's words; any other message as it is. */
export const inPlainWords = (message: string): string =>
  message
    .replace(/Invalid output dir '(.*)': .*\(os error [23]\)/, (_, dir: string) =>
      t("common.folderMissing", { folder: nameOf(dir) }),
    )
    .replace(
      /(?:invalid path|Cannot read input file) '(.*)': .*\(os error [23]\)/,
      (_, path: string) => t("common.fileMissing", { name: nameOf(path) }),
    );

/** Why the file manager did not open. The system does not name the file, nor always say it is gone. */
export const whyNotShown = (message: string, path: string): string =>
  /\(os error [23]\)|path doesn't exist/.test(message)
    ? t("common.fileMissing", { name: nameOf(path) })
    : message;

/** A number of files, grouped as "1.204" in Spanish too, which by itself starts at 10.000. */
export function formatCount(n: number): string {
  return new Intl.NumberFormat(getLocale(), { useGrouping: "always" }).format(n);
}

/** A share in points (63 = 63 %), spaced and signed the way the locale writes it: "63%", "63 %". */
export function formatPercent(points: number, locale: string = getLocale()): string {
  return new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 1 }).format(
    points / 100,
  );
}

export async function runWithConcurrency<T>(
  items: T[],
  task: (item: T) => Promise<void>,
): Promise<void> {
  if (items.length === 0) return;
  const concurrency = Math.min(Math.max(2, (navigator.hardwareConcurrency || 4) - 2), items.length);
  let nextIndex = 0;
  async function worker() {
    while (nextIndex < items.length) {
      await task(items[nextIndex++]);
    }
  }
  await new Promise<void>((r) => setTimeout(r, 0));
  await Promise.all(Array.from({ length: concurrency }, () => worker()));
}

/**
 * Dedupe-and-append for path-keyed list stores. The same shape was
 * re-implemented in 8+ stores (pdf ×3, compress, convert, resize, privacy,
 * video); new code should use these instead of hand-rolling.
 */
export function addUniqueByPath<T extends { path: string }>(
  curr: T[],
  paths: string[],
  make: (path: string, name: string) => T,
): T[] {
  const existing = new Set(curr.map((f) => f.path));
  const fresh = paths.filter((p) => {
    if (existing.has(p)) return false;
    existing.add(p);
    return true;
  });
  return [...curr, ...fresh.map((p) => make(p, p.split(/[\\/]/).pop() ?? p))];
}

export function removeByPath<T extends { path: string }>(curr: T[], path: string): T[] {
  return curr.filter((f) => f.path !== path);
}

/** Swap an item one position up/down; no-op at the boundaries or if absent. */
export function moveByPath<T extends { path: string }>(
  curr: T[],
  path: string,
  direction: -1 | 1,
): T[] {
  const idx = curr.findIndex((f) => f.path === path);
  const target = idx + direction;
  if (idx === -1 || target < 0 || target >= curr.length) return curr;
  const next = [...curr];
  [next[idx], next[target]] = [next[target], next[idx]];
  return next;
}
