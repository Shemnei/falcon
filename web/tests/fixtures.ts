import type {
  AppState,
  DeliveryReport,
  EvidenceState,
  Item,
  ReleaseReport,
  Stage,
  WorkRow,
} from "../src/types";
import { defaultFilter, stageName } from "../src/types";

export function workspace(): AppState {
  const titles = [
    "Improve workspace onboarding",
    "Upgrade internal auth package",
    "Add environment diff view",
    "Implement release inspection",
    "Fix token refresh handling",
    "Review deployment mappings",
    "Ship activity timeline",
  ];
  const stages: Stage[] = [
    "Backlog",
    "Ready",
    "InProgress",
    "InProgress",
    "Review",
    "Review",
    "Done",
  ];
  const items: Item[] = titles.map((title, i) => ({
    id: `github:acme/platform#${40 + i}`,
    key: `acme/platform#${40 + i}`,
    title,
    url: `https://github.com/acme/platform/pull/${40 + i}`,
    source: "GitHub",
    kind: "PullRequest",
    scope: "acme/platform",
    stage: stages[i],
    source_status: stages[i] === "Done" ? "MERGED" : "OPEN",
    people: [i % 2 ? "alex" : "sam"],
    description:
      "Synthetic browser-test record. All integration behavior remains read-only.",
    updated_at: "2026-11-04T12:00:00Z",
    ci: i === 4 ? "Failed: integration tests" : "4 checks passed",
    merge_status: "CLEAN",
    raw: {},
  }));
  return {
    refresh: {
      epoch: 1,
      revision: 1,
      jobs: [],
      background_refresh: false,
      github_refresh: false,
      syncing: false,
      status: "Ready",
    },
    delivery: { epoch: 1, revision: 1 },
    settings: {
      demo_mode: false,
      epoch: 1,
      revision: 1,
      config: {
        repositories: ["acme/platform"],
        release_branches: {},
        jira: null,
        linear: null,
        users: [
          { name: "Alex Morgan", github: ["alex"], jira: [], linear: [] },
          { name: "Sam Rivera", github: ["sam"], jira: [], linear: [] },
        ],
      },
      preferences: {
        favorites: [],
        filter: { ...defaultFilter, include_done: true },
        views: { "Daily standup": { ...defaultFilter, group: "Developer" } },
        default_view: null,
      },
      database: "/synthetic/falcon.sqlite",
      environment: {},
    },
    data: {
      epoch: 1,
      revision: 1,
      snapshot: {
        synced_at: "2026-11-04T12:00:00Z",
        items,
        edges: [
          {
            from: items[5].id,
            to: items[3].id,
            relation: "DependsOn",
            condition: "@merged",
            evidence: "depends-on: acme/platform#43 @merged",
          },
        ],
        repositories: [],
        errors: [],
      },
    },
  };
}
export function rows(data: AppState): WorkRow[] {
  return data.data.snapshot.items.map((item) => ({
    item,
    roles: [],
    children: [],
    blockers: data.data.snapshot.edges.filter((e) => e.from === item.id),
    groups: [stageName(item.stage)],
    age: 1,
  }));
}
export function workResult(selected: WorkRow[]) {
  return {
    rows: selected,
    total: selected.length,
    offset: 0,
    limit: 100,
    counts: {
      active: selected.filter((r) => r.item.stage !== "Done").length,
      progress: selected.filter((r) => r.item.stage === "InProgress").length,
      review: selected.filter((r) => r.item.stage === "Review").length,
      blocked: selected.filter((r) => r.blockers.length > 0).length,
    },
  };
}
export function delivery(): DeliveryReport {
  const status: EvidenceState = {
    state: "Fresh",
    observed_at: "2026-11-04T12:00:00Z",
  };
  const release: ReleaseReport = {
    release: {
      tag: "v1.4.0",
      url: "https://github.com/acme/platform/releases/tag/v1.4.0",
      published_at: "2026-11-03T10:00:00Z",
      resolved_commit: {
        status,
        value: { sha: "abc123", tree_sha: "tree-abc" },
      },
      pull_requests: { status, value: ["github:acme/platform#43"] },
      inventory: {
        status,
        value: {
          commit: "abc123",
          packages: [],
          dependencies: [
            {
              ecosystem: "npm",
              name: "@acme/auth",
              version: "2.4.1",
              resolved: true,
              evidence: "bun.lock",
            },
          ],
        },
      },
      notes: [],
    },
    exposure: ["Affected"],
    internal: [],
  };
  return {
    name: "acme/platform",
    components: {
      advisories: status,
      deployments: status,
      releases: status,
      upcoming: status,
    },
    notes: ["Synthetic browser-test release evidence"],
    advisories: [
      {
        id: "GHSA-test",
        package: "@acme/auth",
        ecosystem: "npm",
        vulnerable_range: "<2.5.0",
        patched_version: "2.5.0",
        severity: "high",
        state: "open",
        url: "https://github.com/advisories",
      },
    ],
    deployments: [
      {
        id: 101,
        environment: "production",
        sha: "abc123",
        reference: "v1.4.0",
        state: "success",
        created_at: "2026-11-04T10:00:00Z",
        url: "https://example.com",
      },
    ],
    releases: [release],
    upcoming: {
      ...release,
      release: {
        ...release.release,
        tag: "main",
        resolved_commit: {
          status,
          value: { sha: "def456", tree_sha: "tree-def" },
        },
        inventory: {
          status,
          value: { ...release.release.inventory.value, commit: "def456" },
        },
      },
      exposure: ["Unaffected"],
    },
    fixes: [null],
    changes: ["npm · @acme/auth: 2.4.1 → 2.5.0"],
  };
}

