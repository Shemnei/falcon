import type {
  AppState,
  DeliveryReport,
  EvidenceState,
  Item,
  ReleaseReport,
  Stage,
  SyncJob,
  WorkRow,
} from "../src/types";
import { defaultFilter, stageName } from "../src/types";

type Fixture=AppState & {jobs:SyncJob[],data:{snapshot:import("../src/types").Snapshot}};
export function bootstrap(f:Fixture):AppState{
  const {items,edges,...meta}=f.data.snapshot;
  const {jobs,...state}=f;
  return {...state,refresh:{...state.refresh,job_count:jobs.length},data:{...f.data,snapshot:{...meta,item_count:items.length,edge_count:edges.length}}};
}
export function neighborhood(f:Fixture,ids:string[]){
  const s=f.data.snapshot;
  const edges=s.edges.filter(e=>ids.includes(e.from)||ids.includes(e.to));
  const keys=new Set([...ids,...edges.flatMap(e=>[e.from,e.to])]);
  return {edges,items:s.items.filter(i=>keys.has(i.id)),results:edges.filter(e=>e.relation==="DependsOn").map(e=>({...e,condition:e.condition ?? null,met:true,deployment:null}))};
}
export async function evidenceRoutes(page:import("@playwright/test").Page,f:Fixture){
  await page.route("**/api/sync/jobs*",route=>{
    const q=new URL(route.request().url()).searchParams;
    const jobs=f.jobs.filter(j=>(j.item_id??null)===q.get("item_id")&&(!q.has("source")||j.source===q.get("source"))&&(!q.has("scope")||j.scope===q.get("scope"))).map((j,slot)=>({...j,slot}));
    const details=q.has("scope")||q.has("item_id");
    return route.fulfill({json:{epoch:f.refresh.epoch,revision:f.refresh.revision,reset:true,total:jobs.length,pages:1,jobs:details?jobs:[],scopes:details?[]:jobs.map(j=>({source:j.source,scope:j.scope,failed:!!j.error,description:j.error?`Incomplete · ${j.github?.component??j.source}: ${j.error}`:j.state}))}});
  });
  await page.route("**/api/item?*",route=>{
    const id=new URL(route.request().url()).searchParams.get("id")!;
    return route.fulfill({json:{...f.data.snapshot.items.find(i=>i.id===id),neighborhood:neighborhood(f,[id])}});
  });
  await page.route("**/api/evidence",route=>route.fulfill({json:neighborhood(f,route.request().postDataJSON().ids)}));
  await page.route("**/api/palette",route=>route.fulfill({json:f.data.snapshot.items.slice(0,100).map(({raw,description,...item})=>item)}));
  await page.route("**/api/scopes",route=>route.fulfill({json:[]}));
}
export function workspace(): Fixture {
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
    ci: { outcome: i === 4 ? "Failed" : "Passed", total: 1, failures: i === 4 ? ["integration tests"] : [] },
    head: "abc123",
    checks: [{ source: "CheckRun", name: "integration tests", status: i === 4 ? "FAILURE" : "SUCCESS", outcome: i === 4 ? "Failed" : "Passed", url: null }],
    merge_status: "CLEAN",
    work_evidence: {show_delivery: stages[i] === "Done", requirements: [], implementations: {}},
    raw: {},
  }));
  return {
    jobs: [],
    refresh: {
      epoch: 1,
      revision: 1,
      job_count: 0,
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
        columns: {},
        views: {
          "Daily standup": {
            path: "/work",
            params: {},
            filter: { ...defaultFilter, group: "Developer" },
          },
        },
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
        item_count:items.length,edge_count:1,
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
        repository_count: 0,
        errors: [],
      },
    },
  };
}
export function rows(data: Fixture): WorkRow[] {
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
    edges:selected.flatMap(r=>r.blockers),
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
    investigation: {
      previous: null,
      sha: "abc123",
      prs: ["github:acme/platform#43"],
      tickets: [],
      cached_prs: [],
      filtered_out: false,
      coverage: {advisories:status, deployments:status, release:status, inventory:status, work:status, inventory_commit:'abc123', affected:1, unknown:0},
      membership_status: status,
      status: "Affected",
      requirements: [],
      checks: [],
      changes: null,
      gaps: [],
      attempts: [JSON.stringify(["deployment", "acme/platform", "101"])],
    },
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
    matches: [[{ecosystem:'npm', name:'@acme/auth', version:'2.4.1', evidence:'bun.lock', resolved:true}]],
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
    page:0, pages:1, page_size:10, release_count:1, deployment_count:1, environment_counts:{production:1},
    published:[{tag:release.release.tag,published_at:release.release.published_at,inventory:status,prs:release.investigation.prs?.length ?? null,status:release.investigation.status,exposure:release.exposure}],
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
    latest_attempts: [JSON.stringify(["deployment", "acme/platform", "101"])],
    deployments: [
      {
        id: 101,
        release_tag: "v1.4.0",
        outcome: "success",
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
      investigation: {
        ...release.investigation,
        sha: "def456",
        coverage: {...release.investigation.coverage, inventory_commit:'def456', affected:0},
        previous: "v1.4.0",
        membership_status: status,
        status: "Clear",
        requirements: [],
        checks: [],
        changes: ["npm · @acme/auth: 2.4.1 → 2.5.0"],
        gaps: [],
        attempts: [],
      },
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
      matches: [[{...release.matches[0][0], version:'2.5.0'}]],
    },
    fixes: [null],
    consumers: [],
  };
}

export function metrics(data: Fixture) {
  const dimension = (dimension: string, label: string) => ({
    total: 1,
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
    definitions: {},
    dimensions: {
      Summary: dimension("Summary", "Review backlog"),
      Developer: dimension("Developer", "Alex Morgan"),
      Source: dimension("Source", "GitHub"),
      Scope: dimension("Scope", "acme/platform"),
      Status: dimension("Status", "Review"),
      CI: {
        total: 0,
        groups: [] as import("../src/metrics/report").GroupCount[],
      },
    },
    trends: {},
    previous_start: "2026-10-26",
    previous_end: "2026-10-31",
    pull_requests: {
      through: "2026-11-05T12:00:00Z", state_counts:{},
      matching:0,
      reviews: {
        diff_count:0,max_wait:1,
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
    matching:1,
    points: [
      { at: "2026-11-02T12:00:00Z", counts: counts(2) },
      { at: "2026-11-04T12:00:00Z", counts: counts(1) },
    ],
    weekly: [{ at: "2026-11-04T12:00:00Z", counts: counts(1) }],
    baseline: { at: "2026-10-31T12:00:00Z", counts: counts(3) },
    observed_at: "2026-11-04T12:00:00Z",
    start: "2026-11-01",
    end: "2026-11-06",
    items: [item],
    get detail(){return {items:this.items,edges:data.data.snapshot.edges}},
  };
}
