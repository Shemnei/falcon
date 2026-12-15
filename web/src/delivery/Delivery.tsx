import ViewTabs from "../components/collection/ViewTabs";
import { scopeHref } from "../objectLinks";
import { StatusChip } from "../components/domain/StatusChip";
import { EntityHeader } from "../entities/Layout";
import Work from "../work/Work";
import { defaultFilter, type AppState, type Filter } from "../types";
import {
  ArrowUpRight,
  Box,
  GitBranch,
  GitPullRequest,
  LayoutDashboard,
  Rocket,
  ShieldCheck,
  Waypoints,
} from "lucide-react";
import type { DeliveryReport, Developer } from "../types";
import { Overview } from "./Overview";
import { Releases } from "./Releases";
import { Deployments } from "./Deployments";
import { Security } from "./Security";
import { DependencyInspector } from "./Dependencies";
import { Empty } from "../components/primitives/controls";
import { ResourceStatus } from "../components/primitives/ResourceStatus";
import type { Resource } from "../useResource";
import { currentParams, patchRoute, workspaceFilter } from "../navigation";
import { SaveViewButton } from "../components/primitives/Buttons";
const sections = {
  Overview: LayoutDashboard,
  "Pull requests": GitPullRequest,
  Releases: GitBranch,
  Environments: Waypoints,
  Security: ShieldCheck,
};
type Section = keyof typeof sections;
const tabs = Object.keys(sections) as Section[];
export default function Delivery({
  resource,
  developer,
  data,
  favorite,
  select,
  openSettings,
  repoName,
  saveView,
  changeDeveloper,
  navigate,
}: {
  resource: Resource<{ repositories: DeliveryReport[] }>;
  developer?: Developer;
  data: AppState;
  favorite: (id: string) => void;
  select: (id: string) => void;
  openSettings: () => void;
  repoName: string;
  saveView?: () => void;
  changeDeveloper?: (developer: string | null) => void;
  navigate: (path: string) => void;
}) {
  const params = currentParams();
  const preview = params.has("repo");
  const tab = preview
    ? "Overview"
    : (tabs.find((name) => name === params.get("tab")) ?? "Overview");
  const prFilter: Filter = {
    ...workspaceFilter(
      { ...defaultFilter, view: "List", include_done: true },
      preview ? new URLSearchParams() : params,
    ),
    developer: developer?.name ?? null,
    scope: "",
    tickets_first: false,
  };
  const changePr = (patch: Partial<Filter>) => {
    const values: Record<string, string> = {};
    for (const [key, value] of Object.entries(patch))
      if (key !== "developer")
        values[key] =
          typeof value === "boolean" ? String(Number(value)) : String(value);
    if (!patch.view) values.page = "";
    patchRoute(values, "text" in patch);
    if ("developer" in patch) changeDeveloper?.(patch.developer ?? null);
  };
  const reports = resource.data?.repositories ?? [];
  const repo = reports.find((r) => r.name === repoName);
  const detail = params.get("detail");
  const knownRepo =
    !!repo || data.settings.config.repositories.includes(repoName);
  return (
    <section
      className={`delivery-page${knownRepo ? " repository-detail" : ""}`}
    >
      {!preview && detail && repo && !params.has("item") && (
        <DependencyInspector {...{ repo, detail, select }} />
      )}
      {!preview && (
        <EntityHeader
          icon={Box}
          kind="Repository"
          title={repoName}
          trail="GitHub"
          source={knownRepo ? `https://github.com/${repoName}` : undefined}
          status={
            repo?.upcoming && (
              <StatusChip
                domain="delivery"
                value={repo.upcoming.investigation.status}
              />
            )
          }
          actions={
            <>
              {saveView && <SaveViewButton save={saveView} />}
              <button
                className="button"
                onClick={() =>
                  navigate(
                    `/work?trail=${encodeURIComponent(JSON.stringify([JSON.stringify(["service", "GitHub"])]))}`,
                  )
                }
              >
                All repositories
              </button>
            </>
          }
        />
      )}
      {knownRepo && !preview && (
        <ViewTabs
          className="repo-navigation"
          label="Repository sections"
          view={tab}
          options={tabs}
          change={(tab) => patchRoute({ tab, detail: "", historyPage: "" })}
          render={(name) => {
            const Icon = sections[name];
            return (
              <>
                <Icon size={15} />
                {name}
              </>
            );
          }}
        />
      )}
      {knownRepo && tab === "Pull requests" ? (
        <div className="repository-tab-content">
          <Work
            embeddedTitle="Pull requests"
            data={data}
            filter={prFilter}
            changeFilter={changePr}
            collection={{ source: "GitHub", scope: repoName }}
            select={select}
            favorite={favorite}
            openSettings={openSettings}
            browseScope={(item) => navigate(scopeHref(item.source, item.scope))}
          />
        </div>
      ) : (
        <>
          <ResourceStatus resource={resource} label="delivery data" />
          {!repo ? (
            resource.loading || resource.error ? null : knownRepo ? (
              <p className="muted" role="status">
                Delivery data has not been fetched for this repository.
              </p>
            ) : (
              <Empty
                icon={<Rocket size={30} />}
                title="Repository unavailable"
                action={
                  <button className="button primary" onClick={openSettings}>
                    Connect a repository <ArrowUpRight size={14} />
                  </button>
                }
              >
                Opt into a GitHub repository and refresh to explore
                <br />
                release contents, security exposure, and environments.
              </Empty>
            )
          ) : (
            <div className="repository-tab-content" key={`${repo.name}:${tab}`}>
              {preview && (
                <div className="entity-path">
                  <Box size={15} />
                  Repository{" "}
                  {repo.upcoming && (
                    <StatusChip
                      domain="delivery"
                      value={repo.upcoming.investigation.status}
                    />
                  )}
                </div>
              )}
              {tab !== "Overview" && repo.notes.length > 0 && (
                <details className="coverage">
                  <summary>Source availability & coverage</summary>
                  {repo.notes.map((note, i) => (
                    <p key={i}>{note}</p>
                  ))}
                </details>
              )}
              {tab === "Overview" ? (
                <Overview {...{ data, repo, select, preview }} />
              ) : tab === "Releases" ? (
                <Releases {...{ repo, data, developer }} />
              ) : tab === "Environments" ? (
                <Deployments {...{ data, repo }} />
              ) : (
                <Security repo={repo} />
              )}
            </div>
          )}
        </>
      )}
    </section>
  );
}