export function metrics(data: AppState) {
  const dimension = (dimension: string, label: string) => ({
    total: 1,
    highlights: [] as import("../src/metrics/report").GroupCount[],
    groups: [
      {
        dimension,
        label,
        current: 1,
        previous: 3,
        delta: -2,
        share: 100,
        trend: { delta: -2, percent: -66.6667 },
      },
    ],
  });
  const empty = { median: null, p90: null, eligible: 0, measured: 0 };
  const item = data.data.snapshot.items[3];
  const counts = (count: number) => [
    { dimension: "Summary", label: "Review backlog", count },
    { dimension: "Developer", label: "Alex Morgan", count },
  ];
  return {
    dimensions: {
      Summary: dimension("Summary", "Review backlog"),
      Developer: dimension("Developer", "Alex Morgan"),
      CI: {
        total: 0,
        groups: [] as import("../src/metrics/report").GroupCount[],
        highlights: [] as import("../src/metrics/report").GroupCount[],
      },
    },
    trends: {},
    previous_start: "2026-10-26",
    previous_end: "2026-10-31",
    pull_requests: {
      reviews: {
        items: [],
        diffs: [],
        timing: {},
        rounds: 0,
        pending: [],
        queue_age: empty,
        weighted: null,
        changed_lines: null,
        timed: 0,
        known_diffs: 0,
      },
      activity: {},
      merge_time: empty,
      merge_time_by_size: {},
      rows: [],
      developers: {},
      repositories: {},
      total: {
        prs: 0,
        opened: 0,
        closed: 0,
        merged: 0,
        opened_coverage: 0,
        closed_coverage: 0,
        merged_coverage: 0,
        additions: 0,
        deletions: 0,
        lines_coverage: 0,
        observed_hours: {},
      },
    },
    metrics: [
      { dimension: "Summary", label: "Review backlog", items: [item.id] },
      { dimension: "Developer", label: "Alex Morgan", items: [item.id] },
    ],
    points: [
      { at: "2026-11-02T12:00:00Z", counts: counts(2) },
      { at: "2026-11-04T12:00:00Z", counts: counts(1) },
    ],
    baseline: { at: "2026-10-31T12:00:00Z", counts: counts(3) },
    observed_at: "2026-11-04T12:00:00Z",
    start: "2026-11-01",
    end: "2026-11-06",
    items: [item],
    edges: data.data.snapshot.edges,
  };
}
