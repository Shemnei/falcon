import type { ReactNode } from "react";
import {
  Box,
  GitBranch,
  GitCommitHorizontal,
  GitPullRequest,
  Package,
  ShieldAlert,
  Ticket,
  User,
  Waypoints,
} from "lucide-react";
import { safeUrl } from "./api";
import type { Dependency, Deployment } from "./types";

const icons = {
  repo: Box,
  release: GitBranch,
  commit: GitCommitHorizontal,
  package: Package,
  advisory: ShieldAlert,
  deployment: Waypoints,
  ticket: Ticket,
  pr: GitPullRequest,
  person: User,
};
export function developerHref(name: string, context?: URLSearchParams) {
  const params = new URLSearchParams({ tab: "Developer", label: name });
  if (context)
    for (const key of [
      "start",
      "end",
      "source",
      "scope",
      "kind",
      "status",
      "text",
      "developer",
      "interval",
    ]) {
      if (context.has(key)) params.set(key, context.get(key)!);
    }
  return `#/metrics?${params}`;
}

export function ObjectLink({
  href,
  kind,
  children,
}: {
  href: string | undefined;
  kind: keyof typeof icons;
  children: ReactNode;
}) {
  const internal = href?.startsWith("#/");
  const url = internal ? href : safeUrl(href || "");
  if (!url) return <>{children}</>;
  const Icon = icons[kind];
  return (
    <a
      className="object-link"
      href={url}
      target={internal ? undefined : "_blank"}
      rel={internal ? undefined : "noreferrer"}
    >
      <Icon size={14} aria-hidden="true" />
      <span>{children}</span>
    </a>
  );
}

export function Account({
  id,
  profiles,
  context,
}: {
  id: string;
  profiles?: string[];
  context?: URLSearchParams;
}) {
  return (
    <>
      {id}
      {profiles?.length ? " " : null}
      {profiles?.map((name) => {
        const params = new URLSearchParams(context);
        params.set("developer", name);
        return (
          <ObjectLink
            key={name}
            kind="person"
            href={developerHref(name, params)}
          >
            {name}
          </ObjectLink>
        );
      })}
    </>
  );
}

export const nodeId = (...parts: string[]) => JSON.stringify(parts);
export const releaseId = (repo: string, tag: string, upcoming = false) =>
  nodeId("release", repo, upcoming ? "candidate" : "published", tag);
export const dependencyId = (release: string, d: Dependency) =>
  nodeId(
    "dependency",
    release,
    d.ecosystem,
    d.name,
    d.version,
    d.evidence,
    String(d.resolved),
  );
export const deploymentId = (
  repo: string,
  d: Pick<
    Deployment,
    "id" | "environment" | "sha" | "reference" | "created_at"
  >,
) =>
  nodeId(
    "deployment",
    repo,
    d.id == null
      ? nodeId(d.environment, d.sha, d.reference, d.created_at)
      : String(d.id),
  );
export function scopeHref(
  source: string,
  scope: string,
  children: string[] = [],
  detail?: string,
) {
  if (source === "GitHub" && !children.length && !detail)
    return repoHref(scope);
  const trail = [
    nodeId("service", source),
    nodeId("scope", source, scope),
    ...children,
  ];
  const params = new URLSearchParams({ trail: JSON.stringify(trail) });
  if (detail) {
    params.set("detail", detail);
    params.set("full", "1");
  }
  return `#/work?${params}`;
}
export const releaseHref = (repo: string, tag: string, upcoming = false) =>
  scopeHref("GitHub", repo, [releaseId(repo, tag, upcoming)]);
export const repoHref = (repo: string, tab = "Overview") =>
  `#/repos/${encodeURIComponent(repo)}?tab=${encodeURIComponent(tab)}`;
export const commitHref = (repo: string, sha: string) =>
  /^[\w.-]+\/[\w.-]+$/.test(repo) && /^[a-f\d]{7,64}$/i.test(sha)
    ? `https://github.com/${repo}/commit/${sha}`
    : undefined;
