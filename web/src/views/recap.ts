// Yearly recap: full-screen slides to scroll, numbers that count up, the map lighting up again.

import { api, type Highlight, type Recap } from "../api";
import { h } from "../dom";
import { icon } from "../icons";
import { medallion } from "../badgeArt";
import { flag, formatDate, formatDistance, formatDuration, formatLongDuration, formatMonth, formatNumber, formatPrice } from "../format";
import { FAMILY_COLORS, FAMILY_LABELS } from "../map/style";
import { recapContent } from "../night/shareContents";
import { openShareDialog } from "../night/shareDialog";
import { loadNight, NightMap, type NightData } from "../night/nightMap";

const EARTH_KM = 40_075;
const reduceMotion = (): boolean => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

interface Slide {
  element: HTMLElement;
  /** First time on screen. */
  onSeen?: () => void;
}

const plural = (n: number, one: string, many: string): string => (n > 1 ? many : one);

function slide(className: string, ...children: (HTMLElement | null | false)[]): HTMLElement {
  const shown = children.filter((c) => c instanceof HTMLElement);
  shown.forEach((child, rank) => {
    child.classList.add("rise");
    child.style.setProperty("--rank", String(rank));
  });
  return h("section", { class: `slide ${className}` }, ...shown);
}

const kicker = (text: string): HTMLElement => h("p", { class: "kicker" }, text);
const big = (text: string): HTMLElement => h("p", { class: "big" }, text);
const aside = (text: string): HTMLElement => h("p", { class: "aside" }, text);

