// "Lucioles" base map: a night with barely visible coasts and borders, no roads.
// Vector tiles: OpenFreeMap (OpenStreetMap data, OpenMapTiles schema), no key needed.

import type { StyleSpecification } from "maplibre-gl";

export const COLORS = {
  land: "#0b1226",
  water: "#060b1a",
  coast: "rgba(120, 140, 190, 0.22)",
  border: "rgba(141, 151, 179, 0.28)",
  label: "rgba(160, 172, 205, 0.55)",
  labelHalo: "rgba(6, 10, 24, 0.9)",
};

/** Hue per family (see services/map.rs). */
export const FAMILY_COLORS: Record<string, string> = {
  high_speed: "#f6d365",
  regional: "#ff9f43",
  night: "#ff6b8b",
  bus: "#b8e07a",
};

/** Visited countries and regions: the green of a firefly at rest, under the trips. */
export const TERRITORY_COLOR = "#8fd694";

export const FAMILY_LABELS: Record<string, string> = {
  high_speed: "Grande vitesse",
  regional: "Régional",
  night: "Nuit",
  bus: "Car",
};

export function baseStyle(): StyleSpecification {
  return {
    version: 8,
    glyphs: "https://tiles.openfreemap.org/fonts/{fontstack}/{range}.pbf",
    sources: {
      osm: {
        type: "vector",
        url: "https://tiles.openfreemap.org/planet",
        attribution:
          '<a href="https://openfreemap.org" target="_blank" rel="noopener">OpenFreeMap</a> · ' +
          '© <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener">contributeurs OpenStreetMap</a>',
      },
    },
    layers: [
      { id: "background", type: "background", paint: { "background-color": COLORS.land } },
      {
        id: "water",
        type: "fill",
        source: "osm",
        "source-layer": "water",
        filter: ["!=", ["get", "brunnel"], "tunnel"],
        paint: { "fill-color": COLORS.water, "fill-antialias": true },
      },
      {
        id: "coast",
        type: "line",
        source: "osm",
        "source-layer": "water",
        filter: ["==", ["get", "class"], "ocean"],
        paint: {
          "line-color": COLORS.coast,
          "line-width": ["interpolate", ["linear"], ["zoom"], 3, 0.4, 8, 0.9],
        },
      },
      {
        id: "lakes-outline",
        type: "line",
        source: "osm",
        "source-layer": "water",
        filter: ["==", ["get", "class"], "lake"],
        minzoom: 6,
        paint: { "line-color": COLORS.coast, "line-width": 0.5 },
      },
      {
        id: "borders",
        type: "line",
        source: "osm",
        "source-layer": "boundary",
        filter: [
          "all",
          ["==", ["get", "admin_level"], 2],
          ["!=", ["get", "maritime"], 1],
          ["!", ["has", "claimed_by"]],
        ],
        layout: { "line-join": "round" },
        paint: {
          "line-color": COLORS.border,
          "line-width": ["interpolate", ["linear"], ["zoom"], 3, 0.5, 8, 1.2],
          "line-dasharray": [3, 2],
        },
      },
      {
        id: "regions",
        type: "line",
        source: "osm",
        "source-layer": "boundary",
        filter: ["all", ["==", ["get", "admin_level"], 4], ["!=", ["get", "maritime"], 1]],
        minzoom: 6,
        paint: { "line-color": "rgba(141, 151, 179, 0.12)", "line-width": 0.6 },
      },
      {
        id: "cities",
        type: "symbol",
        source: "osm",
        "source-layer": "place",
        filter: ["==", ["get", "class"], "city"],
        minzoom: 4.5,
        layout: {
          "text-field": ["coalesce", ["get", "name:fr"], ["get", "name"]],
          "text-font": ["Noto Sans Regular"],
          "text-size": ["interpolate", ["linear"], ["zoom"], 4.5, 10, 9, 13],
          "text-letter-spacing": 0.05,
          "text-max-width": 8,
          "symbol-sort-key": ["get", "rank"],
        },
        paint: {
          "text-color": COLORS.label,
          "text-halo-color": COLORS.labelHalo,
          "text-halo-width": 1.2,
        },
      },
      {
        id: "towns",
        type: "symbol",
        source: "osm",
        "source-layer": "place",
        filter: ["==", ["get", "class"], "town"],
        minzoom: 8,
        layout: {
          "text-field": ["coalesce", ["get", "name:fr"], ["get", "name"]],
          "text-font": ["Noto Sans Regular"],
          "text-size": 11,
        },
        paint: {
          "text-color": "rgba(160, 172, 205, 0.4)",
          "text-halo-color": COLORS.labelHalo,
          "text-halo-width": 1,
        },
      },
    ],
  };
}
