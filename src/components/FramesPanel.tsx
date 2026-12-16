import { useEffect, useMemo, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FRAMELESS_ID, type FrameDef } from "../lib/frames";
import { IconNone } from "./Icons";

function Thumb({ frame }: { frame: FrameDef }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const fit = 32 / Math.max(frame.width, frame.height);
  const w = Math.max(1, Math.round(frame.width * fit));
  const h = Math.max(1, Math.round(frame.height * fit));
  useEffect(() => {
    const c = ref.current;
    if (!c || frame.source.kind !== "builtin") return;
    const dpr = window.devicePixelRatio || 1;
    c.width = w * dpr;
    c.height = h * dpr;
    frame.source.draw(c.getContext("2d")!, c.width, c.height);
  }, [frame, w, h]);
  return (
    <div className="thumb">
      {frame.source.kind === "builtin" ? (
        <canvas ref={ref} style={{ width: w, height: h }} />
      ) : (
        <img src={frame.source.thumbUrl ?? frame.source.url} alt="" loading="lazy" decoding="async" />
      )}
    </div>
  );
}

interface Props {
  frames: FrameDef[];
  selected: string;
  onSelect: (id: string) => void;
  framesDir: string | null;
  scanning: boolean;
  onPickDir: (dir: string | null) => void;
}

export default function FramesPanel({ frames, selected, onSelect, framesDir, scanning, onPickDir }: Props) {
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState("All");

  const categories = useMemo(
    () => ["All", "Frameless", ...Array.from(new Set(frames.map((f) => f.category)))],
    [frames],
  );

  const q = query.trim().toLowerCase();
  const visible = frames.filter(
    (f) => (category === "All" || f.category === category) && (!q || f.name.toLowerCase().includes(q)),
  );
  const showFrameless = (category === "All" || category === "Frameless") && (!q || "frameless".includes(q));

  const pick = async () => {
    const dir = await open({ directory: true, multiple: false, title: "Folder with PNG device frames" });
    if (typeof dir === "string") onPickDir(dir);
  };

  return (
    <aside className="panel left">
      <div className="panel-head">
        <h2>Device frames</h2>
        <input className="search" placeholder="Search frames…" value={query} onChange={(e) => setQuery(e.target.value)} />
        <select className="select" value={category} onChange={(e) => setCategory(e.target.value)}>
          {categories.map((c) => (
            <option key={c}>{c}</option>
          ))}
        </select>
      </div>
      <div className="frame-list">
        {showFrameless && (
          <button
            className={`frame-item ${selected === FRAMELESS_ID ? "active" : ""}`}
            onClick={() => onSelect(FRAMELESS_ID)}
          >
            <div className="thumb">
              <IconNone />
            </div>
            <span className="label">Frameless (radius &amp; shadow)</span>
          </button>
        )}
        {visible.map((f) => (
          <button key={f.id} className={`frame-item ${selected === f.id ? "active" : ""}`} onClick={() => onSelect(f.id)} title={f.name}>
            <Thumb frame={f} />
            <span className="label">{f.name}</span>
          </button>
        ))}
        {!showFrameless && visible.length === 0 && <div className="empty">No frames found</div>}
      </div>
      <div className="frames-foot">
        <button className="btn" onClick={pick} disabled={scanning}>
          {scanning ? "Scanning…" : framesDir ? "Change frames folder" : "Add frames folder…"}
        </button>
        {framesDir && (
          <div className="path" title={framesDir}>
            {framesDir}{" "}
            <a href="#" onClick={(e) => { e.preventDefault(); onPickDir(null); }}>remove</a>
          </div>
        )}
      </div>
    </aside>
  );
}