/** A number that counts up when its slide appears. */
function counting(value: number, format: (n: number) => string): { element: HTMLElement; run: () => void } {
  // The final value is what screen readers get, and what is shown if nothing moves.
  const shown = h("span", { "aria-hidden": "true" }, reduceMotion() ? format(value) : format(0));
  const element = h("p", { class: "huge" }, shown, h("span", { class: "sr-only" }, format(value)));
  const run = (): void => {
    if (reduceMotion()) return;
    const start = performance.now();
    const step = (now: number): void => {
      const t = Math.min(1, (now - start) / 1400);
      shown.textContent = format(value * (1 - (1 - t) ** 3));
      if (t < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  };
  return { element, run };
}

function earth(km: number): string {
  const tours = km / EARTH_KM;
  return tours >= 1
    ? `${tours.toLocaleString("fr-FR", { maximumFractionDigits: 1 })} fois le tour de la Terre.`
    : `${Math.max(1, Math.round(tours * 100))} % du tour de la Terre.`;
}

function comparison(recap: Recap): string {
  if (recap.previous_km === null || recap.previous_km < 1) return "";
  const ratio = recap.stats.distance_km / recap.previous_km;
  const before = `qu'en ${recap.year - 1}`;
  if (ratio >= 2) return `${ratio.toLocaleString("fr-FR", { maximumFractionDigits: 1 })} fois plus ${before}.`;
  const percent = Math.round((ratio - 1) * 100);
  if (percent === 0) return `Autant ${before}.`;
  return `${Math.abs(percent)} % de ${percent > 0 ? "plus" : "moins"} ${before}.`;
}

const route = (t: Highlight): string =>
  `${t.from_name} ${flag(t.from_country)} → ${t.to_name} ${flag(t.to_country)}`.replace(/ {2,}/g, " ").trim();

function mapSlide(data: NightData, recap: Recap): Slide {
  const canvas = h("canvas", { "aria-hidden": "true" });
  const date = h("p", { class: "kicker" });
  const count = h("p", { class: "big" });
  const element = h("section", { class: "slide map-slide" }, canvas, date, count);
  const total = data.trips.length;
  const caption = (lit: number): void => {
    date.textContent = lit === 0 ? " " : lit === total ? `Toute ton année ${recap.year}` : formatDate(data.trips[lit - 1].date);
    count.textContent = `${lit} ${plural(lit, "trajet", "trajets")}`;
  };
  caption(0);

  const onSeen = (): void => {
    const ratio = Math.min(window.devicePixelRatio || 1, 2.5);
    const width = Math.round(canvas.clientWidth * ratio);
    const height = Math.round(canvas.clientHeight * ratio);
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    const lit = document.createElement("canvas"); // what stays on from one frame to the next
    lit.width = width;
    lit.height = height;
    const litCtx = lit.getContext("2d");
    if (!ctx || !litCtx) return;
    const edge = 36 * ratio;
    const night = new NightMap(
      data,
      { width, height, top: 90 * ratio, right: edge, bottom: 150 * ratio, left: edge },
      ratio,
    );
    night.drawLand(litCtx);
    ctx.drawImage(lit, 0, 0);
    let done = 0;
    if (reduceMotion()) {
      night.drawAll(ctx);
      caption(total);
      return;
    }
    const step = Math.min(6000, Math.max(1800, total * 220)) / total;
    const start = performance.now() + 500;
    const frame = (now: number): void => {
      if (!canvas.isConnected) return;
      const elapsed = now - start;
      const target = Math.min(total, Math.max(0, Math.floor(elapsed / step) + 1));
      if (target > done) {
        while (done < target) night.drawTrip(litCtx, night.trips[done++]);
        caption(done);
      }
      const flash = done > 0 ? Math.max(0, 1 - (elapsed - (done - 1) * step) / 700) : 0;
      ctx.drawImage(lit, 0, 0);
      if (flash > 0) night.drawTrip(ctx, night.trips[done - 1], flash);
      if (done < total || flash > 0) requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  };
  return { element, onSeen };
}

function slides(recap: Recap, night: NightData): Slide[] {
  const { stats, year } = recap;
  const all: Slide[] = [];
  const add = (element: HTMLElement, onSeen?: () => void): void => void all.push({ element, onSeen });

  const cover = slide(
    "cover",
    kicker(recap.ongoing ? "Ton année jusqu'ici, en lucioles" : "Ton année en lucioles"),
    h("h1", { class: "huge" }, String(year)),
    aside(`${formatNumber(stats.trips)} ${plural(stats.trips, "trajet", "trajets")} dans la nuit.`),
  );
  cover.append(h("p", { class: "scroll-hint", "aria-hidden": "true" }, "Fais défiler ↓"));
  add(cover);

  if (night.trips.length > 0) all.push(mapSlide(night, recap));

  const about = stats.estimated_distances > 0 ? "≈ " : "";
  const km = counting(stats.distance_km, (n) => `${about}${formatNumber(Math.round(n))}`);
  const versus = comparison(recap);
  add(slide("", kicker("Tu as parcouru"), km.element, big("kilomètres"), aside(earth(stats.distance_km)), versus !== "" && aside(versus)), km.run);

  const hours = counting(stats.duration_minutes / 60, (n) => `${stats.estimated_trips > 0 ? "≈ " : ""}${formatNumber(Math.round(n))} h`);
  add(
    slide(
      "",
      kicker("Tu as passé"),
      hours.element,
      big("à bord"),
      stats.duration_minutes >= 1440 && aside(`Soit ${formatLongDuration(stats.duration_minutes)} à regarder par la fenêtre.`),
    ),
    hours.run,
  );

  if (recap.countries.length > 0) {
    const countries = counting(recap.countries.length, (n) => formatNumber(Math.round(n)));
    add(
      slide(
        "",
        kicker("Tu as visité"),
        countries.element,
        big("pays"),
        h(
          "ul",
          { class: "country-flags" },
          ...recap.countries.map((c) =>
            h(
              "li",
              {},
              h("span", { class: "flag", "aria-hidden": "true" }, flag(c.code)),
              h("span", {}, c.name),
              c.first_time && h("span", { class: "first" }, "première fois"),
            ),
          ),
        ),
        aside(`Et ${recap.regions} ${plural(recap.regions, "région", "régions")}.`),
      ),
      countries.run,
    );
  }

  const { farthest, longest } = recap;
  if (farthest) {
    add(
      slide(
        "",
        kicker("Ton trajet le plus long"),
        big(route(farthest)),
        aside(`${formatDistance(farthest.distance_km, farthest.distance_estimated)}, le ${formatDate(farthest.departure_date)}.`),
        longest &&
          aside(
            longest.id === farthest.id
              ? `${formatDuration(longest.duration_minutes)} à bord, ton record de l'année aussi.`
              : `Le plus de temps à bord : ${route(longest)}, ${formatDuration(longest.duration_minutes)}.`,
          ),
      ),
    );
  }

  if (recap.station && recap.station.visits > 1) {
    add(
      slide(
        "",
        kicker("Ta gare favorite"),
        big(`${recap.station.name} ${flag(recap.station.country)}`.trim()),
        aside(`${recap.station.visits} passages.`),
        recap.line && aside(`Ta ligne : ${recap.line.a} – ${recap.line.b}, ${recap.line.trips} fois.`),
      ),
    );
  }

  const month = stats.periods.reduce((a, b) => (b.distance_km > a.distance_km ? b : a));
  const max = Math.max(...stats.families.map((f) => f.distance_km), 1);
  add(
    slide(
      "",
      kicker("Ton mois le plus voyageur"),
      big(formatMonth(`${year}-${String(month.period).padStart(2, "0")}-01`).replace(` ${year}`, "")),
      aside(`${formatDistance(month.distance_km, stats.estimated_distances > 0)} en ${month.trips} ${plural(month.trips, "trajet", "trajets")}.`),
      h(
        "ul",
        { class: "family-bars" },
        ...stats.families.map((f) =>
          h(
            "li",
            { style: `--family:${FAMILY_COLORS[f.family]}` },
            h("div", { class: "family-line" }, h("span", {}, FAMILY_LABELS[f.family]), h("span", { class: "km" }, formatDistance(f.distance_km))),
            h("div", { class: "track" }, h("div", { class: "bar", style: `width:${(f.distance_km / max) * 100}%` })),
          ),
        ),
      ),
    ),
  );

  if (stats.price_cents !== null) {
    const price = counting(stats.price_cents / 100, (n) => `${formatNumber(Math.round(n))} €`);
    add(
      slide(
        "",
        kicker("Tu as dépensé"),
        price.element,
        aside(
          stats.priced_trips < stats.trips
            ? `${formatPrice(stats.price_cents)} pour ${stats.priced_trips} ${plural(stats.priced_trips, "trajet", "trajets")} au prix connu, sur ${stats.trips}.`
            : `${formatPrice(stats.price_cents)} exactement.`,
        ),
      ),
      price.run,
    );
  }

  if (recap.badges.length > 0) {
    add(
      slide(
        "",
        kicker(plural(recap.badges.length, "Une luciole s'est allumée", `${recap.badges.length} lucioles se sont allumées`)),
        h(
          "ul",
          { class: "badge-grid" },
          ...recap.badges.map((b) =>
            h("li", {}, h("div", { class: "badge lit" }, medallion(b.code), h("span", { class: "title" }, b.title))),
          ),
        ),
      ),
    );
  }

  const share = h("button", { type: "button", class: "primary" }, "Partager mon année");
  share.addEventListener("click", () => void openShareDialog(() => Promise.resolve(recapContent(recap, night))));
  add(
    slide(
      "ending",
      kicker(recap.ongoing ? "L'année n'est pas finie." : "À l'année suivante."),
      big("Bonne nuit, et bon voyage."),
      h("div", { class: "actions" }, night.trips.length > 0 && share, h("a", { class: "button", href: "#/stats" }, "Revenir aux stats")),
    ),
  );
  return all;
}

export async function recapView(root: HTMLElement, year: number): Promise<void> {
  const [recap, night] = await Promise.all([api.recap(year), loadNight((t) => t.date.startsWith(String(year)))]);
  const all = slides(recap, night);
  const progress = h("div", { class: "recap-progress", "aria-hidden": "true" });
  const scroller = h("div", { class: "recap", tabindex: 0, "aria-label": `Récap ${year}` }, ...all.map((s) => s.element));
  scroller.addEventListener(
    "scroll",
    () => {
      const length = scroller.scrollHeight - scroller.clientHeight;
      progress.style.transform = `scaleX(${length > 0 ? scroller.scrollTop / length : 1})`;
    },
    { passive: true },
  );
  const observer = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        observer.unobserve(entry.target);
        entry.target.classList.add("seen");
        all.find((s) => s.element === entry.target)?.onSeen?.();
      }
    },
    { root: scroller, threshold: 0.45 },
  );
  for (const s of all) observer.observe(s.element);
  root.replaceChildren(progress, h("a", { class: "button recap-close", href: "#/stats", "aria-label": "Fermer" }, icon("close")), scroller);
  window.setTimeout(() => scroller.focus({ preventScroll: true }), 0);
}
