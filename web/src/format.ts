// Display helpers (French formats).

const integer = new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 0 });
const euro = new Intl.NumberFormat("fr-FR", { style: "currency", currency: "EUR" });

export function formatNumber(n: number): string {
  return integer.format(n);
}

export function formatPrice(cents: number | null): string {
  return cents === null ? "" : euro.format(cents / 100);
}

/** Price typed by hand ("45", "45,9", "45.90 €") -> cents, without floating point. */
export function parsePrice(text: string): number | null | "invalid" {
  const cleaned = text.replace(/[€\s ]/g, "").replace(",", ".");
  if (cleaned === "") return null;
  const match = /^(\d{1,6})(?:\.(\d{0,2}))?$/.exec(cleaned);
  if (!match) return "invalid";
  const euros = Number(match[1]);
  const cents = Number((match[2] ?? "").padEnd(2, "0"));
  return euros * 100 + cents;
}

/** Cents -> text for the price field ("45,90"). */
export function priceInput(cents: number | null): string {
  if (cents === null) return "";
  const euros = Math.floor(cents / 100);
  const rest = String(cents % 100).padStart(2, "0");
  return `${euros},${rest}`;
}

export function formatDistance(km: number | null, estimated = false): string {
  return km === null ? "" : `${estimated ? "≈ " : ""}${integer.format(Math.round(km))} km`;
}

/** Distance typed by hand ("812", "81,5 km"). */
export function parseDistance(text: string): number | null | "invalid" {
  const cleaned = text.replace(/km|[\s\u00a0\u202f]/gi, "").replace(",", ".");
  if (cleaned === "") return null;
  const km = /^\d{1,5}(\.\d+)?$/.test(cleaned) ? Number(cleaned) : 0;
  return km > 0 ? km : "invalid";
}

export function formatDuration(minutes: number | null): string {
  if (minutes === null) return "";
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (h === 0) return `${m} min`;
  return m === 0 ? `${h} h` : `${h} h ${String(m).padStart(2, "0")}`;
}

/** Long total: days as soon as there is more than one ("3 j 4 h"). */
export function formatLongDuration(minutes: number): string {
  const hours = Math.round(minutes / 60);
  if (hours < 24) return formatDuration(minutes);
  const rest = hours % 24;
  return rest === 0 ? `${Math.floor(hours / 24)} j` : `${Math.floor(hours / 24)} j ${rest} h`;
}

export function formatPricePerKm(centsPerKm: number): string {
  return `${euro.format(centsPerKm / 100)}/km`;
}

function parseDate(iso: string): Date {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(y, m - 1, d);
}

const longDate = new Intl.DateTimeFormat("fr-FR", {
  weekday: "short",
  day: "numeric",
  month: "short",
  year: "numeric",
});
const monthYear = new Intl.DateTimeFormat("fr-FR", { month: "long", year: "numeric" });
const dayMonth = new Intl.DateTimeFormat("fr-FR", { weekday: "short", day: "numeric" });

export function formatDate(iso: string): string {
  return longDate.format(parseDate(iso));
}

const shortDate = new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "short", year: "numeric" });

export function formatShortDate(iso: string): string {
  return shortDate.format(parseDate(iso));
}

const dayOnly = new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "short" });

export function formatDayMonth(iso: string): string {
  return dayOnly.format(parseDate(iso));
}

export function formatDay(iso: string): string {
  return dayMonth.format(parseDate(iso));
}

export function formatMonth(iso: string): string {
  const label = monthYear.format(parseDate(iso));
  return label.charAt(0).toUpperCase() + label.slice(1);
}

export function todayIso(): string {
  const now = new Date();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  const d = String(now.getDate()).padStart(2, "0");
  return `${now.getFullYear()}-${m}-${d}`;
}

/** Country flag from an ISO 3166 code ("FR" -> 🇫🇷). */
export function flag(country: string | null): string {
  if (!country || !/^[A-Z]{2}$/.test(country)) return "";
  return String.fromCodePoint(...[...country].map((c) => 0x1f1e6 + c.charCodeAt(0) - 65));
}
