// Countries and regions on the Stats screen: kilometres per country, regions as chips.

import type { Territories, Territory } from "../api";
import { h } from "../dom";
import { flag, formatDistance } from "../format";

const visitedCount = (list: Territory[]): number => list.filter((t) => t.visited).length;

function chips(regions: Territory[]): HTMLElement {
  return h(
    "ul",
    { class: "region-chips" },
    ...regions.map((r) =>
      h(
        "li",
        r.visited ? {} : { class: "crossed", title: "Seulement traversée" },
        r.name,
        !r.visited && h("span", { class: "sr-only" }, " (seulement traversée)"),
      ),
    ),
  );
}

export function territoriesSection({ countries, regions, french_regions }: Territories, estimated: boolean): HTMLElement {
  const max = Math.max(...countries.map((c) => c.distance_km), 1);
  const french = regions.filter((r) => r.country === "FR");
  const abroad = countries
    .filter((c) => c.code !== "FR")
    .map((c) => ({ country: c, regions: regions.filter((r) => r.country === c.code && r.code !== c.code) }))
    .filter((group) => group.regions.length > 0);
  const abroadCount = abroad.reduce((n, group) => n + visitedCount(group.regions), 0);

  return h(
    "section",
    { class: "stats-section territories" },
    h("h2", {}, "Pays et régions"),
    h(
      "ul",
      { class: "family-bars territory-list" },
      ...countries.map((c) =>
        h(
          "li",
          c.visited ? {} : { class: "crossed" },
          h(
            "div",
            { class: "family-line" },
            h("span", {}, `${flag(c.code)} ${c.name}`.trim()),
            h("span", { class: "km" }, formatDistance(c.distance_km, estimated)),
          ),
          h("div", { class: "track" }, h("div", { class: "bar", style: `width:${(c.distance_km / max) * 100}%` })),
          h("span", { class: "detail" }, `${c.trips} trajet${c.trips > 1 ? "s" : ""}${c.visited ? "" : " · seulement traversé"}`),
        ),
      ),
    ),
    french.length > 0 && h("h2", {}, `Régions françaises : ${visitedCount(french)} sur ${french_regions}`),
    french.length > 0 && chips(french),
    abroad.length > 0 &&
      h(
        "details",
        {},
        h("summary", {}, `Régions à l'étranger : ${abroadCount} visitée${abroadCount > 1 ? "s" : ""}`),
        ...abroad.map((group) =>
          h("div", {}, h("p", { class: "detail" }, `${flag(group.country.code)} ${group.country.name}`.trim()), chips(group.regions)),
        ),
      ),
    h("p", { class: "detail" }, "En pointillé ou pâle : seulement traversé. Contours : Natural Earth."),
  );
}
