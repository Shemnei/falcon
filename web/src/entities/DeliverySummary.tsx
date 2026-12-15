import {
  ArrowRight,
  GitBranch,
  GitPullRequest,
  Network,
  OctagonAlert,
  ShieldAlert,
  Waypoints,
  Package,
  Activity,
} from "lucide-react";
import type {
  DeliveryReport,
  Item,
  ReleaseReport,
  Snapshot,
  Deployment,
} from "../types";
import {
  ObjectLink,
  releaseHref,
  repoHref,
  nodeId,
  scopeHref,
  deploymentId,
  commitHref,
} from "../objectLinks";
import { StatusChip } from "../components/domain/StatusChip";
import { graphHref } from "../operations/contracts";
import EvidenceStatus, {
  evidenceCount,
  Observation,
  VersionEvidence,
} from "../delivery/EvidenceStatus";
import { Line, Section, Split } from "./Layout";
import { useMemo, useState } from "react";
import { itemRoute } from "../navigation";

export function WorkLink({
  item,
  id,
  select,
}: {
  item?: Item;
  id: string;
  select?: (id: string) => void;
}) {
  if (!item) return <code>{id} · outside cache</code>;
  const text = (
    <>
      <code>{item.key}</code> {item.title}
    </>
  );
  return select ? (
    <button className="work-ref" onClick={() => select(id)}>
      {text}
    </button>
  ) : (
    <ObjectLink
      kind={item.kind === "Ticket" ? "ticket" : "pr"}
      href={"#" + itemRoute({ context: "current", id })}
    >
      {text}
    </ObjectLink>
  );
}

export function Attention({
  investigation,
  items,
  select,
}: {
  investigation: Pick<
    ReleaseReport["investigation"],
    "requirements" | "checks" | "gaps"
  >;
  items: Map<string, Item>;
  select?: (id: string) => void;
}) {
  const { requirements, checks, gaps } = investigation;
  const [expanded, setExpanded] = useState(false);
  const count = requirements.length + checks.length;
  const limit = expanded ? count : 2;
  if (!requirements.length && !checks.length && !gaps.length) return null;
  return (
    <Section
      title="Needs attention"
      icon={OctagonAlert}
      action={
        count > 2 && (
          <button
            aria-expanded={expanded}
            onClick={() => setExpanded(!expanded)}
          >
            {expanded ? "Show less" : `Show ${count - 2} more`}
          </button>
        )
      }
    >
      {requirements.slice(0, limit).map((r, i) => (
        <Line
          key={i}
          end={<StatusChip compact domain="delivery" value={r.status} />}
        >
          <WorkLink item={items.get(r.from)} id={r.from} select={select} />
          <div className="requirement">
            Requires{" "}
            <WorkLink item={items.get(r.to)} id={r.to} select={select} />
          </div>
          {r.evidence && (
            <details>
              <summary>Evidence</summary>
              {r.evidence}
            </details>
          )}
        </Line>
      ))}
      {checks.slice(0, Math.max(0, limit - requirements.length)).map((id) => (
        <Line key={id} note="Check or merge failure">
          <WorkLink item={items.get(id)} id={id} select={select} />
        </Line>
      ))}
      {!!gaps.length && (
        <details className="ops-gaps">
          <summary>Incomplete evidence · {gaps.length}</summary>
          {gaps.map((g, i) => (
            <p key={i}>{g}</p>
          ))}
        </details>
      )}
    </Section>
  );
}

