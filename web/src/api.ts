// Typed access to the Lucioles API.

export type Mode = "train" | "bus";

export interface Station {
  id: number;
  name: string;
  country: string | null;
  kind: Mode;
  time_zone: string | null;
  latitude: number;
  longitude: number;
  source: string;
}

export interface Trip {
  id: number;
  journey_id: number | null;
  journey_title: string | null;
  from_station_id: number;
  from_name: string;
  from_country: string | null;
  to_station_id: number;
  to_name: string;
  to_country: string | null;
  departure_date: string;
  departure_time: string | null;
  arrival_date: string | null;
  arrival_time: string | null;
  duration_minutes: number | null;
  mode: Mode;
  train_type: string | null;
  operator: string | null;
  number: string | null;
  price_cents: number | null;
  distance_km: number | null;
  /** Neither a real track nor a typed distance. */
  distance_estimated: boolean;
  distance_manual_km: number | null;
  track_source: string;
  track_searched: boolean;
  note: string | null;
  photo_count: number;
  cover_photo: string | null;
  family: string;
}

export interface Photo {
  id: number;
  trip_id: number;
  file: string;
  caption: string | null;
  /** Local time at the departure station: "2025-07-20T18:30". */
  taken_at: string | null;
  width: number;
  height: number;
}

export const photoUrl = (file: string): string => `/api/photos/files/${file}`;
export const thumbUrl = (file: string): string => photoUrl(file.replace(/\.jpg$/, "-thumb.jpg"));

export interface TripInput {
  journey_id: number | null;
  from_station_id: number;
  to_station_id: number;
  departure_date: string;
  departure_time: string | null;
  arrival_date?: string | null;
  arrival_time: string | null;
  mode: Mode;
  train_type: string | null;
  operator: string | null;
  number: string | null;
  price_cents: number | null;
  note: string | null;
  /** `track_ref` of the run found by number: the trip gets its real track. */
  track_ref?: string | null;
  /** Distance typed by the user. */
  distance_manual_km: number | null;
}

export interface RunStop {
  name: string;
  /** Local time at this stop. */
  arrival_time: string | null;
  station: Station | null;
}

export interface Run {
  track_ref: string;
  name: string;
  number: string;
  operator: string | null;
  train_type: string | null;
  departure_time: string;
  stops: RunStop[];
}

export interface TrainSearchResult {
  timetable_date: string;
  /** The date is too old: current timetable, same weekday. */
  approximate: boolean;
  runs: Run[];
}

export interface Journey {
  id: number;
  title: string;
  started_on: string | null;
  note: string | null;
  trip_count: number;
  distance_km: number;
  estimated_distances: number;
  price_cents: number | null;
  first_date: string | null;
}

/** A trip read from a ticket mail, waiting to be accepted. */
export interface Import {
  id: number;
  source: string;
  status: string;
  proposal: TripInput & { arrival_date: string | null };
  from_name: string;
  from_country: string | null;
  to_name: string;
  to_country: string | null;
  journey_title: string | null;
  /** Journey that already has this title. */
  journey_id: number | null;
  warning: string | null;
  duplicate_trip_id: number | null;
}

export interface JourneyInput {
  title: string;
  started_on: string | null;
  note: string | null;
}

export interface FamilyStats {
  family: string;
  trips: number;
  distance_km: number;
  duration_minutes: number;
  estimated_trips: number;
}

export interface PeriodStats {
  /** Year, or month (1 to 12) when a year is chosen. */
  period: number;
  trips: number;
  distance_km: number;
}

export interface Stats {
  trips: number;
  distance_km: number;
  estimated_distances: number;
  duration_minutes: number;
  estimated_trips: number;
  price_cents: number | null;
  priced_trips: number;
  cents_per_km: number | null;
  stations: number;
  countries: string[];
  families: FamilyStats[];
  periods: PeriodStats[];
  years: number[];
}

/** A country or a region: visited (got on or off there) or only crossed. */
export interface Territory {
  kind: "country" | "region";
  code: string;
  country: string;
  name: string;
  visited: boolean;
  distance_km: number;
  trips: number;
}

export interface Territories {
  countries: Territory[];
  regions: Territory[];
  french_regions: number;
}

export interface Badge {
  code: string;
  title: string;
  description: string;
  progress: number;
  target: number;
  unlocked_on: string | null;
  /** The trip that lit it. */
  trip_id: number | null;
  /** Lit, and not looked at yet. */
  fresh: boolean;
}

/** A trip that stands out in a year. */
export interface Highlight {
  id: number;
  from_name: string;
  from_country: string | null;
  to_name: string;
  to_country: string | null;
  departure_date: string;
  distance_km: number | null;
  distance_estimated: boolean;
  duration_minutes: number | null;
}

export interface Recap {
  year: number;
  /** The year is not over yet. */
  ongoing: boolean;
  stats: Stats;
  previous_km: number | null;
  countries: { code: string; name: string; first_time: boolean }[];
  regions: number;
  farthest: Highlight | null;
  longest: Highlight | null;
  station: { name: string; country: string | null; visits: number } | null;
  line: { a: string; b: string; trips: number } | null;
  badges: Badge[];
}

