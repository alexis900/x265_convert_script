import { useEffect, useRef, useState, type ReactNode } from "react";

export const BASE = import.meta.env.BASE_URL.replace(/\/$/, "");

export function apiUrl(path: string): string {
  return BASE + "/" + path.replace(/^\//, "");
}

export async function apiJson<T>(path: string, options?: RequestInit): Promise<T> {
  const response = await fetch(apiUrl(path), { cache: "no-store", ...options });
  if (!response.ok) throw new Error("HTTP " + response.status);
  return (await response.json()) as T;
}

export function useLiveData<T>(
  topics: string,
  event: string,
  initialPath: string,
  initial: T,
): T {
  const [data, setData] = useState<T>(initial);
  useEffect(() => {
    let alive = true;
    apiJson<T>(initialPath)
      .then((value) => {
        if (alive) setData(value);
      })
      .catch(() => {});
    const source = new EventSource(
      apiUrl("events?topics=" + encodeURIComponent(topics)),
    );
    const listener = (message: MessageEvent) => {
      try {
        setData(JSON.parse(message.data) as T);
      } catch {
        /* ignore malformed event */
      }
    };
    source.addEventListener(event, listener as EventListener);
    return () => {
      alive = false;
      source.removeEventListener(event, listener as EventListener);
      source.close();
    };
  }, [topics, event, initialPath]);
  return data;
}

export function formatSize(bytes: number | undefined | null, locale = "es"): string {
  const value = Number(bytes || 0);
  if (!value) return "—";
  const format = (number: number, digits: number) =>
    new Intl.NumberFormat(locale, {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    }).format(number);
  if (value >= 1024 ** 3) {
    return format(value / 1024 ** 3, 2) + " GB";
  }
  if (value >= 1024 ** 2) {
    return format(value / 1024 ** 2, 1) + " MB";
  }
  return Math.round(value / 1024) + " KB";
}

export function formatElapsed(seconds: number | undefined | null, locale = "es"): string {
  const total = Math.max(0, Math.round(Number(seconds || 0)));
  const minutes = Math.floor(total / 60);
  const secs = total % 60;
  const number = (value: number) => new Intl.NumberFormat(locale).format(value);
  return minutes > 0 ? `${number(minutes)}m ${number(secs)}s` : `${number(secs)}s`;
}

export function fmt(value: number | undefined | null, locale = "es"): string {
  return new Intl.NumberFormat(locale, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  }).format(Number(value || 0));
}

export function formatNumber(value: number | undefined | null, locale = "es"): string {
  return new Intl.NumberFormat(locale).format(Number(value || 0));
}

export function promptToken(promptText: string): string | null {
  const current = localStorage.getItem("x265RetryToken") || "";
  const value = window.prompt(promptText, current);
  if (value === null) return null;
  localStorage.setItem("x265RetryToken", value);
  return value;
}

export function Sparkline({
  values,
  maxValue,
  width = 100,
  height = 30,
  stroke = "#22c55e",
}: {
  values: number[];
  maxValue?: number;
  width?: number;
  height?: number;
  stroke?: string;
}) {
  const max = Math.max(1e-6, maxValue ?? Math.max(...values, 1));
  const count = Math.max(values.length, 2);
  const points = values.length
    ? values
        .map((value, index) => {
          const x = (index / (count - 1)) * width;
          const y = height - 1 - Math.min(1, Math.max(0, value / max)) * (height - 3);
          return `${x.toFixed(2)},${y.toFixed(2)}`;
        })
        .join(" ")
    : `0,${height} ${width},${height}`;
  return (
    <svg
      className="spark"
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
    >
      <polyline stroke={stroke} points={points} />
    </svg>
  );
}

export function Section({
  title,
  children,
}: {
  title?: string;
  children: ReactNode;
}) {
  return (
    <section className="wrap">
      {title ? <h2>{title}</h2> : null}
      {children}
    </section>
  );
}

export function useSamples(
  value: number,
  sampleKey: unknown,
  enabled: boolean,
  max = 60,
): number[] {
  const [samples, setSamples] = useState<number[]>([]);
  const wasEnabled = useRef(false);
  useEffect(() => {
    if (!enabled) {
      if (wasEnabled.current) setSamples([]);
      wasEnabled.current = false;
      return;
    }
    wasEnabled.current = true;
    setSamples((current) => [...current, Number.isFinite(value) ? value : 0].slice(-max));
  }, [sampleKey, value, enabled, max]);
  return samples;
}
