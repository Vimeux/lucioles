// Tiny DOM helpers: no framework, text is always set with textContent (no HTML injection).

type Attrs = Record<string, string | number | boolean | null | undefined | EventListener>;
type Child = Node | string | null | undefined | false;

export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs: Attrs = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs)) {
    if (value === null || value === undefined || value === false) continue;
    if (key.startsWith("on") && typeof value === "function") {
      el.addEventListener(key.slice(2), value);
    } else if (key === "class") {
      el.className = String(value);
    } else if (value === true) {
      el.setAttribute(key, "");
    } else {
      el.setAttribute(key, String(value));
    }
  }
  for (const child of children) {
    if (child === null || child === undefined || child === false) continue;
    el.append(child);
  }
  return el;
}

let toastTimer: number | undefined;

/** Short message at the bottom of the screen, with an optional action button. */
export function toast(message: string, action?: { label: string; run: () => void }): void {
  document.querySelector(".toast")?.remove();
  window.clearTimeout(toastTimer);
  const el = h(
    "div",
    { class: "toast", role: "status" },
    h("span", {}, message),
    action &&
      h(
        "button",
        {
          type: "button",
          onclick: () => {
            el.remove();
            action.run();
          },
        },
        action.label,
      ),
  );
  document.body.append(el);
  toastTimer = window.setTimeout(() => el.remove(), action ? 8000 : 3500);
}

export function errorBox(message: string): HTMLElement {
  return h("p", { class: "error-box", role: "alert" }, message);
}
