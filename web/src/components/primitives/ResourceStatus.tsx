import type { Resource } from "../../useResource";
import { LoadError, Spinner } from "./controls";

export function Loading({ label }: { label: string }) {
  return (
    <div className="loading-state" role="status">
      <Spinner /> Loading {label}…
    </div>
  );
}

/** Render alongside the data so a failed refresh doesn't hide a usable result. */
export function ResourceStatus({
  resource,
  label,
  partial,
}: {
  resource: Resource<unknown>;
  label: string;
  partial?: boolean;
}) {
  if (resource.error)
    return (
      <LoadError
        error={resource.error}
        retry={resource.retry}
        cached={resource.data !== null}
      />
    );
  if (resource.loading && resource.data === null)
    return <Loading label={label} />;
  return partial ? (
    <p role="status" className="coverage">
      Showing partial {label}. Some records were omitted.
    </p>
  ) : null;
}
