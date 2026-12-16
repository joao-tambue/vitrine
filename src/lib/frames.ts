import { fileUrl, type ScannedFrame } from "./api";

export type Radii = [number, number, number, number]; // tl, tr, br, bl

export interface FrameHole {
  x: number;
  y: number;
  w: number;
  h: number;
  radius: number;
  radii?: Radii;
}

export type DrawFn = (ctx: CanvasRenderingContext2D, w: number, h: number) => void;

export interface FrameDef {
  id: string;
  name: string;
  category: string;
  width: number;
  height: number;
  hole: FrameHole;
  source: { kind: "builtin"; draw: DrawFn } | { kind: "file"; path: string; url: string };
}

export const FRAMELESS_ID = "frameless";

function designed(W: number, H: number, paint: (ctx: CanvasRenderingContext2D) => void): DrawFn {
  return (ctx, w, h) => {
    ctx.save();
    ctx.scale(w / W, h / H);
    paint(ctx);
    ctx.restore();
  };
}

function cutHole(ctx: CanvasRenderingContext2D, hole: FrameHole) {
  ctx.save();
  ctx.globalCompositeOperation = "destination-out";
  ctx.beginPath();
  ctx.roundRect(hole.x, hole.y, hole.w, hole.h, hole.radii ?? hole.radius);
  ctx.fill();
  ctx.restore();
}

function band(ctx: CanvasRenderingContext2D, x0: number, y0: number, x1: number, y1: number, colors: string[]) {
  const g = ctx.createLinearGradient(x0, y0, x1, y1);
  colors.forEach((c, i) => g.addColorStop(i / Math.max(1, colors.length - 1), c));
  return g;
}

function phone(id: string, name: string, metal: string[], button: string): FrameDef {
  const W = 1068;
  const H = 2160;
  const hole: FrameHole = { x: 54, y: 40, w: 960, h: 2080, radius: 130 };
  return {
    id,
    name,
    category: "Phone",
    width: W,
    height: H,
    hole,
    source: {
      kind: "builtin",
      draw: designed(W, H, (ctx) => {
        ctx.fillStyle = button;
        for (const [x, y, h] of [[2, 400, 90], [2, 560, 160], [2, 760, 160], [1052, 620, 240]]) {
          ctx.beginPath();
          ctx.roundRect(x, y, 14, h, 6);
          ctx.fill();
        }
        ctx.fillStyle = band(ctx, 0, 0, W, H, metal);
        ctx.beginPath();
        ctx.roundRect(14, 0, 1040, 2160, 170);
        ctx.fill();
        ctx.fillStyle = "#0a0a0c";
        ctx.beginPath();
        ctx.roundRect(24, 10, 1020, 2140, 160);
        ctx.fill();
        cutHole(ctx, hole);
        // Camera pill, drawn over the screen.
        ctx.fillStyle = "#000";
        ctx.beginPath();
        ctx.roundRect(W / 2 - 170, 74, 340, 100, 50);
        ctx.fill();
        ctx.fillStyle = "#151824";
        ctx.beginPath();
        ctx.arc(W / 2 + 110, 124, 22, 0, Math.PI * 2);
        ctx.fill();
      }),
    },
  };
}

function tablet(id: string, name: string, metal: string[]): FrameDef {
  const W = 1680;
  const H = 2192;
  const hole: FrameHole = { x: 72, y: 72, w: 1536, h: 2048, radius: 36 };
  return {
    id,
    name,
    category: "Tablet",
    width: W,
    height: H,
    hole,
    source: {
      kind: "builtin",
      draw: designed(W, H, (ctx) => {
        ctx.fillStyle = band(ctx, 0, 0, W, H, metal);
        ctx.beginPath();
        ctx.roundRect(0, 0, W, H, 110);
        ctx.fill();
        ctx.fillStyle = "#0b0b0d";
        ctx.beginPath();
        ctx.roundRect(9, 9, W - 18, H - 18, 102);
        ctx.fill();
        cutHole(ctx, hole);
        ctx.fillStyle = "#1d2030";
        ctx.beginPath();
        ctx.arc(W / 2, 36, 10, 0, Math.PI * 2);
        ctx.fill();
      }),
    },
  };
}

function laptop(id: string, name: string, metal: string[]): FrameDef {
  const W = 3200;
  const H = 1780;
  const hole: FrameHole = { x: 360, y: 80, w: 2480, h: 1550, radius: 14 };
  return {
    id,
    name,
    category: "Laptop",
    width: W,
    height: H,
    hole,
    source: {
      kind: "builtin",
      draw: designed(W, H, (ctx) => {
        // Lid
        ctx.fillStyle = band(ctx, 300, 0, 2900, 0, metal);
        ctx.beginPath();
        ctx.roundRect(300, 0, 2600, 1724, [64, 64, 0, 0]);
        ctx.fill();
        ctx.fillStyle = "#0c0c0e";
        ctx.beginPath();
        ctx.roundRect(310, 10, 2580, 1714, [56, 56, 0, 0]);
        ctx.fill();
        cutHole(ctx, hole);
        ctx.fillStyle = "#1c1f2b";
        ctx.beginPath();
        ctx.arc(W / 2, 42, 11, 0, Math.PI * 2);
        ctx.fill();
        // Base
        ctx.fillStyle = band(ctx, 0, 1724, 0, 1780, [metal[0], metal[metal.length - 1]]);
        ctx.beginPath();
        ctx.roundRect(40, 1724, 3120, 56, [6, 6, 80, 80]);
        ctx.fill();
        ctx.fillStyle = "rgba(0,0,0,0.25)";
        ctx.beginPath();
        ctx.roundRect(W / 2 - 230, 1724, 460, 22, [0, 0, 22, 22]);
        ctx.fill();
      }),
    },
  };
}

