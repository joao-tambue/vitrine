import type { FrameDef, Radii } from "./frames";
import { maskRect, type Layout } from "./layout";

export type Background =
  | { kind: "solid"; color: string }
  | { kind: "gradient"; colors: string[] };

export const BACKGROUNDS: { name: string; bg: Background }[] = [
  { name: "Mist", bg: { kind: "solid", color: "#f2f3f5" } },
  { name: "Paper", bg: { kind: "solid", color: "#ffffff" } },
  { name: "Ink", bg: { kind: "solid", color: "#111318" } },
  { name: "Sunset", bg: { kind: "gradient", colors: ["#8a2387", "#e94057", "#f27121"] } },
  { name: "Lagoon", bg: { kind: "gradient", colors: ["#00c9ff", "#92fe9d"] } },
  { name: "Abyss", bg: { kind: "gradient", colors: ["#1cb5e0", "#000046"] } },
  { name: "Ember", bg: { kind: "gradient", colors: ["#f12711", "#f5af19"] } },
  { name: "Lilac", bg: { kind: "gradient", colors: ["#a18cd1", "#fbc2eb"] } },
  { name: "Slate", bg: { kind: "gradient", colors: ["#0f2027", "#203a43", "#2c5364"] } },
];

export function backgroundCss(bg: Background): string {
  return bg.kind === "solid" ? bg.color : `linear-gradient(135deg, ${bg.colors.join(", ")})`;
}

export interface Shadow {
  opacity: number;
  blur: number;
}

export function paintBackground(
  ctx: CanvasRenderingContext2D,
  l: Layout,
  bg: Background,
  shadow: Shadow | null,
  radii: Radii,
  k = 1,
) {
  const { canvasW: W, canvasH: H } = l;
  ctx.save();
  ctx.setTransform(k, 0, 0, k, 0, 0);
  if (bg.kind === "solid") {
    ctx.fillStyle = bg.color;
  } else {
    const g = ctx.createLinearGradient(0, 0, W, H);
    bg.colors.forEach((c, i) => g.addColorStop(i / (bg.colors.length - 1), c));
    ctx.fillStyle = g;
  }
  ctx.fillRect(0, 0, W, H);

  if (shadow && shadow.opacity > 0 && shadow.blur > 0) {
    const blur = (shadow.blur / 100) * Math.min(W, H);
    ctx.shadowColor = `rgba(0,0,0,${shadow.opacity})`;
    ctx.shadowBlur = blur * k;
    ctx.shadowOffsetY = blur * 0.35 * k;
    ctx.fillStyle = `rgba(0,0,0,${Math.min(1, shadow.opacity + 0.2)})`;
    ctx.beginPath();
    ctx.roundRect(l.posX, l.posY, l.cropW, l.cropH, radii);
    ctx.fill();
  }
  ctx.restore();
}

export function maskRadii(l: Layout, frame: FrameDef | null): Radii {
  if (!frame) {
    const r = l.holeRadius;
    return [r, r, r, r];
  }
  const r = frame.hole.radii ?? [frame.hole.radius, frame.hole.radius, frame.hole.radius, frame.hole.radius];
  return r.map((v) => v * l.scale) as Radii;
}

function canvas(w: number, h: number) {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  return c;
}

function toPng(c: HTMLCanvasElement): Promise<Blob> {
  return new Promise((resolve, reject) =>
    c.toBlob((b) => (b ? resolve(b) : reject(new Error("Could not encode PNG"))), "image/png"),
  );
}

export async function renderBackgroundPng(l: Layout, bg: Background, shadow: Shadow | null, frame: FrameDef | null) {
  const c = canvas(l.canvasW, l.canvasH);
  paintBackground(c.getContext("2d")!, l, bg, frame ? null : shadow, maskRadii(l, frame));
  return toPng(c);
}

export async function renderMaskPng(l: Layout, frame: FrameDef | null) {
  const c = canvas(l.holeW, l.holeH);
  const ctx = c.getContext("2d")!;
  ctx.fillStyle = "#000";
  ctx.fillRect(0, 0, l.holeW, l.holeH);
  const m = maskRect(l, frame === null);
  ctx.fillStyle = "#fff";
  ctx.beginPath();
  ctx.roundRect(m.x, m.y, m.w, m.h, maskRadii(l, frame));
  ctx.fill();
  return toPng(c);
}

export async function renderFramePng(l: Layout, frame: FrameDef) {
  if (frame.source.kind !== "builtin") throw new Error("File frames are passed by path");
  const c = canvas(l.deviceW, l.deviceH);
  frame.source.draw(c.getContext("2d")!, l.deviceW, l.deviceH);
  return toPng(c);
}
