// What each shared image says. Prices are left out on purpose.

import { api, type Recap, type Trip } from "../api";
import { formatDate, formatDistance, formatDuration, formatLongDuration, formatNumber } from "../format";
import { loadNight, type NightData } from "./nightMap";
import type { ShareContent } from "./shareImage";

const trips = (n: number): [string, string] => [formatNumber(n), n > 1 ? "trajets" : "trajet"];

/** The whole map, or one year of it. */
export async function mapContent(year: string): Promise<ShareContent> {
  const only = year ? Number(year) : undefined;
  const [night, stats, territories] = await Promise.all([
    loadNight((t) => t.date.startsWith(year)),
    api.stats({ year: only }),
    api.territories(only),
  ]);
  return {
    kicker: year ? "Mes trajets en train et en car" : "Tous mes trajets en train et en car",
    title: year || "Ma carte de nuit",
    figures: [
      [formatDistance(stats.distance_km, stats.estimated_distances > 0), "parcourus"],
      trips(stats.trips),
      [formatNumber(territories.countries.filter((c) => c.visited).length), "pays"],
    ],
    night,
    name: year ? `lucioles-${year}` : "lucioles-carte",
  };
}

export async function tripContent(trip: Trip): Promise<ShareContent> {
  const duration = formatDuration(trip.duration_minutes);
  const kind = [trip.train_type ?? (trip.mode === "bus" ? "Car" : "Train"), trip.number].filter(Boolean).join(" ");
  return {
    kicker: formatDate(trip.departure_date),
    title: `${trip.from_name} → ${trip.to_name}`,
    figures: [
      [formatDistance(trip.distance_km, trip.distance_estimated), "parcourus"],
      ...(duration ? [[duration, "à bord"] as [string, string]] : []),
      [kind, trip.mode === "bus" ? "en car" : "en train"],
    ],
    night: await loadNight((t) => t.id === trip.id),
    name: `lucioles-trajet-${trip.departure_date}`,
  };
}

export function recapContent(recap: Recap, night: NightData): ShareContent {
  const { stats } = recap;
  return {
    kicker: recap.ongoing ? "Mon année jusqu'ici, en lucioles" : "Mon année en lucioles",
    title: String(recap.year),
    figures: [
      [formatDistance(stats.distance_km, stats.estimated_distances > 0), "parcourus"],
      [`${stats.estimated_trips > 0 ? "≈ " : ""}${formatLongDuration(stats.duration_minutes)}`, "à bord"],
      trips(stats.trips),
      [formatNumber(recap.countries.length), "pays"],
    ],
    night,
    name: `lucioles-recap-${recap.year}`,
  };
}
