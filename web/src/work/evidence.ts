import { request } from "../api";
import { investigationVersion } from "../state";
import type { AppState, ReleaseReport, Snapshot } from "../types";
import { useResource } from "../useResource";

export const empty: Snapshot = { items: [], edges: [] };
export function useEvidence(
  data: AppState,
  ids: string[],
  implementationsOnly = true,
) {
  const keys = [...new Set(ids)];
  return useResource(
    keys.length ? JSON.stringify([keys, implementationsOnly]) : null,
    investigationVersion(data),
    async (signal) => {
      const result: Snapshot = { items: [], edges: [], results: [] };
      const items = new Map<string, Snapshot["items"][number]>();
      const edges = new Set<string>();
      for (let i = 0; i < keys.length; i += 200) {
        const page = await request<Snapshot>(
          "evidence",
          {
            ids: keys.slice(i, i + 200),
            implementations_only: implementationsOnly,
          },
          "POST",
          signal,
        );
        for (const item of page.items) items.set(item.id, item);
        for (const edge of page.edges) {
          const key = JSON.stringify(edge);
          if (!edges.has(key)) result.edges.push(edge);
          edges.add(key);
        }
        result.results!.push(...(page.results ?? []));
        result.truncated ||= page.truncated;
      }
      result.items = [...items.values()];
      return result;
    },
  );
}
export function useReleaseWork(
  data: AppState,
  ...entries: (ReleaseReport | null | undefined)[]
) {
  return useEvidence(
    data,
    entries.flatMap((entry) => {
      if (!entry) return [];
      const { prs, cached_prs, tickets, checks, requirements } =
        entry.investigation;
      return [
        ...(prs ?? cached_prs),
        ...tickets,
        ...checks,
        ...requirements.flatMap((r) => [r.from, r.to]),
      ];
    }),
    true,
  );
}
