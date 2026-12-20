// New trip / edit trip: one screen, made to be filled in a few gestures on a phone.

import { api, ApiError, type Journey, type Mode, type Trip, type TripInput } from "../api";
import { errorBox, h, toast } from "../dom";
import { icon } from "../icons";
import { formatDistance, formatDuration, parseDistance, parsePrice, priceInput, todayIso } from "../format";
import { go } from "../router";
import { stationPicker } from "../stationPicker";
import { trackInfo } from "../tracks";
import { trainSearch } from "../trainSearch";
import { tripPhotos } from "./photos";

const TYPES: Record<Mode, string[]> = {
  train: ["TGV INOUI", "Ouigo", "TER", "Intercités", "Nuit", "Eurostar", "Lyria", "ICE", "Étranger"],
  bus: ["FlixBus", "BlaBlaCar Bus", "Car régional", "Autre car"],
};
const NEW_JOURNEY = "new";

/** Minutes between two "HH:MM" on the same day (negative: arrival the next day). */
function minutesBetween(from: string, to: string): number {
  const [fh, fm] = from.split(":").map(Number);
  const [th, tm] = to.split(":").map(Number);
  return th * 60 + tm - (fh * 60 + fm);
}

export async function tripFormView(
  root: HTMLElement,
  options: { tripId?: number; nextOf?: number; importId?: number },
): Promise<void> {
  const editing = options.tripId !== undefined;
  const [trip, previous, journeys, imported] = await Promise.all([
    editing ? api.trip(options.tripId as number) : Promise.resolve(null),
    options.nextOf ? api.trip(options.nextOf).catch(() => null) : Promise.resolve(null),
    api.journeys(),
    options.importId ? api.import(options.importId) : Promise.resolve(null),
  ]);
  const proposal = imported?.proposal ?? null;

  let mode: Mode = trip?.mode ?? proposal?.mode ?? previous?.mode ?? "train";
  let trainType: string | null = trip?.train_type ?? proposal?.train_type ?? previous?.train_type ?? null;
  // Once the user picks the mode, stations no longer change it.
  let modeChosen = editing || proposal !== null;

  /** The saved trip: its distance is right as long as the stations do not change. */
  let known = trip;

  const error = h("div");
  const onStationChange = (): void => {
    const picked = [from.get(), to.get()].filter((s) => s !== null);
    if (!modeChosen && picked.some((s) => s.kind === "bus") && mode !== "bus") {
      mode = "bus";
      trainType = null;
      renderMode();
    }
    updateSummary();
  };
  const from = stationPicker("Départ", () => {
    forgetRun();
    onStationChange();
  });
  const to = stationPicker("Arrivée", () => onStationChange());

  const swap = h(
    "button",
    { type: "button", class: "swap", "aria-label": "Inverser départ et arrivée" },
    icon("swap"),
  );
  swap.addEventListener("click", () => {
    const a = from.get();
    from.set(to.get());
    to.set(a);
    forgetRun();
    updateSummary();
  });

  const date = h("input", { id: "date", type: "date", required: true, value: todayIso() });
  const departure = h("input", { id: "departure", type: "time" });
  const arrival = h("input", { id: "arrival", type: "time" });
  const unknownTimes = h("input", { id: "unknown-times", type: "checkbox" });
  const nextDay = h("p", { class: "hint", hidden: true }, "Arrivée le lendemain.");
  const times = h(
    "div",
    { class: "row" },
    h("div", { class: "field" }, h("label", { for: "departure" }, "Départ à"), departure),
    h("div", { class: "field" }, h("label", { for: "arrival" }, "Arrivée à"), arrival),
  );

  const modeSwitch = h("div", { class: "segmented", role: "radiogroup", "aria-label": "Mode" });
  const chips = h("div", { class: "chips", role: "radiogroup", "aria-label": "Type" });

  const number = h("input", { id: "number", type: "text", inputmode: "numeric", autocomplete: "off" });
  const price = h("input", {
    id: "price",
    type: "text",
    inputmode: "decimal",
    autocomplete: "off",
    placeholder: "0,00",
  });
  const operator = h("input", { id: "operator", type: "text", autocomplete: "off" });
  const distance = h("input", {
    id: "distance",
    type: "text",
    inputmode: "decimal",
    autocomplete: "off",
    placeholder: "calculée",
  });
  const note = h("textarea", { id: "note", rows: 3 });

  const journeySelect = h(
    "select",
    { id: "journey" },
    h("option", { value: "" }, "Aucun"),
    ...journeys.map((j: Journey) => h("option", { value: String(j.id) }, j.title)),
    h("option", { value: NEW_JOURNEY }, "Nouveau voyage…"),
  );
  const journeyTitle = h("input", {
    id: "journey-title",
    type: "text",
    placeholder: "Titre du voyage (ex. Week-end à Lyon)",
    hidden: true,
  });
  journeySelect.addEventListener("change", () => {
    journeyTitle.hidden = journeySelect.value !== NEW_JOURNEY;
    if (!journeyTitle.hidden) journeyTitle.focus();
  });

  // Run found by number, whose track is sent with the trip.
  let trackRef: string | null = null;
  const search = trainSearch(
    () => ({ from: from.get(), to: to.get(), date: date.value, number: number.value, mode }),
    (run, stop) => {
      trackRef = run.track_ref;
      number.value = run.number;
      operator.value = run.operator ?? operator.value;
      trainType = run.train_type ?? trainType;
      unknownTimes.checked = false;
      departure.value = run.departure_time;
      if (stop) {
        arrival.value = stop.arrival_time ?? "";
        to.set(stop.station);
        if (!stop.station) toast("Gare inconnue de Lucioles : choisis l'arrivée à la main.");
      }
      renderMode();
      updateTimes();
    },
  );
  // Another train: what was found no longer applies.
  const forgetRun = (): void => {
    trackRef = null;
    search.clear();
  };
  number.addEventListener("input", forgetRun);
  date.addEventListener("input", forgetRun);

  const summary = h("p", { class: "summary" });
  const save = h("button", { type: "submit", class: "primary big" }, editing ? "Enregistrer" : "Ajouter le trajet");

  // --- Mode and type chips ---
  const renderMode = (): void => {
    modeSwitch.replaceChildren(
      ...(["train", "bus"] as Mode[]).map((value) =>
        h(
          "button",
          {
            type: "button",
            role: "radio",
            "aria-checked": value === mode ? "true" : "false",
            onclick: () => {
              modeChosen = true;
              if (mode === value) return;
              mode = value;
              trainType = null;
              forgetRun();
              renderMode();
            },
          },
          icon(value),
          value === "train" ? "Train" : "Car",
        ),
      ),
    );
    const types = [...TYPES[mode]];
    if (trainType && !types.includes(trainType)) types.push(trainType);
    chips.replaceChildren(
      ...types.map((value) =>
        h(
          "button",
          {
            type: "button",
            role: "radio",
            class: "chip",
            "aria-checked": value === trainType ? "true" : "false",
            onclick: () => {
              trainType = trainType === value ? null : value;
              renderMode();
            },
          },
          value,
        ),
      ),
    );
  };

  // --- Times ---
  const updateTimes = (): void => {
    times.hidden = unknownTimes.checked;
    const shift =
      !unknownTimes.checked && departure.value && arrival.value
        ? minutesBetween(departure.value, arrival.value)
        : 0;
    nextDay.hidden = shift >= 0;
    updateSummary();
  };
  unknownTimes.addEventListener("change", updateTimes);
  departure.addEventListener("input", updateTimes);
  arrival.addEventListener("input", updateTimes);

  function updateSummary(): void {
    const a = from.get();
    const b = to.get();
    const parts: string[] = [];
    if (known && a?.id === known.from_station_id && b?.id === known.to_station_id && mode === known.mode) {
      parts.push(formatDistance(known.distance_km, known.distance_estimated));
    } else if (a && b && a.id !== b.id) {
      // Great circle: the real distance is computed once the trip is saved.
      const rad = Math.PI / 180;
      const dLat = (b.latitude - a.latitude) * rad;
      const dLon = (b.longitude - a.longitude) * rad;
      const s =
        Math.sin(dLat / 2) ** 2 +
        Math.cos(a.latitude * rad) * Math.cos(b.latitude * rad) * Math.sin(dLon / 2) ** 2;
      parts.push(`${formatDistance(2 * 6371 * Math.asin(Math.sqrt(s)))} à vol d'oiseau`);
    }
    if (!unknownTimes.checked && departure.value && arrival.value && a?.time_zone === b?.time_zone) {
      let minutes = minutesBetween(departure.value, arrival.value);
      if (minutes < 0) minutes += 24 * 60;
      parts.push(formatDuration(minutes));
    }
    summary.textContent = parts.join(" · ");
  }

  // --- Prefill ---
  const prefill = trip ?? proposal;
  if (prefill) {
    const [a, b] = await Promise.all([
      api.station(prefill.from_station_id),
      api.station(prefill.to_station_id),
    ]);
    from.set(a);
    to.set(b);
    date.value = prefill.departure_date;
    unknownTimes.checked = prefill.departure_time === null;
    departure.value = prefill.departure_time?.slice(0, 5) ?? "";
    arrival.value = prefill.arrival_time?.slice(0, 5) ?? "";
    number.value = prefill.number ?? "";
    price.value = priceInput(prefill.price_cents);
    operator.value = prefill.operator ?? "";
    note.value = prefill.note ?? "";
    distance.value = prefill.distance_manual_km?.toLocaleString("fr-FR", { useGrouping: false }) ?? "";
    const journeyId = trip ? trip.journey_id : imported?.journey_id;
    if (journeyId) {
      journeySelect.value = String(journeyId);
    } else if (imported?.journey_title) {
      journeySelect.value = NEW_JOURNEY;
      journeyTitle.value = imported.journey_title;
      journeyTitle.hidden = false;
    }
  } else if (previous) {
    // "Next trip": leave from where the previous one arrived, same day and journey.
    from.set(await api.station(previous.to_station_id));
    date.value = previous.arrival_date ?? previous.departure_date;
    journeySelect.value = previous.journey_id ? String(previous.journey_id) : "";
  } else {
    const journeyParam = new URLSearchParams(location.hash.split("?")[1] ?? "").get("voyage");
    if (journeyParam) journeySelect.value = journeyParam;
  }
  renderMode();
  updateTimes();

  // --- Save ---
  const form = h(
    "form",
    { class: "trip-form", novalidate: true },
    error,
    modeSwitch,
    h("div", { class: "stations" }, from.element, swap, to.element),
    h("div", { class: "field" }, h("label", { for: "date" }, "Date"), date),
    h(
      "div",
      { class: "field" },
      h("label", { for: "number" }, "Numéro (facultatif)"),
      h("div", { class: "number-search" }, number, search.button),
    ),
    search.results,
    times,
    nextDay,
    h("label", { class: "check", for: "unknown-times" }, unknownTimes, "Horaires inconnus"),
    h("div", { class: "field" }, h("span", { class: "label" }, "Type"), chips),
    h("div", { class: "field" }, h("label", { for: "price" }, "Prix payé (€)"), price),
    h(
      "div",
      { class: "field" },
      h("label", { for: "journey" }, "Voyage"),
      journeySelect,
      journeyTitle,
    ),
    h("div", { class: "field" }, h("label", { for: "note" }, "Note"), note),
    h(
      "details",
      { class: "more" },
      h("summary", {}, "Plus de détails"),
      h("div", { class: "field" }, h("label", { for: "operator" }, "Opérateur"), operator),
      h("div", { class: "field" }, h("label", { for: "distance" }, "Distance (km), si tu la connais mieux"), distance),
    ),
    summary,
    h("div", { class: "actions" }, save),
  );

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    error.replaceChildren();
    const fail = (message: string): void => {
      error.replaceChildren(errorBox(message));
      error.scrollIntoView({ behavior: "smooth", block: "center" });
    };
    const a = from.get();
    const b = to.get();
    if (!a || !b) return fail("Choisis les gares de départ et d'arrivée dans les suggestions.");
    if (!date.value) return fail("Indique la date du trajet.");
    const cents = parsePrice(price.value);
    if (cents === "invalid") return fail("Prix invalide : écris par exemple 45,90.");
    const km = parseDistance(distance.value);
    if (km === "invalid") return fail("Distance invalide : écris par exemple 748.");
    if (!unknownTimes.checked && !departure.value && arrival.value) {
      return fail("Une heure d'arrivée demande aussi l'heure de départ.");
    }

    save.disabled = true;
    try {
      let journeyId: number | null = journeySelect.value ? Number(journeySelect.value) : null;
      if (journeySelect.value === NEW_JOURNEY) {
        const title = journeyTitle.value.trim();
        if (!title) {
          save.disabled = false;
          return fail("Donne un titre au nouveau voyage.");
        }
        journeyId = (await api.createJourney({ title, started_on: date.value, note: null })).id;
      }
      const input: TripInput = {
        journey_id: journeyId,
        from_station_id: a.id,
        to_station_id: b.id,
        departure_date: date.value,
        departure_time: unknownTimes.checked || !departure.value ? null : departure.value,
        arrival_time: unknownTimes.checked || !arrival.value ? null : arrival.value,
        mode,
        train_type: trainType,
        operator: operator.value || null,
        number: number.value || null,
        price_cents: cents,
        note: note.value || null,
        track_ref: trackRef,
        distance_manual_km: km,
      };
      const saved: Trip = editing
        ? await api.updateTrip(options.tripId as number, input)
        : imported
          ? await api.acceptImport(imported.id, input)
          : await api.createTrip(input);
      if (editing) {
        toast("Trajet enregistré.");
        history.back();
      } else if (imported) {
        toast(`${saved.from_name} → ${saved.to_name} ajouté.`);
        go("#/a-valider");
      } else {
        toast(`${saved.from_name} → ${saved.to_name} ajouté.`, {
          label: "Trajet suivant",
          run: () => go(`#/nouveau?suite=${saved.id}`),
        });
        go("#/journal");
      }
    } catch (e) {
      save.disabled = false;
      fail(e instanceof ApiError ? e.message : "Enregistrement impossible.");
    }
  });

  const header = h(
    "header",
    { class: "page-header" },
    h("h1", {}, editing ? "Modifier le trajet" : imported ? "Corriger le trajet" : previous ? "Trajet suivant" : "Nouveau trajet"),
  );
  const children: Node[] = [header, form];
  if (imported?.warning) children.splice(1, 0, h("p", { class: "import-warning" }, imported.warning));

  if (editing && trip) {
    const gallery = await tripPhotos(trip.id);
    const track = trackInfo(trip, (found) => {
      known = found;
      updateSummary();
    });
    children.splice(1, 0, gallery.element);
    children.push(track);
    const remove = h("button", { type: "button", class: "danger" }, "Supprimer ce trajet");
    remove.addEventListener("click", async () => {
      const count = gallery.count();
      const withPhotos = count === 0 ? "" : count === 1 ? " et sa photo" : ` et ses ${count} photos`;
      if (!confirm(`Supprimer le trajet ${trip.from_name} → ${trip.to_name}${withPhotos} ? C'est définitif.`)) return;
      try {
        await api.deleteTrip(trip.id);
        toast("Trajet supprimé.");
        go("#/journal");
      } catch (e) {
        error.replaceChildren(errorBox(e instanceof ApiError ? e.message : "Suppression impossible."));
      }
    });
    const next = h(
      "button",
      { type: "button", onclick: () => go(`#/nouveau?suite=${trip.id}`) },
      "Ajouter le trajet suivant",
    );
    const share = h("button", { type: "button" }, "Créer une image à partager");
    share.addEventListener("click", async () => {
      // Loaded on demand; the saved trip, not what is being typed.
      const [{ openShareDialog }, { tripContent }] = await Promise.all([
        import("../night/shareDialog"),
        import("../night/shareContents"),
      ]);
      await openShareDialog(async () => tripContent(await api.trip(trip.id)));
    });
    children.push(h("div", { class: "secondary-actions" }, next, share, remove));
  }

  root.replaceChildren(...children);
  // The view is attached to the page right after this function returns.
  window.setTimeout(() => {
    if (!prefill && !previous) from.focus();
    else if (previous) to.focus();
  }, 0);
}
