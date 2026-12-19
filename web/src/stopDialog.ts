// Dialog to create a stop missing from the Trainline data (mostly bus stops).
// The position comes from an address search on OpenStreetMap (Nominatim), run on demand only:
// Nominatim forbids search-as-you-type and asks apps to identify themselves (Referer).

import { api, ApiError, type Mode, type Station } from "./api";
import { h } from "./dom";

interface Place {
  display_name: string;
  lat: string;
  lon: string;
}

async function searchPlaces(query: string): Promise<Place[]> {
  const url = new URL("https://nominatim.openstreetmap.org/search");
  url.search = new URLSearchParams({
    q: query,
    format: "jsonv2",
    limit: "5",
    "accept-language": "fr",
  }).toString();
  const response = await fetch(url, { referrerPolicy: "strict-origin" });
  if (!response.ok) throw new Error(`Nominatim ${response.status}`);
  return (await response.json()) as Place[];
}

export function openStopDialog(initialName: string): Promise<Station | null> {
  return new Promise((resolve) => {
    let position: { latitude: number; longitude: number } | null = null;
    let kind: Mode = "bus";

    const name = h("input", { id: "stop-name", type: "text", required: true, value: initialName });
    const address = h("input", {
      id: "stop-address",
      type: "search",
      placeholder: "Adresse, ville, gare routière…",
      value: initialName,
    });
    const places = h("ul", { class: "places" });
    const chosen = h("p", { class: "hint" }, "Choisis un lieu dans les résultats.");
    const error = h("p", { class: "error-box", role: "alert", hidden: true });
    const save = h("button", { type: "submit", class: "primary", disabled: true }, "Créer l'arrêt");

    const kinds = h(
      "div",
      { class: "segmented", role: "radiogroup", "aria-label": "Type d'arrêt" },
      ...(["bus", "train"] as Mode[]).map((value) =>
        h(
          "button",
          {
            type: "button",
            role: "radio",
            "aria-checked": value === kind ? "true" : "false",
            onclick: (event: Event) => {
              kind = value;
              for (const b of kinds.querySelectorAll("button")) b.setAttribute("aria-checked", "false");
              (event.currentTarget as HTMLElement).setAttribute("aria-checked", "true");
            },
          },
          value === "bus" ? "Arrêt de car" : "Gare",
        ),
      ),
    );

    const runSearch = async (): Promise<void> => {
      const query = address.value.trim();
      if (query.length < 3) return;
      places.replaceChildren(h("li", { class: "hint" }, "Recherche…"));
      try {
        const found = await searchPlaces(query);
        places.replaceChildren(
          ...(found.length === 0 ? [h("li", { class: "hint" }, "Aucun lieu trouvé.")] : []),
          ...found.map((place) =>
            h(
              "li",
              {},
              h(
                "button",
                {
                  type: "button",
                  onclick: (event: Event) => {
                    position = { latitude: Number(place.lat), longitude: Number(place.lon) };
                    for (const b of places.querySelectorAll("button")) b.classList.remove("active");
                    (event.currentTarget as HTMLElement).classList.add("active");
                    chosen.textContent = `Position : ${position.latitude.toFixed(5)}, ${position.longitude.toFixed(5)}`;
                    save.disabled = false;
                  },
                },
                place.display_name,
              ),
            ),
          ),
        );
      } catch {
        places.replaceChildren(h("li", { class: "hint" }, "Recherche d'adresse indisponible."));
      }
    };

    const searchButton = h("button", { type: "button", onclick: () => void runSearch() }, "Chercher");
    address.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        void runSearch();
      }
    });

    const form = h(
      "form",
      { method: "dialog" },
      h("h2", {}, "Nouvel arrêt"),
      h("div", { class: "field" }, h("label", { for: "stop-name" }, "Nom"), name),
      kinds,
      h(
        "div",
        { class: "field" },
        h("label", { for: "stop-address" }, "Où est-il ?"),
        h("div", { class: "inline" }, address, searchButton),
      ),
      places,
      chosen,
      error,
      h(
        "p",
        { class: "credit" },
        "Recherche d'adresse : © contributeurs OpenStreetMap (Nominatim).",
      ),
      h(
        "div",
        { class: "actions" },
        h("button", { type: "button", onclick: () => finish(null) }, "Annuler"),
        save,
      ),
    );

    const dialog = h("dialog", { class: "sheet" }, form);

    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      if (!position) return;
      save.disabled = true;
      error.hidden = true;
      try {
        const station = await api.createStation({ name: name.value, kind, ...position });
        finish(station);
      } catch (e) {
        error.textContent = e instanceof ApiError ? e.message : "Impossible de créer l'arrêt.";
        error.hidden = false;
        save.disabled = false;
      }
    });
    dialog.addEventListener("cancel", () => finish(null));

    function finish(station: Station | null): void {
      dialog.close();
      dialog.remove();
      resolve(station);
    }

    document.body.append(dialog);
    dialog.showModal();
    if (initialName.length >= 3) void runSearch();
  });
}
