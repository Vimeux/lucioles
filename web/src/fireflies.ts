// A few fireflies drifting slowly and blinking in the background.

interface Firefly {
  x: number;
  y: number;
  vx: number;
  vy: number;
  phase: number;
  speed: number;
  size: number;
}

const COLORS = ["246, 211, 101", "255, 179, 71", "190, 230, 120"];

export function startFireflies(canvas: HTMLCanvasElement): void {
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  let width = 0;
  let height = 0;
  const resize = (): void => {
    const ratio = window.devicePixelRatio || 1;
    width = window.innerWidth;
    height = window.innerHeight;
    canvas.width = width * ratio;
    canvas.height = height * ratio;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  };
  resize();
  window.addEventListener("resize", resize);

  const count = Math.round(Math.min(40, (width * height) / 30000));
  const flies: Firefly[] = Array.from({ length: count }, () => ({
    x: Math.random() * width,
    y: Math.random() * height,
    vx: (Math.random() - 0.5) * 0.25,
    vy: (Math.random() - 0.5) * 0.25,
    phase: Math.random() * Math.PI * 2,
    speed: 0.006 + Math.random() * 0.012,
    size: 1 + Math.random() * 1.6,
  }));

  const draw = (): void => {
    ctx.clearRect(0, 0, width, height);
    flies.forEach((f, i) => {
      if (!reduceMotion) {
        f.x = (f.x + f.vx + width) % width;
        f.y = (f.y + f.vy + height) % height;
        f.phase += f.speed;
      }
      const light = Math.max(0, Math.sin(f.phase)) ** 2;
      const color = COLORS[i % COLORS.length];
      const halo = ctx.createRadialGradient(f.x, f.y, 0, f.x, f.y, f.size * 8);
      halo.addColorStop(0, `rgba(${color}, ${0.55 * light})`);
      halo.addColorStop(1, `rgba(${color}, 0)`);
      ctx.fillStyle = halo;
      ctx.beginPath();
      ctx.arc(f.x, f.y, f.size * 8, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = `rgba(${color}, ${0.15 + 0.85 * light})`;
      ctx.beginPath();
      ctx.arc(f.x, f.y, f.size, 0, Math.PI * 2);
      ctx.fill();
    });
    if (!reduceMotion) requestAnimationFrame(draw);
  };
  draw();
}
