// Hash router: #/ (map), #/journal, #/a-valider, #/nouveau, #/trajet/12, #/voyages, #/voyage/3, #/stats, #/badges,
// #/recap/2026.

export interface Route {
  name: "map" | "journal" | "imports" | "new" | "trip" | "journeys" | "journey" | "stats" | "badges" | "recap";
  id?: number;
  params: URLSearchParams;
}

export function currentRoute(): Route {
  const [path, query = ""] = location.hash.replace(/^#/, "").split("?");
  const params = new URLSearchParams(query);
  const parts = path.split("/").filter(Boolean);
  const id = parts[1] ? Number(parts[1]) : undefined;
  switch (parts[0]) {
    case "journal":
      return { name: "journal", params };
    case "a-valider":
      return { name: "imports", params };
    case "nouveau":
      return { name: "new", params };
    case "trajet":
      return id ? { name: "trip", id, params } : { name: "journal", params };
    case "voyages":
      return { name: "journeys", params };
    case "voyage":
      return id ? { name: "journey", id, params } : { name: "journeys", params };
    case "recap":
      return id ? { name: "recap", id, params } : { name: "stats", params };
    case "badges":
      return { name: "badges", params };
    case "stats":
      return { name: "stats", params };
    default:
      return { name: "map", params };
  }
}

export function go(hash: string): void {
  if (location.hash === hash) {
    window.dispatchEvent(new HashChangeEvent("hashchange"));
  } else {
    location.hash = hash;
  }
}