export function Attempts({
  repo,
  attempts,
  mode = "latest",
  limit,
}: {
  repo: DeliveryReport;
  attempts: Deployment[];
  mode?: "latest" | "release" | "environment";
  limit?: number;
}) {
  const [expanded, setExpanded] = useState(false);
  return (
    <Section
      title={
        mode === "latest"
          ? "Latest deployment attempts"
          : mode === "release"
            ? "Deployment attempts at this commit"
            : "Deployment history"
      }
      icon={Waypoints}
      action={<a href={repoHref(repo.name, "Environments")}>Environments</a>}
    >
      <EvidenceStatus
        label="deployments"
        status={repo.components.deployments}
      />
      <p className="muted small">
        Deployment attempts do not verify live traffic.
      </p>
      {repo.components.deployments.state === "Fresh" && (
        <Observation label="Deployments" status={repo.components.deployments} />
      )}
      {attempts.slice(0, expanded ? undefined : limit).map((d) => {
        const path = [nodeId("environment", repo.name, d.environment)];
        const id = deploymentId(repo.name, d);
        return (
          <Line
            key={id}
            end={<StatusChip compact domain="deployment" value={d.outcome} />}
            note={
              <>
                {d.created_at && new Date(d.created_at).toLocaleString()} ·{" "}
                <ObjectLink kind="commit" href={commitHref(repo.name, d.sha)}>
                  {d.sha.slice(0, 12) || "Unknown commit"}
                </ObjectLink>
              </>
            }
          >
            {mode !== "environment" && (
              <>
                <ObjectLink
                  kind="deployment"
                  href={scopeHref("GitHub", repo.name, path)}
                >
                  {d.environment}
                </ObjectLink>{" "}
                ·{" "}
              </>
            )}
            <ObjectLink
              kind="deployment"
              href={scopeHref("GitHub", repo.name, path, id)}
            >
              Attempt{d.reference && ` · ${d.reference}`}
            </ObjectLink>
            {d.release_tag && d.release_tag !== d.reference && (
              <>
                {" "}
                ·{" "}
                <ObjectLink
                  kind="release"
                  href={releaseHref(repo.name, d.release_tag)}
                >
                  {d.release_tag}
                </ObjectLink>
              </>
            )}
          </Line>
        );
      })}
      {limit && attempts.length > limit && (
        <button
          className="show-attempts"
          aria-expanded={expanded}
          onClick={() => setExpanded(!expanded)}
        >
          {expanded
            ? "Show less"
            : `Show ${attempts.length - limit} more attempts`}
        </button>
      )}
      {!attempts.length && repo.components.deployments.state === "Fresh" && (
        <p className="muted">No attempts observed.</p>
      )}
    </Section>
  );
}

export function Exposure({
  repo,
  report,
}: {
  repo: DeliveryReport;
  report: ReleaseReport;
}) {
  return (
    <Section
      title="Security exposure"
      icon={ShieldAlert}
      action={<a href={repoHref(repo.name, "Security")}>Security</a>}
    >
      <EvidenceStatus label="advisories" status={repo.components.advisories} />
      {repo.components.advisories.state === "Fresh" && (
        <Observation
          label="Advisories"
          status={repo.components.advisories}
          empty={!repo.advisories.length}
        />
      )}
      <Observation
        label="Inventory"
        status={report.investigation.coverage.inventory}
      />
      {repo.advisories.map((a, i) => (
        <Line
          key={i}
          note={
            <>
              {a.severity} · {a.vulnerable_range}
              <VersionEvidence
                repo={repo.name}
                commit={report.investigation.coverage.inventory_commit}
                matches={report.matches[i]}
              />
              <ObjectLink kind="advisory" href={a.url}>
                {a.id}
              </ObjectLink>
            </>
          }
          end={
            <StatusChip compact domain="security" value={report.exposure[i]} />
          }
        >
          {" "}
          <ObjectLink
            kind="advisory"
            href={scopeHref(
              "GitHub",
              repo.name,
              [],
              nodeId("advisory", repo.name, a.id, a.package),
            )}
          >
            {a.package}
          </ObjectLink>
        </Line>
      ))}
      {!repo.advisories.length &&
        repo.components.advisories.state === "Fresh" && (
          <p className="muted">No advisories observed.</p>
        )}
    </Section>
  );
}

export function Changes({ report }: { report: ReleaseReport }) {
  const { changes, previous } = report.investigation;
  return (
    <Section
      icon={Package}
      title="Dependency changes"
      action={previous && <small>Since {previous}</small>}
    >
      {changes?.length ? (
        changes.map((change, i) => (
          <Line key={i}>
            <code>{change}</code>
          </Line>
        ))
      ) : (
        <p className="muted">
          {changes ? "No observed changes." : "Comparison unavailable."}
        </p>
      )}
    </Section>
  );
}

export function IncludedWork({
  report,
  items,
  select,
}: {
  report: ReleaseReport;
  items: Map<string, Item>;
  select?: (id: string) => void;
}) {
  const { membership_status, prs, tickets, cached_prs, filtered_out } =
    report.investigation;
  return (
    <Section
      icon={GitPullRequest}
      title={cached_prs.length ? "Cached comparison" : "Included work"}
    >
      <EvidenceStatus label="Included work" status={membership_status} />
      {membership_status.state === "Fresh" && (
        <Observation
          label="Comparison"
          status={membership_status}
          empty={!filtered_out && prs?.length === 0}
        />
      )}
      {[...tickets, ...(prs ?? cached_prs)].map((id) => {
        const item = items.get(id);
        return (
          <Line
            key={id}
            end={
              item && (
                <StatusChip
                  compact
                  domain="workflow"
                  stage={item.stage}
                  value={item.source_status}
                />
              )
            }
          >
            <WorkLink item={item} id={id} select={select} />
          </Line>
        );
      })}
      {filtered_out ? (
        <p className="muted">
          No included work matches the selected developer.
        </p>
      ) : (
        prs?.length === 0 && (
          <p className="muted">No associated pull requests.</p>
        )
      )}
    </Section>
  );
}

