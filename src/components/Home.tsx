import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errorText, type CaptureSource, type SourceThumbnail, type Tools } from "../lib/api";
import type { Origin } from "../App";
import { IconFolder, IconMonitor, IconRefresh, IconWindow, Logo } from "./Icons";

const VIDEO_EXT = ["mp4", "mov", "m4v", "webm", "mkv", "avi", "wmv", "flv", "mpg", "mpeg", "ts", "3gp"];
const REFRESH_MS = 2500;

type Kind = "display" | "window";

interface Props {
  tools: Tools | null;
  onRecheckTools: () => void;
  onOpen: (path: string, origin: Origin) => void;
  onRecord: (source: CaptureSource) => void;
}

function mergeStable(prev: CaptureSource[], next: CaptureSource[]): CaptureSource[] {
  const byId = new Map(next.map((s) => [s.id, s]));
  const kept = prev.filter((s) => byId.has(s.id)).map((s) => byId.get(s.id)!);
  const added = next.filter((s) => !prev.some((p) => p.id === s.id));
  return [...kept, ...added];
}

const displayName = (s: CaptureSource) => s.name.replace(/ — \d+×\d+$/, "");

export default function Home({ tools, onRecheckTools, onOpen, onRecord }: Props) {
  const [tab, setTab] = useState<Kind>("display");
  const [sources, setSources] = useState<CaptureSource[]>([]);
  const [thumbs, setThumbs] = useState<Record<string, SourceThumbnail>>({});
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const sourcesRef = useRef<CaptureSource[]>([]);

  const loadList = useCallback(async (): Promise<CaptureSource[]> => {
    try {
      const list = mergeStable(sourcesRef.current, await api.listSources());
      sourcesRef.current = list;
      setSources(list);
      setError(null);
      return list;
    } catch (e) {
      setError(errorText(e));
      return sourcesRef.current;
    } finally {
      setLoading(false);
    }
  }, []);

  const loadThumbs = useCallback(async (list: CaptureSource[], alive: () => boolean) => {
    await Promise.all(
      list.map(async (s) => {
        try {
          const t = await api.sourceThumbnail(s);
          if (!alive()) return;
          // Keep the last good picture if this one came back empty.
          setThumbs((m) => ({ ...m, [s.id]: { image: t.image ?? m[s.id]?.image ?? null, icon: t.icon ?? m[s.id]?.icon ?? null } }));
        } catch {
          /* the window closed between listing and capturing */
        }
      }),
    );
  }, []);

  const [tick, setTick] = useState(0);
  useEffect(() => {
    let alive = true;
    let timer = 0;
    const run = async () => {
      const list = await loadList();
      await loadThumbs(list.filter((s) => s.kind === tab), () => alive);
      if (alive) timer = window.setTimeout(run, REFRESH_MS);
    };
    run();
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [tab, tick, loadList, loadThumbs]);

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

  const importVideo = async () => {
    const file = await open({ multiple: false, directory: false, filters: [{ name: "Video", extensions: VIDEO_EXT }] });
    if (typeof file === "string") onOpen(file, "import");
  };

  const ffmpegMissing = tools !== null && (!tools.ffmpeg || !tools.ffprobe);
  const list = sources.filter((s) => s.kind === tab);
  const selected =
    list.find((s) => s.id === selectedId) ?? (tab === "display" ? list.find((s) => s.primary) ?? list[0] : undefined) ?? null;
  const counts = {
    display: sources.filter((s) => s.kind === "display").length,
    window: sources.filter((s) => s.kind === "window").length,
  };
  const captureSupported = sources.length > 0;
  const canRecord = !!selected && !ffmpegMissing;

  return (
    <div className="home">
      <header className="home-bar">
        <div className="brand">
          <Logo size={26} />
          <span>Vitrine</span>
        </div>
        <button className="btn" onClick={importVideo}>
          <IconFolder /> Import video
        </button>
      </header>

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

      <div className="home-toolbar">
        <h1>What do you want to record?</h1>
        <div className="segmented" role="tablist">
          {(["display", "window"] as const).map((k) => (
            <button
              key={k}
              role="tab"
              aria-selected={tab === k}
              className={tab === k ? "active" : ""}
              onClick={() => setTab(k)}
            >
              {k === "display" ? "Entire screen" : "Window"}
              <span className="count">{counts[k]}</span>
            </button>
          ))}
        </div>
        <button className="icon-btn" onClick={() => setTick((t) => t + 1)} title="Refresh" aria-label="Refresh">
          <IconRefresh />
        </button>
      </div>

      <main className={`source-grid ${tab}`}>
        {loading ? (
          <div className="empty">Looking for screens and windows…</div>
        ) : error ? (
          <div className="empty" style={{ color: "var(--danger)" }}>{error}</div>
        ) : !captureSupported ? (
          <div className="empty">Screen recording is not available on this system yet. Import a video to edit it here.</div>
        ) : list.length === 0 ? (
          <div className="empty">{tab === "window" ? "No open windows to record." : "No screens found."}</div>
        ) : (
          list.map((s) => {
            const t = thumbs[s.id];
            return (
              <button
                key={s.id}
                className={`tile ${selected?.id === s.id ? "active" : ""}`}
                onClick={() => setSelectedId(s.id)}
                onDoubleClick={() => !ffmpegMissing && onRecord(s)}
                title={s.name}
              >
                <div className="tile-shot" style={{ aspectRatio: tab === "display" ? `${s.width} / ${s.height}` : undefined }}>
                  {t?.image ? (
                    <img src={t.image} alt="" draggable={false} />
                  ) : (
                    <span className="tile-placeholder">{s.kind === "display" ? <IconMonitor /> : <IconWindow />}</span>
                  )}
                </div>
                <div className="tile-label">
                  {t?.icon ? (
                    <img className="app-icon" src={t.icon} alt="" />
                  ) : s.kind === "display" ? (
                    <IconMonitor />
                  ) : (
                    <IconWindow />
                  )}
                  <span className="tile-name">{displayName(s)}</span>
                  {s.kind === "display" && (
                    <span className="tile-meta">
                      {s.width}×{s.height}
                    </span>
                  )}
                </div>
              </button>
            );
          })
        )}
      </main>

      <footer className="home-foot">
        <span className="drop-hint">Double-click a preview to start, or drop a video file anywhere to edit it.</span>
        <button className="btn danger record" disabled={!canRecord} onClick={() => selected && onRecord(selected)}>
          <span className="rec-mark" /> Record
        </button>
      </footer>

      {dragging && <div className="drop-overlay">Drop to open the video</div>}
    </div>
  );
}
