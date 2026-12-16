import { describe, expect, it } from "vitest";
import { canvasSize, computeLayout, framelessSubject, maskRect, NO_CROP, type LayoutInput } from "./layout";

const phone = {
  width: 1000,
  height: 2000,
  hole: { x: 50, y: 50, w: 900, h: 1900, radius: 100 },
};

const base: LayoutInput = { aspect: "9:16", quality: "1080p", padding: 0.1, crop: NO_CROP, subject: phone };

describe("canvasSize", () => {
  it("maps aspect + quality to an even output size", () => {
    expect(canvasSize(base)).toEqual({ w: 1080, h: 1920 });
    expect(canvasSize({ ...base, aspect: "16:9", quality: "720p" })).toEqual({ w: 1280, h: 720 });
    expect(canvasSize({ ...base, aspect: "1:1", quality: "4k" })).toEqual({ w: 2160, h: 2160 });
  });

  it("auto follows the visible subject's shape", () => {
    const s = canvasSize({ ...base, aspect: "auto", subject: framelessSubject(1920, 1080, 0) });
    expect(s).toEqual({ w: 1920, h: 1080 });
    const top = canvasSize({ ...base, aspect: "auto", crop: { top: 0, bottom: 0.5, left: 0, right: 0 } });
    expect(top.w / top.h).toBeCloseTo(1, 1);
  });

  it("caps the long side and keeps sizes even", () => {
    const tall = canvasSize({ ...base, aspect: "auto", quality: "4k", subject: framelessSubject(500, 3001, 0) });
    expect(Math.max(tall.w, tall.h)).toBeLessThanOrEqual(4096);
    expect(tall.w % 2).toBe(0);
    expect(tall.h % 2).toBe(0);
  });
});

describe("computeLayout", () => {
  it("fits the subject inside the padding and centres it", () => {
    const l = computeLayout(base);
    expect(l.deviceH).toBe(Math.round(1920 * 0.9));
    expect(l.deviceW).toBe(864);
    expect(l.posX).toBe((1080 - l.cropW) / 2);
    expect(l.posY).toBe(Math.round((1920 - l.cropH) / 2));
    expect(l.holeX).toBe(Math.round(50 * l.scale));
    expect(l.holeRadius).toBeCloseTo(100 * l.scale);
  });

  it("zooms the visible part when cropping", () => {
    const full = computeLayout(base);
    const top = computeLayout({ ...base, crop: { top: 0, bottom: 0.5, left: 0, right: 0 } });
    expect(top.scale).toBeGreaterThan(full.scale);
    expect(top.cropY).toBe(0);
    expect(top.cropH).toBe(Math.round(top.deviceH * 0.5));
  });

  it("keeps the hole and crop inside the device", () => {
    for (const padding of [0, 0.05, 0.3, 0.6]) {
      for (const crop of [NO_CROP, { top: 0.25, bottom: 0.25, left: 0.1, right: 0.33 }]) {
        const l = computeLayout({ ...base, padding, crop });
        expect(l.holeX + l.holeW).toBeLessThanOrEqual(l.deviceW);
        expect(l.holeY + l.holeH).toBeLessThanOrEqual(l.deviceH);
        expect(l.cropX + l.cropW).toBeLessThanOrEqual(l.deviceW);
        expect(l.cropY + l.cropH).toBeLessThanOrEqual(l.deviceH);
        expect(l.posX).toBeGreaterThanOrEqual(0);
        expect(l.posY).toBeGreaterThanOrEqual(0);
      }
    }
  });

  it("clamps impossible crops", () => {
    const l = computeLayout({ ...base, crop: { top: 0.8, bottom: 0.8, left: 0, right: 0 } });
    expect(l.cropH).toBeGreaterThan(0);
    expect(l.cropY + l.cropH).toBeLessThanOrEqual(l.deviceH);
  });
});

describe("maskRect", () => {
  it("rounds the whole screen for device frames", () => {
    const l = computeLayout(base);
    expect(maskRect(l, false)).toEqual({ x: 0, y: 0, w: l.holeW, h: l.holeH, r: l.holeRadius });
  });

  it("rounds the visible rectangle for frameless videos", () => {
    const l = computeLayout({
      ...base,
      subject: framelessSubject(1920, 1080, 40),
      crop: { top: 0.5, bottom: 0, left: 0, right: 0 },
    });
    const m = maskRect(l, true);
    expect(m.y).toBe(l.cropY);
    expect(m.h).toBe(l.cropH);
  });
});
