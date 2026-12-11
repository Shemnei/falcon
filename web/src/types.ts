export type View = "Kanban" | "List" | "Graph";
export type Stage = "Backlog" | "Ready" | "InProgress" | "Review" | "Done";
export type Provider = "GitHub" | "Jira" | "Linear";
export type Group = "Stage" | "Developer" | "Scope" | "Readiness";
export type Sort = "Updated" | "Title" | "OldestUpdate";
export interface Filter {
  text: string;
  developer: string | null;
  tickets_first: boolean;
  favorites_only: boolean;
  include_done: boolean;
  scope: string;
  view: View;
  group: Group;
  sort: Sort;
}
export interface Developer {
  name: string;
  github: string[];
  jira: string[];
  linear: string[];
}
export interface Config {
  repositories: string[];
  release_branches: Record<string, string>;
  users: Developer[];
  jira: {
    base_url: string;
    projects: string[];
    email_env: string;
    token_env: string;
  } | null;
  linear: { teams: string[]; token_env: string } | null;
}
export interface Preferences {
  favorites: string[];
  filter: Filter;
  views: Record<string, Filter>;
  default_view: string | null;
}
export interface Draft {
  config: Config;
  preferences: Preferences;
}
export interface Item {
  id: string;
  key: string;
  title: string;
  url: string;
  source: Provider;
  kind: "Ticket" | "PullRequest";
  scope: string;
  stage: Stage;
  source_status: string;
  people: string[];
  description?: string;
  updated_at: string;
  ci: string | null;
  merge_status: string | null;
  raw?: unknown;
  pr_delivery?: {
    releases: string[];
    environments: [string, string, boolean][];
  } | null;
}
export interface Edge {
  condition?: string;
  from: string;
  to: string;
  relation: "Related" | "Implements" | "DependsOn";
  evidence: string;
}
export interface Dependency {
  ecosystem: string;
  name: string;
  version: string;
  resolved: boolean;
  evidence: string;
}
export interface Release {
  tag: string;
  url: string;
  published_at: string;
  resolved_commit: Evidence<ResolvedCommit>;
  inventory: Evidence<Inventory>;
  pull_requests: Evidence<string[]>;
  notes: string[];
}
export interface ResolvedCommit {
  sha: string;
  tree_sha: string | null;
}
export type EvidenceState =
  | { state: "NotFetched" }
  | { state: "Fresh"; observed_at: string }
  | { state: "Failed"; error: string; last_success: string | null };
export interface Evidence<T> {
  value: T;
  status: EvidenceState;
}
export interface Inventory {
  commit: string;
  dependencies: Dependency[];
  packages: {
    ecosystem: string;
    name: string;
    version: string | null;
    evidence: string;
  }[];
}
export interface Advisory {
  id: string;
  package: string;
  ecosystem: string;
  vulnerable_range: string;
  patched_version: string | null;
  severity: string;
  state: string;
  url: string;
}
export interface Deployment {
  id: number | null;
  environment: string;
  sha: string;
  reference: string;
  state: string;
  created_at: string;
  url: string;
}
export interface Repository {
  name: string;
  releases: Evidence<Release[]>;
  upcoming: Evidence<Release | null>;
  advisories: Evidence<Advisory[]>;
  deployments: Evidence<Deployment[]>;
  notes: string[];
}
export interface Snapshot {
  synced_at: string;
  items: Item[];
  edges: Edge[];
  repositories: Repository[];
  errors: string[];
}
export interface AppState {
  settings: {
    demo_mode: boolean;
    epoch: number;
    revision: number;
    config: Config;
    preferences: Preferences;
    database: string;
    environment: Record<string, boolean>;
  };
  data: { epoch: number; revision: number; snapshot: Snapshot };
  delivery: { epoch: number; revision: number };
  refresh: {
    epoch: number;
    revision: number;
    jobs: SyncJob[];
    syncing: boolean;
    background_refresh: boolean;
    github_refresh: boolean;
    status: string;
  };
}
/** Updates contain complete versioned domains, never partial domain fields. */
export type StateUpdate = Partial<AppState>;
export interface SyncJob {
  github?: {
    component: string;
    cursor: {
      initialized: boolean;
      page: number;
      started: string | null;
      fetched: number;
      target: string | null;
    };
    next_due: number;
  } | null;
  delivery_revoked: boolean;
  identity: {
    work:
      | { provider: "GitHub" }
      | {
          provider: "Jira";
          base_url: string;
          email_env: string;
          token_env: string;
        }
      | { provider: "Linear"; token_env: string };
    delivery: { release_branch: string | null } | null;
  };
  item_id?: string | null;
  source: Provider;
  scope: string;
  state:
    | "Queued"
    | "Running"
    | "Succeeded"
    | "Partial"
    | "Failed"
    | "Superseded";
  last_success: string | null;
  error: string | null;
}
export interface WorkRow {
  roles: string[];
  item: Item;
  children: Item[];
  blockers: Edge[];
  groups: string[];
  age: number | null;
}
export interface WorkResult {
  rows: WorkRow[];
  total: number;
  counts: { active: number; progress: number; review: number; blocked: number };
  offset: number;
  limit: number;
}
export type Exposure = "Affected" | "Unaffected" | "Unknown";
export interface ReleaseReport {
  release: Release;
  exposure: Exposure[];
  internal: { dependency: Dependency; repositories: string[] }[];
}
export interface DeliveryReport {
  name: string;
  notes: string[];
  components: Record<
    "releases" | "upcoming" | "advisories" | "deployments",
    EvidenceState
  >;
  advisories: Advisory[];
  deployments: Deployment[];
  releases: ReleaseReport[];
  upcoming: ReleaseReport | null;
  fixes: (string | null)[];
  changes: string[] | null;
}
export type SettingsPage =
  | "GitHub"
  | "Jira"
  | "Linear"
  | "Developers"
  | "Views"
  | "Storage"
  | "Advanced";
export interface Discovery {
  next_cursor: string | null;
  message: string;
  choices: { id: string; label: string }[];
}
export const stages: Stage[] = [
  "Backlog",
  "Ready",
  "InProgress",
  "Review",
  "Done",
];
export const stageName = (stage: Stage) =>
  stage === "InProgress" ? "In progress" : stage;
export const defaultFilter: Filter = {
  text: "",
  developer: null,
  tickets_first: false,
  favorites_only: false,
  include_done: false,
  scope: "",
  view: "Kanban",
  group: "Stage",
  sort: "Updated",
};
