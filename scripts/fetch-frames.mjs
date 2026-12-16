#!/usr/bin/env node
//   npm run frames:fetch                 # everything
//   npm run frames:fetch -- --only=pixel # one group: iphone, ipad, mac, pixel
//   npm run frames:fetch -- --dir=D:\frames
//
// Apple bezels are licensed only for mock-ups of Apple-OS software: they stay
// on this machine and are never committed or bundled.

import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";

const IDENTIFIER = "app.vitrine.desktop";
const MONKR = { repo: "blaineam/Monkr", ref: "7815b1e1515c12ba77844c95e37639e460283abb" };
const AOSP_BASE =
  "https://android.googlesource.com/platform/tools/adt/idea/+/da9b8926a60c863bf15a94c08cc78375877a6159/artwork/resources/device-art-resources";

const APPLE = {
  "iphone-18-pro-max": ["iPhone", "iPhone 18 Pro Max"],
  "iphone-18-pro": ["iPhone", "iPhone 18 Pro"],
  "iphone-17-pro-max": ["iPhone", "iPhone 17 Pro Max"],
  "iphone-17-pro": ["iPhone", "iPhone 17 Pro"],
  "iphone-17-air": ["iPhone", "iPhone Air"],
  "iphone-17": ["iPhone", "iPhone 17"],
  "iphone-16-pro-max": ["iPhone", "iPhone 16 Pro Max"],
  "iphone-16-pro": ["iPhone", "iPhone 16 Pro"],
  "iphone-16-plus": ["iPhone", "iPhone 16 Plus"],
  "iphone-16": ["iPhone", "iPhone 16"],
  "iphone-15-pro-max": ["iPhone", "iPhone 15 Pro Max"],
  "iphone-15-pro": ["iPhone", "iPhone 15 Pro"],
  "iphone-15-plus": ["iPhone", "iPhone 15 Plus"],
  "iphone-15": ["iPhone", "iPhone 15"],
  "ipad-pro-m5-13": ["iPad", "iPad Pro 13 (M5)"],
  "ipad-pro-m5-11": ["iPad", "iPad Pro 11 (M5)"],
  "ipad-air": ["iPad", "iPad Air"],
  "ipad-mini": ["iPad", "iPad mini"],
  "macbook-pro-16": ["Mac", "MacBook Pro 16"],
  "macbook-air-13": ["Mac", "MacBook Air 13"],
  "macbook-neo": ["Mac", "MacBook Neo"],
  "imac-m4-24": ["Mac", "iMac 24 (M4)"],
  "studio-display": ["Mac", "Studio Display"],
  "pro-display-xdr": ["Mac", "Pro Display XDR"],
};

const PIXEL = {
  pixel_10_pro_xl: "Pixel 10 Pro XL",
  pixel_10_pro: "Pixel 10 Pro",
  pixel_10: "Pixel 10",
  pixel_10a: "Pixel 10a",
  pixel_9_pro_xl: "Pixel 9 Pro XL",
  pixel_9_pro: "Pixel 9 Pro",
  pixel_9: "Pixel 9",
  pixel_9a: "Pixel 9a",
  pixel_8_pro: "Pixel 8 Pro",
  pixel_8: "Pixel 8",
  pixel_8a: "Pixel 8a",
  pixel_tablet: "Pixel Tablet",
};

const GROUP_DIRS = { iPhone: "iPhone", iPad: "iPad", Mac: "Mac", Pixel: "Google Pixel" };

function libraryDir() {
  if (process.platform === "win32") return join(process.env.LOCALAPPDATA ?? join(homedir(), "AppData", "Local"), IDENTIFIER, "frames");
  if (process.platform === "darwin") return join(homedir(), "Library", "Application Support", IDENTIFIER, "frames");
  return join(process.env.XDG_DATA_HOME ?? join(homedir(), ".local", "share"), IDENTIFIER, "frames");
}

function args() {
  const out = { dir: libraryDir(), only: null };
  for (const a of process.argv.slice(2)) {
    const [k, v] = a.replace(/^--/, "").split("=");
    if (k === "dir" && v) out.dir = v;
    else if (k === "only" && v) out.only = v.toLowerCase();
    else if (k === "help" || k === "h") {
      console.log("usage: fetch-frames [--dir=<folder>] [--only=iphone|ipad|mac|pixel]");
      process.exit(0);
    }
  }
  return out;
}

const title = (slug) =>
  slug
    .split("-")
    .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
    .join(" ");

