import { DataTable, useColumns } from "../components/collection/DataTable";
import { Pagination } from "../components/collection/Pagination";
import CollectionToolbar from "../components/collection/CollectionToolbar";
import { ChoiceGroup } from "../components/primitives/controls";
import { Box, GitBranch, Network, TriangleAlert } from "lucide-react";
import { request } from "../api";
import { useResource } from "../useResource";
import { detailHref } from "./links";

import { StatusChip } from "../components/domain/StatusChip";
import { ResourceStatus } from "../components/primitives/ResourceStatus";
import {
  graphHref,
  type Context,
  type DeliveryRow,
  type Matrix,
} from "./contracts";

import { DeliveryInspector } from "./DeliveryInspector";

const labels: Record<string, string> = {
  repo: "Service",
  tag: "Release",
  previous: "Previous",
  published: "Published",
  prs: "PRs",
  changes: "Δ Packages",
  consumers: "Consumers",
  status: "Attention",
  alerts: "Advisories",
};
export function ServiceMatrix(ctx: Context) {
  const { path, params, version, change, page, data } = ctx;
  const releases = path === "/releases",
    deployments = path === "/deployments",
    security = path === "/security";
  const kind = params.get("kind") || (releases ? "all" : "candidate");
  const env = params.get("env") || "",
    sort = params.get("sort") || "repo",
    desc = params.get("desc") === "true";
  const query = new URLSearchParams({
    q: params.get("q") || "",
    group: params.get("group") || "",
    sort,
    desc: String(desc),
    env,
    status: params.get("status") || "",
    kind,
    page: String(page),
    repo: params.get("service") || "",
    developer: ctx.developer ?? "",
  });
  const resource = useResource(
    query.toString(),
    version,
    (signal) =>
      request<Matrix>(`delivery/matrix?${query}`, undefined, "GET", signal),
    params.has("q") ? 150 : 0,
  );
  const report = resource.data;
  const ordered = report?.rows || [];
  const selected = ordered.find((r) => r.id === params.get("inspect"));
  const group = params.get("group") || "";
  const opts = deployments
    ? ["repo", "previous"]
    : security
      ? ["repo", "tag", "alerts", "status"]
      : releases
        ? ["repo", "tag", "previous", "published", "prs", "changes", "status"]
        : ["repo", "previous", "tag", "prs", "changes", "status", "consumers"];
  const environments =
    deployments || path === "/delivery"
      ? env
        ? [env]
        : report?.environments || []
      : [];
  function inspect(id: string) {
    change({ inspect: id, page: String(page) });
  }
  const header = (key: string) =>
    key === "previous" && !releases
      ? "Latest"
      : key === "tag" && !releases && kind === "candidate"
        ? "Candidate"
        : labels[key];
  const cell = (key: string, r: DeliveryRow) => {
    switch (key) {
      case "repo":
        return (
          <button className="service-name">
            <Box size={16} />
            {r.repo}
            {r.gaps.length > 0 && (
              <TriangleAlert size={13} aria-label="Incomplete evidence" />
            )}
          </button>
        );
      case "tag":
        return (
          <code className="branch">
            {r.candidate && <GitBranch size={13} />}
            {r.tag || "—"}
          </code>
        );
      case "previous":
        return <code>{r.previous || "—"}</code>;
      case "published":
        return r.published.slice(0, 10) || "Candidate";
      case "prs":
        return r.prs?.length ?? "—";
      case "changes":
        return r.changes?.length ?? "—";
      case "consumers":
        return (
          <a
            className="branch"
            href={graphHref(`service:${r.repo}`, "services", "downstream")}
            onClick={(e) => e.stopPropagation()}
          >
            <Network size={13} />
            {r.consumers.length}
          </a>
        );
      case "status":
        return <StatusChip domain="delivery" compact value={r.status} />;
      case "alerts":
        return r.alerts.length
          ? r.alerts.map(({ advisory: a, exposure }, i) => (
              <span key={i}>
                {a.package}{" "}
                <StatusChip domain="security" compact value={exposure} />
              </span>
            ))
          : r.coverage.advisories.state !== "Fresh"
            ? "Unknown"
            : "Verified empty";
    }
  };
  const columns = useColumns<DeliveryRow>(path, [
    ...opts.map((id) => ({
      id,
      label: header(id),
      sortable: true,
      cell: (r: DeliveryRow) => cell(id, r),
    })),
    ...environments.map((label) => ({
      id: `env:${label}`,
      label,
      cell: (r: DeliveryRow) => {
        const d = r.attempts.find((a) => a.environment === label);
        return d ? (
          <span className="deployment-result" title={`${d.state} · ${d.at}`}>
            <StatusChip compact domain="deployment" value={d.state} />
            <code>{d.tag || d.sha.slice(0, 8)}</code>
          </span>
        ) : (
          "—"
        );
      },
    })),
  ]);
  const defaults: Record<string, string> = {
    service: "",
    status: "",
    env: "",
    kind: releases ? "all" : "candidate",
  };
  const clear = () =>
    change({ q: "", service: "", status: "", env: "", kind: "" });
  const order = (sort: string, desc: boolean) =>
    change({ sort, desc: String(desc) });
  return (
    <>
      <CollectionToolbar
        search={ctx.search}
        loading={resource.loading}
        clearFilters={clear}
        activeFilters={Object.keys(defaults)
          .filter((k) => params.get(k) && params.get(k) !== defaults[k])
          .map((k) => ({
            label: `${k}: ${params.get(k)}`,
            clear: () => change({ [k]: "" }),
          }))}
        group={{
          label: "Group by",
          value: group,
          options: [
            { value: "", label: "None" },
            { value: "status", label: "Attention" },
          ],
          change: (group) => change({ group }),
        }}
        sort={{
          label: "Order by",
          value: sort,
          options: opts.map((value) => ({ value, label: header(value) })),
          change: (key) => order(key, false),
        }}
        display={
          <>
            <ChoiceGroup
              label="Direction"
              values={[
                ["asc", "Ascending"],
                ["desc", "Descending"],
              ]}
              value={desc ? "desc" : "asc"}
              change={(v) => order(sort, v === "desc")}
            />
            {columns.menu}
          </>
        }
        filters={
          <>
            <ChoiceGroup
              label="Service"
              values={[["", "All services"], ...(report?.services || [])]}
              value={params.get("service") || ""}
              change={(service) => change({ service })}
            />
            {(releases || security) && (
              <ChoiceGroup
                label="Release type"
                values={[
                  ["all", "All releases"],
                  ["candidate", "Candidates"],
                  ["published", "Published"],
                ]}
                value={kind}
                change={(kind) => change({ kind })}
              />
            )}
            {!security && (
              <ChoiceGroup
                label="Environment"
                values={[
                  ["", "All environments"],
                  ...(report?.environments || []),
                ]}
                value={env}
                change={(env) => change({ env })}
              />
            )}
            <ChoiceGroup
              label="Attention"
              values={[
                ["", "All states"],
                ["Attention", "Needs attention"],
                "Blocked",
                "Checks failed",
                "Deploy failed",
                "Affected",
                "Unknown",
                "Clear",
              ]}
              value={params.get("status") || ""}
              change={(status) => change({ status })}
            />
          </>
        }
      />
      <ResourceStatus resource={resource} label="delivery matrix" />
      <div className="ops-split">
        <div className="ops-content">
          {!report ? null : ordered.length ? (
            <DataTable
              label="Delivery matrix"
              rows={ordered}
              columns={columns}
              group={group === "status" ? (r) => r.status : undefined}
              sort={{ key: sort, desc, change: order }}
              record={(r) => ({
                id: r.id,
                identifier: r.repo,
                href: detailHref(r, path, ctx.developer),
                source: r.url,
                selected: r === selected,
                inspect: () => inspect(r.id),
                actions: [
                  {
                    label: "Trace dependencies",
                    run: () => ctx.navigate(graphHref(r.id)),
                  },
                ],
              })}
            />
          ) : (
            !resource.error && (
              <div className="ops-empty" role="status">
                {data.settings.config.repositories.length ? (
                  <>
                    <strong>No matching releases or services</strong>
                    <button onClick={clear}>Clear filters</button>
                  </>
                ) : (
                  <>
                    <Box size={24} />
                    <strong>Connect a repository to follow delivery</strong>
                    <a className="button primary" href="#/settings/github">
                      Configure GitHub
                    </a>
                  </>
                )}
              </div>
            )
          )}
        </div>
        {selected && !params.has("item") && (
          <DeliveryInspector
            key={selected.id}
            {...ctx}
            row={selected}
            close={() => inspect("")}
          />
        )}
      </div>
      <Pagination
        label="delivery"
        total={report?.total ?? 0}
        page={page}
        unit={releases || security ? "releases" : "services"}
        change={(p) => change({ page: String(p) })}
      />
    </>
  );
}
