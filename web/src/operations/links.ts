import { repoHref, releaseHref } from "../objectLinks";
import type { DeliveryRow } from "./contracts";
export function detailHref(
  r: DeliveryRow,
  path: string,
  developer: string | null,
) {
  const href =
    path === "/releases" && r.tag
      ? releaseHref(r.repo, r.tag, r.candidate)
      : repoHref(
          r.repo,
          path === "/security"
            ? "Security"
            : path === "/deployments"
              ? "Environments"
              : "Overview",
        );
  return developer
    ? `${href}&developer=${encodeURIComponent(developer)}`
    : href;
}
