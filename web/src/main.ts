import { ApiError } from "./api";
import { errorBox, h } from "./dom";
import { startFireflies } from "./fireflies";
import { fillIcons } from "./icons";
import { currentRoute, type Route } from "./router";
import { badgesView } from "./views/badges";
import { importsView } from "./views/imports";
import { journalView } from "./views/journal";
import { journeysView, journeyView } from "./views/journeys";
import { statsView } from "./views/stats";
import { tripFormView } from "./views/tripForm";

const root = document.getElementById("app") as HTMLElement;
const nav = document.querySelector("nav.tabs") as HTMLElement;
fillIcons(nav);
let renderId = 0;
let previous: Route["name"] | null = null;

async function render(): Promise<void> {
  const route = currentRoute();
  const current = ++renderId;
  if (previous === "map" && route.name !== "map") {
    const { leaveMap } = await import("./map/view");
    leaveMap();
  }
  previous = route.name;
  document.body.classList.toggle("on-map", route.name === "map");
  document.body.classList.toggle("on-recap", route.name === "recap");
  for (const link of nav.querySelectorAll<HTMLAnchorElement>("a")) {
    const active =
      link.dataset.route === route.name ||
      (link.dataset.route === "journeys" && route.name === "journey") ||
      (link.dataset.route === "stats" && route.name === "badges") ||
      (link.dataset.route === "journal" && (route.name === "trip" || route.name === "imports"));
    link.toggleAttribute("aria-current", active);
  }
  root.setAttribute("aria-busy", "true");
  const view = h("div", { class: "view" });
  try {
    switch (route.name) {
      case "map": {
        // Loaded on demand: MapLibre is large, the other screens stay light.
        const { mapView } = await import("./map/view");
        await mapView(view);
        break;
      }
      case "journal":
        await journalView(view);
        break;
      case "imports":
        await importsView(view);
        break;
      case "new": {
        const next = route.params.get("suite");
        const imported = route.params.get("import");
        await tripFormView(view, {
          nextOf: next ? Number(next) : undefined,
          importId: imported ? Number(imported) : undefined,
        });
        break;
      }
      case "trip":
        await tripFormView(view, { tripId: route.id });
        break;
      case "journeys":
        await journeysView(view);
        break;
      case "journey":
        await journeyView(view, route.id as number);
        break;
      case "recap": {
        const { recapView } = await import("./views/recap");
        await recapView(view, route.id as number);
        break;
      }
      case "badges":
        await badgesView(view);
        break;
      case "stats":
        await statsView(view);
        break;
    }
  } catch (e) {
    view.replaceChildren(
      errorBox(e instanceof ApiError ? e.message : "Quelque chose s'est mal passé."),
      h("a", { class: "button", href: "#/journal" }, "Retour au journal"),
    );
    console.error(e);
  }
  if (current !== renderId) return; // the user already went elsewhere
  root.replaceChildren(view);
  root.removeAttribute("aria-busy");
  window.scrollTo(0, 0);
}

window.addEventListener("hashchange", () => void render());
void render();

const canvas = document.getElementById("sky");
if (canvas instanceof HTMLCanvasElement) startFireflies(canvas);

if ("serviceWorker" in navigator && import.meta.env.PROD) {
  void navigator.serviceWorker.register("/sw.js");
}
