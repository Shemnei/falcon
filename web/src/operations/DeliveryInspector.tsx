import { useMemo, type ReactNode } from "react";
import {
  ChevronRight,
  ExternalLink,
  GitBranch,
  Network,
  ShieldAlert,
  Waypoints,
} from "lucide-react";
import {
  ObjectLink,
  commitHref,
  repoHref,
  nodeId,
  scopeHref,
  releaseHref,
} from "../objectLinks";
import { Section, Line } from "../entities/Layout";
import { Attention, WorkLink } from "../entities/DeliverySummary";
import { StatusChip } from "../components/domain/StatusChip";
import { safeUrl } from "../api";
import { graphHref, type Context, type DeliveryRow } from "./contracts";
import { Inspector } from "../components/workspace/Inspector";
import { detailHref } from "./links";
import { useEvidence } from "../work/evidence";
import { Observation, VersionEvidence } from "../delivery/EvidenceStatus";

function EvidenceSection({
  title,
  count,
  children,
}: {
  title: string;
  count?: number;
  children: ReactNode;
}) {
  const heading = (
    <>
      {title}
      {count != null && <span className="evidence-count">{count}</span>}
    </>
  );
  return (
    <details className="evidence-section">
      <summary>
        <ChevronRight size={16} />
        {heading}
      </summary>
      {children}
    </details>
  );
}

function Attempts({ row }: { row: DeliveryRow }) {
  return (
    <>
      <Observation
        label="Deployments"
        status={row.coverage.deployments}
        empty={!row.attempts.length && (row.candidate || !!row.sha)}
      />
      <p className="muted small">
        {row.candidate
          ? "Latest per environment, including other commits."
          : "Latest per environment at this commit."}{" "}
        Attempts do not verify live traffic.
      </p>
      {row.attempts.map((d) => (
        <Line
          key={d.id}
          end={<StatusChip compact domain="deployment" value={d.state} />}
          note={
            <>
              <time dateTime={d.at}>{new Date(d.at).toLocaleString()}</time>
              {safeUrl(d.url) && (
                <>
                  {" "}
                  ·{" "}
                  <a href={safeUrl(d.url)} target="_blank" rel="noreferrer">
                    Source attempt ↗
                  </a>
                </>
              )}
            </>
          }
        >
          <ObjectLink
            kind="deployment"
            href={scopeHref("GitHub", row.repo, [
              nodeId("environment", row.repo, d.environment),
            ])}
          >
            {d.environment}
          </ObjectLink>{" "}
          ·{" "}
          <ObjectLink
            kind="deployment"
            href={scopeHref(
              "GitHub",
              row.repo,
              [nodeId("environment", row.repo, d.environment)],
              d.id,
            )}
          >
            {d.tag || d.sha.slice(0, 10) || "Attempt"}
          </ObjectLink>
        </Line>
      ))}
      {!row.attempts.length && (
        <p>
          {row.coverage.deployments.state === "Fresh" &&
          (row.candidate || row.sha)
            ? "No matching attempts observed."
            : "Deployment coverage unavailable."}
        </p>
      )}
      <a href={repoHref(row.repo, "Environments")}>Deployment history →</a>
    </>
  );
}

function Advisories({ row }: { row: DeliveryRow }) {
  return (
    <>
      <Observation
        label="Advisories"
        status={row.coverage.advisories}
        empty={!row.alerts.length}
      />
      <Observation label="Inventory" status={row.coverage.inventory} />
      {row.alerts.map(({ advisory: a, exposure, matches }, i) => (
        <Line
          key={i}
          end={<StatusChip compact domain="security" value={exposure} />}
          note={
            <>
              {a.severity} · Vulnerable: {a.vulnerable_range || "unknown"} ·
              Patch {a.patched_version || "unknown"}
              <VersionEvidence
                repo={row.repo}
                commit={row.coverage.inventory_commit}
                matches={matches}
              />
              <ObjectLink kind="advisory" href={a.url}>
                {a.id}
              </ObjectLink>
            </>
          }
        >
          <ObjectLink
            href={scopeHref(
              "GitHub",
              row.repo,
              [],
              nodeId("advisory", row.repo, a.id, a.package),
            )}
            kind="advisory"
          >
            {a.package}
          </ObjectLink>
        </Line>
      ))}
      {!row.alerts.length && (
        <p>
          {row.coverage.advisories.state !== "Fresh"
            ? "Advisory coverage unavailable."
            : "No advisories observed."}
        </p>
      )}
      <a href={repoHref(row.repo, "Security")}>Security history →</a>
    </>
  );
}

