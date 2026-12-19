/** macOS draws its own window buttons (traffic lights) over the page; elsewhere the app draws them. */
export const isMac =
  typeof navigator !== "undefined" && /Mac|iPod|iPhone|iPad/.test(navigator.platform);
