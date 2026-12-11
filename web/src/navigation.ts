import type { Filter } from "./types";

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

/** URL overrides and preferences resolve once, for both rendering and saving. */
export function workspaceFilter(
  filter: Filter,
  params: URLSearchParams,
): Filter {
  const view = params.get("view");
  return {
    ...filter,
    view:
      view === "Kanban" || view === "List" || view === "Graph"
        ? view
        : filter.view,
  };
}
