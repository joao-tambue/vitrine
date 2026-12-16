import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, errorText, fileName, fileUrl, type OpenedVideo, type Tools } from "../lib/api";
import { BUILTIN_FRAMES, FRAMELESS_ID, frameFromScan, type FrameDef } from "../lib/frames";
import { BITRATE_KBPS, computeLayout, framelessSubject, NO_CROP, type Subject } from "../lib/layout";
import { renderBackgroundPng, renderFramePng, renderMaskPng } from "../lib/render";
import type { Origin } from "../App";
import FramesPanel from "./FramesPanel";
import Inspector, { type Look } from "./Inspector";
import Stage from "./Stage";
import Timeline from "./Timeline";
import { IconBack, IconDownload } from "./Icons";
import { useToast } from "./Toasts";

const FRAMES_DIR_KEY = "vitrine.framesDir";

type ExportState =
  | { phase: "idle" }
  | { phase: "running"; progress: number; cancelling: boolean }
  | { phase: "done"; path: string };

function initialLook(origin: Origin): Look {
  return {
    background: { kind: "gradient", colors: ["#a18cd1", "#fbc2eb"] },
    padding: origin === "display" ? 0.06 : 0.14,
    aspect: "auto",
    quality: "1080p",
    crop: NO_CROP,
    cropPreset: "full",
    radiusPct: 1.5,
    shadow: { opacity: 0.35, blur: 4 },
  };
}

interface Props {
  video: OpenedVideo;
  origin: Origin;
  tools: Tools;
  onBack: () => void;
}

