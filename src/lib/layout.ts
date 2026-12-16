import type { ExportLayout } from "./api";

export type Aspect = "auto" | "9:16" | "4:5" | "1:1" | "16:9" | "3:4";
export type Quality = "720p" | "1080p" | "4k";

export interface Crop {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

export const NO_CROP: Crop = { top: 0, bottom: 0, left: 0, right: 0 };

export const CROP_PRESETS: { id: string; label: string; crop: Crop }[] = [
  { id: "full", label: "Full", crop: NO_CROP },
  { id: "top", label: "Top half", crop: { top: 0, bottom: 0.5, left: 0, right: 0 } },
  { id: "bottom", label: "Bottom half", crop: { top: 0.5, bottom: 0, left: 0, right: 0 } },
  { id: "middle", label: "Middle", crop: { top: 0.25, bottom: 0.25, left: 0, right: 0 } },
];

export interface Subject {
  width: number;
  height: number;
  hole: { x: number; y: number; w: number; h: number; radius: number };
}

export interface LayoutInput {
  aspect: Aspect;
  quality: Quality;
  padding: number;
  crop: Crop;
  subject: Subject;
}

export interface Layout extends ExportLayout {
  scale: number;
  holeRadius: number;
}

const SHORT_SIDE: Record<Quality, number> = { "720p": 720, "1080p": 1080, "4k": 2160 };
const MAX_SIDE = 4096;

export const BITRATE_KBPS: Record<Quality, number> = { "720p": 6000, "1080p": 12000, "4k": 35000 };

const ASPECT_RATIO: Record<Exclude<Aspect, "auto">, number> = {
  "9:16": 9 / 16,
  "4:5": 4 / 5,
  "1:1": 1,
  "16:9": 16 / 9,
  "3:4": 3 / 4,
};

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const even = (v: number) => Math.max(2, Math.floor(v / 2) * 2);

export function normalizeCrop(c: Crop): Crop {
  const top = clamp(c.top, 0, 0.9);
  const left = clamp(c.left, 0, 0.9);
  return {
    top,
    left,
    bottom: clamp(c.bottom, 0, 0.95 - top),
    right: clamp(c.right, 0, 0.95 - left),
  };
}

function visibleSize(subject: Subject, crop: Crop) {
  return {
    w: subject.width * (1 - crop.left - crop.right),
    h: subject.height * (1 - crop.top - crop.bottom),
  };
}

export function canvasSize(input: LayoutInput): { w: number; h: number } {
  const crop = normalizeCrop(input.crop);
  const vis = visibleSize(input.subject, crop);
  const ratio = input.aspect === "auto" ? vis.w / vis.h : ASPECT_RATIO[input.aspect];
  const short = SHORT_SIDE[input.quality];
  let w = ratio >= 1 ? short * ratio : short;
  let h = ratio >= 1 ? short : short / ratio;
  const over = Math.max(w, h) / MAX_SIDE;
  if (over > 1) {
    w /= over;
    h /= over;
  }
  return { w: even(w), h: even(h) };
}

export function computeLayout(input: LayoutInput): Layout {
  const crop = normalizeCrop(input.crop);
  const { subject } = input;
  const { w: canvasW, h: canvasH } = canvasSize(input);
  const pad = clamp(input.padding, 0, 0.6);
  const vis = visibleSize(subject, crop);

  const scale = Math.min((canvasW * (1 - pad)) / vis.w, (canvasH * (1 - pad)) / vis.h);

  const deviceW = Math.max(2, Math.round(subject.width * scale));
  const deviceH = Math.max(2, Math.round(subject.height * scale));

  const holeX = Math.round(subject.hole.x * scale);
  const holeY = Math.round(subject.hole.y * scale);
  const holeW = Math.max(2, Math.min(deviceW - holeX, Math.round(subject.hole.w * scale)));
  const holeH = Math.max(2, Math.min(deviceH - holeY, Math.round(subject.hole.h * scale)));

  const cropX = Math.round(deviceW * crop.left);
  const cropY = Math.round(deviceH * crop.top);
  const cropW = Math.max(2, Math.min(deviceW - cropX, Math.round(deviceW * (1 - crop.left - crop.right))));
  const cropH = Math.max(2, Math.min(deviceH - cropY, Math.round(deviceH * (1 - crop.top - crop.bottom))));

  return {
    canvasW,
    canvasH,
    deviceW,
    deviceH,
    holeX,
    holeY,
    holeW,
    holeH,
    cropX,
    cropY,
    cropW,
    cropH,
    posX: Math.round((canvasW - cropW) / 2),
    posY: Math.round((canvasH - cropH) / 2),
    scale,
    holeRadius: subject.hole.radius * scale,
  };
}

export function framelessSubject(videoW: number, videoH: number, radiusPx: number): Subject {
  return { width: videoW, height: videoH, hole: { x: 0, y: 0, w: videoW, h: videoH, radius: radiusPx } };
}

export function maskRect(l: Layout, frameless: boolean) {
  if (!frameless) return { x: 0, y: 0, w: l.holeW, h: l.holeH, r: l.holeRadius };
  const x = Math.max(0, l.cropX - l.holeX);
  const y = Math.max(0, l.cropY - l.holeY);
  return { x, y, w: Math.min(l.cropW, l.holeW - x), h: Math.min(l.cropH, l.holeH - y), r: l.holeRadius };
}
