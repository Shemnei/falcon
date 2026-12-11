import type { SyncJob } from "../types";

export function summarizeJobs(jobs: SyncJob[]) {
  const active = jobs.filter((job) => job.state !== "Superseded");
  const failed = active.some((job) =>
    ["Failed", "Partial"].includes(job.state),
  );
  const state = active.some((job) => job.state === "Running")
    ? "Running"
    : active.some((job) => job.state === "Queued")
      ? "Queued"
      : failed
        ? "Incomplete"
        : active.some(
              (job) =>
                job.github &&
                (!job.github.cursor.initialized || job.github.cursor.started),
            )
          ? "Backfilling"
          : active.length
            ? "Up to date"
            : "Not synced";
  const error = active
    .filter((job) => job.error)
    .map((job) => `${job.github?.component || job.source}: ${job.error}`)
    .join("; ");
  const progress = active
    .filter((job) => job.github?.cursor.started)
    .map(
      (job) =>
        `${job.github!.component}: ${job.github!.cursor.target || `${job.github!.cursor.fetched} fetched · page ${job.github!.cursor.page}`}`,
    )
    .join("; ");
  return {
    state,
    failed,
    description: [state, error || progress].filter(Boolean).join(" · "),
  };
}
