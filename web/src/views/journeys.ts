// Journeys: list, and one journey with its trips (title and note editable).

import { api, ApiError, type Journey } from "../api";
import { errorBox, h, toast } from "../dom";
import { icon } from "../icons";
import { formatDate, formatDistance, formatPrice } from "../format";
import { go } from "../router";
import { journeyPhotos } from "./photos";
import { tripRows } from "./tripCard";

function journeyMeta(j: Journey): string {
  return [
    j.first_date && formatDate(j.first_date),
    `${j.trip_count} trajet${j.trip_count > 1 ? "s" : ""}`,
    j.trip_count > 0 && formatDistance(j.distance_km, j.estimated_distances > 0),
    j.price_cents !== null && formatPrice(j.price_cents),
  ]
    .filter(Boolean)
    .join(" · ");
}

export async function journeysView(root: HTMLElement): Promise<void> {
  const journeys = await api.journeys();
  const title = h("input", { type: "text", placeholder: "Titre (ex. Week-end à Lyon)", "aria-label": "Titre du voyage" });
  const error = h("div");
  const form = h(
    "form",
    { class: "inline new-journey" },
    title,
    h("button", { type: "submit", class: "primary" }, "Créer"),
  );
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    try {
      const journey = await api.createJourney({ title: title.value, started_on: null, note: null });
      go(`#/voyage/${journey.id}`);
    } catch (e) {
      error.replaceChildren(errorBox(e instanceof ApiError ? e.message : "Création impossible."));
    }
  });

  root.replaceChildren(
    h("header", { class: "page-header" }, h("h1", {}, "Voyages")),
    form,
    error,
    journeys.length === 0
      ? h(
          "p",
          { class: "empty" },
          "Un voyage regroupe plusieurs trajets : correspondances, aller-retour, week-end…",
        )
      : h(
          "div",
          { class: "journey-list" },
          ...journeys.map((j) =>
            h(
              "a",
              { class: "journey-card", href: `#/voyage/${j.id}` },
              h("span", { class: "title" }, j.title),
              h("span", { class: "meta" }, journeyMeta(j)),
            ),
          ),
        ),
  );
}

export async function journeyView(root: HTMLElement, id: number): Promise<void> {
  const [journey, trips, gallery] = await Promise.all([
    api.journey(id),
    api.trips(),
    journeyPhotos(id),
  ]);
  const own = trips.filter((t) => t.journey_id === id).reverse(); // chronological
  const error = h("div");

  const title = h("input", { id: "journey-title", type: "text", value: journey.title, required: true });
  const note = h("textarea", { id: "journey-note", rows: 3 }, journey.note ?? "");
  const save = h("button", { type: "submit", class: "primary" }, "Enregistrer");
  const form = h(
    "form",
    { class: "journey-form" },
    h("div", { class: "field" }, h("label", { for: "journey-title" }, "Titre"), title),
    h("div", { class: "field" }, h("label", { for: "journey-note" }, "Note"), note),
    h("div", { class: "actions" }, save),
  );
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    try {
      await api.updateJourney(id, { title: title.value, started_on: journey.started_on, note: note.value || null });
      toast("Voyage enregistré.");
      void journeyView(root, id);
    } catch (e) {
      error.replaceChildren(errorBox(e instanceof ApiError ? e.message : "Enregistrement impossible."));
    }
  });

  const remove = h("button", { type: "button", class: "danger" }, "Supprimer ce voyage");
  remove.addEventListener("click", async () => {
    if (!confirm(`Supprimer le voyage « ${journey.title} » ? Ses trajets sont conservés.`)) return;
    try {
      await api.deleteJourney(id);
      toast("Voyage supprimé, trajets conservés.");
      go("#/voyages");
    } catch (e) {
      error.replaceChildren(errorBox(e instanceof ApiError ? e.message : "Suppression impossible."));
    }
  });

  root.replaceChildren(
    h(
      "header",
      { class: "page-header" },
      h("a", { class: "back", href: "#/voyages" }, icon("back"), "Voyages"),
      h("h1", {}, journey.title),
      h("p", { class: "meta" }, journeyMeta(journey)),
    ),
    error,
    h(
      "div",
      { class: "trip-list" },
      own.length > 0 && tripRows(own),
      h("a", { class: "button", href: `#/nouveau?voyage=${id}` }, icon("plus"), "Ajouter un trajet à ce voyage"),
    ),
    gallery,
    form,
    h("div", { class: "secondary-actions" }, remove),
  );
}