const safe = (s) => s.replace(/[<>:"/\\|?*]/g, "");

async function get(url, attempt = 1) {
  let res;
  try {
    res = await fetch(url, { headers: { "user-agent": "vitrine-frame-fetcher" } });
  } catch (e) {
    if (attempt < 3) return get(url, attempt + 1);
    throw e;
  }
  if (!res.ok) {
    if (attempt < 3 && res.status >= 500) return get(url, attempt + 1);
    throw new Error(`${res.status} ${res.statusText} for ${url}`);
  }
  return Buffer.from(await res.arrayBuffer());
}

function findFfmpeg() {
  const candidates = [process.env.VITRINE_FFMPEG, "ffmpeg"].filter(Boolean);
  for (const c of candidates) {
    const r = spawnSync(c, ["-hide_banner", "-version"], { stdio: "ignore" });
    if (r.status === 0) return c;
  }
  return null;
}

async function appleJobs(only) {
  const tree = JSON.parse(
    (await get(`https://api.github.com/repos/${MONKR.repo}/git/trees/${MONKR.ref}?recursive=1`)).toString(),
  );
  const jobs = [];
  for (const node of tree.tree) {
    const m = /^static\/devices\/([^/]+)\/([^/]+)\.png$/.exec(node.path);
    if (!m || !APPLE[m[1]]) continue;
    const [group, device] = APPLE[m[1]];
    if (only && group.toLowerCase() !== only) continue;
    jobs.push({
      group,
      file: safe(`${device} - ${title(m[2])}.png`),
      fetch: () => get(`https://raw.githubusercontent.com/${MONKR.repo}/${MONKR.ref}/${node.path}`),
    });
  }
  return jobs;
}

function pixelJobs(only, ffmpeg) {
  if (only && only !== "pixel") return [];
  if (!ffmpeg) {
    console.warn("! FFmpeg not found: skipping Pixel frames (they ship as WebP and need converting).");
    return [];
  }
  return Object.entries(PIXEL).map(([slug, device]) => ({
    group: "Pixel",
    file: safe(`${device}.png`),
    fetch: async () => {
      // Gitiles serves raw files base64-encoded with ?format=TEXT.
      const b64 = await get(`${AOSP_BASE}/${slug}/back.webp?format=TEXT`);
      const tmp = join(tmpdir(), `vitrine-${slug}-${process.pid}`);
      writeFileSync(`${tmp}.webp`, Buffer.from(b64.toString(), "base64"));
      const r = spawnSync(ffmpeg, ["-v", "error", "-y", "-i", `${tmp}.webp`, "-pix_fmt", "rgba", `${tmp}.png`]);
      try {
        if (r.status !== 0) throw new Error(`could not convert ${slug}: ${r.stderr?.toString().trim()}`);
        return readFileSync(`${tmp}.png`);
      } finally {
        rmSync(`${tmp}.webp`, { force: true });
        rmSync(`${tmp}.png`, { force: true });
      }
    },
  }));
}

async function runPool(jobs, size, work) {
  let next = 0;
  await Promise.all(
    Array.from({ length: Math.min(size, jobs.length) }, async () => {
      while (next < jobs.length) await work(jobs[next++]);
    }),
  );
}

const LICENSES = `# Vitrine frame library

These frames were downloaded by \`scripts/fetch-frames.mjs\`. They live on this
machine only: do not commit or redistribute them.

## iPhone, iPad, Mac
Product bezels from Apple Design Resources
(https://developer.apple.com/design/resources/), as PNG exports kept in
https://github.com/${MONKR.repo} (commit ${MONKR.ref}).
Apple licenses them for creating mock-ups of user interfaces for software that
runs on Apple operating systems, and for showing those mock-ups. Use them for
that purpose only.

## Google Pixel
Android Studio device art, from the Android Open Source Project
(${AOSP_BASE}).
Copyright The Android Open Source Project, Apache License 2.0
(https://www.apache.org/licenses/LICENSE-2.0). Converted from WebP to PNG.
`;

async function main() {
  const { dir, only } = args();
  if (only && !["iphone", "ipad", "mac", "pixel"].includes(only)) {
    console.error(`Unknown group "${only}". Use iphone, ipad, mac or pixel.`);
    process.exit(2);
  }
  const ffmpeg = findFfmpeg();
  console.log(`Frame library: ${dir}`);

  const jobs = [...(only === "pixel" ? [] : await appleJobs(only)), ...pixelJobs(only, ffmpeg)];
  let fetched = 0;
  let skipped = 0;
  const failed = [];

  await runPool(jobs, 4, async (job) => {
    const folder = join(dir, GROUP_DIRS[job.group]);
    const target = join(folder, job.file);
    if (existsSync(target)) {
      skipped++;
      return;
    }
    try {
      const bytes = await job.fetch();
      mkdirSync(folder, { recursive: true });
      writeFileSync(target, bytes);
      fetched++;
      console.log(`  + ${GROUP_DIRS[job.group]}/${job.file}`);
    } catch (e) {
      failed.push(`${job.file}: ${e.message}`);
    }
  });

  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "LICENSES.md"), LICENSES);

  const total = readdirSync(dir, { withFileTypes: true })
    .filter((d) => d.isDirectory())
    .reduce((n, d) => n + readdirSync(join(dir, d.name)).filter((f) => f.endsWith(".png")).length, 0);
  console.log(`\nDone: ${fetched} downloaded, ${skipped} already there, ${failed.length} failed. ${total} frames in the library.`);
  for (const f of failed) console.log(`  ! ${f}`);
  if (failed.length) process.exit(1);
}

main().catch((e) => {
  console.error(e.message ?? e);
  process.exit(1);
});
