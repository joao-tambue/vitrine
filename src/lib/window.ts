import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { api } from "./api";

const FULL = { w: 1280, h: 820, minW: 960, minH: 620 };

export async function enterPillMode() {
  const win = getCurrentWindow();
  await win.setMinSize(null);
  await win.setResizable(false);
  await win.setDecorations(false);
  await win.setSize(new LogicalSize(440, 64));
  await win.setAlwaysOnTop(true);
  await api.setCaptureExcluded(true).catch(() => {});
}

export async function exitPillMode() {
  const win = getCurrentWindow();
  await api.setCaptureExcluded(false).catch(() => {});
  await win.setAlwaysOnTop(false);
  await win.setDecorations(true);
  await win.setResizable(true);
  await win.setSize(new LogicalSize(FULL.w, FULL.h));
  await win.setMinSize(new LogicalSize(FULL.minW, FULL.minH));
  await win.center();
  await win.setFocus();
}
