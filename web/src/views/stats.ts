// Statistics: big numbers, breakdown by family, kilometres over time.

import { api, type FamilyStats, type PeriodStats, type Stats } from "../api";
import { h } from "../dom";
import {
  flag,
  formatDistance,
  formatDuration,
  formatLongDuration,
  formatMonth,
  formatNumber,
  formatPrice,
  formatPricePerKm,
} from "../format";
import { badgesLink } from "./badges";
import { territoriesSection } from "./territories";
import { FAMILY_COLORS, FAMILY_LABELS } from "../map/style";

const EARTH_KM = 40_075;
const MONTH_INITIALS = ["J", "F", "M", "A", "M", "J", "J", "A", "S", "O", "N", "D"];

let year: number | undefined; // kept between visits

export async function statsView(root: HTMLElement): Promise<void> {
  let [stats, territories] = await Promise.all([api.stats({ year }), api.territories(year)]);
  if (year !== undefined && !stats.years.includes(year)) {
    year = undefined;
    [stats, territories] = await Promise.all([api.stats({}), api.territories()]);
  }

  const reload = async (next: number | undefined): Promise<void> => {
    year = next;
    await statsView(root);
  };

  const header = h("header", { class: "page-header stats-header" }, h("h1", {}, "Stats"));
  if (stats.trips === 0) {
    root.replaceChildren(
      header,
      h(
        "div",
        { class: "empty" },
        h("p", {}, "Les chiffres arriveront avec ton premier trajet."),
        h("a", { class: "button primary", href: "#/nouveau" }, "Noter un trajet"),
      ),
    );
    return;
  }

  const select = h(
    "select",
    { "aria-label": "Année" },
    h("option", { value: "" }, "Toutes"),
    ...stats.years.map((y) => h("option", { value: y }, String(y))),
  );
  select.value = year === undefined ? "" : String(year);
  select.addEventListener("change", () => {
    void reload(select.value ? Number(select.value) : undefined);
  });
  header.append(select);

  root.replaceChildren(header, badgesLink(), recapLinks(stats), figures(stats), families(stats), periods(stats, reload), territoriesSection(territories, stats.estimated_distances > 0));
}

/** The chosen year, or every year. */
function recapLinks(s: Stats): HTMLElement {
  if (year !== undefined) {
    return h(
      "a",
      { class: "card-link", href: `#/recap/${year}` },
      h("span", {}, `✦ Récap ${year}`),
      h("span", { class: "detail" }, "Ton année en lucioles"),
    );
  }
  return h(
    "div",
    { class: "card-link recap-years" },
    h("span", {}, "✦ Récaps"),
    h("span", { class: "chips" }, ...s.years.map((y) => h("a", { class: "chip", href: `#/recap/${y}` }, String(y)))),
  );
}

function plural(n: number, one: string, many: string): string {
  return n > 1 ? many : one;
}

function figures(s: Stats): HTMLElement {
  const tours = s.distance_km / EARTH_KM;
  const earth =
    tours >= 1
      ? `${tours.toLocaleString("fr-FR", { maximumFractionDigits: 1 })} ${plural(Math.floor(tours), "tour", "tours")} de la Terre`
      : `${Math.max(1, Math.round(tours * 100))} % du tour de la Terre`;
  const distanceDetail = [
    earth,
    s.estimated_distances > 0 &&
      `estimé pour ${s.estimated_distances} ${plural(s.estimated_distances, "trajet", "trajets")} sur ${s.trips}`,
  ]
    .filter(Boolean)
    .join(" · ");
  const estimated =
    s.estimated_trips === 0
      ? ""
      : s.estimated_trips === s.trips
        ? "durée estimée"
        : `estimé pour ${s.estimated_trips} ${plural(s.estimated_trips, "trajet", "trajets")} sur ${s.trips}`;
  const priced = [
    s.cents_per_km === null ? "" : formatPricePerKm(s.cents_per_km),
    s.priced_trips < s.trips ? `${s.priced_trips} ${plural(s.priced_trips, "prix connu", "prix connus")} sur ${s.trips}` : "",
  ]
    .filter(Boolean)
    .join(" · ");

  return h(
    "div",
    { class: "figures" },
    figure(formatDistance(s.distance_km, s.estimated_distances > 0), "parcourus", distanceDetail),
    figure(
      `${s.estimated_trips > 0 ? "≈ " : ""}${formatLongDuration(s.duration_minutes)}`,
      "à bord",
      estimated,
    ),
    figure(formatNumber(s.trips), plural(s.trips, "trajet", "trajets")),
    s.price_cents === null
      ? figure("—", "dépensés", "aucun prix noté")
      : figure(formatPrice(s.price_cents), "dépensés", priced),
    figure(formatNumber(s.stations), plural(s.stations, "gare", "gares")),
    figure(
      formatNumber(s.countries.length),
      "pays",
      s.countries.map((c) => flag(c)).join(" "),
    ),
  );
}