export function DeliveryInspector({
  row: r,
  close,
  data,
  developer,
  select,
  path,
}: Context & { row: DeliveryRow; close: () => void }) {
  const evidence = useEvidence(data, [
    ...(r.prs ?? []),
    ...r.cached_prs,
    ...r.checks,
    ...r.tickets,
    ...r.requirements.flatMap((l) => [l.from, l.to]),
  ]);
  const items = useMemo(
    () => new Map(evidence.data?.items.map((item) => [item.id, item])),
    [evidence.data],
  );
  const deployments = path === "/deployments";
  const security = path === "/security";
  return (
    <Inspector
      title={r.repo}
      close={close}
      actions={
        <a className="button" href={detailHref(r, path, developer)}>
          Open full page
        </a>
      }
    >
      <div className="entity-stack">
        <div className="ops-actions">
          <StatusChip compact domain="delivery" value={r.status} />
          <a href={graphHref(r.id)} className="button">
            <Network size={16} />
            Trace dependencies
          </a>
        </div>
        {deployments && (
          <Section icon={Waypoints} title="Latest deployment attempts">
            <Attempts row={r} />
          </Section>
        )}
        {security && (
          <Section icon={ShieldAlert} title="Security advisories">
            <Advisories row={r} />
          </Section>
        )}
        <Section
          icon={GitBranch}
          title={r.candidate ? "Release candidate" : "Published release"}
          action={<a href={repoHref(r.repo)}>Repository</a>}
        >
          <div className="release-refs">
            {r.previous && (
              <>
                <ObjectLink
                  kind="release"
                  href={releaseHref(r.repo, r.previous)}
                >
                  {r.previous}
                </ObjectLink>{" "}
                →{" "}
              </>
            )}
            {r.tag ? (
              <ObjectLink
                kind="release"
                href={releaseHref(r.repo, r.tag, r.candidate)}
              >
                {r.tag}
              </ObjectLink>
            ) : (
              "Unavailable"
            )}
            {r.sha && (
              <ObjectLink kind="commit" href={commitHref(r.repo, r.sha)}>
                {r.sha.slice(0, 12)}
              </ObjectLink>
            )}
            {safeUrl(r.url) && (
              <a target="_blank" rel="noreferrer" href={safeUrl(r.url)}>
                GitHub <ExternalLink size={14} />
              </a>
            )}
          </div>
          <Observation
            label={r.candidate ? "Candidate" : "Releases"}
            status={r.coverage.release}
          />
        </Section>
        <Attention investigation={r} items={items} select={select} />
        <div>
          {!deployments && (
            <EvidenceSection
              title="Deployment attempts"
              count={
                r.coverage.deployments.state === "Fresh" &&
                (r.candidate || r.sha)
                  ? r.attempts.length
                  : undefined
              }
            >
              <Attempts row={r} />
            </EvidenceSection>
          )}
          <EvidenceSection title="Dependency changes" count={r.changes?.length}>
            <Observation label="Inventory" status={r.coverage.inventory} />
            {r.changes?.length ? (
              r.changes.map((c) => (
                <p key={c}>
                  <code>{c}</code>
                </p>
              ))
            ) : (
              <p>
                {r.changes ? "No observed changes." : "Comparison unavailable."}
              </p>
            )}
            <a href={graphHref(r.id, "packages", "upstream")}>
              Explore inventory →
            </a>
          </EvidenceSection>
          {!!r.consumers.length && (
            <EvidenceSection
              title="Candidate consumers"
              count={r.consumers.length}
            >
              {r.consumers.map((name) => (
                <p key={name}>
                  <ObjectLink kind="repo" href={repoHref(name)}>
                    {name}
                  </ObjectLink>
                </p>
              ))}
            </EvidenceSection>
          )}
          {!security && (
            <EvidenceSection
              title="Security advisories"
              count={
                r.coverage.advisories.state !== "Fresh"
                  ? undefined
                  : r.alerts.length
              }
            >
              <Advisories row={r} />
            </EvidenceSection>
          )}
          <EvidenceSection
            title={r.cached_prs.length ? "Cached comparison" : "Included work"}
            count={r.prs ? r.tickets.length + r.prs.length : undefined}
          >
            <Observation
              label="Comparison"
              status={r.coverage.work}
              empty={r.prs?.length === 0 && !r.filtered_out}
            />
            {!r.prs && <p>Pull request comparison unavailable.</p>}
            {r.filtered_out && (
              <p>No included work matches the selected developer.</p>
            )}
            {!r.filtered_out && r.prs && !r.prs.length && !r.tickets.length && (
              <p>No included work observed.</p>
            )}
            {[...r.tickets, ...(r.prs ?? r.cached_prs)].map((id) => (
              <p key={id}>
                <WorkLink item={items.get(id)} id={id} select={select} />
              </p>
            ))}
          </EvidenceSection>
        </div>
      </div>
    </Inspector>
  );
}
