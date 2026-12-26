/**
 * For an element that scrolls and also drags the macOS window: a press on its scroll bar only
 * scrolls. The bar has no element of its own, so Tauri, which listens on the document, would take
 * the press as one on the element.
 */
export function keepScrollbar(el: HTMLElement) {
  const onmousedown = (e: MouseEvent) => {
    if (e.target === el && e.offsetX >= el.clientWidth) e.stopPropagation();
  };
  el.addEventListener("mousedown", onmousedown);
  return () => el.removeEventListener("mousedown", onmousedown);
}