function figure(value: string, label: string, detail = ""): HTMLElement {
  return h(
    "div",
    { class: "figure" },
    h("span", { class: "value" }, value),
    h("span", { class: "label" }, label),
    detail !== "" && h("span", { class: "detail" }, detail),
  );
}

/** Estimates are rounded to the hour: no false precision. */
function familyDuration(f: FamilyStats): string {
  if (f.estimated_trips === 0) return formatDuration(f.duration_minutes);
  return `≈ ${Math.max(1, Math.round(f.duration_minutes / 60))} h`;
}

function families(s: Stats): HTMLElement {
  const max = Math.max(...s.families.map((f) => f.distance_km), 1);
  return h(
    "section",
    { class: "stats-section" },
    h("h2", {}, "Par famille"),
    h(
      "ul",
      { class: "family-bars" },
      ...s.families.map((f) => {
        const share = s.distance_km > 0 ? Math.round((f.distance_km / s.distance_km) * 100) : 0;
        return h(
          "li",
          { style: `--family:${FAMILY_COLORS[f.family]}` },
          h(
            "div",
            { class: "family-line" },
            h("span", {}, FAMILY_LABELS[f.family]),
            h("span", { class: "km" }, formatDistance(f.distance_km)),
          ),
          h("div", { class: "track" }, h("div", { class: "bar", style: `width:${(f.distance_km / max) * 100}%` })),
          h(
            "span",
            { class: "detail" },
            `${share} % des km · ${f.trips} ${plural(f.trips, "trajet", "trajets")} · ${familyDuration(f)}`,
          ),
        );
      }),
    ),
  );
}

function periods(s: Stats, reload: (year: number | undefined) => Promise<void>): HTMLElement {
  const byMonth = year !== undefined;
  const max = Math.max(...s.periods.map((p) => p.distance_km), 1);
  const name = (p: PeriodStats): string =>
    byMonth ? formatMonth(`${year}-${String(p.period).padStart(2, "0")}-01`) : String(p.period);
  const describe = (p: PeriodStats): string =>
    `${name(p)} : ${formatDistance(p.distance_km)}, ${p.trips} ${plural(p.trips, "trajet", "trajets")}`;
  const short = (p: PeriodStats): string => {
    if (byMonth) return MONTH_INITIALS[p.period - 1];
    return s.periods.length > 7 ? `’${String(p.period).slice(2)}` : String(p.period);
  };

  const best = s.periods.reduce((a, b) => (b.distance_km > a.distance_km ? b : a));
  const readout = h("p", { class: "readout", role: "status" }, describe(best));
  const columns = s.periods.map((p) => {
    const column = h(
      "button",
      {
        type: "button",
        class: "column",
        "aria-label": describe(p),
        disabled: !byMonth && p.trips === 0,
        onclick: () => {
          if (byMonth) show(p, column);
          else void reload(p.period);
        },
        onmouseenter: () => show(p, column),
        onfocus: () => show(p, column),
      },
      h(
        "span",
        { class: "plot" },
        h("span", { class: "bar", style: `height:${(p.distance_km / max) * 100}%` }),
      ),
      h("span", { class: "tick" }, short(p)),
    );
    column.classList.toggle("active", p === best);
    return column;
  });
  function show(p: PeriodStats, column: HTMLElement): void {
    readout.textContent = describe(p);
    for (const c of columns) c.classList.toggle("active", c === column);
  }

  return h(
    "section",
    { class: "stats-section" },
    h("h2", {}, byMonth ? `Kilomètres par mois en ${year}` : "Kilomètres par année"),
    readout,
    h("div", { class: "columns" }, ...columns),
    byMonth
      ? h(
          "button",
          { type: "button", class: "all-years", onclick: () => void reload(undefined) },
          "Voir toutes les années",
        )
      : h("p", { class: "detail" }, "Touche une année pour la détailler."),
  );
}
