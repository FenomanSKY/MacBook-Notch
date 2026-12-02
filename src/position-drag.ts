import { t, th } from "./i18n";
import type { Backend } from "./backend";
import type { Settings } from "./contract";
import { icon } from "./icons";

type Position = Settings["appearance"]["position"];
const anchors: { id: Position; label: string; x: number; y: number }[] = [
  { id: "corner-top-left", get label() { return t("top_left_corner"); }, x: 5, y: 8 },
  { id: "top-left", get label() { return t("top_left"); }, x: 26, y: 8 },
  { id: "top-center", get label() { return t("top_center"); }, x: 50, y: 8 },
  { id: "top-right", get label() { return t("top_right"); }, x: 74, y: 8 },
  { id: "corner-top-right", get label() { return t("top_right_corner"); }, x: 95, y: 8 },
  { id: "left-center", get label() { return t("center_left"); }, x: 5, y: 50 },
  { id: "right-center", get label() { return t("center_right"); }, x: 95, y: 50 },
  { id: "corner-bottom-left", get label() { return t("bottom_left_corner"); }, x: 5, y: 92 },
  { id: "corner-bottom-right", get label() { return t("bottom_right_corner"); }, x: 95, y: 92 },
];

export const positionHandle = () => `<button type="button" class="icon-button position-handle" data-position-handle
  aria-label="${th("move_drop_panels")}" title="${th("drag_to_move")}">${icon("grip", 16)}</button>`;

export class PositionDrag {
  #layer: HTMLElement;
  #origin: { id: number; x: number; y: number } | undefined;
  #moving: Promise<void> | undefined;
  #closing = false;

  relocalize(): void {
    this.#layer.setAttribute("aria-label", t("choose_widget_position"));
    for (const [index, button] of [...this.#layer.querySelectorAll("button")].entries()) {
      button.setAttribute("aria-label", button.title = anchors[index].label);
    }
  }

  constructor(root: HTMLElement, private host: HTMLElement, private backend: Backend,
    private save: (position: Position) => Promise<void>, private closed: () => void,
    private error: () => void) {
    const layer = this.#layer = document.createElement("div");
    layer.className = "position-snap";
    layer.hidden = true;
    layer.setAttribute("role", "group");
    layer.setAttribute("aria-label", t("choose_widget_position"));
    layer.innerHTML = anchors.map(({ id, label, x, y }) =>
      `<button type="button" data-snap-position="${id}" style="--snap-x:${x}%;--snap-y:${y}%" aria-label="${label}" title="${label}"><span></span></button>`).join("");
    root.append(layer);

    host.addEventListener("pointerdown", event => {
      const handle = (event.target as Element).closest("[data-position-handle]");
      if (!handle || event.button !== 0 || !event.isPrimary) return;
      event.stopImmediatePropagation();
      if (this.active) return;
      this.#origin = { id: event.pointerId, x: event.clientX, y: event.clientY };
      handle.setPointerCapture(event.pointerId);
    }, true);
    host.addEventListener("pointermove", event => {
      if (event.pointerId !== this.#origin?.id || this.#closing) return;
      if (!this.active && Math.hypot(event.clientX - this.#origin.x, event.clientY - this.#origin.y) < 6) return;
      event.preventDefault();
      this.#start();
      this.#select(this.#nearest(event.clientX, event.clientY));
    });
    host.addEventListener("pointerup", event => {
      if (event.pointerId !== this.#origin?.id) return;
      this.#origin = undefined;
      if (this.active) this.#end(this.#nearest(event.clientX, event.clientY));
    });
    for (const type of ["pointercancel", "lostpointercapture"]) {
      host.addEventListener(type, event => {
        if ((event as PointerEvent).pointerId === this.#origin?.id) this.cancel();
      });
    }
    host.addEventListener("click", event => {
      if (!(event.target as Element).closest("[data-position-handle]")) return;
      event.stopImmediatePropagation();
      if (event.detail === 0 && !this.active) {
        this.#start();
        layer.querySelector<HTMLElement>("[data-snap-position=top-center]")?.focus();
      }
    }, true);
    layer.addEventListener("click", event => {
      const button = (event.target as Element).closest<HTMLElement>("[data-snap-position]");
      if (button) this.#end(button.dataset.snapPosition as Position);
    });
    document.addEventListener("keydown", event => {
      if (event.key !== "Escape" || !this.active) return;
      event.stopImmediatePropagation();
      event.preventDefault();
      this.cancel();
    }, true);
  }

  get active(): boolean { return !!this.#moving; }

  cancel(): void {
    this.#origin = undefined;
    this.#end();
  }

  #start(): void {
    if (this.active) return;
    this.#layer.dataset.layoutMode = this.host.dataset.layoutMode;
    this.#layer.hidden = false;
    this.host.dataset.positionDragging = "";
    this.#moving = this.backend.positionDrag(true);
    void this.#moving.catch(() => this.#end());
  }

  #select(id: Position): void {
    const prev = this.#layer.querySelector("[data-snapped]");
    if ((prev as HTMLElement | null)?.dataset.snapPosition === id) return;
    prev?.removeAttribute("data-snapped");
    this.#layer.querySelector(`[data-snap-position="${id}"]`)?.setAttribute("data-snapped", "");
  }

  #nearest(x: number, y: number): Position {
    const distance = (anchor: typeof anchors[number]) =>
      (x - innerWidth * anchor.x / 100) ** 2 + (y - innerHeight * anchor.y / 100) ** 2;
    const choices = this.host.dataset.layoutMode === "macbook-notch"
      ? anchors.filter(anchor => anchor.id?.startsWith("top-")) : anchors;
    return choices.reduce((nearest, anchor) => distance(anchor) < distance(nearest) ? anchor : nearest).id;
  }

  #end(position?: Position): void {
    const moving = this.#moving;
    if (!moving || this.#closing) return;
    this.#closing = true;
    void (async () => {
      try {
        await moving;
        if (position) await this.save(position);
      } catch { this.error(); }
      finally {
        await this.backend.positionDrag(false).catch(this.error);
        this.#layer.hidden = true;
        this.#layer.querySelector("[data-snapped]")?.removeAttribute("data-snapped");
        delete this.host.dataset.positionDragging;
        this.#closing = false;
        this.#moving = undefined;
        this.closed();
      }
    })();
  }
}