export interface Status {
  version: string;
  postgis: string;
  stations: number;
  stations_train: number;
  stations_bus: number;
  countries: number;
  trips: number;
}

export class ApiError extends Error {}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  // A FormData sets its own Content-Type (multipart boundary).
  const json = body !== undefined && !(body instanceof FormData);
  let response: Response;
  try {
    response = await fetch(`/api${path}`, {
      method,
      headers: !json ? undefined : { "Content-Type": "application/json" },
      body: json ? JSON.stringify(body) : (body as FormData | undefined),
    });
  } catch {
    throw new ApiError("Serveur injoignable. Tailscale est-il actif ?");
  }
  if (response.status === 204) return undefined as T;
  const text = await response.text();
  let data: unknown = null;
  try {
    data = text ? JSON.parse(text) : null;
  } catch {
    // Non-JSON error (e.g. malformed request rejected by the server).
  }
  if (!response.ok) {
    const message =
      data && typeof data === "object" && "error" in data
        ? String((data as { error: unknown }).error)
        : `Erreur ${response.status}.`;
    throw new ApiError(message);
  }
  return data as T;
}

export const api = {
  status: () => request<Status>("GET", "/status"),
  stats: (filter: { year?: number; mode?: Mode }) => {
    const params = new URLSearchParams();
    if (filter.year !== undefined) params.set("year", String(filter.year));
    if (filter.mode) params.set("mode", filter.mode);
    return request<Stats>("GET", `/stats?${params}`);
  },
  recap: (year: number) => request<Recap>("GET", `/recaps/${year}`),
  badges: () => request<Badge[]>("GET", "/badges"),
  badgesSeen: () => request<void>("POST", "/badges/seen"),
  territories: (year?: number) =>
    request<Territories>("GET", `/territories${year === undefined ? "" : `?year=${year}`}`),
  searchStations: (q: string) =>
    request<Station[]>("GET", `/stations?q=${encodeURIComponent(q)}&limit=8`),
  station: (id: number) => request<Station>("GET", `/stations/${id}`),
  createStation: (input: { name: string; kind: Mode; latitude: number; longitude: number }) =>
    request<Station>("POST", "/stations", input),
  trains: (query: { station_id: number; date: string; number: string; mode: Mode }) =>
    request<TrainSearchResult>(
      "GET",
      `/trains?${new URLSearchParams({ ...query, station_id: String(query.station_id) })}`,
    ),
  trips: () => request<Trip[]>("GET", "/trips"),
  trip: (id: number) => request<Trip>("GET", `/trips/${id}`),
  createTrip: (input: TripInput) => request<Trip>("POST", "/trips", input),
  updateTrip: (id: number, input: TripInput) => request<Trip>("PUT", `/trips/${id}`, input),
  findTrack: (id: number) => request<Trip>("POST", `/trips/${id}/track`),
  deleteTrip: (id: number) => request<void>("DELETE", `/trips/${id}`),
  tripPhotos: (id: number) => request<Photo[]>("GET", `/trips/${id}/photos`),
  journeyPhotos: (id: number) => request<Photo[]>("GET", `/journeys/${id}/photos`),
  addPhoto: (
    tripId: number,
    photo: { uploadId: string; image: Blob; thumb: Blob; takenAt: string | null },
  ) => {
    const form = new FormData();
    form.set("upload_id", photo.uploadId);
    if (photo.takenAt) form.set("taken_at", photo.takenAt);
    form.set("image", photo.image, "image.jpg");
    form.set("thumb", photo.thumb, "thumb.jpg");
    return request<Photo>("POST", `/trips/${tripId}/photos`, form);
  },
  updatePhoto: (id: number, input: { caption: string | null }) =>
    request<Photo>("PUT", `/photos/${id}`, input),
  deletePhoto: (id: number) => request<void>("DELETE", `/photos/${id}`),
  imports: () => request<Import[]>("GET", "/imports"),
  import: (id: number) => request<Import>("GET", `/imports/${id}`),
  /** Without `input`, the trip is saved as proposed. */
  acceptImport: (id: number, input?: TripInput) => request<Trip>("POST", `/imports/${id}/accept`, input),
  ignoreImport: (id: number) => request<void>("POST", `/imports/${id}/ignore`),
  restoreImport: (id: number) => request<void>("POST", `/imports/${id}/restore`),
  journeys: () => request<Journey[]>("GET", "/journeys"),
  journey: (id: number) => request<Journey>("GET", `/journeys/${id}`),
  createJourney: (input: JourneyInput) => request<Journey>("POST", "/journeys", input),
  updateJourney: (id: number, input: JourneyInput) =>
    request<Journey>("PUT", `/journeys/${id}`, input),
  deleteJourney: (id: number) => request<void>("DELETE", `/journeys/${id}`),
};
