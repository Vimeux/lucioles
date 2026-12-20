// Station field with suggestions (combobox), plus the "stop missing from the list" entry.

import { api, type Station } from "./api";
import { h } from "./dom";
import { icon } from "./icons";
import { flag } from "./format";
import { openStopDialog } from "./stopDialog";

export interface StationPicker {
  element: HTMLElement;
  get(): Station | null;
  set(station: Station | null): void;
  focus(): void;
}

let pickerCount = 0;

export function stationPicker(label: string, onChange: () => void = () => {}): StationPicker {
  const id = `station-${++pickerCount}`;
  let selected: Station | null = null;
  let results: Station[] = [];
  let active = -1;
  let timer: number | undefined;
  let requestId = 0;

  const input = h("input", {
    id,
    type: "text",
    autocomplete: "off",
    autocapitalize: "words",
    spellcheck: "false",
    placeholder: "Nom de la gare",
    role: "combobox",
    "aria-expanded": "false",
    "aria-controls": `${id}-list`,
    "aria-autocomplete": "list",
  });
  const list = h("ul", { id: `${id}-list`, class: "suggestions", role: "listbox", hidden: true });
  const clear = h("button", { type: "button", class: "clear", "aria-label": "Effacer", hidden: true }, icon("close"));
  const element = h(
    "div",
    { class: "field station-field" },
    h("label", { for: id }, label),
    h("div", { class: "combo" }, input, clear, list),
  );

  const close = (): void => {
    list.hidden = true;
    input.setAttribute("aria-expanded", "false");
    active = -1;
  };

  const choose = (station: Station): void => {
    set(station);
    close();
    onChange();
  };

  const render = (): void => {
    list.replaceChildren();
    results.forEach((station, index) => {
      const option = h(
        "li",
        {
          role: "option",
          id: `${id}-opt-${index}`,
          class: index === active ? "active" : "",
          "aria-selected": index === active ? "true" : "false",
        },
        h("span", { class: "name" }, station.name),
        h(
          "span",
          { class: "meta" },
          `${flag(station.country)} ${station.kind === "bus" ? "car" : ""}`.trim(),
        ),
      );
      // pointerdown fires before the input loses focus.
      option.addEventListener("pointerdown", (event) => {
        event.preventDefault();
        choose(station);
      });
      list.append(option);
    });
    const missing = h("li", { class: "missing" }, "Arrêt absent de la liste…");
    missing.addEventListener("pointerdown", (event) => {
      event.preventDefault();
      close();
      void openStopDialog(input.value.trim()).then((station) => {
        if (station) choose(station);
      });
    });
    list.append(missing);
    list.hidden = false;
    input.setAttribute("aria-expanded", "true");
    input.setAttribute("aria-activedescendant", active >= 0 ? `${id}-opt-${active}` : "");
  };

  const search = (): void => {
    const query = input.value.trim();
    window.clearTimeout(timer);
    if (query.length < 2) {
      close();
      return;
    }
    timer = window.setTimeout(async () => {
      const current = ++requestId;
      try {
        const found = await api.searchStations(query);
        if (current !== requestId) return; // a newer search is on its way
        results = found;
        active = found.length > 0 ? 0 : -1;
        render();
      } catch {
        close();
      }
    }, 180);
  };

  input.addEventListener("input", () => {
    if (selected) {
      selected = null;
      element.classList.remove("chosen");
      onChange();
    }
    clear.hidden = input.value === "";
    search();
  });
  input.addEventListener("keydown", (event) => {
    if (list.hidden) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      active = Math.max(0, Math.min(results.length - 1, active + step));
      render();
    } else if (event.key === "Enter" && active >= 0) {
      event.preventDefault();
      choose(results[active]);
    } else if (event.key === "Escape") {
      close();
    }
  });
  input.addEventListener("blur", () => window.setTimeout(close, 150));
  input.addEventListener("focus", () => {
    if (!selected) input.select();
  });
  clear.addEventListener("click", () => {
    set(null);
    onChange();
    input.focus();
  });

  function set(station: Station | null): void {
    selected = station;
    input.value = station ? station.name : "";
    clear.hidden = input.value === "";
    element.classList.toggle("chosen", station !== null);
  }

  return {
    element,
    get: () => selected,
    set,
    focus: () => input.focus(),
  };
}
