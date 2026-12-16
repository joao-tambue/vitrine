import { useCallback, useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errorText, type CaptureSource, type Tools } from "../lib/api";
import type { Origin } from "../App";
import { IconFolder, IconMonitor, IconRefresh, IconWindow } from "./Icons";

const VIDEO_EXT = ["mp4", "mov", "m4v", "webm", "mkv", "avi", "wmv", "flv", "mpg", "mpeg", "ts", "3gp"];

interface Props {
  tools: Tools | null;
  onRecheckTools: () => void;
  onOpen: (path: string, origin: Origin) => void;
  onRecord: (source: CaptureSource) => void;
}

export default function Home({ tools, onRecheckTools, onOpen, onRecord }: Props) {
  const [tab, setTab] = useState<"display" | "window">("display");
  const [sources, setSources] = useState<CaptureSource[]>([]);
  const [selected, setSelected] = useState<CaptureSource | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await api.listSources();
      setSources(list);
      setSelected((cur) => list.find((s) => s.id === cur?.id) ?? list.find((s) => s.kind === "display") ?? null);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  // Drop a video file anywhere on the window to open it.
  useEffect(() => {
    const un = getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload;
      if (p.type === "enter" || p.type === "over") setDragging(true);
      else if (p.type === "leave") setDragging(false);
      else if (p.type === "drop") {
        setDragging(false);
        const file = p.paths.find((f) => VIDEO_EXT.includes(f.split(".").pop()?.toLowerCase() ?? ""));
        if (file) onOpen(file, "import");
      }
    });
    return () => {
      un.then((f) => f());
    };
  }, [onOpen]);

  const switchTab = (kind: "display" | "window") => {
    setTab(kind);
    setSelected(sources.find((s) => s.kind === kind) ?? null);
  };

  const importVideo = async () => {
    const file = await open({ multiple: false, directory: false, filters: [{ name: "Video", extensions: VIDEO_EXT }] });
    if (typeof file === "string") onOpen(file, "import");
  };

  const ffmpegMissing = tools !== null && (!tools.ffmpeg || !tools.ffprobe);
  const list = sources.filter((s) => s.kind === tab);
  const counts = {
    display: sources.filter((s) => s.kind === "display").length,
    window: sources.filter((s) => s.kind === "window").length,
  };
  const captureSupported = sources.length > 0;

  return (
    <div className="home">
      <div className="home-card">
        <div className="home-head">
          <div className="logo">V</div>
          <h1>Select source</h1>
          <button className="icon-btn" onClick={load} title="Refresh sources" aria-label="Refresh sources">
            <IconRefresh />
          </button>
        </div>

        {ffmpegMissing && (
          <div className="banner">
            <div style={{ flex: 1 }}>
              <strong>FFmpeg not found.</strong> Vitrine needs it to record and export. {tools!.installHint}
            </div>
            <button className="btn" style={{ height: 28 }} onClick={onRecheckTools}>
              Check again
            </button>
          </div>
        )}

        <div className="tabs" role="tablist">
          <button className={`tab ${tab === "display" ? "active" : ""}`} onClick={() => switchTab("display")}>
            Screens ({counts.display})
          </button>
          <button className={`tab ${tab === "window" ? "active" : ""}`} onClick={() => switchTab("window")}>
            Windows ({counts.window})
          </button>
        </div>

        <div className="source-list">
          {loading ? (
            <div className="empty">Looking for screens and windows…</div>
          ) : error ? (
            <div className="empty" style={{ color: "var(--danger)" }}>{error}</div>
          ) : !captureSupported ? (
            <div className="empty">Screen recording is available on Windows. Import a video to edit it here.</div>
          ) : list.length === 0 ? (
            <div className="empty">Nothing to show here.</div>
          ) : (
            list.map((s) => (
              <button
                key={s.id}
                className={`source ${selected?.id === s.id ? "active" : ""}`}
                onClick={() => setSelected(s)}
                onDoubleClick={() => !ffmpegMissing && onRecord(s)}
              >
                {s.kind === "display" ? <IconMonitor /> : <IconWindow />}
                <div style={{ minWidth: 0 }}>
                  <div className="name">{s.name}</div>
                  <div className="meta">
                    {s.width}×{s.height}
                  </div>
                </div>
              </button>
            ))
          )}
        </div>

        <div className="home-foot">
          <button className="btn big" onClick={importVideo}>
            <IconFolder /> Import video
          </button>
          <button
            className="btn big danger"
            disabled={!selected || ffmpegMissing}
            onClick={() => selected && onRecord(selected)}
          >
            Record
          </button>
        </div>
        <div className="drop-hint">or drop a video file anywhere</div>
      </div>
      {dragging && <div className="drop-overlay">Drop to open the video</div>}
    </div>
  );
}
