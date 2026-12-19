// Images to share, drawn on the phone: the map, one trip or a year. Never any price.

import { NightMap, type NightData } from "./nightMap";

export type Format = "story" | "square";

export interface ShareContent {
  /** Small line above the title. */
  kicker: string;
  title: string;
  /** Up to four figures, e.g. ["7 355 km", "parcourus"]. */
  figures: [string, string][];
  night: NightData;
  /** File name, without extension. */
  name: string;
}

const SIZES: Record<Format, { width: number; height: number }> = {
  story: { width: 1080, height: 1920 },
  square: { width: 1080, height: 1080 },
};
const FONT = 'system-ui, -apple-system, "Segoe UI", sans-serif';
const MARGIN = 80;

/** Splits a text into lines that fit, in the current font. */
function wrap(ctx: CanvasRenderingContext2D, text: string, width: number): string[] {
  const lines: string[] = [];
  let line = "";
  for (const word of text.split(" ")) {
    const longer = line ? `${line} ${word}` : word;
    if (line && ctx.measureText(longer).width > width) {
      lines.push(line);
      line = word;
    } else {
      line = longer;
    }
  }
  return [...lines, line];
}

function drawTitle(ctx: CanvasRenderingContext2D, content: ShareContent, width: number, top: number): number {
  ctx.textAlign = "left";
  ctx.textBaseline = "alphabetic";
  ctx.font = `500 38px ${FONT}`;
  ctx.fillStyle = "#aab4d0";
  ctx.fillText(content.kicker, MARGIN, top + 38);

  // Smaller letters for long names, three lines at most.
  let size = 104;
  let lines: string[];
  do {
    size -= 8;
    ctx.font = `750 ${size}px ${FONT}`;
    lines = wrap(ctx, content.title, width - MARGIN * 2);
  } while (size > 40 && (lines.length > 3 || (size > 72 && lines.length > 2) || lines.some((l) => ctx.measureText(l).width > width - MARGIN * 2)));
  ctx.save();
  ctx.fillStyle = "#f6d365";
  ctx.shadowColor = "rgba(246, 211, 101, 0.55)";
  ctx.shadowBlur = 34;
  let y = top + 60;
  for (const line of lines) {
    y += size * 1.1;
    ctx.fillText(line, MARGIN, y);
  }
  ctx.restore();
  return y;
}

function drawFigures(ctx: CanvasRenderingContext2D, content: ShareContent, width: number, bottom: number): void {
  const { figures } = content;
  const room = width - MARGIN * 2;
  let size = 62;
  let widths: number[];
  let gap: number;
  // The same space between every figure, whatever its width.
  do {
    size -= 2;
    ctx.font = `400 30px ${FONT}`;
    const labels = figures.map(([, label]) => ctx.measureText(label).width);
    ctx.font = `700 ${size}px ${FONT}`;
    widths = figures.map(([value], index) => Math.max(labels[index], ctx.measureText(value).width));
    gap = (room - widths.reduce((a, b) => a + b, 0)) / Math.max(1, figures.length - 1);
  } while (size > 26 && gap < 56);
  gap = Math.min(gap, 130);
  let x = MARGIN;
  figures.forEach(([value, label], index) => {
    ctx.font = `700 ${size}px ${FONT}`;
    ctx.fillStyle = "#f2f4fa";
    ctx.fillText(value, x, bottom - 46);
    ctx.font = `400 30px ${FONT}`;
    ctx.fillStyle = "#aab4d0";
    ctx.fillText(label, x, bottom);
    x += widths[index] + gap;
  });
}

function shade(ctx: CanvasRenderingContext2D, from: number, to: number, width: number): void {
  const gradient = ctx.createLinearGradient(0, from, 0, to);
  gradient.addColorStop(0, "rgba(6, 10, 24, 0.94)");
  gradient.addColorStop(0.6, "rgba(6, 10, 24, 0.7)");
  gradient.addColorStop(1, "rgba(6, 10, 24, 0)");
  ctx.fillStyle = gradient;
  ctx.fillRect(0, Math.min(from, to), width, Math.abs(to - from));
}

export async function shareImage(content: ShareContent, format: Format): Promise<Blob> {
  const { width, height } = SIZES[format];
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("no canvas");

  // Stories: phones cover the top and the bottom with their own buttons.
  const story = format === "story";
  const top = story ? 230 : 60;
  const bottom = height - (story ? 300 : 120);
  const map = new NightMap(
    content.night,
    { width, height, top: top + 330, right: 110, bottom: height - bottom + 170, left: 110 },
    story ? 3 : 2.6,
  );
  map.drawAll(ctx);
  shade(ctx, 0, top + 420, width);
  shade(ctx, height, bottom - 260, width);
  drawTitle(ctx, content, width, top);
  if (content.figures.length > 0) drawFigures(ctx, content, width, bottom);

  ctx.font = `700 34px ${FONT}`;
  ctx.fillStyle = "rgba(246, 211, 101, 0.85)";
  ctx.textAlign = "right";
  ctx.fillText("✦ Lucioles", width - MARGIN, bottom + 70);

  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error("no image"))), "image/png");
  });
}
