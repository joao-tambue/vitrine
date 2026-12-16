import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, type RefObject } from "react";
import type { FrameDef } from "../lib/frames";
import type { Layout } from "../lib/layout";
import { maskRadii, paintBackground, type Background, type Shadow } from "../lib/render";

interface Props {
  layout: Layout;
  frame: FrameDef | null;
  background: Background;
  shadow: Shadow;
  videoUrl: string;
  videoRef: RefObject<HTMLVideoElement | null>;
  onVideoError: (message: string) => void;
}

const radiusCss = (r: number[]) => r.map((v) => `${v}px`).join(" ");

function Stage({ layout: l, frame, background, shadow, videoUrl, videoRef, onVideoError }: Props) {
  const areaRef = useRef<HTMLDivElement>(null);
  const bgRef = useRef<HTMLCanvasElement>(null);
  const frameRef = useRef<HTMLCanvasElement>(null);
  const [box, setBox] = useState({ w: 0, h: 0 });

  useLayoutEffect(() => {
    const el = areaRef.current;
    if (!el) return;
    const ro = new ResizeObserver(([entry]) => {
      setBox({ w: entry.contentRect.width, h: entry.contentRect.height });
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const fit = box.w > 0 ? Math.min(box.w / l.canvasW, box.h / l.canvasH) : 0;
  const dpr = window.devicePixelRatio || 1;
  const k = fit * dpr;
  const radii = useMemo(() => maskRadii(l, frame), [l, frame]);
  const frameless = frame === null;

  useEffect(() => {
    const c = bgRef.current;
    if (!c || k <= 0) return;
    c.width = Math.max(1, Math.round(l.canvasW * k));
    c.height = Math.max(1, Math.round(l.canvasH * k));
    paintBackground(c.getContext("2d")!, l, background, frameless ? shadow : null, radii, k);
  }, [l, background, shadow, frameless, k, radii]);

  useEffect(() => {
    const c = frameRef.current;
    if (!c || !frame || frame.source.kind !== "builtin" || k <= 0) return;
    c.width = Math.max(1, Math.round(l.deviceW * k));
    c.height = Math.max(1, Math.round(l.deviceH * k));
    const ctx = c.getContext("2d")!;
    ctx.clearRect(0, 0, c.width, c.height);
    frame.source.draw(ctx, c.width, c.height);
  }, [frame, l.deviceW, l.deviceH, k]);

  return (
    <div className="canvas-area">
      <div className="stage-wrap" ref={areaRef}>
        {fit > 0 && (
          <div className="stage-box" style={{ width: l.canvasW * fit, height: l.canvasH * fit }}>
            <div className="stage" style={{ width: l.canvasW, height: l.canvasH, transform: `scale(${fit})` }}>
              <canvas ref={bgRef} style={{ left: 0, top: 0, width: l.canvasW, height: l.canvasH }} />
              <div
                style={{
                  left: l.posX,
                  top: l.posY,
                  width: l.cropW,
                  height: l.cropH,
                  overflow: "hidden",
                  borderRadius: frameless ? radiusCss(radii) : 0,
                }}
              >
                <div className="abs" style={{ left: -l.cropX, top: -l.cropY, width: l.deviceW, height: l.deviceH }}>
                  <div
                    className="abs"
                    style={{
                      left: l.holeX,
                      top: l.holeY,
                      width: l.holeW,
                      height: l.holeH,
                      overflow: "hidden",
                      borderRadius: frameless ? 0 : radiusCss(radii),
                    }}
                  >
                    <video
                      ref={videoRef}
                      src={videoUrl}
                      playsInline
                      preload="auto"
                      onError={(e) => onVideoError(e.currentTarget.error?.message || "This video cannot be previewed.")}
                    />
                  </div>
                  {frame?.source.kind === "builtin" && (
                    <canvas
                      ref={frameRef}
                      className="abs"
                      style={{ left: 0, top: 0, width: l.deviceW, height: l.deviceH, pointerEvents: "none" }}
                    />
                  )}
                  {frame?.source.kind === "file" && (
                    <img
                      className="abs"
                      src={frame.source.url}
                      alt=""
                      draggable={false}
                      style={{ left: 0, top: 0, width: l.deviceW, height: l.deviceH, pointerEvents: "none" }}
                    />
                  )}
                </div>
              </div>
            </div>
          </div>
        )}
      </div>
      <div className="stage-size">
        {l.canvasW}×{l.canvasH}
      </div>
    </div>
  );
}

export default memo(Stage);
