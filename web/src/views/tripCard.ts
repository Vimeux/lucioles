// One trip in a list.

import { thumbUrl, type Trip } from "../api";
import { h } from "../dom";
import { flag, formatDay, formatDistance, formatDuration, formatPrice } from "../format";

export function tripCard(trip: Trip, showJourney = true): HTMLElement {
  const times =
    trip.departure_time && trip.arrival_time
      ? `${trip.departure_time} → ${trip.arrival_time}`
      : (trip.departure_time ?? "");
  const kind = [trip.train_type ?? (trip.mode === "bus" ? "Car" : "Train"), trip.number]
    .filter(Boolean)
    .join(" ");
  const meta = [times, formatDuration(trip.duration_minutes), formatDistance(trip.distance_km, trip.distance_estimated)]
    .filter(Boolean)
    .join(" · ");
  return h(
    "a",
    { class: `trip-card mode-${trip.mode}${trip.cover_photo ? " with-photo" : ""}`, href: `#/trajet/${trip.id}` },
    h("span", { class: "day" }, formatDay(trip.departure_date)),
    h(
      "span",
      { class: "route" },
      h("span", {}, `${trip.from_name} ${flag(trip.from_country)}`.trim()),
      h("span", { class: "arrow", "aria-hidden": "true" }, "→"),
      h("span", {}, `${trip.to_name} ${flag(trip.to_country)}`.trim()),
    ),
    h("span", { class: "meta" }, meta),
    h(
      "span",
      { class: "tags" },
      h("span", { class: "type" }, kind),
      showJourney && trip.journey_title && h("span", { class: "journey" }, trip.journey_title),
      trip.price_cents !== null && h("span", { class: "price" }, formatPrice(trip.price_cents)),
    ),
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
