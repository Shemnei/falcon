import type { Filter, SavedView } from "./types";
export function currentParams() {
  return new URLSearchParams(location.hash.split("?")[1]);
}
export function inspectionPatch(
  item = "",
  patch: Record<string, string> = {},
): Record<string, string> {
  const clear = Object.fromEntries(
    [...currentParams().keys()]
      .filter((key) => key.startsWith("rel."))
      .map((key) => [key, ""]),
  );
  return { ...clear, item, detail: "", repo: "", detailTab: "", ...patch };
}
export function patchRoute(patch: Record<string, string>, replace = false) {
  const next = updateRoute(
    location.hash.split("?")[0] || "#/delivery",
    currentParams(),
    patch,
  );
  if (!replace) {
    location.hash = next;
    return;
  }
  history.replaceState(history.state, "", next);
  window.dispatchEvent(new HashChangeEvent("hashchange"));
}

export function updateRoute(
  path: string,
  params: URLSearchParams,
  patch: Record<string, string>,
) {
  const next = new URLSearchParams(params);
  for (const [key, value] of Object.entries(patch)) {
    if (value) next.set(key, value);
    else next.delete(key);
  }
  return `${path}${next.size ? `?${next}` : ""}`;
}

type ItemDestination =
  | { context: "current"; id: string }
  | { context: "history"; id: string; params: URLSearchParams; full: boolean };

export function itemRoute(destination: ItemDestination) {
  return destination.context === "current"
    ? `/items/${encodeURIComponent(destination.id)}`
    : updateRoute("/metrics", destination.params, {
        item: destination.id,
        full: destination.full ? "1" : "",
      });
}

export function expandItem(id: string, path: string, params: URLSearchParams) {
  const detail = new URLSearchParams();
  for (const [key, value] of params) {
    if (key === "detailTab" || key.startsWith("rel.")) detail.set(key, value);
  }
  if (detail.get("detailTab") === "Relationships" && !detail.has("rel.view"))
    detail.set("rel.view", "List");
  detail.set("returnTo", updateRoute(path, params, {}));
  return `${itemRoute({ context: "current", id })}?${detail}`;
}

/** URL overrides and preferences resolve once, for both rendering and saving. */
export function workspaceFilter(
  filter: Filter,
  params: URLSearchParams,
): Filter {
  const next = { ...filter };
  for (const key of ["text", "scope"] as const)
    next[key] = params.get(key) ?? filter[key];
  if (params.has("developer")) next.developer = params.get("developer") || null;
  for (const key of [
    "tickets_first",
    "favorites_only",
    "include_done",
  ] as const)
    if (params.has(key)) next[key] = params.get(key) === "1";
  const view = params.get("view"),
    group = params.get("group"),
    sort = params.get("sort");
  if (view === "Kanban" || view === "List" || view === "Graph")
    next.view = view;
  if (
    group === "Stage" ||
    group === "Developer" ||
    group === "Scope" ||
    group === "Readiness"
  )
    next.group = group;
  if (
    sort === "Title" ||
    sort === "TitleDescending" ||
    sort === "Updated" ||
    sort === "OldestUpdate"
  )
    next.sort = sort;
  return next;
}

export function captureView(
  path: string,
  params: URLSearchParams,
  filter: Filter,
): SavedView {
  const scoped =
    path === "/work" ||
    path === "/metrics" ||
    path === "/inbox" ||
    path.startsWith("/repos/");
  const query = new URLSearchParams(params);
  if (path === "/work")
    for (const key of Object.keys(filter)) query.delete(key);
  if (scoped) query.delete("developer");
  return {
    path,
    params: Object.fromEntries(query),
    filter: scoped ? filter : null,
  };
}

export function viewRoute({ path, params, filter }: SavedView) {
  const query = new URLSearchParams(params);
  if (filter) {
    if (path === "/work")
      for (const [key, value] of Object.entries(filter))
        query.set(
          key,
          typeof value === "boolean" ? Number(value).toString() : (value ?? ""),
        );
    else query.set("developer", filter.developer ?? "");
  }
  return path + (query.size ? `?${query}` : "");
}
