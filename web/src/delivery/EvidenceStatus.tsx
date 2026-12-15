import type { Dependency, EvidenceState } from "../types";
import { ObjectLink, commitHref } from "../objectLinks";

export function evidenceCount(status: EvidenceState, count: number): string {
  return status.state === "Fresh" ||
    (status.state === "Failed" && status.last_success !== null)
    ? count.toString().padStart(2, "0")
    : "—";
}

export function evidenceLabel(status: EvidenceState): string {
  switch (status.state) {
    case "NotFetched":
      return "Pending · Not fetched";
    case "Fresh":
      return `Fresh · ${new Date(status.observed_at).toLocaleString()}`;
    case "Failed":
      return `${status.last_success ? `Stale · cached evidence retained (last success ${status.last_success})` : "Unavailable · no successful observation"} · Failed: ${status.error}`;
  }
}

export function Observation({
  label,
  status,
  empty = false,
}: {
  label: string;
  status: EvidenceState | null;
  empty?: boolean;
}) {
  return (
    <p className="muted small">
      {label}: {status ? evidenceLabel(status) : "Unavailable"}
      {empty && status?.state === "Fresh" && " · Verified empty"}
    </p>
  );
}

export function ManifestLink({
  repo,
  commit,
  path,
}: {
  repo: string;
  commit: string | null;
  path: string;
}) {
  const parts = path.split("/");
  const href =
    commit &&
    commitHref(repo, commit) &&
    parts.every((p) => p && p !== "." && p !== "..")
      ? `https://github.com/${repo}/blob/${commit}/${parts.map(encodeURIComponent).join("/")}`
      : undefined;
  return (
    <ObjectLink kind="package" href={href}>
      {path} · {commit?.slice(0, 12) || "Unknown commit"}
    </ObjectLink>
  );
}

export function VersionEvidence({
  repo,
  commit,
  matches,
}: {
  repo: string;
  commit: string | null;
  matches: Dependency[];
}) {
  if (!matches.length) return <span>No verified matching inventory.</span>;
  return (
    <>
      {matches.map((d, i) => (
        <span key={i} style={{ display: "block" }}>
          {d.resolved ? "Resolved" : "Declared"} {d.version} ·{" "}
          <ManifestLink repo={repo} commit={commit} path={d.evidence} />
        </span>
      ))}
    </>
  );
}

export default function EvidenceStatus({
  label,
  status,
}: {
  label: string;
  status: EvidenceState;
}) {
  if (status.state === "Fresh") return null;
  return (
    <p
      role={status.state === "Failed" ? "alert" : "status"}
      className={`evidence-notice ${status.state === "Failed" ? "error" : "muted"}`}
    >
      <strong>{label}:</strong> {evidenceLabel(status)}. Automatic GitHub
      updates fill missing evidence; use Refresh or Retry incomplete to try
      again now.
    </p>
  );
}
