// A medallion for each badge: a small round window on the night, with its own drawing.
// 64 × 64 grid. "a" = amber line, "g" = firefly line, "w" = light (filled), "s" = soft fill.
// Colours come from the style sheet, so that a badge still out shows only its outline.

import { svg } from "./icons";

const ART: Record<string, string> = {
  // A single firefly above the rails.
  first_trip:
    '<path class="a" d="M25 50l4-13M39 50l-4-13M26.5 45.500h11M28 40.500h8"/><path class="g" d="M31 23c-5-5-10-4-10-1s5 5 10 3M33 23c5-5 10-4 10-1s-5 5-10 3M32 20v-3"/><ellipse class="w" cx="32" cy="27" rx="2.600" ry="4"/>',
  // A handful of fireflies, each with its trail.
  trips_50:
    '<path class="a" d="M14 41c7 0 9-3 11-8M20 48c8 0 12-5 14-12M32 50c8-1 11-5 13-12M16 31c5 0 7-2 9-6M29 30c4-1 6-3 8-8"/><g class="w"><circle cx="26" cy="31" r="2.400"/><circle cx="35" cy="33.500" r="2.800"/><circle cx="46" cy="35.500" r="2.400"/><circle cx="26" cy="23" r="2"/><circle cx="38" cy="19.500" r="2.400"/></g>',
  // A whole cloud, turning.
  trips_100:
    '<path class="a" d="M15 37c4 10 18 14 28 7s9-20 0-25-20-1-21 7 8 13 13 8"/><g class="w"><circle cx="15" cy="37" r="1.800"/><circle cx="21" cy="44.500" r="1.800"/><circle cx="30" cy="47.500" r="2"/><circle cx="39" cy="46" r="1.800"/><circle cx="46.500" cy="39" r="2"/><circle cx="48.500" cy="30" r="1.800"/><circle cx="45" cy="21" r="2"/><circle cx="37" cy="16.500" r="1.800"/><circle cx="27" cy="18.500" r="2"/><circle cx="22" cy="26" r="1.800"/><circle cx="26" cy="33" r="1.800"/><circle cx="35" cy="34" r="2.400"/></g>',
  // A French milestone.
  km_1000:
    '<path class="s" d="M19 26a13 11 0 0 1 26 0z"/><path class="g" d="M19 47V26a13 11 0 0 1 26 0v21z"/><path class="a" d="M19 26h26M13 47h38M23 34l1.800-1.300V41"/><g class="a"><rect x="27.500" y="32.700" width="3.600" height="8.300" rx="1.800"/><rect x="33" y="32.700" width="3.600" height="8.300" rx="1.800"/><rect x="38.500" y="32.700" width="3.600" height="8.300" rx="1.800"/></g>',
  // A track winding to the horizon.
  km_5000:
    '<path class="a" d="M13 27h11M40 27h11"/><path class="g" d="M22 49c-3-8 20-8 17-14-2-4-10-3-9-8M34 49c4-7 15-9 12-15-2-4-12-3-12-7"/><circle class="w" cx="32" cy="18.500" r="3.500"/>',
  // The engine, head on, with its lamps.
  km_10000:
    '<path class="g" d="M23 43V25c0-5 4-8 9-8s9 3 9 8v18z"/><path class="s" d="M26 25.500c0-3 2.500-5 6-5s6 2 6 5V30H26z"/><path class="a" d="M26 25.500c0-3 2.500-5 6-5s6 2 6 5V30H26zM20 49l3-6M44 49l-3-6M23 47h18"/><g class="w"><circle cx="27.500" cy="36.500" r="2.200"/><circle cx="36.500" cy="36.500" r="2.200"/></g>',
  // The globe, circled once.
  km_earth:
    '<circle class="g" cx="32" cy="32" r="12"/><path class="a" d="M20 32h24M32 20c-6 7-6 17 0 24M32 20c6 7 6 17 0 24"/><path class="g" d="M21.500 38.500c-6 4-9 7-8 9 2 3 14-2 25-11s16-18 14-20-7 0-12 4"/><circle class="w" cx="52" cy="17.500" r="2.800"/>',
  // One straight line, at full speed.
  km_trip:
    '<path class="g" d="M14 38h30c4 0 6-2 4-5-3-4-8-7-15-7H14"/><path class="s" d="M37 27c4 1 7 3 9 6h-8z"/><path class="a" d="M37 27c4 1 7 3 9 6h-8zM14 32h16M12 44h40M14 20h12M20 49h14"/><circle class="w" cx="46" cy="36" r="1.600"/>',
  // A border gate, open.
  countries_5:
    '<path class="g" d="M19 47V30h6v17M15 47h34"/><path class="a" d="M22 34L45 16M27 30l3 3.500M33 25.500l3 3.500M39 21l3 3.500"/><circle class="w" cx="22" cy="26" r="2.800"/>',
  // A compass rose.
  countries_10:
    '<circle class="a" cx="32" cy="32" r="16"/><path class="s" d="M32 18l4 14H28z"/><path class="g" d="M32 18l4 14-4 14-4-14zM28 32h8"/><path class="a" d="M16 32h3M45 32h3M32 12.500V16M32 48v3.500"/><circle class="w" cx="32" cy="32" r="1.800"/>',
  // Leaping over three border posts.
  countries_day:
    '<path class="a" d="M22 47V35M32 47V35M42 47V35M19.500 38.500h5M29.500 38.500h5M39.500 38.500h5M14 47h36"/><path class="g" d="M17 33c1-9 9-9 10 0 1-13 9-13 10 0 1-9 9-11 10-8"/><circle class="w" cx="47.500" cy="24" r="2.600"/>',
  // A village under the hills.
  regions_5:
    '<path class="a" d="M12 43c6-7 12-9 18-5M36 39c5-5 11-4 16 3"/><path class="g" d="M28 47V29l4-11 4 11v18M28 29h8M36 37h8v10M19 47h27"/><path class="w" d="M30.500 33a1.500 1.500 0 0 1 3 0v3.500h-3z"/>',
  // The tower.
  regions_10:
    '<path class="g" d="M32 14c0 14-3 25-10 34M32 14c0 14 3 25 10 34"/><path class="a" d="M28.500 31h7M26 39h12M27.500 48c0-6 9-6 9 0M19 48h8.500M36.500 48H45"/><circle class="w" cx="32" cy="14.500" r="2.500"/>',
  // Mainland France, as the schoolbooks draw it.
  regions_13:
    '<path class="g" d="M32 14l15 9v17l-15 10-15-10V23z"/><path class="a" d="M32 14v12M47 23l-10 6M47 40l-10-5M32 50V39M17 40l10-5M17 23l10 6M32 26l5 3v6l-5 4-5-4v-6z"/><circle class="w" cx="32" cy="32.500" r="2.600"/>',
  // The station master's cap.
  stations_50:
    '<path class="s" d="M18 37c8-4 20-4 28 0l2 5c-9-4-23-4-32 0z"/><path class="g" d="M18 37c0-5-3-7-4-10 4-7 32-7 36 0-1 3-4 5-4 10-8-4-20-4-28 0z"/><path class="a" d="M18 37l-2 5c9-4 23-4 32 0l-2-5"/><path class="w" d="M32 23.500l1.500 3 3.300.400-2.400 2.300.600 3.200-3-1.500-3 1.500.600-3.200-2.400-2.300 3.300-.400z"/>',
  // The moon over the rails.
  first_night:
    '<path class="s" d="M37 15a11 11 0 1 0 8 17 9 9 0 0 1-8-17z"/><path class="g" d="M37 15a11 11 0 1 0 8 17 9 9 0 0 1-8-17z"/><path class="a" d="M14 44h36M14 49h36M20 41.500V51M28 41.500V51M36 41.500V51M44 41.500V51"/><circle class="w" cx="20" cy="21" r="1.600"/><circle class="w" cx="46" cy="20" r="1.600"/>',
  // The coach, head on.
  first_bus:
    '<path class="s" d="M22 23h20v11H22z"/><path class="g" d="M19 44V22c0-3 2-5 5-5h16c3 0 5 2 5 5v22z"/><path class="a" d="M22 23h20v11H22zM32 23v11M23 44v4M41 44v4M19 27h-3v5M45 27h3v5M28 39.500h8"/><g class="w"><circle cx="24" cy="39.500" r="1.900"/><circle cx="40" cy="39.500" r="1.900"/></g>',
  // The sun, not quite up.
  early:
    '<path class="s" d="M23 39a9 9 0 0 1 18 0z"/><path class="g" d="M23 39a9 9 0 0 1 18 0M12 39h40"/><path class="a" d="M32 25v-7M21.500 29l-5-5M42.500 29l5-5M18 44h28M24 49h16"/>',
  // The hourglass, still running.
  long_ride:
    '<path class="s" d="M27 25h10l-5 6zM24.500 46c1-5 5-6 7.500-6s6.500 1 7.500 6z"/><path class="g" d="M23 17c0 9 8 10 8 15s-8 6-8 15M41 17c0 9-8 10-8 15s8 6 8 15"/><path class="a" d="M20 17h24M20 47h24"/><circle class="w" cx="32" cy="35.500" r="1.500"/>',
  // There and back, always the same two stations.
  same_line:
    '<path class="g" d="M19 27c5-9 21-9 26 0M45 37c-5 9-21 9-26 0"/><path class="a" d="M45.500 20v7h-7M18.500 44v-7h7"/><g class="w"><circle cx="16" cy="32" r="3"/><circle cx="48" cy="32" r="3"/></g>',
  // The four families, in an arc.
  families_4:
    '<path class="f1" d="M14 43a18 18 0 0 1 36 0"/><path class="f2" d="M18.500 43a13.500 13.500 0 0 1 27 0"/><path class="f3" d="M23 43a9 9 0 0 1 18 0"/><path class="f4" d="M27.500 43a4.500 4.500 0 0 1 9 0"/><g class="w"><circle cx="22" cy="18.500" r="1.400"/><circle cx="44" cy="17.500" r="1.400"/></g>',
  // The suitcase and its stickers.
  journey_10:
    '<path class="g" d="M27 24v-4c0-2 1-3 3-3h4c2 0 3 1 3 3v4M16 27c0-2 1-3 3-3h26c2 0 3 1 3 3v17c0 2-1 3-3 3H19c-2 0-3-1-3-3z"/><path class="a" d="M21 24v23M43 24v23M33 41l5-5M33.500 36l4.500 5"/><circle class="s" cx="28" cy="32" r="3.600"/><circle class="a" cx="28" cy="32" r="3.600"/><circle class="w" cx="37" cy="30.500" r="1.800"/>',
};

const RADIUS = 30;
const TURN = 2 * Math.PI * RADIUS;

/** `progress` from 0 to 1 draws the ring around a badge still out. */
export function medallion(code: string, progress = 1): SVGSVGElement {
  const done = Math.max(0, Math.min(1, progress)) * TURN;
  const ring = `<circle class="rim" cx="32" cy="32" r="${RADIUS}"/><circle class="progress" cx="32" cy="32" r="${RADIUS}" transform="rotate(-90 32 32)" stroke-dasharray="${done.toFixed(1)} ${TURN.toFixed(1)}"/>`;
  return svg("0 0 64 64", `<circle class="night" cx="32" cy="32" r="28"/>${ART[code] ?? ART.first_trip}${ring}`, "medallion");
}
