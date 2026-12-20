// Badges: a firefly each, out until it is earned.

import { api, type Badge } from "../api";
import { medallion } from "../badgeArt";
import { h } from "../dom";
import { formatNumber, formatShortDate } from "../format";

const isLit = (badge: Badge): boolean => badge.unlocked_on !== null;

/** Filled once the answer is there: the screen does not wait for it. */
function later(fill: (badges: Badge[]) => Node | null): HTMLElement {
  const slot = h("div");
  void api
    .badges()
    .then((badges) => {
      const content = fill(badges);
      if (content) slot.replaceChildren(content);
    })
    .catch(() => {}); // a detail: nothing to show then
  return slot;
}

/** Link at the top of the journal when fireflies have just been lit. */
export function freshBadges(): HTMLElement {
  return later((badges) => {
    const fresh = badges.filter((b) => b.fresh);
    if (fresh.length === 0) return null;
    return h(
      "a",
      { class: "card-link", href: "#/badges" },
      h("span", {}, fresh.length === 1 ? "Nouveau badge" : `${fresh.length} nouveaux badges`),
      h("span", { class: "detail" }, fresh.length === 1 ? fresh[0].title : "Voir tes badges"),
    );
  });
}

/** On the stats screen: the last medallions lit, and the way to all of them. */
export function badgesLink(): HTMLElement {
  return later((badges) => {
    const last = badges.filter(isLit).sort(byDate).slice(0, 5);
    return h(
      "a",
      { class: "badges-strip", href: "#/badges" },
      h(
        "span",
        { class: "strip-title" },
        h("strong", {}, "Badges"),
        h("span", { class: "detail" }, `${badges.filter(isLit).length} allumés sur ${badges.length}`),
      ),
      last.length > 0 && h("span", { class: "strip-row" }, ...last.map((b) => h("span", { class: "badge lit" }, medallion(b.code)))),
    );
  });
}

/** Just lit first, then latest first. */
function byDate(a: Badge, b: Badge): number {
  return Number(b.fresh) - Number(a.fresh) || String(b.unlocked_on).localeCompare(String(a.unlocked_on));
}

function card(badge: Badge, rank: number): HTMLElement {
  const lit = badge.unlocked_on !== null;
  const content = [
    medallion(badge.code, lit ? 1 : badge.progress / badge.target),
    h("span", { class: "title" }, badge.title),
    h("span", { class: "detail" }, badge.description.replace(/(\d) (?=\d|km)/g, "$1\u00a0")),
    badge.unlocked_on !== null
      ? h("span", { class: "when" }, formatShortDate(badge.unlocked_on))
      : badge.target > 1 &&
        h("span", { class: "when" }, `${formatNumber(Math.floor(badge.progress))} / ${formatNumber(badge.target)}`),
  ];
  const attrs = { class: `badge${lit ? " lit" : ""}${badge.fresh ? " fresh" : ""}`, style: `--rank:${rank}` };
  return h(
    "li",
    {},
    lit ? h("a", { ...attrs, href: `#/trajet/${badge.trip_id}` }, ...content) : h("div", attrs, ...content),
  );
}

export async function badgesView(root: HTMLElement): Promise<void> {
  const badges = await api.badges();
  // Latest first; then the ones closest to lighting up.
  const lit = badges.filter(isLit).sort(byDate);
  const out = badges.filter((b) => !isLit(b)).sort((a, b) => b.progress / b.target - a.progress / a.target);
  root.replaceChildren(
    h("header", { class: "page-header" }, h("h1", {}, "Badges")),
    h("p", { class: "detail" }, `${lit.length} allumés sur ${badges.length}. Touche un badge pour voir le trajet qui l'a allumé.`),
    h("ul", { class: "badge-grid" }, ...lit.map(card)),
    ...(out.length > 0
      ? [h("section", { class: "month" }, h("h2", {}, "Encore éteints")), h("ul", { class: "badge-grid" }, ...out.map(card))]
      : []),
  );
  if (lit.some((b) => b.fresh)) void api.badgesSeen().catch(() => {});
}
