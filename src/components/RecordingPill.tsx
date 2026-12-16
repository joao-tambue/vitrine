import { useEffect, useState } from "react";
import type { CaptureSource } from "../lib/api";
import { formatClock } from "../lib/format";

export default function RecordingPill({ source, onStop }: { source: CaptureSource; onStop: () => void }) {
  const [started] = useState(() => Date.now());
  const [now, setNow] = useState(Date.now());
  const [stopping, setStopping] = useState(false);

  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 250);
    return () => window.clearInterval(t);
  }, []);

  const stop = () => {
    if (stopping) return;
    setStopping(true);
    onStop();
  };

  return (
    <div className="pill" data-tauri-drag-region>
      <div className="rec-dot" data-tauri-drag-region />
      <div className="title" data-tauri-drag-region title={source.name}>
        {stopping ? "Finishing recording…" : source.name}
      </div>
      <div className="timer" data-tauri-drag-region>
        <span className="blink" />
        {formatClock((now - started) / 1000)}
      </div>
      <button className="stop" onClick={stop} disabled={stopping} title="Stop recording" aria-label="Stop recording" />
    </div>
  );
}
