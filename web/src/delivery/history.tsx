import { request } from "../api";
import { patchRoute } from "../navigation";
import { investigationVersion } from "../state";
import type { AppState, DeliveryReport } from "../types";
import { useResource } from "../useResource";
import { Pagination } from "../components/collection/Pagination";

function parts(value?: string | null): string[] {
  try {
    const parsed: unknown = JSON.parse(value || "[]");
    if (Array.isArray(parsed) && parsed.every((s) => typeof s === "string"))
      return parsed;
  } catch {
    /* Invalid links are handled by the workspace. */
  }
  return [];
}

export function repositoryQuery(
  repo: string,
  developer: string | null,
  params: URLSearchParams,
  hierarchy: boolean,
) {
  const query = new URLSearchParams({ repo });
  if (developer) query.set("developer", developer);
  if (params.has("repo")) return query;
  const detail = parts(params.get("detail"));
  const target = detail[0] === "dependency" ? parts(detail[1]) : detail;
  let kind = "";
  if (hierarchy) {
    const parent = parts(parts(params.get("trail"))[2]);
    const node =
      target[0] === "deployment" ? parent : target.length ? target : parent;
    if (node[0] === "release") {
      kind = "release";
      if (node[2] === "published") query.set("tag", node[3]);
    } else if (node[0] === "environment") {
      kind = "deployments";
      query.set("environment", node[2]);
    } else if (node[0] === "advisory") kind = "security";
    else kind = "browse";
    if (target[0] === "deployment")
      query.set("deployment", params.get("detail")!);
  } else {
    switch (params.get("tab")) {
      case "Security":
        kind = "security";
        break;
      case "Releases":
        kind = "releases";
        break;
      case "Environments":
        kind = "environments";
        break;
    }
    if (target[0] === "release" && target[2] === "published")
      query.set("tag", target[3]);
  }
  if (kind) query.set("kind", kind);
  const page = params.get("historyPage");
  if (page && /^\d{1,9}$/.test(page)) query.set("page", page);
  return query;
}

export function useRepository(
  data: AppState | null,
  query: URLSearchParams | null,
) {
  const path = `delivery/repositories?${query}`;
  return useResource(
    data && query ? path : null,
    data ? investigationVersion(data) : "",
    (signal) =>
      request<{ repositories: DeliveryReport[] }>(
        path,
        undefined,
        "GET",
        signal,
      ),
  );
}

export function HistoryPages({
  repo,
  attempts = false,
  change = (page: number) =>
    patchRoute({ historyPage: page ? String(page) : "" }),
}: {
  repo: DeliveryReport;
  attempts?: boolean;
  change?: (page: number) => void;
}) {
  if (repo.pages <= 1) return null;
  return (
    <Pagination
      label="history"
      page={repo.page}
      size={repo.page_size}
      total={attempts ? repo.deployment_count : repo.release_count}
      unit={attempts ? "attempts" : "releases"}
      change={change}
    />
  );
}
