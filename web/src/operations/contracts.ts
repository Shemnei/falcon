import type { Advisory, AppState, Dependency, EvidenceState } from "../types";
export type Link = {
  manifest?: {
    repo: string;
    commit: string;
    path: string;
    observed_at: string;
  };
  from: string;
  to: string;
  relation: string;
  evidence: string;
  status: string;
  cycle: boolean;
};
export type Entity = {
  id: string;
  kind: string;
  label: string;
  detail: string;
  repo: string | null;
};
export type Graph = {
  nodes: Entity[];
  edges: Link[];
  total: number;
  depths: Record<string, number>;
  roots: Entity[];
  relations: string[];
};
export type Attempt = {
  id: string;
  environment: string;
  state: string;
  tag: string | null;
  sha: string;
  at: string;
  url: string;
};
export type DeliveryRow = {
  id: string;
  repo: string;
  candidate: boolean;
  tag: string | null;
  previous: string | null;
  published: string;
  url: string;
  sha: string | null;
  prs: string[] | null;
  tickets: string[];
  cached_prs: string[];
  filtered_out: boolean;
  coverage: {
    advisories: EvidenceState;
    deployments: EvidenceState;
    release: EvidenceState;
    inventory: EvidenceState | null;
    inventory_commit: string | null;
    work: EvidenceState | null;
    affected: number;
    unknown: number;
  };
  requirements: Link[];
  checks: string[];
  changes: string[] | null;
  consumers: string[];
  attempts: Attempt[];
  alerts: { advisory: Advisory; exposure: string; matches: Dependency[] }[];
  gaps: string[];
  status: string;
};
export type Matrix = {
  rows: DeliveryRow[];
  total: number;
  services: string[];
  environments: string[];
};
export type Props = {
  developer: string | null;
  path: string;
  params: URLSearchParams;
  data: AppState;
  select: (id: string) => void;
  navigate: (s: string) => void;
  saveView: () => void;
};
export type Context = Props & {
  search: import("react").ComponentProps<
    typeof import("../components/collection/SearchFilter").default
  >;
  version: string;
  change: (patch: Record<string, string>) => void;
  page: number;
};
export function graphHref(
  root: string,
  perspective = "all",
  direction = "both",
) {
  return `#/dependencies?${new URLSearchParams({ root, perspective, direction })}`;
}
