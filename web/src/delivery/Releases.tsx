import { useState } from "react";
import { Box, Rocket, ArrowUpRight, CheckCircle2, Package } from "lucide-react";
import { StatusChip } from "../components/domain/StatusChip";
import { ResourceStatus } from "../components/primitives/ResourceStatus";
import { IncludedWork, Attention } from "../entities/DeliverySummary";
import {
  ObjectLink,
  commitHref,
  scopeHref,
  nodeId,
  releaseHref,
} from "../objectLinks";
import { Dependencies } from "./Dependencies";
import { ReleaseExposure } from "./Security";
import type {
  AppState,
  Developer,
  DeliveryReport,
  ReleaseReport,
  Snapshot,
} from "../types";
import { useReleaseWork } from "../work/evidence";
import { safeUrl } from "../api";
import EvidenceStatus, { evidenceCount } from "./EvidenceStatus";
import { HistoryPages, useRepository } from "./history";
export function Releases({
  repo,
  data,
  developer,
}: {
  repo: DeliveryReport;
  data: AppState;
  developer?: Developer;
}) {
  return (
    <div className="release-main">
      <div className="section-heading">
        <h2>
          <Rocket size={17} /> Upcoming release
        </h2>
        <span className="badge">Branch candidate</span>
      </div>
      <EvidenceStatus
        label="Upcoming candidate"
        status={repo.components.upcoming}
      />
      {repo.upcoming ? (
        <>
          <ReleaseCard data={data} repo={repo} upcoming />
          <details className="setting-card">
            <summary>
              Dependency changes since latest release{" "}
              <span className="count">
                {repo.upcoming.investigation.changes?.length ?? "—"}
              </span>
            </summary>
            {repo.upcoming.investigation.changes === null ? (
              <p className="muted">
                Dependency changes unavailable: fresh inventories and release
                baselines required.
              </p>
            ) : repo.upcoming.investigation.changes.length ? (
              repo.upcoming.investigation.changes.map((change, i) => (
                <p className="dependency-change" key={i}>
                  {change}
                </p>
              ))
            ) : (
              <p className="muted">No observed dependency changes.</p>
            )}
          </details>
          {repo.releases[0] && (
            <div className="unreleased-fixes">
              {repo.advisories.map((advisory, i) =>
                repo.upcoming!.exposure[i] === "Unaffected" &&
                repo.releases[0].exposure[i] === "Affected" ? (
                  <div key={i}>
                    <CheckCircle2 size={15} />
                    <ObjectLink
                      kind="advisory"
                      href={scopeHref(
                        "GitHub",
                        repo.name,
                        [],
                        nodeId(
                          "advisory",
                          repo.name,
                          advisory.id,
                          advisory.package,
                        ),
                      )}
                    >
                      {advisory.id} · {advisory.package}
                    </ObjectLink>
                    <span>Verified fix awaiting release</span>
                  </div>
                ) : null,
              )}
            </div>
          )}
        </>
      ) : repo.components.upcoming.state === "Fresh" ? (
        <p className="muted">No upcoming release candidate available.</p>
      ) : null}
      <div className="section-heading">
        <h2>
          <Box size={17} /> Published releases
        </h2>
        <span className="count">
          {evidenceCount(repo.components.releases, repo.release_count)}
        </span>
      </div>
      <EvidenceStatus
        label="Published releases"
        status={repo.components.releases}
      />
      {!repo.release_count && repo.components.releases.state === "Fresh" && (
        <p className="muted">No published releases.</p>
      )}
      <HistoryPages repo={repo} />
      {repo.published.map((summary) => (
        <ReleaseCard
          data={data}
          developer={developer?.name}
          key={summary.tag}
          summary={summary}
          repo={repo}
        />
      ))}
    </div>
  );
}
function ReleaseCard({
  data,
  developer,
  summary,
  repo,
  upcoming = false,
}: {
  data: AppState;
  developer?: string;
  summary?: DeliveryReport["published"][number];
  repo: DeliveryReport;
  upcoming?: boolean;
}) {
  const [open, setOpen] = useState(upcoming);
  const detail = useRepository(
    data,
    summary && open
      ? new URLSearchParams({
          repo: repo.name,
          kind: "release",
          tag: summary.tag,
          developer: developer ?? "",
        })
      : null,
  );
  const report = upcoming
    ? repo.upcoming
    : detail.data?.repositories[0]?.releases.find(
        (r) => r.release.tag === summary?.tag,
      );
  const evidence = useReleaseWork(data, open ? report : undefined);
  const items = new Map(evidence.data?.items.map((i) => [i.id, i]));
  const release = summary ?? repo.upcoming!.release;
  const inventory =
    summary?.inventory ?? repo.upcoming!.release.inventory.status;
  const prs = summary ? summary.prs : repo.upcoming!.investigation.prs?.length;
  return (
    <details
      className={`release-card ${upcoming ? "upcoming" : ""}`}
      open={open}
      onToggle={(e) => setOpen(e.currentTarget.open)}
    >
      <summary>
        <div className="release-icon">
          {upcoming ? <Rocket size={18} /> : <Package size={18} />}
        </div>
        <div>
          <strong>
            <ObjectLink
              href={releaseHref(repo.name, release.tag, upcoming)}
              kind="release"
            >
              {release.tag}
            </ObjectLink>
          </strong>
          <small>
            {upcoming
              ? "Changes already on the release branch"
              : release.published_at
                ? new Date(release.published_at).toLocaleDateString(undefined, {
                    year: "numeric",
                    month: "short",
                    day: "numeric",
                  })
                : "Publication date unknown"}
          </small>
        </div>
        <span className="badge">
          {prs?.toString().padStart(2, "0") ?? "—"} PRs
        </span>
        <StatusChip
          compact
          domain="delivery"
          value={summary?.status ?? repo.upcoming!.investigation.status}
        />
        {inventory.state !== "Fresh" && (
          <span className="badge amber">
            {inventory.state === "Failed"
              ? "Inventory unavailable / stale"
              : "Inventory not fetched"}
          </span>
        )}
        <span className="release-chevron">⌄</span>
      </summary>
      <ResourceStatus resource={detail} label="release details" />
      <ResourceStatus
        resource={evidence}
        label="included work"
        partial={evidence.data?.truncated}
      />
      {open && report && (
        <ReleaseContent
          report={report}
          repo={detail.data?.repositories[0] ?? repo}
          items={items}
          upcoming={upcoming}
        />
      )}
    </details>
  );
}

