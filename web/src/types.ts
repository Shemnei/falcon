export type View = "Kanban" | "List" | "Graph";
export type Stage = "Backlog" | "Ready" | "InProgress" | "Review" | "Done";
export type Provider = "GitHub" | "Jira" | "Linear";
export type Group = "Stage" | "Developer" | "Scope" | "Readiness";
export type Sort = "Updated" | "Title" | "TitleDescending" | "OldestUpdate";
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
export interface SavedView {
  path: string;
  params: Record<string, string>;
  filter: Filter | null;
}
export interface ColumnLayout {
  order: string[];
  hidden: string[];
  widths: Record<string, number>;
}
export interface Preferences {
  favorites: string[];
  filter: Filter;
  views: Record<string, SavedView>;
  columns: Record<string, ColumnLayout>;
  default_view: string | null;
}
export interface Draft {
  config: Config;
  preferences: Preferences;
}
export type CheckOutcome =
  | "Passed"
  | "Failed"
  | "Pending"
  | "Cancelled"
  | "Skipped";
export interface CiSummary {
  outcome: CheckOutcome | "Empty" | "Incomplete" | "Unavailable";
  total: number;
  failures: string[];
}
export interface CheckRow {
  source: "CheckRun" | "CommitStatus";
  name: string;
  status: string;
  outcome: CheckOutcome;
  url: string | null;
}
export interface Item {
  neighborhood?: Snapshot;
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
  ci: CiSummary | null;
  head?: string | null;
  checks?: CheckRow[];
  check_error?: string | null;
  author_profiles?: string[];
  account_profiles?: Record<string, string[]>;
  profiles?: string[];
  merge_status: string | null;
  raw?: unknown;
  work_evidence?: {
    show_delivery: boolean;
    requirements: {
      target: string;
      condition: string | null;
      status: string;
      evidence: string;
    }[];
    implementations: Record<string, PrDelivery | null>;
  };
  pr_delivery?: PrDelivery | null;
}
export interface PrDelivery {
  candidate: string | null;
  candidate_status: EvidenceState;
  incomplete_releases: string[];
  release_status: EvidenceState;
  deployment_status: EvidenceState;
  releases: string[];
  environments: [string, string, boolean][];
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
  outcome: string;
  release_tag: string | null;
  id: number | null;
  environment: string;
  sha: string;
  reference: string;
  state: string;
  created_at: string;
  url: string;
}
export interface Snapshot {
  items: Item[];
  edges: Edge[];
  truncated?: boolean;
  results?: (Pick<Edge, "from" | "to"> & {
    condition: string | null;
    met: boolean;
    deployment: Pick<
      Deployment,
      "id" | "environment" | "sha" | "reference" | "created_at"
    > | null;
  })[];
}
export interface ScopeCounts {
  source: Provider;
  scope: string;
  total: number;
  active: number;
  review: number;
}
export interface Metadata {
  synced_at: string;
  item_count: number;
  edge_count: number;
  repository_count: number;
  errors: { source: Provider; scope: string; message: string }[];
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
  data: { epoch: number; revision: number; snapshot: Metadata };
  delivery: { epoch: number; revision: number };
  refresh: {
    epoch: number;
    revision: number;
    job_count: number;
    syncing: boolean;
    background_refresh: boolean;
    github_refresh: boolean;
    status: string;
  };
}
/** Updates contain complete versioned domains, never partial domain fields. */
export type StateUpdate = Partial<AppState>;
export interface ScopeStatus {
  source: Provider;
  scope: string;
  failed: boolean;
  description: string;
}
export interface JobsPage {
  epoch: number;
  revision: number;
  reset: boolean;
  total: number;
  pages: number;
  scopes: ScopeStatus[];
  jobs: (SyncJob & { slot: number })[];
}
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
  edges: Edge[];
  rows: WorkRow[];
  total: number;
  counts: { active: number; progress: number; review: number; blocked: number };
  offset: number;
  limit: number;
}
export type Exposure = "Affected" | "Unaffected" | "Unknown";
export interface ReleaseReport {
  release: Release;
  investigation: Pick<
    import("./operations/contracts").DeliveryRow,
    | "previous"
    | "status"
    | "requirements"
    | "checks"
    | "changes"
    | "gaps"
    | "prs"
    | "tickets"
    | "cached_prs"
    | "filtered_out"
    | "coverage"
    | "sha"
  > & { attempts: string[] | null; membership_status: EvidenceState };
  matches: Dependency[][];
  exposure: Exposure[];
  internal: { dependency: Dependency; repositories: string[] }[];
}
export interface DeliveryReport {
  release_count: number;
  deployment_count: number;
  environment_counts: Record<string, number>;
  page: number;
  pages: number;
  published: {
    tag: string;
    published_at: string;
    inventory: EvidenceState;
    prs: number | null;
    status: string;
    exposure: Exposure[];
  }[];
  page_size: number;
  name: string;
  notes: string[];
  components: Record<
    "releases" | "upcoming" | "advisories" | "deployments",
    EvidenceState
  >;
  advisories: Advisory[];
  deployments: Deployment[];
  latest_attempts: string[];
  releases: ReleaseReport[];
  upcoming: ReleaseReport | null;
  fixes: (string | null)[];
  consumers: string[];
}
export type SettingsPage =
  | "GitHub"
  | "Jira"
  | "Linear"
  | "Developers"
  | "Views"
  | "Storage"
  | "Logs"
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
