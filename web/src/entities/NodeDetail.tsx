import {
  Activity,
  Boxes,
  FolderKanban,
  GitBranch,
  Network,
  Package,
  Rocket,
  ShieldAlert,
  Users,
  Waypoints,
} from "lucide-react";
import { useMemo, type ReactNode } from "react";
import type { BrowserNode } from "../browser/model";
import type { Snapshot } from "../types";
import { StatusChip } from "../components/domain/StatusChip";
import { NodeFacts } from "../browser/NodeContent";
import {
  ObjectLink,
  repoHref,
  releaseHref,
  scopeHref,
  nodeId,
  commitHref,
  releaseId,
  deploymentId,
  dependencyId,
} from "../objectLinks";
import { graphHref } from "../operations/contracts";
import { EntityHeader, Line, Section, Split } from "./Layout";
import {
  Attention,
  Attempts,
  Changes,
  Exposure,
  IncludedWork,
} from "./DeliverySummary";
import EvidenceStatus from "../delivery/EvidenceStatus";
import { HistoryPages } from "../delivery/history";

const icons = {
  Service: Boxes,
  Project: FolderKanban,
  Team: Users,
  Release: GitBranch,
  Environment: Waypoints,
  Deployment: Rocket,
  Dependency: Package,
  "Security advisory": ShieldAlert,
};

type Props = {
  node: BrowserNode;
  snapshot: Snapshot;
  select: (id: string) => void;
  compact?: boolean;
  actions?: ReactNode;
  trail?: ReactNode;
  back?: { label: string; run: () => void };
  nodes?: Map<string, BrowserNode>;
};
export function NodeDetail({
  node,
  compact,
  actions,
  trail,
  back,
  ...props
}: Props) {
  const {
    kind,
    title,
    repository,
    source,
    url,
    entry,
    deployment,
    report,
    advisoryIndex,
  } = node;
  const advisory = advisoryIndex != null && report?.advisories[advisoryIndex];
  const attempt =
    deployment ??
    (kind === "Environment"
      ? report?.deployments.find((d) => d.environment === title)
      : undefined);
  const status =
    kind === "Release" ? (
      <StatusChip domain="delivery" value={entry?.investigation.status} />
    ) : attempt && report ? (
      <StatusChip domain="deployment" value={attempt.outcome} />
    ) : advisory ? (
      <StatusChip domain="security" value={advisory.severity} />
    ) : null;
  const parent = repository ? (
    <ObjectLink kind="repo" href={repoHref(repository)}>
      {repository}
    </ObjectLink>
  ) : source !== title ? (
    source
  ) : null;
  const Icon = kind in icons ? icons[kind as keyof typeof icons] : Boxes;
  return (
    <div className="node-detail">
      {compact ? (
        <div className="entity-path">
          <Icon size={16} />
          {kind} {parent}
          {status}
        </div>
      ) : (
        <EntityHeader
          icon={Icon}
          kind={kind}
          title={title}
          trail={trail ?? parent}
          back={back}
          status={status}
          actions={actions}
          source={url}
        />
      )}
      <NodeBody key={node.id} {...props} node={node} compact={compact} />
    </div>
  );
}

