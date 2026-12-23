import type { CSSProperties, ReactNode } from "react";
import { ICONS, type IconElement } from "./data";

export type IconName = keyof typeof ICONS;

type Point = [number, number];

function num(value: number): string {
  const text = value.toFixed(3).replace(/\.?0+$/, "");
  return text === "-0" ? "0" : text;
}

function dist(a: Point, b: Point): number {
  return Math.hypot(a[0] - b[0], a[1] - b[1]);
}

/** Rounded polyline/polygon path, same geometry as IconMCP's outline renderer. */
function roundedPolyPath(
  points: Point[],
  closed: boolean,
  radius: number,
  round: boolean | boolean[] = true,
): string {
  const length = points.length;
  const vertices = points.map((point, index) => {
    const entry = { a: point, b: point, c1: null as Point | null, c2: null as Point | null };
    const isOpenEnd = !closed && (index === 0 || index === length - 1);
    const allowRound = Array.isArray(round) ? Boolean(round[index]) : round;
    if (isOpenEnd || !allowRound || radius <= 0) return entry;
    const prev = points[(index - 1 + length) % length]!;
    const next = points[(index + 1) % length]!;
    const prevDist = dist(prev, point);
    const nextDist = dist(next, point);
    if (prevDist < 1e-6 || nextDist < 1e-6) return entry;
    const u = [(prev[0] - point[0]) / prevDist, (prev[1] - point[1]) / prevDist] as Point;
    const v = [(next[0] - point[0]) / nextDist, (next[1] - point[1]) / nextDist] as Point;
    const angle = Math.acos(Math.max(-1, Math.min(1, u[0] * v[0] + u[1] * v[1])));
    if (angle < 0.001 || angle > Math.PI - 0.001) return entry;
    const offset = Math.min(radius / Math.tan(angle / 2), Math.min(prevDist, nextDist) / 2);
    const handle = offset * Math.tan(angle / 2);
    const k = (4 / 3) * Math.tan((Math.PI - angle) / 4) * handle;
    const start: Point = [point[0] + u[0] * offset, point[1] + u[1] * offset];
    const end: Point = [point[0] + v[0] * offset, point[1] + v[1] * offset];
    entry.a = start;
    entry.b = end;
    entry.c1 = [start[0] - u[0] * k, start[1] - u[1] * k];
    entry.c2 = [end[0] - v[0] * k, end[1] - v[1] * k];
    return entry;
  });
  const coordinate = (point: Point) => `${num(point[0])} ${num(point[1])}`;
  const segment = (entry: (typeof vertices)[number]) =>
    entry.c1 && entry.c2
      ? `L${coordinate(entry.a)} C${coordinate(entry.c1)} ${coordinate(entry.c2)} ${coordinate(entry.b)}`
      : `L${coordinate(entry.a)}`;
  if (closed) {
    let d = `M${coordinate(vertices[0]!.b)}`;
    for (let index = 1; index < length; index++) d += " " + segment(vertices[index]!);
    d += " " + segment(vertices[0]!) + " Z";
    return d;
  }
  let d = `M${coordinate(points[0]!)}`;
  for (let index = 1; index < length - 1; index++) d += " " + segment(vertices[index]!);
  return d + ` L${coordinate(points[length - 1]!)}`;
}

function renderElement(element: IconElement, key: number, strokeWidth: number): ReactNode {
  const e = element as Record<string, unknown> & { t: string };
  const common = element.halo ? { opacity: 0.9 } : {};
  switch (e.t) {
    case "path":
      return <path key={key} d={String(e.d)} {...common} />;
    case "poly": {
      const points = e.pts as Point[];
      const radius = 2 * Number(e.rs ?? 1);
      const closed = Boolean(e.closed);
      const round = (e.round as boolean | boolean[] | undefined) ?? true;
      return (
        <path
          key={key}
          d={roundedPolyPath(points, closed, radius, round)}
          {...(e.fill ? { fill: "currentColor", fillRule: "evenodd" as const, stroke: "none" } : {})}
          {...common}
        />
      );
    }
    case "rect": {
      const radius = Math.max(0, Math.min(2 * Number(e.rs ?? 1), Number(e.w) / 2, Number(e.h) / 2));
      return (
        <rect
          key={key}
          x={Number(e.x)}
          y={Number(e.y)}
          width={Number(e.w)}
          height={Number(e.h)}
          rx={radius}
          {...(e.fill ? { fill: "currentColor", stroke: "none" } : {})}
          {...common}
        />
      );
    }
    case "circle":
      return (
        <circle
          key={key}
          cx={Number(e.cx)}
          cy={Number(e.cy)}
          r={Number(e.r)}
          {...(e.fill ? { fill: "currentColor", stroke: "none" } : {})}
          {...common}
        />
      );
    case "ellipse":
      return (
        <ellipse
          key={key}
          cx={Number(e.cx)}
          cy={Number(e.cy)}
          rx={Number(e.rx)}
          ry={Number(e.ry)}
          {...(e.fill ? { fill: "currentColor", stroke: "none" } : {})}
          {...common}
        />
      );
    case "line":
      return (
        <line
          key={key}
          x1={Number(e.x1)}
          y1={Number(e.y1)}
          x2={Number(e.x2)}
          y2={Number(e.y2)}
          {...common}
        />
      );
    case "dot":
      return (
        <circle
          key={key}
          cx={Number(e.cx)}
          cy={Number(e.cy)}
          r={strokeWidth * 0.66}
          fill="currentColor"
          stroke="none"
        />
      );
    default:
      return null;
  }
}

export function Icon({
  name,
  size = 16,
  strokeWidth = 1.375,
  className,
  style,
  title,
}: {
  name: IconName;
  size?: number;
  strokeWidth?: number;
  className?: string;
  style?: CSSProperties;
  title?: string;
}) {
  const elements = ICONS[name] ?? [];
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      className={className ? `icon ${className}` : "icon"}
      style={style}
      role={title ? "img" : undefined}
      aria-hidden={title ? undefined : true}
      aria-label={title}
      focusable="false"
    >
      {title ? <title>{title}</title> : null}
      {elements.map((element, index) => renderElement(element, index, strokeWidth))}
    </svg>
  );
}
