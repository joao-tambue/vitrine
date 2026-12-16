import { createContext, useCallback, useContext, useState, type ReactNode } from "react";

interface Toast {
  id: number;
  text: string;
  error?: boolean;
  action?: { label: string; run: () => void };
}

type Show = (text: string, opts?: { error?: boolean; action?: Toast["action"]; ms?: number }) => void;

const ToastContext = createContext<Show>(() => {});

export const useToast = () => useContext(ToastContext);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);

  const show = useCallback<Show>((text, opts = {}) => {
    const id = Date.now() + Math.random();
    setToasts((t) => [...t, { id, text, error: opts.error, action: opts.action }]);
    window.setTimeout(
      () => setToasts((t) => t.filter((x) => x.id !== id)),
      opts.ms ?? (opts.error ? 9000 : 6000),
    );
  }, []);

  return (
    <ToastContext.Provider value={show}>
      {children}
      <div className="toasts" role="status">
        {toasts.map((t) => (
          <div key={t.id} className={`toast ${t.error ? "error" : ""}`}>
            <span>{t.text}</span>
            {t.action && <button onClick={t.action.run}>{t.action.label}</button>}
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}
