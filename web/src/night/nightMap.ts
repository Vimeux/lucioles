// The night map drawn on a canvas, without MapLibre nor tiles: yearly recap and shared images.

import { FAMILY_COLORS } from "../map/style";

type Point = [number, number];

export interface NightTrip {
  id: number;
  date: string;
  family: string;
  from: string;
  to: string;
  line: Point[];
}

export interface NightData {
  /** Chronological order. */
  trips: NightTrip[];
  /** Rings of every country. */
  land: Point[][];
}

/** Where the trips must fit, in canvas pixels. */
export interface Frame {
  width: number;
  height: number;
  top: number;
  right: number;
  bottom: number;
  left: number;
}

const WATER = "#060b1a";
const LAND = "#101a35";
const BORDER = "rgba(141, 151, 179, 0.32)";

let land: Promise<Point[][]> | null = null;

async function getJson<T>(path: string): Promise<T> {
  const response = await fetch(path);
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  return (await response.json()) as T;
}

async function loadLand(): Promise<Point[][]> {
  const outlines = await getJson<GeoJSON.FeatureCollection<GeoJSON.Polygon | GeoJSON.MultiPolygon>>(
    "/api/territories/outlines",
  );
  return outlines.features.flatMap(({ geometry }) =>
    (geometry.type === "Polygon" ? [geometry.coordinates] : geometry.coordinates).flatMap((p) => p as Point[][]),
  );
}

/** Trips that pass the filter, and the background. */
export async function loadNight(keep: (trip: { id: number; date: string }) => boolean): Promise<NightData> {
  land ??= loadLand();
  land.catch(() => (land = null)); // try again next time
  const [map, rings] = await Promise.all([
    getJson<{ trips: GeoJSON.FeatureCollection<GeoJSON.LineString, Omit<NightTrip, "line">> }>("/api/map"),
    land,
  ]);
  return {
    land: rings,
    trips: map.trips.features
      .filter((f) => keep(f.properties))
      .map((f) => ({ ...f.properties, line: f.geometry.coordinates as Point[] })),
  };
}

const mercator = ([lon, lat]: Point): Point => [
  (lon * Math.PI) / 180,
  -Math.log(Math.tan(Math.PI / 4 + (Math.min(80, Math.max(-80, lat)) * Math.PI) / 360)),
];

/** Smallest side shown, in radians: a short trip keeps some country around it. */
const MIN_SPAN = 0.035;

export class NightMap {
  private readonly project: (point: Point) => Point;

  constructor(
    private readonly data: NightData,
    private readonly frame: Frame,
    /** Thickness of the strokes: 1 for a phone screen. */
    private readonly weight: number,
  ) {
    const points = data.trips.flatMap((t) => t.line.map(mercator));
    const xs = points.map((p) => p[0]);
    const ys = points.map((p) => p[1]);
    const min: Point = [Infinity, Infinity];
    const max: Point = [-Infinity, -Infinity];
    for (let i = 0; i < points.length; i++) {
      min[0] = Math.min(min[0], xs[i]);
      max[0] = Math.max(max[0], xs[i]);
      min[1] = Math.min(min[1], ys[i]);
      max[1] = Math.max(max[1], ys[i]);
    }
    const inner = {
      width: frame.width - frame.left - frame.right,
      height: frame.height - frame.top - frame.bottom,
    };
    const scale = Math.min(
      inner.width / Math.max(max[0] - min[0], MIN_SPAN),
      inner.height / Math.max(max[1] - min[1], MIN_SPAN),
    );
    const center: Point = [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2];
    this.project = (point) => {
      const [x, y] = mercator(point);
      return [
        frame.left + inner.width / 2 + (x - center[0]) * scale,
        frame.top + inner.height / 2 + (y - center[1]) * scale,
      ];
    };
  }

  private path(points: Point[]): Path2D {
    const path = new Path2D();
    let last: Point | null = null;
    for (const [index, point] of points.entries()) {
      const p = this.project(point);
      // Details smaller than a pixel only cost time.
      if (last && index < points.length - 1 && Math.hypot(p[0] - last[0], p[1] - last[1]) < 1) continue;
      if (last) path.lineTo(p[0], p[1]);
      else path.moveTo(p[0], p[1]);
      last = p;
    }
    return path;
  }

  drawLand(ctx: CanvasRenderingContext2D): void {
    ctx.fillStyle = WATER;
    ctx.fillRect(0, 0, this.frame.width, this.frame.height);
    // One path for every country: an island of one is never filled over another.
    const all = new Path2D();
    for (const ring of this.data.land) {
      const path = this.path(ring);
      path.closePath();
      all.addPath(path);
    }
    ctx.lineJoin = "round";
    ctx.fillStyle = LAND;
    ctx.fill(all, "nonzero");
    ctx.strokeStyle = BORDER;
    ctx.lineWidth = 0.7 * this.weight;
    ctx.stroke(all);
  }

  /** One trip: halo, bright core, and its two stations. `flash` draws it whiter and wider. */
  drawTrip(ctx: CanvasRenderingContext2D, trip: NightTrip, flash = 0): void {
    const color = flash > 0 ? "#fff6d6" : (FAMILY_COLORS[trip.family] ?? FAMILY_COLORS.regional);
    const path = this.path(trip.line);
    const strength = flash > 0 ? flash : 1;
    ctx.save();
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.strokeStyle = color;
    // "lighter": trips that overlap shine more.
    ctx.globalCompositeOperation = "lighter";
    for (const [width, alpha] of [
      [11, 0.05],
      [7, 0.08],
      [3.6, 0.16],
    ]) {
      ctx.lineWidth = width * this.weight;
      ctx.globalAlpha = alpha * strength;
      ctx.stroke(path);
    }
    ctx.globalCompositeOperation = "source-over";
    ctx.globalAlpha = 0.95 * strength;
    ctx.lineWidth = (flash > 0 ? 2.4 : 1.4) * this.weight;
    ctx.stroke(path);
    ctx.restore();
    for (const end of [trip.line[0], trip.line[trip.line.length - 1]]) this.drawStation(ctx, end, strength);
  }

  private drawStation(ctx: CanvasRenderingContext2D, at: Point, strength: number): void {
    const [x, y] = this.project(at);
    const radius = 6 * this.weight;
    const glow = ctx.createRadialGradient(x, y, 0, x, y, radius);
    glow.addColorStop(0, `rgba(246, 211, 101, ${0.5 * strength})`);
    glow.addColorStop(1, "rgba(246, 211, 101, 0)");
    ctx.fillStyle = glow;
    ctx.fillRect(x - radius, y - radius, radius * 2, radius * 2);
    ctx.fillStyle = `rgba(255, 243, 196, ${strength})`;
    ctx.beginPath();
    ctx.arc(x, y, 1.9 * this.weight, 0, Math.PI * 2);
    ctx.fill();
  }

  drawAll(ctx: CanvasRenderingContext2D): void {
    this.drawLand(ctx);
    for (const trip of this.data.trips) this.drawTrip(ctx, trip);
  }

  get trips(): NightTrip[] {
    return this.data.trips;
  }
}
