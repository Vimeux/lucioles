// Real tracks: where the distance of a trip comes from, and searching the missing ones.

import { api, ApiError, type Trip } from "./api";
import { errorBox, h } from "./dom";

const SOURCES: Record<string, string> = {
  transitous: "Vrai tracé : celui de ce train.",
  direct: "Vrai tracé : celui d'un train direct sur la même liaison.",
  connection: "Vrai tracé, avec correspondance : aucun train direct aujourd'hui.",
  road: "Tracé par la route.",
  straight: "Aucun tracé trouvé : ligne droite sur la carte, distance estimée.",
};

/** No track yet, and never searched. */
const isPending = (trip: Trip): boolean => trip.track_source === "straight" && !trip.track_searched;

/** Line on the trip screen, with a button when the track is missing. */
export function trackInfo(trip: Trip, onFound: (trip: Trip) => void): HTMLElement {
  const element = h("div", { class: "track-info" });
  const show = (current: Trip, problem = ""): void => {
    const missing = current.track_source === "straight";
    const text =
      current.mode === "bus" && current.track_source === "transitous"
        ? "Vrai tracé : celui de ce car."
        : isPending(current)
          ? "Vrai tracé pas encore cherché : distance estimée."
          : (SOURCES[current.track_source] ?? "");
    const typed = current.distance_manual_km !== null ? " Distance saisie à la main." : "";
    const button = h("button", { type: "button" }, "Chercher le vrai tracé");
    button.addEventListener("click", async () => {
      button.disabled = true;
      button.textContent = "Recherche en cours…";
      try {
        const found = await api.findTrack(current.id);
        onFound(found);
        show(found);
      } catch (e) {
        show(current, e instanceof ApiError ? e.message : "Recherche impossible.");
      }
    });
    element.replaceChildren(
      h("p", {}, `${missing && typed ? "Ligne droite sur la carte." : text}${typed}`),
      ...(missing ? [button] : []),
      ...(problem ? [errorBox(problem)] : []),
    );
  };
  show(trip);
  return element;
}

/**
 * Banner of the journal: searches the missing tracks one by one. A trip that has just been saved
 * is already being searched by the server, hence the delay before offering anything.
 */
export function missingTracks(trips: Trip[], onChange: (trips: Trip[]) => void): HTMLElement {
  const element = h("div", { class: "missing-tracks" });
  const offer = (pending: Trip[], problem = ""): void => {
    if (pending.length === 0) {
      element.replaceChildren();
      return;
    }
    const button = h(
      "button",
      { type: "button" },
      pending.length === 1 ? "Chercher le vrai tracé d'un trajet" : `Chercher les vrais tracés de ${pending.length} trajets`,
    );
    button.addEventListener("click", async () => {
      button.disabled = true;
      let message = "";
      for (const [index, trip] of pending.entries()) {
        if (!element.isConnected) return; // the user left the journal
        button.textContent = `Recherche ${index + 1} sur ${pending.length}…`;
        try {
          await api.findTrack(trip.id);
        } catch (e) {
          message = e instanceof ApiError ? e.message : "Recherche impossible.";
          break; // the service is down: no need to insist
        }
      }
      await refresh(message);
    });
    element.replaceChildren(button, ...(problem ? [errorBox(problem)] : []));
  };
  const refresh = async (problem = ""): Promise<void> => {
    const current = await api.trips();
    if (!element.isConnected) return;
    onChange(current);
    offer(current.filter(isPending), problem);
  };
  if (trips.some(isPending)) window.setTimeout(() => void refresh().catch(() => {}), 4000);
  return element;
}