function ReleaseContent({
  report,
  repo,
  items,
  upcoming,
}: {
  report: ReleaseReport;
  repo: DeliveryReport;
  items: Map<string, Snapshot["items"][number]>;
  upcoming: boolean;
}) {
  const release = report.release;
  return (
    <div className="release-content">
      <EvidenceStatus
        label="Commit resolution"
        status={release.resolved_commit.status}
      />
      <EvidenceStatus
        label="Dependency inventory"
        status={release.inventory.status}
      />
      {safeUrl(release.url) && (
        <a href={safeUrl(release.url)} target="_blank" rel="noreferrer">
          View source release
          <ArrowUpRight size={12} />
        </a>
      )}
      <code className="commit-sha">
        Resolved commit:{" "}
        <ObjectLink
          kind="commit"
          href={commitHref(repo.name, release.resolved_commit.value.sha)}
        >
          {release.resolved_commit.value.sha || "unavailable"}
        </ObjectLink>
      </code>
      <p className="field-help">
        Inventory commit:{" "}
        <ObjectLink
          kind="commit"
          href={commitHref(repo.name, release.inventory.value.commit)}
        >
          {release.inventory.value.commit || "unavailable"}
        </ObjectLink>
      </p>
      {release.notes.map((note, i) => (
        <p className="field-help" key={i}>
          {note}
        </p>
      ))}
      <Attention investigation={report.investigation} items={items} />
      <div className="included-work">
        <IncludedWork report={report} items={items} />
      </div>
      <Dependencies {...{ repo, report, upcoming }} />
      <ReleaseExposure {...{ repo, report }} />
    </div>
  );
}
