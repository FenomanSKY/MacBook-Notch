const fields = "button, input, select, textarea";
const cards = ".token-totals > div, .current-weather, .media-detail";

export function bindSpotlight(host: HTMLElement): (open: boolean) => void {
  let open = false;
  let active: HTMLElement | null = null;
  let cursor: { x: number; y: number } | null = null;

  function select(target: HTMLElement | null): void {
    if (active === target) return;
    if (active?.isConnected) active.dataset.spotlight = "";
    active = target;
    if (active) active.dataset.spotlight = "active";
  }

  function paint(element: Element | null): void {
    const field = element?.closest<HTMLElement>(fields);
    if (!element || !host.contains(element) || field?.matches(":disabled")) {
      select(null);
      return;
    }
    const target = field?.matches("button") ? field
      : element.closest<HTMLElement>(".setting-row, .stacked-field") ?? field ?? element.closest<HTMLElement>(cards);
    select(target);
  }

  host.addEventListener("pointermove", event => {
    if (!open || event.pointerType === "touch") return;
    cursor = { x: event.clientX, y: event.clientY };
    paint(event.target as Element);
  });
  host.addEventListener("pointerleave", () => {
    cursor = null;
    select(null);
  });

  return next => {
    if (open !== next) {
      open = next;
      cursor = null;
      select(null);
    }
    // A live report may replace the hovered card while the pointer is still.
    if (cursor && active && !active.isConnected) {
      paint(document.elementFromPoint(cursor.x, cursor.y));
    }
  };
}
