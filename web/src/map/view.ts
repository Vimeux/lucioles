// The map: every trip as a glowing line on a night map, stations twinkling.
// The map is created once and kept between visits (WebGL context, tiles already loaded).

import {
  AttributionControl,
  LngLatBounds,
  Map as MapLibreMap,
  Popup,
  setWorkerUrl,
  type ExpressionSpecification,
  type GeoJSONSource,
  type LngLat,
  type MapGeoJSONFeature,
} from "maplibre-gl";
import "maplibre-gl/dist/maplibre-gl.css";
import workerUrl from "maplibre-gl/dist/maplibre-gl-worker.mjs?url";

import { h, toast } from "../dom";
import { flag, formatDate, formatDistance, formatNumber } from "../format";
import { icon, type IconName } from "../icons";
import { mapContent } from "../night/shareContents";
import { openShareDialog } from "../night/shareDialog";
import { baseStyle, FAMILY_COLORS, FAMILY_LABELS, TERRITORY_COLOR } from "./style";

setWorkerUrl(workerUrl);

interface TripProps {
  id: number;
  from_id: number;
  to_id: number;
  family: string;
  mode: string;
  train_type: string | null;
  number: string | null;
  date: string;
  from: string;
  to: string;
  pair_count: number;
  km: number;
  km_estimated: boolean;
}

interface StationProps {
  id: number;
  name: string;
  kind: string;
  visits: number;
  first_date: string;
  phase: number;
}

type Feature<P> = GeoJSON.Feature<GeoJSON.Geometry, P>;

interface TerritoryProps {
  name: string;
  country: string;
  /** Trips that stopped there, or only crossed it. */
  visited_by: number[];
  crossed_by: number[];
}

interface MapData {
  trips: GeoJSON.FeatureCollection<GeoJSON.LineString, TripProps>;
  stations: GeoJSON.FeatureCollection<GeoJSON.Point, StationProps>;
}

const EMPTY: GeoJSON.FeatureCollection = { type: "FeatureCollection", features: [] };
const FRANCE = new LngLatBounds([-5, 42], [9, 51.2]);
const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

const familyColor: ExpressionSpecification = [
  "match",
  ["get", "family"],
  ...Object.entries(FAMILY_COLORS).flat(),
  FAMILY_COLORS.regional,
] as unknown as ExpressionSpecification;

/** Widths follow the zoom: fine threads over Europe, full glow over a region. */
const byZoom = (value: (scale: number) => ExpressionSpecification | number): ExpressionSpecification => [
  "interpolate",
  ["linear"],
  ["zoom"],
  3,
  value(0.5),
  6,
  value(1),
  10,
  value(1.4),
];

/** More trips on the same pair of stations: wider, brighter line. */
const byCount = (one: number, many: number): ExpressionSpecification => [
  "interpolate",
  ["linear"],
  ["get", "pair_count"],
  1,
  one,
  6,
  many,
];

// --- State kept between visits ---
let map: MapLibreMap | null = null;
let container: HTMLElement | null = null;
let ready: Promise<void> | null = null;
let layersReady = false;
let data: MapData | null = null;
let territories: GeoJSON.FeatureCollection<GeoJSON.Geometry, TerritoryProps> | null = null;
let showTerritories = false;
let animated = false;
let twinkleFrame = 0;
let animationFrame = 0;
const filters: { year: string; families: Set<string> } = {
  year: "",
  families: new Set(Object.keys(FAMILY_COLORS)),
};

