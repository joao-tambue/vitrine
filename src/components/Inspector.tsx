import { CROP_PRESETS, type Aspect, type Crop, type Quality } from "../lib/layout";
import { BACKGROUNDS, backgroundCss, type Background, type Shadow } from "../lib/render";

export interface Look {
  background: Background;
  padding: number;
  aspect: Aspect;
  quality: Quality;
  crop: Crop;
  cropPreset: string;
  /** Frameless corner radius, % of the video's short side. */
  radiusPct: number;
  shadow: Shadow;
}

const ASPECTS: { id: Aspect; label: string }[] = [
  { id: "auto", label: "Auto" },
  { id: "9:16", label: "9:16" },
  { id: "4:5", label: "4:5" },
  { id: "3:4", label: "3:4" },
  { id: "1:1", label: "1:1" },
  { id: "16:9", label: "16:9" },
];

const QUALITIES: { id: Quality; label: string }[] = [
  { id: "720p", label: "720p" },
  { id: "1080p", label: "1080p" },
  { id: "4k", label: "4K" },
];

function Section({ title, value, children }: { title: string; value?: string; children: React.ReactNode }) {
  return (
    <div className="section">
      <div className="section-title">
        {title}
        {value && <span>{value}</span>}
      </div>
      {children}
    </div>
  );
}

function Slider(props: { label?: string; value: number; min: number; max: number; step: number; onChange: (v: number) => void }) {
  const input = (
    <input
      className="slider"
      type="range"
      min={props.min}
      max={props.max}
      step={props.step}
      value={props.value}
      onChange={(e) => props.onChange(Number(e.target.value))}
    />
  );
  return props.label ? (
    <label className="slider-row">
      {props.label}
      {input}
    </label>
  ) : (
    input
  );
}

const sameBg = (a: Background, b: Background) => JSON.stringify(a) === JSON.stringify(b);

export default function Inspector({ look, frameless, onChange }: { look: Look; frameless: boolean; onChange: (l: Partial<Look>) => void }) {
  const setCrop = (side: keyof Crop, v: number) => onChange({ crop: { ...look.crop, [side]: v }, cropPreset: "custom" });
  const customColor = look.background.kind === "solid" && !BACKGROUNDS.some((b) => sameBg(b.bg, look.background));

  return (
    <aside className="panel right">
      <h2>Look &amp; export</h2>

      <Section title="Background">
        <div className="row">
          {BACKGROUNDS.map((b) => (
            <button
              key={b.name}
              className={`swatch ${sameBg(b.bg, look.background) ? "active" : ""}`}
              style={{ background: backgroundCss(b.bg) }}
              title={b.name}
              aria-label={`${b.name} background`}
              onClick={() => onChange({ background: b.bg })}
            />
          ))}
          <label className={`swatch swatch-picker ${customColor ? "active" : ""}`} title="Custom colour">
            <input
              type="color"
              value={look.background.kind === "solid" ? look.background.color : "#ffffff"}
              onChange={(e) => onChange({ background: { kind: "solid", color: e.target.value } })}
            />
          </label>
        </div>
      </Section>

      <Section title="Padding" value={`${Math.round(look.padding * 100)}%`}>
        <Slider value={look.padding} min={0} max={0.6} step={0.01} onChange={(padding) => onChange({ padding })} />
      </Section>

      <Section title="Aspect ratio">
        <div className="row">
          {ASPECTS.map((a) => (
            <button key={a.id} className={`chip ${look.aspect === a.id ? "active" : ""}`} onClick={() => onChange({ aspect: a.id })}>
              {a.label}
            </button>
          ))}
        </div>
      </Section>

      <Section title="Quality">
        <div className="row">
          {QUALITIES.map((q) => (
            <button key={q.id} className={`pill-btn ${look.quality === q.id ? "active" : ""}`} onClick={() => onChange({ quality: q.id })}>
              {q.label}
            </button>
          ))}
        </div>
      </Section>

      <Section title={frameless ? "Crop" : "Device crop"}>
        <div className="row" style={{ marginBottom: look.cropPreset === "custom" ? 10 : 0 }}>
          {CROP_PRESETS.map((p) => (
            <button
              key={p.id}
              className={`chip ${look.cropPreset === p.id ? "active" : ""}`}
              onClick={() => onChange({ crop: p.crop, cropPreset: p.id })}
            >
              {p.label}
            </button>
          ))}
          <button className={`chip ${look.cropPreset === "custom" ? "active" : ""}`} onClick={() => onChange({ cropPreset: "custom" })}>
            Custom
          </button>
        </div>
        {look.cropPreset === "custom" &&
          (["top", "bottom", "left", "right"] as const).map((side) => (
            <Slider
              key={side}
              label={side[0].toUpperCase() + side.slice(1)}
              value={look.crop[side]}
              min={0}
              max={0.9}
              step={0.01}
              onChange={(v) => setCrop(side, v)}
            />
          ))}
      </Section>

      {frameless && (
        <>
          <Section title="Corner radius" value={`${look.radiusPct.toFixed(1)}%`}>
            <Slider value={look.radiusPct} min={0} max={20} step={0.5} onChange={(radiusPct) => onChange({ radiusPct })} />
          </Section>
          <Section title="Shadow">
            <Slider label="Opacity" value={look.shadow.opacity} min={0} max={1} step={0.05} onChange={(opacity) => onChange({ shadow: { ...look.shadow, opacity } })} />
            <Slider label="Blur" value={look.shadow.blur} min={0} max={12} step={0.5} onChange={(blur) => onChange({ shadow: { ...look.shadow, blur } })} />
          </Section>
        </>
      )}
    </aside>
  );
}
