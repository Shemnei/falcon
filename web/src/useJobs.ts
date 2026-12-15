import { request } from "./api";
import { useRef } from "react";
import type { AppState, JobsPage } from "./types";
import { scopeKey } from "./settings/sync";
import { useResource } from "./useResource";

export function useJobs(refresh: AppState["refresh"], query: string | null) {
  const key =
    query !== null && refresh.job_count ? `${refresh.epoch}:${query}` : null;
  const last = useRef<{ key: string | null; page: JobsPage } | null>(null);
  return useResource(key, String(refresh.revision), async (signal) => {
    const previous = last.current?.key === key ? last.current.page : null;
    const params = new URLSearchParams(query ?? "");
    if (previous) {
      params.set("since", String(previous.revision));
      params.set("epoch", String(previous.epoch));
    }
    const page = await request<JobsPage>(
      `sync/jobs?${params}`,
      undefined,
      "GET",
      signal,
    );
    signal.throwIfAborted();
    if (!page.reset && previous && previous.epoch === page.epoch) {
      const scopes = new Map(previous.scopes.map((s) => [scopeKey(s), s]));
      for (const scope of page.scopes) scopes.set(scopeKey(scope), scope);
      const jobs = new Map(previous.jobs.map((j) => [j.slot, j]));
      for (const job of page.jobs) jobs.set(job.slot, job);
      page.scopes = [...scopes.values()];
      page.jobs = [...jobs.values()];
    }
    last.current = { key, page };
    return page;
  });
}