function createMap(): Promise<void> {
  container = h("div", { class: "map-canvas" });
  map = new MapLibreMap({
    container,
    style: baseStyle(),
    bounds: FRANCE,
    fitBoundsOptions: { padding: 24 },
    attributionControl: false,
    dragRotate: false,
    pitchWithRotate: false,
    maxZoom: 13,
    minZoom: 2,
    renderWorldCopies: false,
  });
  map.touchZoomRotate.disableRotation();
  map.addControl(new AttributionControl({ compact: true }), "bottom-left");

  const m = map;
  return new Promise((resolve) => {
    m.on("load", () => {
      m.addSource("trips", { type: "geojson", data: EMPTY });
      m.addSource("flash", { type: "geojson", data: EMPTY });
      m.addSource("stations", { type: "geojson", data: EMPTY });

      // Visited regions glow under the trips; regions only crossed stay pale.
      m.addSource("territories", { type: "geojson", data: EMPTY });
      const lit = (visited: number, crossed: number): ExpressionSpecification => [
        "case",
        ["get", "visited"],
        visited,
        crossed,
      ];
      m.addLayer({
        id: "territories-fill",
        type: "fill",
        source: "territories",
        paint: { "fill-color": TERRITORY_COLOR, "fill-opacity": lit(0.32, 0.09) },
      });
      m.addLayer({
        id: "territories-line",
        type: "line",
        source: "territories",
        layout: { "line-join": "round" },
        paint: { "line-color": TERRITORY_COLOR, "line-width": 0.8, "line-opacity": lit(0.55, 0.2) },
      });

      // Halo under the line, then the bright core.
      m.addLayer({
        id: "trips-halo",
        type: "line",
        source: "trips",
        layout: { "line-cap": "round", "line-join": "round" },
        paint: {
          "line-color": familyColor,
          "line-width": byZoom((s) => byCount(7 * s, 16 * s)),
          "line-blur": byZoom((s) => byCount(5 * s, 10 * s)),
          "line-opacity": byCount(0.25, 0.5),
        },
      });
      m.addLayer({
        id: "trips-core",
        type: "line",
        source: "trips",
        layout: { "line-cap": "round", "line-join": "round" },
        paint: {
          "line-color": familyColor,
          "line-width": byZoom((s) => byCount(0.4 + 0.9 * s, 0.4 + 2.8 * s)),
          "line-opacity": byCount(0.8, 1),
        },
      });
      // Flash of the trip that has just lit up.
      m.addLayer({
        id: "flash",
        type: "line",
        source: "flash",
        layout: { "line-cap": "round", "line-join": "round" },
        paint: {
          "line-color": "#fff6d6",
          "line-width": byZoom((s) => 10 * s),
          "line-blur": byZoom((s) => 6 * s),
          "line-opacity": 0,
        },
      });
      // Stations: a soft glow per twinkling rhythm, then a small bright dot.
      for (const phase of [0, 1, 2]) {
        m.addLayer({
          id: `stations-glow-${phase}`,
          type: "circle",
          source: "stations",
          filter: ["==", ["get", "phase"], phase],
          paint: {
            "circle-color": "#f6d365",
            "circle-radius": byZoom((s) => ["interpolate", ["linear"], ["get", "visits"], 1, 7 * s, 20, 14 * s]),
            "circle-blur": 1,
            "circle-opacity": 0.35,
          },
        });
      }
      m.addLayer({
        id: "stations-dot",
        type: "circle",
        source: "stations",
        paint: {
          "circle-color": "#fff3c4",
          "circle-radius": byZoom((s) => ["interpolate", ["linear"], ["get", "visits"], 1, 0.6 + 1.2 * s, 20, 0.6 + 2.9 * s]),
          "circle-opacity": 0.95,
        },
      });

      layersReady = true;
      m.on("click", (event) => showPopup(event.point.x, event.point.y, event.lngLat));
      for (const layer of ["trips-halo", "stations-dot"]) {
        m.on("mouseenter", layer, () => (m.getCanvas().style.cursor = "pointer"));
        m.on("mouseleave", layer, () => (m.getCanvas().style.cursor = ""));
      }
      resolve();
    });
  });
}

// --- Popups ---
let popup: Popup | null = null;

