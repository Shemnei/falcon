import { expect, test } from "@playwright/test";
import { writeFileSync } from "node:fs";
import { dirname, relative, resolve } from "node:path";
import ts from "typescript";

// Contextually type the actual HTTP JSON as literals. Server-only object fields
// are allowed, but every field the client consumes must have its declared type.
test("serialized Rust reports satisfy the browser contracts", async ({
  request,
}, info) => {
  const file = info.outputPath("reports.ts");
  const src = relative(dirname(file), resolve("src")).replaceAll("\\", "/");
  const source = [
    `
    import type * as W from "${src}/types";
    import type * as O from "${src}/operations/contracts";
    import type * as M from "${src}/metrics/report";
    type Wire<T> = T extends readonly unknown[] ? { [K in keyof T]: Wire<T[K]> }
      : T extends object ? { [K in keyof T]: Wire<T[K]> } & Record<string, unknown> : T;
    type Detail = W.Item & Required<Pick<W.Item, "checks" | "head" | "check_error" | "description" | "author_profiles" | "account_profiles" | "work_evidence">>;
    type Historical = M.Timeline & {detail: {items: [Detail, ...W.Item[]]}};
  `,
  ];
  async function report(
    name: string,
    contract: string,
    path: string,
    data?: unknown,
  ) {
    const response = await request.fetch(`/api/${path}`, {
      method: data ? "POST" : "GET",
      headers: { "X-Falcon-Request": "1" },
      data,
    });
    expect(response.ok(), path).toBeTruthy();
    const body = await response.json();
    source.push(
      `export const ${name}: Wire<${contract}> = ${JSON.stringify(body, null, 2)};`,
    );
    return body;
  }
  const id = "github:falcon-demo/auth#31";
  const item = encodeURIComponent(id);
  const state = await report("state", "W.AppState", "state");
  await report("scopes", "W.ScopeCounts[]", "scopes");
  await report("jobs", "W.JobsPage", "sync/jobs");
  for(const kind of ["security","releases","deployments&environment=production","release&tag=v1.0.0"]){
    await report(`history_${kind.split("&")[0]}`,"{repositories: W.DeliveryReport[]}", `delivery/repositories?repo=falcon-demo/web&kind=${kind}`);
  }
  await report("work", "W.WorkResult", "query", {
    include_done: true,
    limit: 12,
  });
  await report(
    "current",
    "Detail & Required<Pick<W.Item, 'neighborhood' | 'pr_delivery'>>",
    `item?id=${item}`,
  );
  await report("evidence", "Required<W.Snapshot>", "evidence", { ids: [id] });
  const matrix = await report("matrix", "O.Matrix", "delivery/matrix?kind=all");
  expect(matrix.rows.length).toBeGreaterThan(0);
  const graph = await report("graph", "O.Graph", "dependencies");
  expect(graph.edges.length).toBeGreaterThan(0);
  let partial = false;
  for (const [i, repo] of state.settings.config.repositories.entries()) {
    const details = await report(
      `repo${i}`,
      "{repositories: W.DeliveryReport[]}",
      `delivery/repositories?repo=${encodeURIComponent(repo)}`,
    );
    const r = details.repositories[0];
    partial ||=
      r.upcoming?.release.inventory.status.state === "Failed" ||
      r.components.advisories.state === "Failed";
  }
  expect(partial).toBe(true);
  const metrics = "metrics?start=2026-11-01&end=2026-11-17";
  await report(
    "empty",
    "M.Timeline",
    "metrics?start=1999-01-01&end=1999-01-02",
  );
  await report("history", "Historical", `${metrics}&dimension=CI&item=${item}`);
  const reviews = await report(
    "reviews",
    "M.Timeline & {pull_requests: {reviews: M.Reviews}}",
    `${metrics}&dimension=Reviews`,
  );
  expect(
    reviews.pull_requests.reviews.timing["Review duration"].rows.length,
  ).toBeGreaterThan(0);
  await report(
    "pulls",
    "M.Timeline & {pull_requests: Required<Pick<M.PrReport,'matching'|'rows'>>}",
    `${metrics}&dimension=Pull+requests`,
  );
  await report(
    "developers",
    "M.Timeline & {pull_requests: M.PrReport}",
    `${metrics}&dimension=Developer`,
  );

  // An unused @ts-expect-error fails the gate if the contracts become permissive.
  source.push(`
    // @ts-expect-error revision cannot be null
    const badState: Wire<W.AppState> = {...state, data: {...state.data, revision: null}};
    // @ts-expect-error missing PR coverage is null, never a count
    const badRow: Wire<O.DeliveryRow> = {...matrix.rows[0], prs: 0};
    // @ts-expect-error historical details require check rows
    const badHistory: Wire<Historical> = {...history, detail: {...history.detail, items: [{...history.detail.items[0], checks: null}]}};
  `);
  writeFileSync(file, source.join("\n"));
  const config = ts.readConfigFile("tsconfig.json", ts.sys.readFile);
  const { options } = ts.parseJsonConfigFileContent(
    config.config,
    ts.sys,
    process.cwd(),
  );
  const program = ts.createProgram([file], {
    ...options,
    noUnusedLocals: false,
  });
  const diagnostics = ts.getPreEmitDiagnostics(
    program,
    program.getSourceFile(file),
  );
  expect(
    ts.formatDiagnostics(diagnostics, {
      getCurrentDirectory: process.cwd,
      getCanonicalFileName: (name) => name,
      getNewLine: () => "\n",
    }),
  ).toBe("");
});