export default function Editor({ video, origin, tools, onBack }: Props) {
  const toast = useToast();
  const videoRef = useRef<HTMLVideoElement>(null);
  const [look, setLook] = useState<Look>(() => initialLook(origin));
  const [frameId, setFrameId] = useState(FRAMELESS_ID);
  const [duration, setDuration] = useState(video.info.duration);
  const [trim, setTrim] = useState<[number, number]>([0, video.info.duration]);
  const [framesDir, setFramesDir] = useState<string | null>(() => localStorage.getItem(FRAMES_DIR_KEY));
  const [userFrames, setUserFrames] = useState<FrameDef[]>([]);
  const [libraryFrames, setLibraryFrames] = useState<FrameDef[]>([]);
  const [scanning, setScanning] = useState(false);
  const [exporting, setExporting] = useState<ExportState>({ phase: "idle" });

  useEffect(() => {
    let alive = true;
    api
      .frameLibraryDir()
      .then((dir) => (dir ? api.scanFrames(dir) : []))
      .then((found) => alive && setLibraryFrames(found.map(frameFromScan)))
      .catch((e) => alive && toast(errorText(e), { error: true }));
    return () => {
      alive = false;
    };
  }, [toast]);

  useEffect(() => {
    if (!framesDir) {
      setUserFrames([]);
      return;
    }
    let alive = true;
    setScanning(true);
    api
      .scanFrames(framesDir)
      .then((found) => {
        if (!alive) return;
        setUserFrames(found.map(frameFromScan));
        if (found.length === 0) toast("No PNG frames with a transparent screen were found in that folder.");
      })
      .catch((e) => alive && toast(errorText(e), { error: true }))
      .finally(() => alive && setScanning(false));
    return () => {
      alive = false;
    };
  }, [framesDir, toast]);

  const pickFramesDir = (dir: string | null) => {
    if (dir) localStorage.setItem(FRAMES_DIR_KEY, dir);
    else localStorage.removeItem(FRAMES_DIR_KEY);
    setFramesDir(dir);
  };

  const frames = useMemo(() => {
    const seen = new Set<string>();
    return [...libraryFrames, ...userFrames, ...BUILTIN_FRAMES].filter((f) => !seen.has(f.id) && !!seen.add(f.id));
  }, [libraryFrames, userFrames]);
  const frame = frameId === FRAMELESS_ID ? null : (frames.find((f) => f.id === frameId) ?? null);

  const subject: Subject = useMemo(() => {
    if (frame) return { width: frame.width, height: frame.height, hole: frame.hole };
    const { width, height } = video.info;
    return framelessSubject(width, height, (look.radiusPct / 100) * Math.min(width, height));
  }, [frame, video.info, look.radiusPct]);

  const layout = useMemo(
    () => computeLayout({ aspect: look.aspect, quality: look.quality, padding: look.padding, crop: look.crop, subject }),
    [look.aspect, look.quality, look.padding, look.crop, subject],
  );

  const changeLook = useCallback((patch: Partial<Look>) => setLook((l) => ({ ...l, ...patch })), []);

  const selectFrame = (id: string) => {
    setFrameId(id);
    if (id !== FRAMELESS_ID && look.aspect === "auto" && frameId === FRAMELESS_ID) {
      const f = frames.find((x) => x.id === id);
      if (f && f.height > f.width) changeLook({ aspect: "9:16", padding: 0.14 });
    }
  };

  useEffect(() => {
    const v = videoRef.current;
    if (!v) return;
    const ready = () => {
      if (Number.isFinite(v.duration) && v.duration > 0) {
        setDuration(v.duration);
        setTrim(([a, b]) => [a, b <= 0 || b > v.duration ? v.duration : b]);
      }
      v.play().catch(() => {});
    };
    v.addEventListener("loadedmetadata", ready, { once: true });
    return () => v.removeEventListener("loadedmetadata", ready);
  }, []);

  const runExport = async () => {
    if (!tools.ffmpeg) {
      toast(`FFmpeg was not found. ${tools.installHint}`, { error: true });
      return;
    }
    const output = await save({
      defaultPath: await api.defaultExportPath(),
      filters: [{ name: "MP4 video", extensions: ["mp4"] }],
    });
    if (!output) return;

    videoRef.current?.pause();
    setExporting({ phase: "running", progress: 0, cancelling: false });
    const un = await api.onProgress("export-progress", (p) =>
      setExporting((s) => (s.phase === "running" ? { ...s, progress: p } : s)),
    );
    try {
      const [bg, mask, framePng] = await Promise.all([
        renderBackgroundPng(layout, look.background, look.shadow, frame).then((b) => api.writeRenderLayer("background.png", b)),
        renderMaskPng(layout, frame).then((b) => api.writeRenderLayer("mask.png", b)),
        !frame
          ? Promise.resolve(null)
          : frame.source.kind === "file"
            ? Promise.resolve(frame.source.path)
            : renderFramePng(layout, frame).then((b) => api.writeRenderLayer("frame.png", b)),
      ]);
      const path = await api.exportVideo({
        source: video.path,
        output,
        trimStart: trim[0],
        trimEnd: trim[1],
        fps: video.info.fps,
        hasAudio: video.info.hasAudio,
        bitrateKbps: BITRATE_KBPS[look.quality],
        backgroundPng: bg,
        maskPng: mask,
        framePng,
        layout,
      });
      setExporting({ phase: "done", path });
    } catch (e) {
      setExporting({ phase: "idle" });
      const msg = errorText(e);
      if (msg !== "Export cancelled.") toast(`Export failed.\n${msg.slice(-400)}`, { error: true });
      else toast("Export cancelled.");
    } finally {
      un();
    }
  };

  const cancelExport = () => {
    setExporting((s) => (s.phase === "running" ? { ...s, cancelling: true } : s));
    api.cancelExport();
  };

  return (
    <div className="editor">
      <header className="toolbar">
        <button className="icon-btn" onClick={onBack} title="Back to sources" aria-label="Back">
          <IconBack />
        </button>
        <div className="file" title={video.path}>
          {fileName(video.path)}
          <small>
            {video.info.width}×{video.info.height} · {video.info.fps.toFixed(0)} fps{video.proxied ? " · preview copy" : ""}
          </small>
        </div>
        <button className="btn primary" onClick={runExport} disabled={exporting.phase === "running"}>
          <IconDownload /> Export
        </button>
      </header>

      <div className="workspace">
        <FramesPanel
          frames={frames}
          selected={frameId}
          onSelect={selectFrame}
          framesDir={framesDir}
          scanning={scanning}
          onPickDir={pickFramesDir}
        />
        <Stage
          layout={layout}
          frame={frame}
          background={look.background}
          shadow={look.shadow}
          videoUrl={fileUrl(video.previewPath)}
          videoRef={videoRef}
          onVideoError={(m) => toast(`Preview error: ${m}`, { error: true })}
        />
        <Inspector look={look} frameless={!frame} onChange={changeLook} />
      </div>

      <Timeline videoRef={videoRef} duration={duration} trim={trim} onTrim={setTrim} />

      {exporting.phase === "running" && (
        <div className="modal-bg">
          <div className="modal">
            <h3>Exporting video</h3>
            <div className={`progress ${exporting.progress <= 0 ? "indeterminate" : ""}`}>
              <div style={{ width: `${exporting.progress * 100}%` }} />
            </div>
            <div className="pct">{exporting.progress > 0 ? `${(exporting.progress * 100).toFixed(1)}%` : "Starting…"}</div>
            <div className="actions">
              <button className="btn" onClick={cancelExport} disabled={exporting.cancelling}>
                {exporting.cancelling ? "Cancelling…" : "Cancel"}
              </button>
            </div>
          </div>
        </div>
      )}
      {exporting.phase === "done" && (
        <div className="modal-bg">
          <div className="modal">
            <h3>Export finished</h3>
            <p>{exporting.path}</p>
            <div className="actions">
              <button className="btn" onClick={() => setExporting({ phase: "idle" })}>
                Close
              </button>
              <button
                className="btn primary"
                onClick={() => {
                  revealItemInDir(exporting.path).catch((e) => toast(errorText(e), { error: true }));
                  setExporting({ phase: "idle" });
                }}
              >
                Show in folder
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