function showPopup(x: number, y: number, lngLat: LngLat): void {
  if (!map) return;
  // Closest first: a narrow box around the finger, widened only when it finds nothing.
  const query = (layers: string[]): MapGeoJSONFeature[] => {
    for (const r of [5, 14]) {
      const found = map?.queryRenderedFeatures(
        [
          [x - r, y - r],
          [x + r, y + r],
        ],
        { layers },
      );
      if (found && found.length > 0) return found;
    }
    return [];
  };
  const stations = query(["stations-dot", "stations-glow-0", "stations-glow-1", "stations-glow-2"]);
  const trips = stations.length > 0 ? [] : query(["trips-core", "trips-halo"]);
  popup?.remove();
  const region = showTerritories
    ? map.queryRenderedFeatures([x, y], { layers: ["territories-fill"] })[0]?.properties
    : undefined;
  if (stations.length === 0 && trips.length === 0 && !region) return;

  const content = h("div", { class: "map-popup" });
  if (stations.length > 0) {
    const s = stations[0].properties as StationProps;
    content.append(
      h("strong", {}, s.name),
      h(
        "span",
        { class: "meta" },
        `${s.visits} passage${s.visits > 1 ? "s" : ""} · depuis le ${formatDate(s.first_date)}`,
      ),
    );
  } else if (trips.length === 0 && region) {
    content.append(
      h("strong", {}, `${region.name} ${flag(String(region.country))}`.trim()),
      h("span", { class: "meta" }, region.visited ? "Visité" : "Seulement traversé"),
    );
  } else {
    const seen = new Set<number>();
    const unique: TripProps[] = [];
    for (const f of trips) {
      const p = f.properties as TripProps;
      if (!seen.has(p.id)) {
        seen.add(p.id);
        unique.push(p);
      }
    }
    unique.sort((a, b) => b.date.localeCompare(a.date));
    const list = h("ul");
    for (const p of unique.slice(0, 6)) {
      list.append(
        h(
          "li",
          {},
          h(
            "a",
            { href: `#/trajet/${p.id}` },
            h("span", { class: "dot", style: `background:${FAMILY_COLORS[p.family] ?? FAMILY_COLORS.regional}` }),
            h("span", { class: "route" }, `${p.from} → ${p.to}`),
            h(
              "span",
              { class: "meta" },
              [formatDate(p.date), [p.train_type, p.number].filter(Boolean).join(" ")]
                .filter(Boolean)
                .join(" · "),
            ),
          ),
        ),
      );
    }
    if (unique.length > 6) list.append(h("li", { class: "meta" }, `et ${unique.length - 6} autres…`));
    content.append(list);
  }
  popup = new Popup({ closeButton: false, maxWidth: "280px", offset: 8, className: "lucioles-popup" })
    .setLngLat(lngLat)
    .setDOMContent(content)
    .addTo(map);
}

// --- Filters ---
function visibleTrips(): Feature<TripProps>[] {
  if (!data) return [];
  return data.trips.features.filter(
    (f) =>
      (!filters.year || f.properties.date.startsWith(filters.year)) &&
      filters.families.has(f.properties.family),
  );
}

/** Stations at either end of the given trips. */
function stationsOf(trips: Feature<TripProps>[]): Feature<StationProps>[] {
  if (!data) return [];
  const ids = new Set(trips.flatMap((t) => [t.properties.from_id, t.properties.to_id]));
  return data.stations.features.filter((s) => ids.has(s.properties.id));
}

function fit(trips: Feature<TripProps>[], animate: boolean): void {
  if (!map) return;
  if (trips.length === 0) {
    map.fitBounds(FRANCE, { padding: 24, animate });
    return;
  }
  const bounds = new LngLatBounds();
  for (const t of trips) {
    for (const c of (t.geometry as GeoJSON.LineString).coordinates) bounds.extend(c as [number, number]);
  }
  // As close as the screen allows: the overlay above, the counter and the tabs below.
  const side = window.innerWidth < 600 ? 18 : 48;
  map.fitBounds(bounds, {
    padding: { top: 130, bottom: 150, left: side, right: side },
    maxZoom: 9,
    animate,
    duration: animate ? 800 : 0,
  });
}

function setSource(id: string, features: GeoJSON.Feature[]): void {
  (map?.getSource(id) as GeoJSONSource | undefined)?.setData({ type: "FeatureCollection", features });
}

