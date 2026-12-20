// Journal: every trip, most recent first, grouped by journey (or by month), filtered by year and mode.

import { api, type Mode, type Trip } from "../api";
import { h } from "../dom";
import { formatDistance, formatMonth, formatNumber, formatPrice } from "../format";
import { missingTracks } from "../tracks";
import { freshBadges } from "./badges";
import { importsBanner } from "./imports";
import { tripRows } from "./tripCard";

const filters: { year: string; mode: Mode | "" } = { year: "", mode: "" };

export async function journalView(root: HTMLElement): Promise<void> {
  const [allTrips, waiting] = await Promise.all([api.trips(), api.imports()]);
  let trips = allTrips;
  const years = [...new Set(trips.map((t) => t.departure_date.slice(0, 4)))];
  if (filters.year && !years.includes(filters.year)) filters.year = "";

  const list = h("div", { class: "trip-list" });
  const totals = h("div", { class: "totals" });

  const yearSelect = h(
    "select",
    { "aria-label": "Année" },
    h("option", { value: "" }, "Toutes"),
    ...years.map((y) => h("option", { value: y }, y)),
  );
  yearSelect.value = filters.year;
  yearSelect.addEventListener("change", () => {
    filters.year = yearSelect.value;
    render();
  });

  const modes = h("div", { class: "segmented small", role: "radiogroup", "aria-label": "Mode" });
  const renderModes = (): void => {
    modes.replaceChildren(
      ...(
        [
          ["", "Tous"],
          ["train", "Train"],
          ["bus", "Car"],
        ] as [Mode | "", string][]
      ).map(([value, label]) =>
        h(
          "button",
          {
            type: "button",
            role: "radio",
            "aria-checked": filters.mode === value ? "true" : "false",
            onclick: () => {
              filters.mode = value;
              renderModes();
              render();
            },
          },
          label,
        ),
      ),
    );
  };

  // Same totals as the Stats screen: added up by the server only.
  let totalsId = 0;
  async function renderTotals(): Promise<void> {
    const current = ++totalsId;
    const stats = await api.stats({
      year: filters.year ? Number(filters.year) : undefined,
      mode: filters.mode || undefined,
    });
    if (current !== totalsId) return; // the filters changed meanwhile
    totals.replaceChildren(
      stat(formatNumber(stats.trips), stats.trips > 1 ? "trajets" : "trajet"),
      stat(formatDistance(stats.distance_km, stats.estimated_distances > 0), "parcourus"),
      stat(stats.price_cents === null ? "—" : formatPrice(stats.price_cents), "dépensés"),
    );
  }

  function render(): void {
    const shown = trips.filter(
      (t) =>
        (!filters.year || t.departure_date.startsWith(filters.year)) &&
        (!filters.mode || t.mode === filters.mode),
    );
    void renderTotals().catch(() => totals.replaceChildren());

    if (shown.length === 0) {
      list.replaceChildren(
        h(
          "div",
          { class: "empty" },
          h("p", {}, trips.length === 0 ? "Aucun trajet pour l'instant." : "Aucun trajet avec ces filtres."),
          trips.length === 0 && h("a", { class: "button primary", href: "#/nouveau" }, "Noter un premier trajet"),
        ),
      );
      return;
    }
    const groups = new Map<string, Trip[]>();
    for (const trip of shown) {
      const key = trip.journey_id === null ? trip.departure_date.slice(0, 7) : `journey-${trip.journey_id}`;
      const group = groups.get(key);
      if (group) group.push(trip);
      else groups.set(key, [trip]);
    }
    list.replaceChildren(...[...groups.values()].map(group));
  }

  renderModes();
  render();
  root.replaceChildren(
    h("header", { class: "page-header" }, h("h1", { class: "brand" }, "Lucioles")),
    importsBanner(waiting.length) ?? "",
    freshBadges(),
    totals,
    h("div", { class: "filters" }, yearSelect, modes),
    missingTracks(trips, (current) => {
      trips = current;
      render();
    }),
    list,
    h(
      "p",
      { class: "credit" },
      "Gares : ",
      h("a", { href: "https://github.com/trainline-eu/stations" }, "base open data de Trainline"),
      ", licence ODbL. Horaires et tracés : ",
      h("a", { href: "https://transitous.org/sources/" }, "Transitous et ses sources"),
      ".",
    ),
  );
}

function stat(value: string, label: string): HTMLElement {
  return h("div", { class: "stat" }, h("span", { class: "value" }, value), h("span", { class: "label" }, label));
}

/** The trips of one journey, or those of a month that belong to none, with their totals. */
function group(trips: Trip[]): HTMLElement {
  const [first] = trips;
  const prices = trips.flatMap((t) => (t.price_cents === null ? [] : [t.price_cents]));
  const km = trips.reduce((sum, t) => sum + (t.distance_km ?? 0), 0);
  const detail = [
    `${trips.length} trajet${trips.length > 1 ? "s" : ""}`,
    formatDistance(km, trips.some((t) => t.distance_estimated)),
  ].join(", ");
  return h(
    "section",
    { class: "trip-group" },
    h(
      "header",
      {},
      h(
        "h2",
        {},
        first.journey_id === null
          ? formatMonth(`${first.departure_date.slice(0, 7)}-01`)
          : h("a", { href: `#/voyage/${first.journey_id}` }, first.journey_title ?? "Voyage"),
      ),
      h("span", { class: "detail" }, detail),
      prices.length > 0 && h("span", { class: "price" }, formatPrice(prices.reduce((a, b) => a + b, 0))),
    ),
    tripRows(trips),
  );
}