function browser(id: string, name: string, dark: boolean): FrameDef {
  const W = 1600;
  const H = 1060;
  const bar = 76;
  const r = 22;
  const hole: FrameHole = { x: 0, y: bar, w: W, h: H - bar, radius: 0, radii: [0, 0, r, r] };
  return {
    id,
    name,
    category: "Window",
    width: W,
    height: H,
    hole,
    source: {
      kind: "builtin",
      draw: designed(W, H, (ctx) => {
        ctx.fillStyle = dark ? "#2a2b2f" : "#e9e9ec";
        ctx.beginPath();
        ctx.roundRect(0, 0, W, H, r);
        ctx.fill();
        cutHole(ctx, hole);
        ctx.strokeStyle = dark ? "rgba(255,255,255,0.08)" : "rgba(0,0,0,0.08)";
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.moveTo(0, bar - 1);
        ctx.lineTo(W, bar - 1);
        ctx.stroke();
        ["#ff5f57", "#febc2e", "#28c840"].forEach((c, i) => {
          ctx.fillStyle = c;
          ctx.beginPath();
          ctx.arc(40 + i * 34, bar / 2, 11, 0, Math.PI * 2);
          ctx.fill();
        });
        ctx.fillStyle = dark ? "#3a3b40" : "#ffffff";
        ctx.beginPath();
        ctx.roundRect(W / 2 - 300, 18, 600, 40, 20);
        ctx.fill();
      }),
    },
  };
}

function landscape(def: FrameDef): FrameDef {
  if (def.source.kind !== "builtin") return def;
  const draw = def.source.draw;
  const { x, y, w, h, radius, radii } = def.hole;
  return {
    ...def,
    id: `${def.id}-landscape`,
    name: `${def.name} (landscape)`,
    width: def.height,
    height: def.width,
    hole: {
      x: def.height - (y + h),
      y: x,
      w: h,
      h: w,
      radius,
      radii: radii ? [radii[3], radii[0], radii[1], radii[2]] : undefined,
    },
    source: {
      kind: "builtin",
      draw: (ctx, cw, ch) => {
        ctx.save();
        ctx.translate(cw, 0);
        ctx.rotate(Math.PI / 2);
        draw(ctx, ch, cw);
        ctx.restore();
      },
    },
  };
}

const GRAPHITE = ["#5b5f66", "#2e3035", "#4a4d53"];
const SILVER = ["#f1f2f4", "#bfc2c7", "#e2e4e7"];
const OCEAN = ["#9cb6cf", "#5d7891", "#8aa5bf"];

const phoneGraphite = phone("phone-graphite", "Phone — Graphite", GRAPHITE, "#3a3c41");
const phoneSilver = phone("phone-silver", "Phone — Silver", SILVER, "#c9ccd1");
const phoneOcean = phone("phone-ocean", "Phone — Ocean", OCEAN, "#7d97b0");
const tabletSpace = tablet("tablet-space", "Tablet — Space", GRAPHITE);
const tabletSilver = tablet("tablet-silver", "Tablet — Silver", SILVER);

export const BUILTIN_FRAMES: FrameDef[] = [
  phoneGraphite,
  phoneSilver,
  phoneOcean,
  landscape(phoneGraphite),
  tabletSpace,
  tabletSilver,
  landscape(tabletSpace),
  laptop("laptop-silver", "Laptop — Silver", ["#c9ccd1", "#eef0f2", "#c9ccd1"]),
  laptop("laptop-midnight", "Laptop — Midnight", ["#2f3540", "#4a5260", "#2f3540"]),
  browser("browser-light", "Browser — Light", false),
  browser("browser-dark", "Browser — Dark", true),
];

export function frameFromScan(f: ScannedFrame): FrameDef {
  return {
    id: `file:${f.path}`,
    name: f.name,
    category: f.category,
    width: f.frameW,
    height: f.frameH,
    hole: f.hole,
    source: { kind: "file", path: f.path, url: fileUrl(f.path) },
  };
}

export function cssRadius(hole: FrameHole, scale: number): string {
  const r = hole.radii ?? [hole.radius, hole.radius, hole.radius, hole.radius];
  return r.map((v) => `${v * scale}px`).join(" ");
}
