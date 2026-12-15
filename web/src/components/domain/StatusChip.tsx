import {
  Circle,
  CircleCheck,
  CircleDashed,
  CircleDot,
  CircleX,
  GitPullRequest,
  TriangleAlert,
} from "lucide-react";
import { stageName, type Stage, type CiSummary } from "../../types";

const icons = {
  neutral: CircleDashed,
  ready: Circle,
  active: CircleDot,
  review: GitPullRequest,
  good: CircleCheck,
  warning: TriangleAlert,
  bad: CircleX,
};
type Tone = keyof typeof icons;
const stages: Record<Stage, Tone> = {
  Backlog: "neutral",
  Ready: "ready",
  InProgress: "active",
  Review: "review",
  Done: "good",
};
const checks: Record<string, Tone> = {
  success: "good",
  passed: "good",
  failed: "bad",
  failure: "bad",
  error: "bad",
  timed_out: "bad",
  action_required: "bad",
  startup_failure: "bad",
  stale: "bad",
  pending: "active",
  queued: "active",
  in_progress: "active",
  waiting: "active",
  cancelled: "warning",
  incomplete: "active",
  unavailable: "warning",
  blocked: "warning",
};
const states: Record<
  "delivery" | "ci" | "deployment" | "merge" | "security",
  Record<string, Tone>
> = {
  ci: checks,
  delivery: {
    clear: "good",
    blocked: "bad",
    "checks failed": "bad",
    "deploy failed": "bad",
    affected: "bad",
    satisfied: "good",
    unresolved: "warning",
    stale: "warning",
    ambiguous: "warning",
  },
  deployment: checks,
  merge: {
    clean: "good",
    merged: "good",
    dirty: "bad",
    conflicting: "bad",
    blocked: "warning",
    behind: "warning",
    unstable: "warning",
    draft: "neutral",
    has_hooks: "active",
  },
  security: {
    high: "bad",
    critical: "bad",
    affected: "bad",
    medium: "warning",
    moderate: "warning",
    low: "neutral",
    unaffected: "good",
    fixed: "good",
    open: "warning",
  },
};
const names = {
  delivery: "Delivery",
  workflow: "Status",
  ci: "CI",
  deployment: "Deployment",
  merge: "Merge",
  security: "Security",
};
type Props = (
  | { domain: "workflow"; stage: Stage; value?: string }
  | { domain: "ci"; value: CiSummary | null }
  | { domain: keyof typeof states; value: string | null | undefined }
) & { compact?: boolean };

export function ciLabel(ci: CiSummary) {
  switch (ci.outcome) {
    case "Failed":
      return `Failed: ${ci.failures.join(", ")}`;
    case "Passed":
      return `Passed · ${ci.total} ${ci.total === 1 ? "check" : "checks"}`;
    case "Incomplete":
      return "Checks incomplete";
    case "Unavailable":
      return "Checks unavailable";
    case "Empty":
      return "No checks";
    case "Skipped":
      return "Skipped / neutral";
    default:
      return ci.outcome;
  }
}

export function StatusChip(props: Props) {
  const { domain, compact } = props;
  const value =
    (typeof props.value === "object" && props.value
      ? ciLabel(props.value)
      : props.value?.trim()) ||
    (domain === "workflow" ? stageName(props.stage) : "");
  if (!value) return null;
  const key = (
    typeof props.value === "object" && props.value ? props.value.outcome : value
  ).toLowerCase();
  const tone: Tone =
    domain === "workflow"
      ? stages[props.stage]
      : (states[domain][key] ?? "neutral");
  const Icon = icons[tone];
  return (
    <span
      className={`status-chip tone-${tone}${compact ? " compact" : ""}`}
      title={`${names[domain]}: ${value}`}
    >
      <Icon size={13} aria-hidden="true" />
      {!compact && domain !== "workflow" && <small>{names[domain]}</small>}
      {value}
    </span>
  );
}
