import type { AppState, DeliveryReport } from "../types";
import { RepositorySummary } from "../entities/DeliverySummary";
import { empty, useReleaseWork } from "../work/evidence";
import { ResourceStatus } from "../components/primitives/ResourceStatus";
export function Overview({
  repo,
  data,
  select,
  preview,
}: {
  repo: DeliveryReport;
  data: AppState;
  select: (id: string) => void;
  preview: boolean;
}) {
  const evidence = useReleaseWork(data, repo.upcoming);
  const snapshot = evidence.data ?? empty;
  return (
    <>
      <ResourceStatus
        resource={evidence}
        label="included work"
        partial={snapshot.truncated}
      />
      <RepositorySummary
        repo={repo}
        snapshot={snapshot}
        select={select}
        compact={preview}
      />
    </>
  );
}
