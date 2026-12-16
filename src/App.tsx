import { useCallback, useEffect, useState } from "react";
import { api, errorText, type CaptureSource, type OpenedVideo, type Tools } from "./lib/api";
import { enterPillMode, exitPillMode } from "./lib/window";
import Home from "./components/Home";
import RecordingPill from "./components/RecordingPill";
import Editor from "./components/Editor";
import { useToast } from "./components/Toasts";

export type Origin = "display" | "window" | "import";

type View =
  | { name: "home" }
  | { name: "recording"; source: CaptureSource }
  | { name: "editor"; video: OpenedVideo; origin: Origin };

export default function App() {
  const toast = useToast();
  const [view, setView] = useState<View>({ name: "home" });
  const [tools, setTools] = useState<Tools | null>(null);
  const [preparing, setPreparing] = useState<number | null>(null);

  const refreshTools = useCallback(async (refresh: boolean) => {
    try {
      setTools(await api.getTools(refresh));
    } catch (e) {
      toast(errorText(e), { error: true });
    }
  }, [toast]);

  useEffect(() => {
    refreshTools(false);
  }, [refreshTools]);

  useEffect(() => {
    const un = api.onProgress("prepare-progress", (p) => setPreparing(p));
    return () => {
      un.then((f) => f());
    };
  }, []);

  /** Probe (and if needed transcode a preview of) a file, then open the editor. */
  const openVideo = useCallback(
    async (path: string, origin: Origin) => {
      setPreparing(0);
      try {
        const video = await api.openVideo(path);
        setView({ name: "editor", video, origin });
      } catch (e) {
        toast(`Could not open the video.\n${errorText(e)}`, { error: true });
      } finally {
        setPreparing(null);
      }
    },
    [toast],
  );

  const startRecording = useCallback(
    async (source: CaptureSource) => {
      try {
        await enterPillMode();
        setView({ name: "recording", source });
        await api.startRecording(source, 30);
      } catch (e) {
        await exitPillMode();
        setView({ name: "home" });
        toast(errorText(e), { error: true });
      }
    },
    [toast],
  );

  const stopRecording = useCallback(
    async (source: CaptureSource) => {
      try {
        const rec = await api.stopRecording();
        await exitPillMode();
        await openVideo(rec.path, source.kind);
      } catch (e) {
        await exitPillMode();
        setView({ name: "home" });
        toast(errorText(e), { error: true });
      }
    },
    [openVideo, toast],
  );

  return (
    <>
      {view.name === "home" && (
        <Home tools={tools} onRecheckTools={() => refreshTools(true)} onOpen={openVideo} onRecord={startRecording} />
      )}
      {view.name === "recording" && <RecordingPill source={view.source} onStop={() => stopRecording(view.source)} />}
      {view.name === "editor" && tools && (
        <Editor
          key={view.video.path}
          video={view.video}
          origin={view.origin}
          tools={tools}
          onBack={() => setView({ name: "home" })}
        />
      )}
      {preparing !== null && (
        <div className="busy">
          <div className="spinner" />
          <strong>Preparing video…</strong>
          {preparing > 0 ? (
            <>
              <div className="progress">
                <div style={{ width: `${preparing * 100}%` }} />
              </div>
              <small>Making a preview copy · {Math.round(preparing * 100)}%</small>
            </>
          ) : (
            <small>This might take a moment.</small>
          )}
        </div>
      )}
    </>
  );
}