/** Regions touched by the trips currently shown. */
function drawTerritories(trips: Feature<TripProps>[]): void {
  if (!showTerritories || !territories) return setSource("territories", []);
  const ids = new Set(trips.map((t) => t.properties.id));
  setSource(
    "territories",
    territories.features.flatMap((f) => {
      const visited = f.properties.visited_by.some((id) => ids.has(id));
      if (!visited && !f.properties.crossed_by.some((id) => ids.has(id))) return [];
      const { name, country } = f.properties;
      return [{ ...f, properties: { name, country, visited } }];
    }),
  );
}

async function loadTerritories(): Promise<void> {
  const response = await fetch("/api/territories/map");
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  territories = (await response.json()) as typeof territories;
}

// --- Counter: kilometres and trips on the map, climbing as the trips light up ---
const counterKm = h("span", { class: "km" });
const counterTrips = h("span", { class: "trips" });
const counter = h("a", { class: "map-counter", href: "#/stats" }, counterKm, counterTrips);

function count(trips: Feature<TripProps>[]): void {
  const km = trips.reduce((sum, t) => sum + t.properties.km, 0);
  counterKm.textContent = formatDistance(km, trips.some((t) => t.properties.km_estimated));
  counterTrips.textContent = `${formatNumber(trips.length)} trajet${trips.length > 1 ? "s" : ""}`;
}

function showAll(): void {
  cancelAnimationFrame(animationFrame);
  popup?.remove();
  const trips = visibleTrips();
  setSource("trips", trips);
  setSource("stations", stationsOf(trips));
  setSource("flash", []);
  drawTerritories(trips);
  count(trips);
}

// --- Signature effect: trips light up one by one, in chronological order ---
function lightUp(): void {
  if (!map) return;
  cancelAnimationFrame(animationFrame);
  const trips = visibleTrips();
  if (reduceMotion || trips.length === 0) {
    showAll();
    return;
  }
  const total = Math.min(6000, Math.max(1500, trips.length * 220));
  const step = total / trips.length;
  const start = performance.now() + 400;
  let lit = 0;
  setSource("trips", []);
  setSource("stations", []);
  drawTerritories([]);
  count([]);

  const frame = (now: number): void => {
    if (!map) return;
    const elapsed = now - start;
    const target = Math.min(trips.length, Math.max(0, Math.floor(elapsed / step) + 1));
    if (target > lit) {
      lit = target;
      const shown = trips.slice(0, lit);
      setSource("trips", shown);
      setSource("stations", stationsOf(shown));
      drawTerritories(shown);
      count(shown);
      setSource("flash", [trips[lit - 1]]);
    }
    // The flash fades over 700 ms after each new trip.
    const sinceLast = elapsed - (lit - 1) * step;
    map.setPaintProperty("flash", "line-opacity", lit > 0 ? Math.max(0, 0.9 * (1 - sinceLast / 700)) : 0);
    if (lit < trips.length || sinceLast < 700) {
      animationFrame = requestAnimationFrame(frame);
    } else {
      setSource("flash", []);
    }
  };
  animationFrame = requestAnimationFrame(frame);
}

// --- Twinkling stations (three rhythms, ~15 updates per second) ---
function startTwinkle(): void {
  if (reduceMotion || twinkleFrame || !layersReady) return;
  let last = 0;
  const loop = (now: number): void => {
    twinkleFrame = requestAnimationFrame(loop);
    if (!map || now - last < 66) return;
    last = now;
    for (const phase of [0, 1, 2]) {
      const wave = Math.sin(now / (900 + phase * 370) + phase * 2.1);
      map.setPaintProperty(`stations-glow-${phase}`, "circle-opacity", 0.22 + 0.22 * (wave + 1) / 2);
    }
  };
  twinkleFrame = requestAnimationFrame(loop);
}

function stopTwinkle(): void {
  cancelAnimationFrame(twinkleFrame);
  twinkleFrame = 0;
}

document.addEventListener("visibilitychange", () => {
  if (document.hidden) stopTwinkle();
  else if (container?.isConnected) startTwinkle();
});

