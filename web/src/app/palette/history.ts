import { useEffect, useState } from "react";
import { nodeId } from "../../objectLinks";
import { destinations } from "../sections";

export const modifier = /Mac|iPhone|iPad/.test(navigator.platform)
  ? "⌘"
  : "Ctrl";
export const repoId = (name: string) => nodeId("scope", "GitHub", name);
export const workId = (id: string) => nodeId("work", id);

// Store only catalog IDs. Rehydrate labels and destinations from the current workspace.
function visited(hash: string, item: string | null, repo: string | null) {
  const [path, query] = hash.slice(1).split("?");
  const params = new URLSearchParams(query);
  if (path === "/metrics") return `metrics:${params.get("tab") || "Overview"}`;
  const work = item || params.get("item");
  if (work) return workId(work);
  if (repo) return repoId(repo);
  if (path === "/work") {
    if (params.get("detail")) return params.get("detail");
    if (params.has("trail")) {
      try {
        const ids = JSON.parse(params.get("trail")!);
        if (Array.isArray(ids) && typeof ids.at(-1) === "string")
          return ids.at(-1) as string;
      } catch {
        return null;
      }
    }
    if (params.get("level") === "services") return "/work?level=services";
  }
  return destinations.find((d) => d.route === path)?.route;
}
function load(key: string): string[] {
  try {
    const ids: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
    if (Array.isArray(ids))
      return ids.filter((id) => typeof id === "string").slice(0, 20);
  } catch {
    /* Optional local history. */
  }
  return [];
}
export function useRecent(
  database: string | undefined,
  hash: string,
  item: string | null,
  repo: string | null,
) {
  const key = `falcon:recent:${database}`;
  const [ids, setIds] = useState<string[]>([]);
  const current = visited(hash, item, repo);
  const save = (list: string[]) => {
    setIds(list);
    try {
      localStorage.setItem(key, JSON.stringify(list));
    } catch {
      /* Storage is optional. */
    }
  };
  useEffect(() => {
    if (!database) return;
    const list = load(key);
    if (current)
      save([current, ...list.filter((id) => id !== current)].slice(0, 20));
    else setIds(list);
  }, [key, current]);
  return { ids: ids.filter((id) => id !== current), clear: () => save([]) };
}
