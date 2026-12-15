import type {
  AppState,
  DeliveryReport,
  EvidenceState,
  Snapshot,
  ScopeCounts,
  ReleaseReport,
  Deployment,
  Dependency,
  Provider,
} from "../types";
import { evidenceLabel } from "../delivery/EvidenceStatus";
import { ciLabel } from "../components/domain/StatusChip";
import {
  nodeId as id,
  releaseId as releaseKey,
  deploymentId,
  dependencyId,
} from "../objectLinks";
import { releaseHref, commitHref } from "../objectLinks";

function availability(...states: EvidenceState[]) {
  const warnings = states.filter((s) => s.state !== "Fresh").map(evidenceLabel);
  return warnings.length ? ` · ${warnings.join(" · ")}` : "";
}

export interface BrowserNode {
  id: string;
  title: string;
  kind:
    | "Service"
    | "Repository"
    | "Project"
    | "Team"
    | "Release"
    | "Environment"
    | "Deployment"
    | "Dependency"
    | "Security advisory"
    | "Ticket"
    | "Pull request";
  group: string;
  subtitle: string;
  facts: {
    label: string;
    value: string | number;
    href?: string;
    linkKind?: "release" | "commit";
  }[];
  children: string[];
  target:
    | { type: "work"; id: string }
    | { type: "browse" }
    | { type: "detail" };
  repository?: string;
  source?: Provider;
  report?: DeliveryReport;
  entry?: ReleaseReport;
  deployment?: Deployment;
  dependency?: Dependency;
  advisoryIndex?: number;
  url?: string;
}
const fact = (
  label: string,
  value: string | number,
  href?: string,
  linkKind?: "release" | "commit",
) => ({ label, value, href, linkKind });

function dependencyNode(
  report: DeliveryReport,
  entry: ReleaseReport,
  dependency: Dependency,
): BrowserNode {
  const { name: scope } = report;
  const { release } = entry;
  const upcoming = entry === report.upcoming;
  const collection = report.components[upcoming ? "upcoming" : "releases"];
  return {
    id: dependencyId(releaseKey(scope, release.tag, upcoming), dependency),
    target: { type: "detail" },
    title: dependency.name,
    subtitle: `${dependency.ecosystem} · ${dependency.version}${availability(collection, release.inventory.status)}`,
    kind: "Dependency",
    repository: scope,
    report,
    entry,
    dependency,
    group: dependency.resolved
      ? "Resolved dependencies"
      : "Unresolved dependencies",
    children: [],
    facts: [
      fact("Release evidence", evidenceLabel(collection)),
      fact("Inventory status", evidenceLabel(release.inventory.status)),
      fact(
        "Inventory commit",
        release.inventory.value.commit || "Unknown",
        commitHref(scope, release.inventory.value.commit),
        "commit",
      ),
      fact("Version", dependency.version),
      fact("Ecosystem", dependency.ecosystem),
      fact("Evidence", dependency.evidence),
      fact("Resolution", dependency.resolved ? "Resolved" : "Unresolved"),
    ],
  };
}

export function findDependency(report: DeliveryReport, id: string) {
  for (const entry of [report.upcoming, ...report.releases]) {
    if (!entry) continue;
    const key = releaseKey(
      report.name,
      entry.release.tag,
      entry === report.upcoming,
    );
    const dependency = entry.release.inventory.value.dependencies.find(
      (d) => dependencyId(key, d) === id,
    );
    if (dependency) return dependencyNode(report, entry, dependency);
  }
}

