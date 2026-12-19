// Trips read from ticket mails: accept, correct or ignore each of them.

import { api, ApiError, type Import } from "../api";
import { errorBox, h, toast } from "../dom";
import { flag, formatDate, formatPrice } from "../format";

/** Link at the top of the journal, as long as trips are waiting. */
export function importsBanner(count: number): HTMLElement | null {
  if (count === 0) return null;
  return h(
    "a",
    { class: "button imports-banner", href: "#/a-valider" },
    count === 1 ? "1 trajet à valider" : `${count} trajets à valider`,
  );
}

const problem = (e: unknown): string => (e instanceof ApiError ? e.message : "Quelque chose s'est mal passé.");
const needsCheck = (item: Import): boolean => item.warning !== null || item.duplicate_trip_id !== null;

export async function importsView(root: HTMLElement): Promise<void> {
  let items = await api.imports();
  let onlyDoubts = false;
  const intro = h("p", { class: "hint" });
  const error = h("div");
  const actions = h("div", { class: "import-bulk" });
  const list = h("div", { class: "trip-list" });

  const refresh = async (message = ""): Promise<void> => {
    items = await api.imports();
    render();
    error.replaceChildren(...(message ? [errorBox(message)] : []));
  };

  /** Runs an action on one trip, then shows the queue again. */
  const act = async (card: HTMLElement, run: () => Promise<void>): Promise<void> => {
    for (const button of card.querySelectorAll("button")) button.disabled = true;
    let message = "";
    try {
      await run();
    } catch (e) {
      message = problem(e);
    }
    await refresh(message).catch((e: unknown) => error.replaceChildren(errorBox(problem(e))));
  };

  function card(item: Import): HTMLElement {
    const trip = item.proposal;
    const times = [trip.departure_time, trip.arrival_time]
      .filter((t) => t !== null)
      .map((t) => t.slice(0, 5))
      .join(" → ");
    const kind = [trip.train_type ?? (trip.mode === "bus" ? "Car" : "Train"), trip.number].filter(Boolean).join(" ");
    const element = h(
      "article",
      { class: `trip-card import-card mode-${trip.mode}` },
      h("span", { class: "day" }, formatDate(trip.departure_date)),
      h(
        "span",
        { class: "route" },
        h("span", {}, `${item.from_name} ${flag(item.from_country)}`.trim()),
        h("span", { class: "arrow", "aria-hidden": "true" }, "→"),
        h("span", {}, `${item.to_name} ${flag(item.to_country)}`.trim()),
      ),
      h("span", { class: "meta" }, times || "Horaires inconnus"),
      h(
        "span",
        { class: "tags" },
        h("span", { class: "type" }, kind),
        h("span", { class: "price" }, trip.price_cents === null ? "—" : formatPrice(trip.price_cents)),
      ),
      item.duplicate_trip_id !== null &&
        h(
          "p",
          { class: "import-warning" },
          "Déjà dans le journal ? ",
          h("a", { href: `#/trajet/${item.duplicate_trip_id}` }, "Voir le trajet"),
        ),
      item.warning && h("p", { class: "import-warning" }, item.warning),
      trip.note && h("p", { class: "import-note" }, trip.note),
    );
    const accept = h("button", { type: "button", class: "primary" }, "Valider");
    accept.addEventListener("click", () =>
      void act(element, async () => {
        await api.acceptImport(item.id);
      }),
    );
    const ignore = h("button", { type: "button" }, "Ignorer");
    ignore.addEventListener("click", () =>
      void act(element, async () => {
        await api.ignoreImport(item.id);
        toast("Trajet ignoré.", {
          label: "Annuler",
          run: () =>
            void api
              .restoreImport(item.id)
              .then(() => refresh())
              .catch((e: unknown) => error.replaceChildren(errorBox(problem(e)))),
        });
      }),
    );
    element.append(
      h(
        "div",
        { class: "import-actions" },
        accept,
        h("a", { class: "button", href: `#/nouveau?import=${item.id}` }, "Corriger"),
        ignore,
      ),
    );
    return element;
  }

  function renderBulk(): void {
    const sure = items.filter((i) => !needsCheck(i));
    const doubts = items.length - sure.length;
    const all = h(
      "button",
      { type: "button", class: "primary" },
      sure.length === 1 ? "Valider le trajet sûr" : `Valider les ${sure.length} trajets sûrs`,
    );
    all.addEventListener("click", async () => {
      if (!confirm(`Ajouter ${sure.length} trajet${sure.length > 1 ? "s" : ""} au journal ?`)) return;
      all.disabled = true;
      let message = "";
      for (const [index, item] of sure.entries()) {
        if (!list.isConnected) return; // the user left: the rest stays in the queue
        all.textContent = `Ajout ${index + 1} sur ${sure.length}…`;
        try {
          await api.acceptImport(item.id);
        } catch (e) {
          message = problem(e);
          break;
        }
      }
      await refresh(message).catch((e: unknown) => error.replaceChildren(errorBox(problem(e))));
    });
    const filter = h(
      "button",
      { type: "button", "aria-pressed": onlyDoubts ? "true" : "false" },
      onlyDoubts ? "Voir tout" : `Voir les ${doubts} à vérifier`,
    );
    filter.addEventListener("click", () => {
      onlyDoubts = !onlyDoubts;
      render();
    });
    actions.replaceChildren(...(sure.length > 0 ? [all] : []), ...(doubts > 0 && sure.length > 0 ? [filter] : []));
  }

  function render(): void {
    if (!items.some(needsCheck)) onlyDoubts = false;
    intro.textContent =
      items.length === 0
        ? ""
        : "Lus dans tes mails de billets. Rien n'entre dans le journal sans ta validation.";
    renderBulk();
    if (items.length === 0) {
      list.replaceChildren(
        h(
          "div",
          { class: "empty" },
          h("p", {}, "Aucun trajet à valider."),
          h("a", { class: "button", href: "#/journal" }, "Retour au journal"),
        ),
      );
      return;
    }
    // Consecutive trips of one journey stay together.
    const sections: { title: string; items: Import[] }[] = [];
    for (const item of items.filter((i) => !onlyDoubts || needsCheck(i))) {
      const title = item.journey_title ?? "Sans voyage";
      const last = sections[sections.length - 1];
      if (last?.title === title) last.items.push(item);
      else sections.push({ title, items: [item] });
    }
    list.replaceChildren(
      ...sections.map((s) => h("section", { class: "month" }, h("h2", {}, s.title), ...s.items.map(card))),
    );
  }

  render();
  root.replaceChildren(h("header", { class: "page-header" }, h("h1", {}, "À valider")), intro, error, actions, list);
}