function NodeBody({ node, snapshot, select, compact, nodes }: Props) {
  const {
    kind,
    report: repo,
    entry,
    dependency,
    advisoryIndex,
    deployment,
  } = node;
  const items = useMemo(
    () => new Map(snapshot.items.map((i) => [i.id, i])),
    [snapshot],
  );
  const facts = (
    <Section icon={Activity} title="Evidence">
      <NodeFacts
        node={node}
        limit={
          dependency || advisoryIndex != null
            ? 3
            : deployment
              ? 1
              : node.facts.length
        }
      />
      {deployment && (
        <Line end={deployment.state || "Unknown"}>Reported state</Line>
      )}
      {deployment && (
        <Line end={<code>{deployment.id ?? "Unknown"}</code>}>Source ID</Line>
      )}
    </Section>
  );
  if (!repo) {
    // Work for a scope is paged by the collection, not part of this tree.
    if (kind !== "Service") return facts;
    const scopes = node.children.flatMap((id) => {
      const n = nodes?.get(id);
      return n && n.target.type !== "work" ? [n] : [];
    });
    return (
      <Split aside={facts}>
        <Section title="Connected scopes" icon={Boxes}>
          {scopes.slice(0, 6).map((n) => (
            <Line
              key={n.id}
              end={
                n.report?.upcoming && (
                  <StatusChip
                    compact
                    domain="delivery"
                    value={n.report.upcoming.investigation.status}
                  />
                )
              }
              note={
                n.report?.upcoming
                  ? `Candidate · ${n.report.upcoming.release.tag}`
                  : n.subtitle
              }
            >
              <ObjectLink kind="repo" href={scopeHref(node.title, n.title)}>
                {n.title}
              </ObjectLink>
            </Line>
          ))}
          {!scopes.length && <p className="muted">No scopes configured.</p>}
          {scopes.length > 6 && (
            <small>Showing 6 of {scopes.length} scopes</small>
          )}
        </Section>
      </Split>
    );
  }
  const candidate = entry === repo.upcoming;
  const release = entry?.release;
  const coverage = entry && (
    <EvidenceStatus
      label="Release evidence"
      status={candidate ? repo.components.upcoming : repo.components.releases}
    />
  );
  if (dependency && entry && release) {
    const key = releaseId(repo.name, release.tag, candidate);
    const owners =
      entry.internal.find((l) => dependencyId(key, l.dependency) === node.id)
        ?.repositories ?? [];
    return (
      <Split aside={facts}>
        <Section title="Package provenance" icon={Package}>
          <Line
            note={dependency.evidence}
            end={<code>{dependency.version}</code>}
          >
            {dependency.ecosystem} ·{" "}
            {dependency.resolved
              ? "Resolved version"
              : "Declared / identity hint"}
          </Line>
          <Line
            end={
              <ObjectLink
                kind="release"
                href={releaseHref(repo.name, release.tag, candidate)}
              >
                {release.tag}
              </ObjectLink>
            }
          >
            Consuming {candidate ? "candidate" : "release"}
          </Line>
          {coverage}
          <EvidenceStatus label="Inventory" status={release.inventory.status} />
        </Section>
        <Section
          title="Possible owners"
          icon={Network}
          action={
            <a
              href={`#/dependencies?${new URLSearchParams({ perspective: "packages", q: dependency.name })}`}
            >
              Find usage
            </a>
          }
        >
          {owners.map((name) => (
            <Line key={name}>
              <ObjectLink kind="repo" href={repoHref(name)}>
                {name}
              </ObjectLink>
            </Line>
          ))}
          <p className="muted">
            {owners.length
              ? "Package identity matches do not establish release requirements."
              : "No verified identity match available."}
          </p>
        </Section>
      </Split>
    );
  }
  if (advisoryIndex != null) {
    const a = repo.advisories[advisoryIndex],
      fix = repo.fixes[advisoryIndex];
    return (
      <Split aside={facts}>
        <Section title={a.package} icon={ShieldAlert}>
          <Line end={<code>{a.vulnerable_range}</code>}>
            {a.ecosystem} · Vulnerable range
          </Line>
          <Line end={<code>{a.patched_version || "Unknown"}</code>}>
            Upstream patch
          </Line>
          <Line
            end={
              fix ? (
                <ObjectLink kind="release" href={releaseHref(repo.name, fix)}>
                  {fix}
                </ObjectLink>
              ) : (
                "Not verified"
              )
            }
          >
            First verified fix
          </Line>
        </Section>
        <Section title="Release exposure" icon={GitBranch}>
          <EvidenceStatus
            label="Advisories"
            status={repo.components.advisories}
          />
          <EvidenceStatus
            label="Published releases"
            status={repo.components.releases}
          />
          <EvidenceStatus label="Candidate" status={repo.components.upcoming} />
          {[
            ...(repo.upcoming ? [repo.upcoming] : []),
            ...repo.published.map((p) => ({
              release: p,
              exposure: p.exposure,
            })),
          ].map((r) => (
            <Line
              key={releaseId(repo.name, r.release.tag, r === repo.upcoming)}
              end={
                <StatusChip
                  compact
                  domain="security"
                  value={r.exposure[advisoryIndex]}
                />
              }
            >
              <ObjectLink
                kind="release"
                href={releaseHref(
                  repo.name,
                  r.release.tag,
                  r === repo.upcoming,
                )}
              >
                {r.release.tag}
              </ObjectLink>{" "}
              {r === repo.upcoming && "· Candidate"}
            </Line>
          ))}
          <HistoryPages repo={repo} />
          {!repo.release_count && !repo.upcoming && (
            <p className="muted">No observed releases to compare.</p>
          )}
        </Section>
      </Split>
    );
  }
  if (kind === "Environment") {
    const history = repo.deployments.filter(
      (d) => d.environment === node.title,
    );
    return (
      <Split aside={facts}>
        <Attempts
          mode="environment"
          repo={repo}
          attempts={history}
          limit={compact ? 3 : 5}
        />
        <HistoryPages repo={repo} attempts />
      </Split>
    );
  }
  if (deployment)
    return (
      <Split aside={facts}>
        <Section title="Deployment attempt" icon={Rocket}>
          <EvidenceStatus
            label="Deployments"
            status={repo.components.deployments}
          />
          <Line
            note={node.subtitle}
            end={
              <ObjectLink
                kind="commit"
                href={commitHref(repo.name, deployment.sha)}
              >
                {deployment.sha || "Unknown commit"}
              </ObjectLink>
            }
          >
            <ObjectLink
              kind="deployment"
              href={scopeHref("GitHub", repo.name, [
                nodeId("environment", repo.name, deployment.environment),
              ])}
            >
              {deployment.environment}
            </ObjectLink>
          </Line>
          <EvidenceStatus
            label="Release match"
            status={repo.components.releases}
          />
          {release ? (
            <Line
              end={
                <ObjectLink
                  kind="release"
                  href={releaseHref(repo.name, release.tag)}
                >
                  {release.tag}
                </ObjectLink>
              }
            >
              Exact release commit
            </Line>
          ) : (
            <p className="muted">
              No exact release-commit match. Included work is unknown.
            </p>
          )}
          <p className="muted">An attempt does not verify live traffic.</p>
        </Section>
        {entry && <IncludedWork items={items} report={entry} select={select} />}
      </Split>
    );
  if (entry && release) {
    const key = releaseId(repo.name, release.tag, candidate);
    const matches =
      entry.investigation.attempts && new Set(entry.investigation.attempts);
    return (
      <Split
        aside={
          <>
            <Changes report={entry} />
            <Exposure repo={repo} report={entry} />
            <details>
              <summary>Commit & coverage</summary>
              {facts}
            </details>
          </>
        }
      >
        <Section
          icon={GitBranch}
          title={candidate ? "Branch candidate" : "Published release"}
          action={<a href={graphHref(key)}>Trace dependencies</a>}
        >
          <Line
            note={
              release.published_at
                ? new Date(release.published_at).toLocaleString()
                : undefined
            }
            end={
              <ObjectLink
                kind="commit"
                href={commitHref(repo.name, entry.investigation.sha ?? "")}
              >
                {entry.investigation.sha?.slice(0, 12) || "Unknown commit"}
              </ObjectLink>
            }
          >
            {entry.investigation.previous ? (
              <ObjectLink
                kind="release"
                href={releaseHref(repo.name, entry.investigation.previous)}
              >
                {entry.investigation.previous}
              </ObjectLink>
            ) : (
              "No baseline"
            )}{" "}
            → <strong>{release.tag}</strong>
          </Line>
          {coverage}
          <EvidenceStatus
            label="Commit resolution"
            status={release.resolved_commit.status}
          />
          <EvidenceStatus
            label="Dependency inventory"
            status={release.inventory.status}
          />
        </Section>
        <Attention
          investigation={entry.investigation}
          items={items}
          select={select}
        />
        {matches ? (
          <Attempts
            mode="release"
            repo={repo}
            attempts={repo.deployments.filter((d) =>
              matches.has(deploymentId(repo.name, d)),
            )}
            limit={2}
          />
        ) : (
          <p className="muted">
            A fresh release commit is required to match deployment attempts.
          </p>
        )}
        <HistoryPages repo={repo} attempts />
        {(compact ||
          entry.investigation.prs === null ||
          entry.investigation.filtered_out) && (
          <IncludedWork items={items} report={entry} select={select} />
        )}
      </Split>
    );
  }
  return facts;
}
