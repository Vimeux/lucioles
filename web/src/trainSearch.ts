// Search by train number: button, then the stops of the train ("where did you get off?").

import { api, ApiError, type Mode, type Run, type RunStop, type Station } from "./api";
import { errorBox, h } from "./dom";

interface Context {
  from: Station | null;
  to: Station | null;
  date: string;
  number: string;
  mode: Mode;
}

export interface TrainSearch {
  button: HTMLButtonElement;
  results: HTMLElement;
  clear(): void;
}

const weekday = (iso: string): string =>
  new Date(`${iso}T12:00:00`).toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long" });

export function trainSearch(
  context: () => Context,
  /** `stop` is null until the user says where they got off. */
  apply: (run: Run, stop: RunStop | null) => void,
): TrainSearch {
  const button = h("button", { type: "button", class: "search-train" }, "Rechercher");
  const results = h("div", { class: "train-results", role: "status" });
  let request = 0;

  const clear = (): void => {
    request++;
    results.replaceChildren();
  };

  const showRun = (run: Run, arrivalId: number | null): HTMLElement => {
    const items = run.stops.map((stop) => {
      const item = h(
        "button",
        {
          type: "button",
          class: "stop",
          "aria-pressed": arrivalId !== null && stop.station?.id === arrivalId ? "true" : "false",
          onclick: () => {
            for (const other of items) other.setAttribute("aria-pressed", other === item ? "true" : "false");
            apply(run, stop);
          },
        },
        h("span", { class: "time" }, stop.arrival_time ?? "—"),
        h("span", {}, stop.station?.name ?? stop.name),
      );
      return item;
    });
    return h(
      "section",
      { class: "run" },
      h("strong", {}, `${run.name} · départ ${run.departure_time}`),
      h("p", { class: "question" }, "Où es-tu descendu ?"),
      h("div", { class: "stops" }, ...items),
    );
  };

  button.addEventListener("click", async () => {
    const { from, to, date, number, mode } = context();
    const missing = [!from && "la gare de départ", !date && "la date", !number.trim() && "le numéro"].filter(
      (part) => typeof part === "string",
    );
    if (!from || missing.length > 0) {
      results.replaceChildren(errorBox(`Pour chercher, indique ${missing.join(", ").replace(/, ([^,]*)$/, " et $1")}.`));
      return;
    }
    const mine = ++request;
    button.disabled = true;
    results.replaceChildren(h("p", { class: "searching" }, "Recherche en cours…"));
    try {
      const found = await api.trains({ station_id: from.id, date, number: number.trim(), mode });
      if (mine !== request) return; // the form changed meanwhile
      if (found.runs.length === 0) {
        results.replaceChildren(
          h(
            "p",
            { class: "not-found" },
            `Aucun ${mode === "bus" ? "car" : "train"} ${number.trim()} au départ de ${from.name}. ` +
              "Vérifie le numéro, ou remplis la suite à la main.",
          ),
        );
        return;
      }
      results.replaceChildren(
        ...(found.approximate
          ? [
              h(
                "p",
                { class: "approximate" },
                `Horaires actuels, à vérifier : ceux du ${weekday(found.timetable_date)}. Le train a pu changer depuis ton trajet.`,
              ),
            ]
          : []),
        ...found.runs.map((run) => showRun(run, to?.id ?? null)),
      );
      // The arrival is already known: nothing left to choose.
      const only = found.runs.length === 1 ? found.runs[0] : null;
      if (only) apply(only, only.stops.find((s) => to !== null && s.station?.id === to.id) ?? null);
    } catch (e) {
      if (mine === request) {
        results.replaceChildren(errorBox(e instanceof ApiError ? e.message : "Recherche impossible."));
      }
    } finally {
      button.disabled = false;
    }
  });

  return { button, results, clear };
}
