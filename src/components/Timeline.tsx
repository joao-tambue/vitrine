import { useEffect, useRef, useState, type RefObject } from "react";
import { formatTime } from "../lib/format";
import { IconBack5, IconFwd5, IconPause, IconPlay } from "./Icons";

interface Props {
  videoRef: RefObject<HTMLVideoElement | null>;
  duration: number;
  trim: [number, number];
  onTrim: (t: [number, number]) => void;
}

const MIN_CLIP = 0.2;

export default function Timeline({ videoRef, duration, trim, onTrim }: Props) {
  const trackRef = useRef<HTMLDivElement>(null);
  const [time, setTime] = useState(0);
  const [playing, setPlaying] = useState(false);
  const trimRef = useRef(trim);
  trimRef.current = trim;

  useEffect(() => {
    let raf = 0;
    const tick = () => {
      const v = videoRef.current;
      if (v) {
        const [a, b] = trimRef.current;
        if (!v.paused && v.currentTime >= b) {
          v.currentTime = a;
        }
        setTime(v.currentTime);
        setPlaying(!v.paused);
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [videoRef]);

  const seek = (t: number) => {
    const v = videoRef.current;
    if (v) v.currentTime = Math.min(Math.max(0, t), duration);
  };

  const togglePlay = () => {
    const v = videoRef.current;
    if (!v) return;
    if (v.paused) {
      const [a, b] = trimRef.current;
      if (v.currentTime < a || v.currentTime >= b - 0.05) v.currentTime = a;
      v.play().catch(() => {});
    } else {
      v.pause();
    }
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      if (target.tagName === "INPUT" || target.tagName === "SELECT" || target.tagName === "TEXTAREA") return;
      const v = videoRef.current;
      if (!v) return;
      const [a, b] = trimRef.current;
      if (e.code === "Space") {
        e.preventDefault();
        togglePlay();
      } else if (e.key === "ArrowLeft") {
        seek(v.currentTime - (e.shiftKey ? 5 : 1 / 30));
      } else if (e.key === "ArrowRight") {
        seek(v.currentTime + (e.shiftKey ? 5 : 1 / 30));
      } else if (e.key.toLowerCase() === "i") {
        onTrim([Math.min(v.currentTime, b - MIN_CLIP), b]);
      } else if (e.key.toLowerCase() === "o") {
        onTrim([a, Math.max(v.currentTime, a + MIN_CLIP)]);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const timeAt = (clientX: number) => {
    const r = trackRef.current!.getBoundingClientRect();
    return Math.min(1, Math.max(0, (clientX - r.left) / r.width)) * duration;
  };

  const drag = (which: "start" | "end") => (e: React.PointerEvent) => {
    e.stopPropagation();
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    videoRef.current?.pause();
    const move = (ev: PointerEvent) => {
      const t = timeAt(ev.clientX);
      const [a, b] = trimRef.current;
      const next: [number, number] =
        which === "start" ? [Math.min(t, b - MIN_CLIP), b] : [a, Math.max(t, a + MIN_CLIP)];
      onTrim(next);
      seek(which === "start" ? next[0] : next[1]);
    };
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
  };

  const scrub = (e: React.PointerEvent) => {
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    seek(timeAt(e.clientX));
    const move = (ev: PointerEvent) => seek(timeAt(ev.clientX));
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
  };

  const pct = (t: number) => `${duration > 0 ? (t / duration) * 100 : 0}%`;

  return (
    <div className="timeline">
      <div className="times">
        <span>{formatTime(time)}</span>
        <span className="sel">
          Clip {formatTime(trim[0])} → {formatTime(trim[1])} · {formatTime(trim[1] - trim[0])}
        </span>
        <span>{formatTime(duration)}</span>
      </div>
      <div className="track" ref={trackRef} onPointerDown={scrub}>
        <div className="range" style={{ left: pct(trim[0]), width: `calc(${pct(trim[1] - trim[0])})` }} />
        <div className="handle" style={{ left: pct(trim[0]) }} onPointerDown={drag("start")} title="Clip start (I)" />
        <div className="handle" style={{ left: pct(trim[1]) }} onPointerDown={drag("end")} title="Clip end (O)" />
        <div className="playhead" style={{ left: pct(time) }} />
      </div>
      <div className="controls">
        <button className="icon-btn" onClick={() => seek(time - 5)} title="Back 5 s (Shift+←)" aria-label="Back 5 seconds">
          <IconBack5 />
        </button>
        <button className="play" onClick={togglePlay} title="Play / pause (Space)" aria-label={playing ? "Pause" : "Play"}>
          {playing ? <IconPause /> : <IconPlay />}
        </button>
        <button className="icon-btn" onClick={() => seek(time + 5)} title="Forward 5 s (Shift+→)" aria-label="Forward 5 seconds">
          <IconFwd5 />
        </button>
      </div>
    </div>
  );
}
