import type { Snapshot, Item } from "../types";
export interface Point {
  at: string;
  counts: { dimension: string; label: string; count: number }[];
}
export interface Timeline {
  definitions: Record<string, string>;
  detail_observed_at?: string | null;
  previous_start: string;
  previous_end: string;
  trends?: Trends;
  dimensions: Record<string, Dimension>;
  pull_requests?: PrReport;
  matching: number;
  points: Point[];
  weekly: Point[];
  baseline: Point | null;
  observed_at: string | null;
  start: string;
  end: string;
  items: Item[];
  detail?: Snapshot;
}
export const breakdowns = ["Source", "Scope", "Status", "CI"] as const;
export const metricViews = [
  "Overview",
  "Pull requests",
  "Reviews",
  "Developers",
  "Breakdowns",
] as const;
export function metricTab(view: (typeof metricViews)[number]) {
  return view === "Developers"
    ? "Developer"
    : view === "Breakdowns"
      ? breakdowns[0]
      : view;
}
export type Breakdown = (typeof breakdowns)[number];
export function recentRange(days: number) {
  const end = new Date();
  const start = new Date(end);
  start.setUTCDate(start.getUTCDate() - days + 1);
  return {
    start: start.toISOString().slice(0, 10),
    end: end.toISOString().slice(0, 10),
  };
}
export function rangeLabel(start: string, end: string, withYear = false) {
  if (!(Date.parse(start) <= Date.parse(end))) return "Custom dates";
  const dates = new Intl.DateTimeFormat(undefined, {
    timeZone: "UTC",
    month: "short",
    day: "numeric",
    ...(withYear || start.slice(0, 4) !== end.slice(0, 4)
      ? { year: "numeric" }
      : {}),
  });
  return dates.formatRange(new Date(start), new Date(end));
}
export interface GroupCount {
  trend: Trend | null;
  dimension: string;
  label: string;
  current: number | null;
  previous: number | null;
  delta: number | null;
  share: number | null;
}
export interface Trend {
  delta: number;
  percent: number | null;
}
export type Trends = Record<string, Trend>;
export interface Dimension {
  groups: GroupCount[];
  total: number;
}
export interface Distribution {
  median: number | null;
  p90: number | null;
  measured: number;
  eligible: number;
}
interface Totals {
  prs: number;
  opened: number;
  closed: number;
  merged: number;
  opened_coverage: number;
  closed_coverage: number;
  merged_coverage: number;
  additions: number;
  deletions: number;
  lines_coverage: number;
  observed_hours: Record<string, number>;
}
interface Evidence {
  id: string;
  key: string;
  reviewer: string;
  start: string | null;
  submitted: string;
  seconds: number | null;
  changed_lines: number | null;
  seconds_per_line: number | null;
}
export interface Reviews {
  diff_count: number;
  max_wait: number;
  rounds: number;
  known_diffs: number;
  changed_lines: number | null;
  weighted: number | null;
  timed: number;
  diffs: {
    id: string;
    key: string;
    added: number | null;
    removed: number | null;
    files: number | null;
    rounds: number;
    reviewers: number;
  }[];
  timing: Record<string, { rows?: Evidence[]; distribution: Distribution }>;
  queue_age: Distribution;
  pending: { id: string; key: string; seconds: number | null }[];
}
export interface PrReport {
  through: string | null;
  state_counts: Record<string, number>;
  matching?: number;
  total: Totals;
  developers: Record<string, Totals>;
  repositories: Record<string, Totals>;
  rows?: {
    item: Item;
    author: string;
    opened: boolean | null;
    closed: boolean | null;
    merged: boolean | null;
    merge_seconds: number | null;
    additions: number | null;
    deletions: number | null;
    observed_hours: Record<string, number>;
  }[];
  reviews?: Reviews;
  merge_time: Distribution;
  merge_time_by_size: Record<string, Distribution>;
  activity: Record<
    string,
    {
      unmapped: boolean;
      reviewed: number;
      rounds: number;
      seconds_per_line: number | null;
      timed: number;
    }
  >;
}
export function elapsed(s: number | null | undefined) {
  if (s == null) return "—";
  if (s < 60) return s > 0 && s < 1 ? "<1s" : `${Math.round(s)}s`;
  const m = Math.round(s / 60);
  return m < 60
    ? `${m}m`
    : m < 1440
      ? `${(m / 60).toFixed(1)}h`
      : `${(m / 1440).toFixed(1)}d`;
}
export function rate(v: number | null) {
  return v === null
    ? "—"
    : v > 0 && v < 0.1
      ? "<0.1 s/line"
      : `${v.toLocaleString(undefined, { maximumFractionDigits: 1 })} s/line`;
}
