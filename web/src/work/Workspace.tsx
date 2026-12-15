import { useMemo } from "react";
import { ChevronRight } from "lucide-react";
import type { AppState, DeliveryReport, Filter, Item } from "../types";
import { NodeDetail } from "../entities/NodeDetail";
import { SaveViewButton } from "../components/primitives/Buttons";
import { ResourceStatus } from "../components/primitives/ResourceStatus";
import { Inspector } from "../components/workspace/Inspector";
import Work from "./Work";
import { browserTree, type BrowserNode } from "../browser/model";
import { NodeActions } from "../browser/NodeContent";
import { useResource, type Resource } from "../useResource";
import { empty, useReleaseWork } from "./evidence";
import { request } from "../api";
import { investigationVersion } from "../state";
import type { ScopeCounts } from "../types";
import { inspectionPatch, updateRoute } from "../navigation";
import { repoHref } from "../objectLinks";
import { HistoryPages, repositoryQuery } from "../delivery/history";
import type { RecordTarget } from "../components/collection/Record";

export default function Workspace({
  data,
  filter,
  changeFilter,
  params,
  navigate,
  select,
  favorite,
  preview,
  delivery,
  openSettings,
  saveView,
}: {
  data: AppState;
  filter: Filter;
  changeFilter: (patch: Partial<Filter>) => void;
  params: URLSearchParams;
  navigate: (path: string) => void;
  select: (id: string) => void;
  favorite: (id: string) => void;
  preview: (name: string) => void;
  delivery: Resource<{ repositories: DeliveryReport[] }>;
  openSettings: () => void;
  saveView: () => void;
}) {
  const counts = useResource(
    params.has("trail") || params.has("level") ? "scopes" : null,
    investigationVersion(data),
    (signal) => request<ScopeCounts[]>("scopes", undefined, "GET", signal),
  );
  const repo = delivery.data?.repositories[0];
  const query =
    repo && params.has("trail") && !params.has("repo")
      ? repositoryQuery(repo.name, null, params, true)
      : null;
  const entry =
    query?.get("kind") === "release"
      ? query.has("tag")
        ? repo?.releases.find((r) => r.release.tag === query.get("tag"))
        : repo?.upcoming
      : query?.has("deployment")
        ? repo?.releases[0]
        : undefined;
  const evidence = useReleaseWork(data, entry);
  const tree = useMemo(
    () =>
      browserTree(
        data,
        delivery.data?.repositories ?? [],
        counts.data ?? [],
        evidence.data ?? empty,
      ),
    [
      data.data.snapshot,
      data.settings.config,
      delivery.data,
      counts.data,
      evidence.data,
    ],
  );
  let requested: string[] = [];
  try {
    const value: unknown = JSON.parse(params.get("trail") || "[]");
    if (Array.isArray(value) && value.every((v) => typeof v === "string"))
      requested = value;
  } catch {
    /* Invalid hierarchy links resolve to merged work. */
  }
  const trail: string[] = [];
  let allowed = tree.roots;
  for (const id of requested) {
    if (!allowed.includes(id)) break;
    trail.push(id);
    allowed = tree.nodes.get(id)!.children;
  }
  const merged =
    trail.length === 0 &&
    !["services", "scopes"].includes(params.get("level") || "");
  const parent = tree.nodes.get(trail.at(-1) || "");
  if (!trail.length && params.get("level") === "scopes")
    allowed = tree.roots.flatMap((id) => tree.nodes.get(id)!.children);
  const children = allowed
    .map((id) => tree.nodes.get(id))
    .filter((node): node is BrowserNode => !!node);
  const kind = params.get("kind") || "";
  const collection =
    parent?.source &&
    ["Repository", "Project", "Team"].includes(parent.kind) &&
    (!kind || kind === (parent.source === "GitHub" ? "Pull request" : "Ticket"))
      ? { source: parent.source, scope: parent.title }
      : undefined;
  const selectedChildren = children.filter(
    (node) => !kind || node.kind === kind,
  );
  const itemIds = merged
    ? undefined
    : selectedChildren.flatMap((node) =>
        node.target.type === "work" ? [node.target.id] : [],
      );
  const update = (patch: Record<string, string>) => {
    navigate(updateRoute("/work", params, patch));
  };
  const jump = (level: string, nextTrail: string[] = []) => {
    const destination = tree.nodes.get(nextTrail.at(-1) || "");
    if (destination?.kind === "Repository" && destination.repository) {
      navigate(repoHref(destination.repository));
      return;
    }
    if (filter.text) changeFilter({ text: "" });
    update({
      level,
      focus: "",
      text: "",
      page: "",
      trail: nextTrail.length ? JSON.stringify(nextTrail) : "",
      historyPage: "",
      kind: "",
      ...inspectionPatch(),
    });
  };
  const allScopes = tree.roots.flatMap((id) => tree.nodes.get(id)!.children);
  const scopeTrail = (id: string) => {
    const source = tree.roots.find((root) =>
      tree.nodes.get(root)!.children.includes(id),
    );
    return source ? [source, id] : [];
  };
  const record = (node: BrowserNode): RecordTarget => {
    const { id } = node;
    const repo = node.kind === "Repository" ? node.repository : undefined;
    const nextTrail =
      !trail.length && allScopes.includes(id) ? scopeTrail(id) : [...trail, id];
    const next = new URLSearchParams(params);
    for (const key of [...Object.keys(inspectionPatch()), "full", "focus"])
      next.delete(key);
    const browse = node.target.type === "browse";
    if (browse) next.set("text", "");
    const href = repo
      ? repoHref(repo)
      : "#" +
        updateRoute(
          "/work",
          next,
          browse
            ? {
                level: "",
                kind: "",
                page: "",
                historyPage: "",
                trail: JSON.stringify(nextTrail),
              }
            : { detail: id, full: "1" },
        );
    return {
      id,
      href,
      identifier: node.title,
      source: node.url,
      selected: repo
        ? params.get("repo") === repo
        : params.get("detail") === id,
      inspect: () =>
        repo
          ? preview(repo)
          : update({ ...inspectionPatch(), detail: id, full: "" }),
    };
  };
  const browseScope = (item: Item) => {
    const id = JSON.stringify(["scope", item.source, item.scope]);
    jump("", scopeTrail(id));
  };
  const breadcrumbs = (
    <nav
      className="browser-breadcrumbs workspace-breadcrumbs"
      aria-label="Workspace hierarchy"
    >
      <button
        aria-current={
          !merged && !trail.length && params.get("level") === "services"
            ? "page"
            : undefined
        }
        onClick={() => jump("services")}
      >
        Services
      </button>
      {trail.length ? (
        trail.map((id, index) => (
          <span key={`${id}:${index}`}>
            <ChevronRight size={12} />
            <button
              aria-current={index === trail.length - 1 ? "page" : undefined}
              onClick={() => jump("", trail.slice(0, index + 1))}
            >
              {tree.nodes.get(id)?.title}
            </button>
          </span>
        ))
      ) : (
        <>
          <ChevronRight size={12} />
          <button
            aria-current={
              !merged && params.get("level") === "scopes" ? "page" : undefined
            }
            onClick={() => jump("scopes")}
          >
            All scopes
          </button>
          <ChevronRight size={12} />
          <button
            aria-current={merged ? "page" : undefined}
            onClick={() => jump("")}
          >
            All items
          </button>
        </>
      )}
      {!!trail.length && (
        <button className="hierarchy-home" onClick={() => jump("")}>
          All items
        </button>
      )}
    </nav>
  );
  const nodeActions = (node: BrowserNode) =>
    node.target.type === "browse" ? (
      <div className="button-row">
        <a className="button" href={record(node).href}>
          Open <ChevronRight size={14} />
        </a>
        <NodeActions node={node} preview={preview} />
      </div>
    ) : null;
  const details = tree.nodes.get(params.get("detail") || "");
  const nodeProps = {
    snapshot: evidence.data ?? empty,
    select,
    nodes: tree.nodes,
  };
  if (
    (params.get("detail") && !details) ||
    (trail.length < requested.length && !details)
  )
    return (
      <div className="detail-body">
        <ResourceStatus resource={delivery} label="delivery data" />
        {!delivery.loading && !delivery.error && (
          <>
            <h1>Entity unavailable</h1>
            <p>
              This record is outside the cached evidence or configured scopes.
            </p>
            <a href="#/work?level=services">Browse services</a>
          </>
        )}
      </div>
    );
  if (details && params.get("full") === "1")
    return (
      <section className="detail-page">
        <div className="detail-body">
          <ResourceStatus resource={delivery} label="delivery data" />
          <ResourceStatus
            resource={evidence}
            label="included work"
            partial={evidence.data?.truncated}
          />
          <NodeDetail
            {...nodeProps}
            node={details}
            back={{
              label: parent ? `Back to ${parent.title}` : "Back to work",
              run: () => update({ detail: "", full: "" }),
            }}
            select={(id) => navigate(`/items/${encodeURIComponent(id)}`)}
          />
        </div>
      </section>
    );
  return (
    <>
      <ResourceStatus resource={counts} label="scope counts" />
      {repo && query?.get("kind") === "browse" && <HistoryPages repo={repo} />}
      <ResourceStatus
        resource={evidence}
        label="included work"
        partial={evidence.data?.truncated}
      />
      <Work
        key={parent?.id}
        data={data}
        filter={filter}
        changeFilter={changeFilter}
        select={select}
        favorite={favorite}
        openSettings={openSettings}
        saveView={saveView}
        breadcrumbs={!merged && !parent && breadcrumbs}
        browseScope={browseScope}
        itemIds={collection ? undefined : itemIds}
        collection={collection}
        hierarchy={
          merged
            ? undefined
            : {
                title:
                  parent?.title ||
                  (params.get("level") === "scopes"
                    ? "All scopes"
                    : "Services"),
                description: parent
                  ? `${parent.kind} · ${parent.subtitle}`
                  : "Browse connected services, repositories, projects, and teams.",
                parent,
                children: selectedChildren,
                delivery,
                record,
                actions: nodeActions,
                kind,
                kinds: [
                  ...new Set([
                    ...children.map((node) => node.kind),
                    ...(["Repository", "Project", "Team"].includes(
                      parent?.kind ?? "",
                    )
                      ? [
                          parent?.source === "GitHub"
                            ? "Pull request"
                            : "Ticket",
                        ]
                      : []),
                  ]),
                ],
                changeKind: (value) => update({ kind: value, page: "" }),
                overview: parent && (
                  <NodeDetail
                    {...nodeProps}
                    node={parent}
                    trail={breadcrumbs}
                    actions={<SaveViewButton save={saveView} />}
                  />
                ),
              }
        }
      />
      {details && !params.has("item") && !params.has("repo") && (
        <Inspector
          title={details.title}
          actions={
            <a className="button" href={record(details).href}>
              Open full page
            </a>
          }
          close={() => update({ detail: "" })}
        >
          <NodeDetail {...nodeProps} node={details} compact />
        </Inspector>
      )}
    </>
  );
}
