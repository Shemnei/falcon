import ReportTable from "../components/collection/ReportTable";
import { NodeDetail } from "../entities/NodeDetail";
import { findDependency } from "../browser/model";
import { Inspector } from "../components/workspace/Inspector";
import { graphHref } from "../operations/contracts";
import { useMemo } from "react";
import {
  ObjectLink,
  scopeHref,
  repoHref,
  releaseId,
  dependencyId,
} from "../objectLinks";
import { patchRoute } from "../navigation";
import type { DeliveryReport, ReleaseReport } from "../types";
import { empty } from "../work/evidence";
export function DependencyInspector({
  repo,
  detail,
  select,
}: {
  repo: DeliveryReport;
  detail: string;
  select: (id: string) => void;
}) {
  const repoName = repo.name;
  const selected = useMemo(() => findDependency(repo, detail), [repo, detail]);
  if (!selected?.entry || !selected.dependency) return null;
  return (
    <Inspector
      title={selected.title}
      close={() => patchRoute({ detail: "" })}
      actions={
        <a
          className="button"
          href={scopeHref(
            "GitHub",
            repoName,
            [
              releaseId(
                repoName,
                selected.entry.release.tag,
                selected.entry === repo?.upcoming,
              ),
            ],
            selected.id,
          )}
        >
          Open full page
        </a>
      }
    >
      <NodeDetail node={selected} compact snapshot={empty} select={select} />
    </Inspector>
  );
}
export function Dependencies({
  report,
  repo,
  upcoming,
}: {
  report: ReleaseReport;
  repo: DeliveryReport;
  upcoming: boolean;
}) {
  const release = report.release;
  const key = releaseId(repo.name, release.tag, upcoming);
  const depHref = (d: Parameters<typeof dependencyId>[1]) =>
    scopeHref("GitHub", repo.name, [key], dependencyId(key, d));
  return (
    <>
      <details>
        <summary>
          Internal packages{" "}
          <span className="count">{report.internal.length}</span>
        </summary>
        {report.internal.map((link, i) => (
          <p key={i}>
            <ObjectLink kind="package" href={depHref(link.dependency)}>
              {link.dependency.name} {link.dependency.version}
            </ObjectLink>{" "}
            →{" "}
            {link.repositories.map((name) => (
              <ObjectLink key={name} kind="repo" href={repoHref(name)}>
                {name}
              </ObjectLink>
            ))}
            {link.repositories.length > 1 && " (ambiguous identity)"}
          </p>
        ))}
      </details>
      <details>
        <summary>
          Dependency evidence{" "}
          <span className="count">
            {release.inventory.value.dependencies.length}
          </span>
        </summary>
        <a className="button" href={graphHref(key, "packages", "upstream")}>
          Package dependency graph
        </a>
        <ReportTable
          name="inventory"
          scope={`inventory.${key}`}
          label="Delivery evidence"
          rows={release.inventory.value.dependencies}
          record={(d) => ({
            id: dependencyId(key, d),
            identifier: d.name,
            href: depHref(d),
            inspect: () => {
              patchRoute({ detail: dependencyId(key, d), item: "" });
            },
          })}
          columns={[
            {
              id: "name",
              label: "Package / submodule",
              value: (d) => d.name,
              cell: (d) => (
                <>
                  <ObjectLink kind="package" href={depHref(d)}>
                    {d.name}
                  </ObjectLink>
                  <small>{d.ecosystem}</small>
                </>
              ),
            },
            {
              id: "version",
              label: "Version",
              value: (d) => d.version,
              cell: (d) => (
                <>
                  <code>{d.version}</code>
                  <small>
                    {d.resolved ? "Resolved" : "Declared / identity hint"}
                  </small>
                </>
              ),
            },
            {
              id: "evidence",
              label: "Evidence",
              value: (d) => d.evidence,
              cell: (d) => d.evidence,
            },
          ]}
        />
      </details>
    </>
  );
}
