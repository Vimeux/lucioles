// One set of line icons for the whole app: 24 px grid, same stroke everywhere.
// The drawings are constants of this file: innerHTML never receives outside data.

const ICONS = {
  // A line between two stations.
  map: '<circle cx="5.5" cy="18.5" r="2.5"/><circle cx="18.5" cy="5.5" r="2.5"/><path d="M8 18.5h6a3.25 3.25 0 0 0 0-6.5h-4a3.25 3.25 0 0 1 0-6.5h6"/>',
  // A ticket with its notches.
  journal:
    '<path d="M3.5 7.5a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v2a2.5 2.5 0 0 0 0 5v2a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2v-2a2.5 2.5 0 0 0 0-5z"/><path d="M14.5 9v.01M14.5 12v.01M14.5 15v.01"/>',
  journeys:
    '<rect x="3.5" y="7.5" width="17" height="12" rx="2.5"/><path d="M8.5 7.5V6a2 2 0 0 1 2-2h3a2 2 0 0 1 2 2v1.5M8 7.5v12M16 7.5v12"/>',
  stats: '<path d="M5 19.5v-6M12 19.5v-15M19 19.5v-10"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  close: '<path d="M6 6l12 12M18 6L6 18"/>',
  back: '<path d="M14.5 5.5L8 12l6.5 6.5"/>',
  arrow: '<path d="M4.5 12h15M14 6.5l5.5 5.5-5.5 5.5"/>',
  swap: '<path d="M8 4.5v15M4.5 16L8 19.5l3.5-3.5M16 19.5v-15M12.5 8L16 4.5 19.5 8"/>',
  share: '<path d="M12 15V3.5M8 7.5l4-4 4 4M7 11H6a2 2 0 0 0-2 2v5.5a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V13a2 2 0 0 0-2-2h-1"/>',
  replay: '<path d="M4.5 12a7.5 7.5 0 1 0 2.4-5.5L4.5 8.8M4.5 4.5v4.3h4.3"/><circle cx="12" cy="12" r="1.6" fill="currentColor" stroke="none"/>',
  territories: '<path d="M12 3.5l8.5 4.3-8.5 4.3-8.5-4.3zM3.5 12l8.5 4.3 8.5-4.3M3.5 16.2l8.5 4.3 8.5-4.3"/>',
  train:
    '<rect x="5.5" y="3.5" width="13" height="13.5" rx="3.5"/><path d="M5.5 11h13M12 3.5V11M8.5 17l-2 3.5M15.5 17l2 3.5M8.8 14v.01M15.2 14v.01"/>',
  bus: '<rect x="4.5" y="4.5" width="15" height="13" rx="2.5"/><path d="M4.5 12h15M7.5 17.5v2M16.5 17.5v2M8 15v.01M16 15v.01M9.5 7.5h5"/>',
} as const;

export type IconName = keyof typeof ICONS;

export function svg(viewBox: string, markup: string, className: string): SVGSVGElement {
  const el = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  el.setAttribute("viewBox", viewBox);
  el.setAttribute("class", className);
  el.setAttribute("aria-hidden", "true");
  el.innerHTML = markup;
  return el;
}

export function icon(name: IconName): SVGSVGElement {
  return svg("0 0 24 24", ICONS[name], "icon");
}

/** Icons written in index.html as <span data-icon="…">. */
export function fillIcons(root: ParentNode): void {
  for (const slot of root.querySelectorAll<HTMLElement>("[data-icon]")) {
    slot.replaceWith(icon(slot.dataset.icon as IconName));
  }
}
