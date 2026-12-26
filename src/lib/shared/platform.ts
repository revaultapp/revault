/** macOS lays its window buttons over the page; elsewhere the system draws its own title bar. */
export const isMac =
  typeof navigator !== "undefined" && /Mac|iPod|iPhone|iPad/.test(navigator.platform);

export const isLinux = typeof navigator !== "undefined" && /Linux/.test(navigator.platform);