/** Presentation tree over the canonical cached work and server delivery reports. */
export function browserTree(
  data: AppState,
  reports: DeliveryReport[],
  counts: ScopeCounts[] = [],
  evidence?: Snapshot,
) {
  const nodes = new Map<string, BrowserNode>();
  // Global search indexes work directly, without a second copy of every work node.
  const workItems = evidence?.items ?? [];
  const byId = new Map(workItems.map((item) => [item.id, item]));
  const byScope = new Map(counts.map((c) => [`${c.source}:${c.scope}`, c]));
  const byRepo = new Map(reports.map((report) => [report.name, report]));
  const add = (node: BrowserNode) => {
    nodes.set(node.id, node);
    return node.id;
  };
  const work = (item: Snapshot["items"][number]) =>
    add({
      id: id("work", item.id),
      title: item.title,
      kind: item.kind === "Ticket" ? "Ticket" : "Pull request",
      group: item.stage === "InProgress" ? "In progress" : item.stage,
      subtitle: item.key,
      children: [],
      target: { type: "work", id: item.id },
      facts: [
        fact("Status", item.source_status),
        fact("People", item.people.join(", ") || "Unassigned"),
        fact("CI", item.ci ? ciLabel(item.ci) : "Unknown"),
        fact(
          "Updated",
          item.updated_at
            ? new Date(item.updated_at).toLocaleDateString()
            : "Unknown",
        ),
      ],
    });
  workItems.forEach(work);
  const roots: string[] = [];
  for (const source of ["GitHub", "Jira", "Linear"] as const) {
    const scopes =
      source === "GitHub"
        ? data.settings.config.repositories
        : source === "Jira"
          ? (data.settings.config.jira?.projects ?? [])
          : (data.settings.config.linear?.teams ?? []);
    const items = counts.filter((c) => c.source === source);
    const scopeKind =
      source === "GitHub"
        ? "Repository"
        : source === "Jira"
          ? "Project"
          : "Team";
    const children: string[] = [];
    for (const scope of scopes) {
      const scoped = byScope.get(`${source}:${scope}`);
      const report = source === "GitHub" ? byRepo.get(scope) : undefined;
      const scopeChildren: string[] = [];
      const releaseNode = (entry: ReleaseReport, upcoming: boolean) => {
        const release = entry.release;
        const membership = entry.investigation.membership_status;
        const collection =
          report!.components[upcoming ? "upcoming" : "releases"];
        const warning = availability(
          collection,
          release.resolved_commit.status,
          release.inventory.status,
          membership,
        );
        const releaseId = releaseKey(scope, release.tag, upcoming);
        const { prs, tickets, coverage, gaps } = entry.investigation;
        const included = [...(prs ?? []), ...tickets]
          .filter((key) => byId.has(key))
          .map((key) => id("work", key));
        const dependencies = release.inventory.value.dependencies.map(
          (dependency) => add(dependencyNode(report!, entry, dependency)),
        );
        return add({
          id: releaseId,
          title: release.tag,
          subtitle:
            (upcoming ? "Upcoming branch candidate" : "Published release") +
            warning,
          kind: "Release",
          report,
          entry,
          target: { type: "browse" },
          group: upcoming ? "Upcoming" : "Releases",
          children: [...new Set([...included, ...dependencies])],
          repository: scope,
          url: release.url,
          facts: [
            fact("Release evidence", evidenceLabel(collection)),
            fact(
              "Commit resolution",
              evidenceLabel(release.resolved_commit.status),
            ),
            fact("Included PRs", prs?.length ?? "Unknown"),
            fact("Included work status", evidenceLabel(membership)),
            fact("Inventory status", evidenceLabel(release.inventory.status)),
            fact("Dependencies", release.inventory.value.dependencies.length),
            fact(
              "Inventory commit",
              release.inventory.value.commit.slice(0, 12) || "Unknown",
              commitHref(scope, release.inventory.value.commit),
              "commit",
            ),
            fact(
              "Resolved commit",
              release.resolved_commit.value.sha || "Unknown",
              commitHref(scope, release.resolved_commit.value.sha),
              "commit",
            ),
            fact(
              "Published",
              release.published_at
                ? new Date(release.published_at).toLocaleDateString()
                : "Not published",
            ),
            fact(
              "Affected alerts",
              coverage.advisories.state === "Fresh"
                ? coverage.affected
                : "Unknown",
            ),
            fact(
              "Coverage",
              [...gaps, ...release.notes].join(" · ") || "Fetched evidence",
            ),
          ],
        });
      };
      if (report) {
        const releases = report.releases.map((entry) =>
          releaseNode(entry, false),
        );
        scopeChildren.push(...releases);
        if (report.upcoming)
          scopeChildren.push(releaseNode(report.upcoming, true));
        for (const environment of new Set(
          report.deployments.map((d) => d.environment),
        )) {
          const deployments = report.deployments.filter(
            (d) => d.environment === environment,
          );
          const latest = deployments[0];
          const history = deployments.map((deployment) => {
            const matching = report.releases.find(
              (r) => r.release.tag === deployment.release_tag,
            );
            return add({
              // Old persisted observations lack source IDs. Their immutable fields
              // provide a stable identity until the next source refresh.
              id: deploymentId(scope, deployment),
              target: { type: "detail" },
              title:
                deployment.reference ||
                deployment.sha.slice(0, 12) ||
                "Deployment attempt",
              kind: "Deployment",
              repository: scope,
              report,
              deployment,
              entry: matching,
              group: deployment.outcome,
              subtitle:
                (deployment.created_at
                  ? new Date(deployment.created_at).toLocaleString()
                  : "Unknown date") +
                availability(report.components.deployments),
              children: [],
              url: deployment.url,
              facts: [
                fact(
                  "Deployment evidence",
                  evidenceLabel(report.components.deployments),
                ),
                fact("Environment", environment),
                fact("State", deployment.state || "Unknown"),
                fact(
                  "Commit",
                  deployment.sha,
                  commitHref(scope, deployment.sha),
                  "commit",
                ),
                fact(
                  "Release",
                  deployment.release_tag || "No exact commit match",
                  deployment.release_tag
                    ? releaseHref(scope, deployment.release_tag)
                    : undefined,
                  "release",
                ),
              ],
            });
          });
          scopeChildren.push(
            add({
              id: id("environment", scope, environment),
              title: environment,
              kind: "Environment",
              report,
              target: { type: "browse" },
              group: "Environments",
              subtitle:
                "Latest reported deployment" +
                availability(report.components.deployments),
              children: history,
              repository: scope,
              facts: [
                fact(
                  "Deployment evidence",
                  evidenceLabel(report.components.deployments),
                ),
                fact("Reference", latest.reference),
                fact("State", latest.state || "Unknown"),
                fact("Attempts", report.environment_counts[environment]),
                fact(
                  "Commit",
                  latest.sha.slice(0, 12),
                  commitHref(scope, latest.sha),
                  "commit",
                ),
              ],
            }),
          );
        }
        for (const [advisoryIndex, advisory] of report.advisories.entries()) {
          scopeChildren.push(
            add({
              id: id("advisory", scope, advisory.id, advisory.package),
              title: advisory.id,
              subtitle:
                advisory.package + availability(report.components.advisories),
              kind: "Security advisory",
              repository: scope,
              report,
              advisoryIndex,
              target: { type: "detail" },
              group: "Security",
              children: [],
              url: advisory.url,
              facts: [
                fact(
                  "Advisory evidence",
                  evidenceLabel(report.components.advisories),
                ),
                fact("Severity", advisory.severity),
                fact("State", advisory.state),
                fact("Vulnerable range", advisory.vulnerable_range),
                fact("Patched version", advisory.patched_version || "Unknown"),
              ],
            }),
          );
        }
      }
      children.push(
        add({
          id: id("scope", source, scope),
          title: scope,
          kind: scopeKind,
          source,
          report,
          target: { type: "browse" },
          group: scopeKind === "Repository" ? "Repositories" : `${scopeKind}s`,
          subtitle:
            source +
            (report ? availability(...Object.values(report.components)) : ""),
          children: scopeChildren,
          repository: source === "GitHub" ? scope : undefined,
          facts: [
            fact("Work items", scoped?.total ?? 0),
            fact("Active", scoped?.active ?? 0),
            fact("In review", scoped?.review ?? 0),
            ...(source === "GitHub"
              ? [
                  fact(
                    "Latest release",
                    report?.releases[0]?.release.tag || "Not fetched",
                    report?.releases[0] &&
                      releaseHref(scope, report.releases[0].release.tag),
                    "release",
                  ),
                  ...Object.entries(report?.components ?? {}).map(
                    ([label, status]) =>
                      fact(`${label} evidence`, evidenceLabel(status)),
                  ),
                  fact(
                    "Candidate",
                    report?.upcoming?.release.tag || "Not fetched",
                    report?.upcoming
                      ? releaseHref(scope, report.upcoming.release.tag, true)
                      : undefined,
                    "release",
                  ),
                  fact(
                    "Environments",
                    new Set(report?.deployments.map((d) => d.environment)).size,
                  ),
                ]
              : []),
          ],
        }),
      );
    }
    roots.push(
      add({
        id: id("service", source),
        title: source,
        kind: "Service",
        source,
        target: { type: "browse" },
        group: scopes.length ? "Connected services" : "Not configured",
        subtitle: `${source === "GitHub" ? "repositories" : `${scopeKind.toLowerCase()}s`} and source work`,
        children,
        facts: [
          fact(
            scopeKind === "Repository" ? "Repositories" : `${scopeKind}s`,
            scopes.length,
          ),
          fact(
            "Work items",
            items.reduce((sum, c) => sum + c.total, 0),
          ),
          fact(
            "Active",
            items.reduce((sum, c) => sum + c.active, 0),
          ),
          fact(
            "Last refresh",
            data.data.snapshot.synced_at
              ? new Date(data.data.snapshot.synced_at).toLocaleString()
              : "Never",
          ),
        ],
      }),
    );
  }
  return { nodes, roots };
}
