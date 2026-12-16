import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface Tools {
  ffmpeg: string | null;
  ffprobe: string | null;
  h264Encoder: string | null;
  ffmpegVersion: string | null;
  installHint: string;
}

export interface VideoInfo {
  width: number;
  height: number;
  duration: number;
  fps: number;
  codec: string;
  pixFmt: string;
  hasAudio: boolean;
}

export interface OpenedVideo {
  path: string;
  previewPath: string;
  info: VideoInfo;
  proxied: boolean;
}

export interface CaptureSource {
  id: string;
  name: string;
  kind: "display" | "window";
  x: number;
  y: number;
  width: number;
  height: number;
  primary: boolean;
}

export interface SourceThumbnail {
  /** JPEG data URL, or null when the source cannot be previewed (minimised, protected). */
  image: string | null;
  /** App icon as a PNG data URL (windows only). */
  icon: string | null;
}

export interface ScannedFrame {
  path: string;
  name: string;
  category: string;
  frameW: number;
  frameH: number;
  hole: { x: number; y: number; w: number; h: number; radius: number };
  thumb: string | null;
}

export interface ExportLayout {
  canvasW: number;
  canvasH: number;
  deviceW: number;
  deviceH: number;
  holeX: number;
  holeY: number;
  holeW: number;
  holeH: number;
  cropX: number;
  cropY: number;
  cropW: number;
  cropH: number;
  posX: number;
  posY: number;
}

export interface ExportJob {
  source: string;
  output: string;
  trimStart: number;
  trimEnd: number;
  fps: number;
  hasAudio: boolean;
  bitrateKbps: number;
  backgroundPng: string;
  maskPng: string;
  framePng: string | null;
  layout: ExportLayout;
}

export const api = {
  getTools: (refresh = false) => invoke<Tools>("get_tools", { refresh }),
  openVideo: (path: string) => invoke<OpenedVideo>("open_video", { path }),
  listSources: () => invoke<CaptureSource[]>("list_sources"),
  sourceThumbnail: (source: CaptureSource, maxSize = 480) =>
    invoke<SourceThumbnail>("source_thumbnail", { source, maxSize }),
  startRecording: (source: CaptureSource, fps = 30) =>
    invoke<string>("start_recording", { source, fps }),
  stopRecording: () => invoke<{ path: string; seconds: number }>("stop_recording"),
  setCaptureExcluded: (excluded: boolean) => invoke<void>("set_capture_excluded", { excluded }),
  scanFrames: (dir: string) => invoke<ScannedFrame[]>("scan_frames", { dir }),
  frameLibraryDir: () => invoke<string | null>("frame_library_dir"),
  defaultExportPath: () => invoke<string>("default_export_path"),
  exportVideo: (job: ExportJob) => invoke<string>("export_video", { job }),
  cancelExport: () => invoke<boolean>("cancel_export"),

  writeRenderLayer: async (name: string, blob: Blob) => {
    const bytes = new Uint8Array(await blob.arrayBuffer());
    return invoke<string>("write_render_layer", bytes, { headers: { "x-name": name } });
  },

  onProgress: (event: "export-progress" | "prepare-progress", cb: (p: number) => void): Promise<UnlistenFn> =>
    listen<number>(event, (e) => cb(e.payload)),
};

export const fileUrl = (path: string) => convertFileSrc(path);

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return JSON.stringify(e);
}

export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}
