const base = { width: 18, height: 18, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", strokeWidth: 2, strokeLinecap: "round" as const, strokeLinejoin: "round" as const };

export const IconRefresh = () => (
  <svg {...base}><path d="M21 12a9 9 0 1 1-2.64-6.36" /><path d="M21 3v6h-6" /></svg>
);
export const IconMonitor = () => (
  <svg {...base}><rect x="3" y="4" width="18" height="12" rx="2" /><path d="M8 20h8M12 16v4" /></svg>
);
export const IconWindow = () => (
  <svg {...base}><rect x="3" y="4" width="18" height="16" rx="2" /><path d="M3 9h18" /></svg>
);
export const IconFolder = () => (
  <svg {...base}><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" /></svg>
);
export const IconBack = () => (
  <svg {...base}><path d="M15 18l-6-6 6-6" /></svg>
);
export const IconDownload = () => (
  <svg {...base}><path d="M12 4v11M7 10l5 5 5-5M5 20h14" /></svg>
);
export const IconPlay = () => (
  <svg width="22" height="22" viewBox="0 0 24 24" fill="currentColor"><path d="M8 5.5v13a1 1 0 0 0 1.5.86l10.5-6.5a1 1 0 0 0 0-1.72L9.5 4.64A1 1 0 0 0 8 5.5z" /></svg>
);
export const IconPause = () => (
  <svg width="22" height="22" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="5" width="4" height="14" rx="1.2" /><rect x="14" y="5" width="4" height="14" rx="1.2" /></svg>
);
export const IconBack5 = () => (
  <svg {...base}><path d="M3 12a9 9 0 1 0 3-6.7L3 8" /><path d="M3 3v5h5" /><text x="12" y="15.5" fontSize="7" textAnchor="middle" fill="currentColor" stroke="none" fontWeight="700">5</text></svg>
);
export const IconFwd5 = () => (
  <svg {...base}><path d="M21 12a9 9 0 1 1-3-6.7L21 8" /><path d="M21 3v5h-5" /><text x="12" y="15.5" fontSize="7" textAnchor="middle" fill="currentColor" stroke="none" fontWeight="700">5</text></svg>
);
export const IconNone = () => (
  <svg {...base}><rect x="5" y="5" width="14" height="14" rx="4" strokeDasharray="3 3" /></svg>
);

export function Logo({ size = 28 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 100 100" role="img" aria-label="Vitrine">
      <rect width="100" height="100" rx="23" fill="#EFE9DD" />
      <path
        d="M20 38 V24 Q20 20 24 20 H38 M80 62 V76 Q80 80 76 80 H62"
        fill="none" stroke="#15171C" strokeWidth="7" strokeLinecap="round"
      />
      <path
        d="M36 34 L50 66 L64 34"
        fill="none" stroke="#1E6B52" strokeWidth="10" strokeLinecap="round" strokeLinejoin="round"
      />
    </svg>
  );
}