// --- The view ---
export async function mapView(root: HTMLElement): Promise<void> {
  if (!map) ready = createMap();
  const response = await fetch("/api/map");
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  data = (await response.json()) as MapData;
  territories = null; // trips may have changed
  if (showTerritories) await loadTerritories();

  const years = [...new Set(data.trips.features.map((f) => f.properties.date.slice(0, 4)))].reverse();
  if (filters.year && !years.includes(filters.year)) filters.year = "";
  const present = new Set(data.trips.features.map((f) => f.properties.family));

  const yearSelect = h(
    "select",
    { "aria-label": "Année" },
    h("option", { value: "" }, "Toutes"),
    ...years.map((y) => h("option", { value: y }, y)),
  );
  yearSelect.value = filters.year;
  yearSelect.addEventListener("change", () => {
    filters.year = yearSelect.value;
    showAll();
    fit(visibleTrips(), true);
  });

  const legend = h("div", { class: "legend", role: "group", "aria-label": "Familles" });
  for (const [family, label] of Object.entries(FAMILY_LABELS)) {
    if (!present.has(family)) continue;
    const button = h(
      "button",
      {
        type: "button",
        "aria-pressed": filters.families.has(family) ? "true" : "false",
        style: `--family:${FAMILY_COLORS[family]}`,
      },
      h("span", { class: "dot", "aria-hidden": "true" }),
      label,
    );
    button.addEventListener("click", () => {
      if (filters.families.has(family)) filters.families.delete(family);
      else filters.families.add(family);
      button.setAttribute("aria-pressed", filters.families.has(family) ? "true" : "false");
      showAll();
    });
    legend.append(button);
  }

  // Within reach of the thumb, above the tabs.
  const tool = (name: IconName, label: string): HTMLButtonElement =>
    h("button", { type: "button", class: "map-tool", "aria-label": label, title: label }, icon(name));

  const territoryButton = tool("territories", "Pays et régions visités");
  territoryButton.setAttribute("aria-pressed", showTerritories ? "true" : "false");
  territoryButton.addEventListener("click", async () => {
    showTerritories = !showTerritories;
    territoryButton.setAttribute("aria-pressed", showTerritories ? "true" : "false");
    try {
      if (showTerritories && !territories) await loadTerritories();
    } catch {
      showTerritories = false;
      territoryButton.setAttribute("aria-pressed", "false");
      toast("Territoires indisponibles pour l'instant.");
    }
    showAll();
  });

  const replay = tool("replay", "Rallumer les trajets");
  replay.addEventListener("click", () => {
    fit(visibleTrips(), true);
    lightUp();
  });

  const share = tool("share", "Créer une image à partager");
  share.addEventListener("click", () => void openShareDialog(() => mapContent(filters.year)));

  const total = data.trips.features.length;
  const overlay = h(
    "div",
    { class: "map-overlay" },
    h(
      "div",
      { class: "map-top" },
      h("h1", { class: "brand" }, "Lucioles"),
      total > 0 && yearSelect,
    ),
    total > 0 && legend,
  );
  const bottom = h("div", { class: "map-bottom" }, counter, h("div", { class: "map-tools" }, territoryButton, replay, share));
  const empty =
    total === 0 &&
    h(
      "div",
      { class: "map-empty" },
      h("p", {}, "La nuit attend ses premières lucioles."),
      h("a", { class: "button primary", href: "#/nouveau" }, "Noter un trajet"),
    );

  root.classList.add("map-view");
  root.replaceChildren(container as HTMLElement, overlay, empty || bottom);
  count(animated ? visibleTrips() : []);

  // Once the view is in the page: size the canvas, then draw.
  window.setTimeout(async () => {
    await ready;
    if (!map) return;
    map.resize();
    const trips = visibleTrips();
    if (!animated) {
      animated = true;
      fit(trips, false);
      // Wait for the base map to be drawn, so the lighting up is seen on a finished night.
      const m = map;
      const timeout = window.setTimeout(lightUp, 2500);
      m.once("idle", () => {
        window.clearTimeout(timeout);
        lightUp();
      });
    } else {
      showAll();
    }
    startTwinkle();
  }, 0);
}

/** Called when leaving the map: stop animations (the map itself is kept). */
export function leaveMap(): void {
  stopTwinkle();
  cancelAnimationFrame(animationFrame);
  popup?.remove();
}