export function RepositorySummary({
  repo,
  snapshot,
  select,
  compact,
}: {
  repo: DeliveryReport;
  snapshot: Snapshot;
  select: (id: string) => void;
  compact: boolean;
}) {
  const items = useMemo(
    () => new Map(snapshot.items.map((i) => [i.id, i])),
    [snapshot],
  );
  const latest = repo.releases[0],
    candidate = repo.upcoming;
  const latestIds = new Set(repo.latest_attempts);
  const attempts = repo.deployments.filter((d) =>
    latestIds.has(deploymentId(repo.name, d)),
  );
  const release = (
    entry: ReleaseReport | null | undefined,
    upcoming: boolean,
  ) => {
    const status = repo.components[upcoming ? "upcoming" : "releases"];
    return (
      <div>
        <small>{upcoming ? "Branch candidate" : "Latest published"}</small>
        {entry ? (
          <ObjectLink
            kind="release"
            href={releaseHref(repo.name, entry.release.tag, upcoming)}
          >
            {entry.release.tag}
          </ObjectLink>
        ) : (
          <strong>
            {status.state === "Fresh" ? "None observed" : "Unavailable"}
          </strong>
        )}
        {entry && (
          <small>
            {entry.investigation.prs?.length.toString().padStart(2, "0") ?? "—"}{" "}
            PRs · {entry.investigation.sha?.slice(0, 12) || "Unknown commit"}
          </small>
        )}
      </div>
    );
  };
  return (
    <Split
      aside={
        <>
          <Section title="Repository" icon={Activity}>
            <div className="delivery-metrics">
              {(
                [
                  [
                    "Published releases",
                    "Releases",
                    evidenceCount(repo.components.releases, repo.release_count),
                  ],
                  [
                    "Environments",
                    "Environments",
                    evidenceCount(repo.components.deployments, attempts.length),
                  ],
                  [
                    "Security alerts",
                    "Security",
                    evidenceCount(
                      repo.components.advisories,
                      repo.advisories.length,
                    ),
                  ],
                ] as const
              ).map(([label, tab, value]) => (
                <a key={tab} href={repoHref(repo.name, tab)} className="metric">
                  <span>{label}</span>
                  <strong>{value}</strong>
                </a>
              ))}
            </div>
            <a href={repoHref(repo.name, "Pull requests")}>
              Browse pull requests →
            </a>
          </Section>
          <Section
            title="Candidate consumers"
            icon={Network}
            action={
              <a href={graphHref(`service:${repo.name}`)}>Trace dependencies</a>
            }
          >
            {repo.consumers.map((name) => (
              <Line key={name}>
                <ObjectLink kind="repo" href={repoHref(name)}>
                  {name}
                </ObjectLink>
              </Line>
            ))}
            {!repo.consumers.length && (
              <p className="muted">No candidate matches observed.</p>
            )}
          </Section>
          {candidate && <Changes report={candidate} />}
          {!!repo.notes.length && (
            <details className="coverage">
              <summary>Source availability & coverage</summary>
              {repo.notes.map((note, i) => (
                <p key={i}>{note}</p>
              ))}
            </details>
          )}
        </>
      }
    >
      <Section
        title="Release summary"
        icon={GitBranch}
        action={<a href={repoHref(repo.name, "Releases")}>Release history</a>}
      >
        <div className="entity-comparison">
          {release(latest, false)}
          <ArrowRight size={19} />
          {release(candidate, true)}
        </div>
        <EvidenceStatus label="releases" status={repo.components.releases} />
        <EvidenceStatus label="upcoming" status={repo.components.upcoming} />
      </Section>
      {candidate && (
        <Attention
          key={repo.name}
          investigation={candidate.investigation}
          items={items}
          select={select}
        />
      )}
      <Attempts repo={repo} attempts={attempts} />
      {candidate || latest ? (
        <Exposure repo={repo} report={(candidate || latest)!} />
      ) : (
        <EvidenceStatus
          label="advisories"
          status={repo.components.advisories}
        />
      )}
      {candidate &&
        (compact ? (
          <details>
            <summary>Included work</summary>
            <IncludedWork items={items} report={candidate} select={select} />
          </details>
        ) : (
          <IncludedWork items={items} report={candidate} select={select} />
        ))}
    </Split>
  );
}
