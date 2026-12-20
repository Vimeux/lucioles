// One trip in a list: a line of the timetable, with its price aligned on the right.

import { thumbUrl, type Trip } from "../api";
import { h } from "../dom";
import { flag, formatDayMonth, formatDistance, formatDuration, formatPrice } from "../format";
import { icon } from "../icons";
import { FAMILY_COLORS } from "../map/style";

/** Flags only for stations abroad: in France they say nothing. */
function place(name: string, country: string | null): string {
  return country === "FR" ? name : `${name}\u00a0${flag(country)}`.trim();
}

/** `showDate` is false when the trip above left on the same day. */
export function tripCard(trip: Trip, showDate = true): HTMLElement {
  const times =
    trip.departure_time && trip.arrival_time
      ? `${trip.departure_time} – ${trip.arrival_time}`
      : (trip.departure_time ?? "");
  const kind = [trip.train_type ?? (trip.mode === "bus" ? "Car" : "Train"), trip.number].filter(Boolean).join(" ");
  const meta = [
    kind,
    times,
    formatDuration(trip.duration_minutes),
    formatDistance(trip.distance_km, trip.distance_estimated),
  ]
    .filter(Boolean)
    .map((part) => part.replace(/ /g, "\u00a0")) // a figure never leaves its unit
    .join(", ");
  const date = formatDayMonth(trip.departure_date);
  return h(
    "a",
    {
      class: "trip-card",
      href: `#/trajet/${trip.id}`,
      style: `--family:${FAMILY_COLORS[trip.family] ?? FAMILY_COLORS.regional}`,
    },
    h("span", { class: showDate ? "day" : "day same" }, date),
    h(
      "span",
      { class: "what" },
      h("span", { class: "from" }, place(trip.from_name, trip.from_country)),
      h("span", { class: "to" }, icon("arrow"), h("span", { class: "sr-only" }, "vers "), place(trip.to_name, trip.to_country)),
      h("span", { class: "meta" }, h("span", { class: "dot", "aria-hidden": "true" }), meta),
    ),
    h("span", { class: "price" }, trip.price_cents === null ? "" : formatPrice(trip.price_cents)),
    trip.cover_photo &&
      h(
        "span",
        { class: "cover" },
        h("img", { src: thumbUrl(trip.cover_photo), alt: "", loading: "lazy", decoding: "async" }),
        h(
          "span",
          { class: "count", "aria-label": `${trip.photo_count} photo${trip.photo_count > 1 ? "s" : ""}` },
          String(trip.photo_count),
        ),
      ),
  );
}

/** Trips one after the other, the date written once a day. */
export function tripRows(trips: Trip[]): HTMLElement {
  return h(
    "div",
    { class: "trip-rows" },
    ...trips.map((t, i) => tripCard(t, trips[i - 1]?.departure_date !== t.departure_date)),
  );
}
