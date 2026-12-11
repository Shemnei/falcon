import { useMemo } from "react";
import { ArrowUpRight, ChevronRight } from "lucide-react";
import type { AppState, DeliveryReport, Filter, Item } from "../types";
import { safeUrl } from "../api";
import { Modal } from "../ui";
import Work from "./Work";
import { browserTree, type BrowserNode } from "../browser/model";
import { NodeActions, NodeFacts } from "../browser/NodeContent";
import type { Resource } from "../useResource";
import { updateRoute } from "../navigation";
import { ObjectLink, repoHref } from "../objectLinks";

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
  const tree = useMemo(
    () => browserTree(data, delivery.data?.repositories ?? []),
    [data.data.snapshot, data.settings.config, delivery.data],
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
      trail: nextTrail.length ? JSON.stringify(nextTrail) : "",
      kind: "",
      detail: "",
      item: "",
      repo: "",
    });
  };
  const allScopes = tree.roots.flatMap((id) => tree.nodes.get(id)!.children);
  const scopeTrail = (id: string) => {
    const source = tree.roots.find((root) =>
      tree.nodes.get(root)!.children.includes(id),
    );
    return source ? [source, id] : [];
  };
  const drill = (id: string) => {
    const node = tree.nodes.get(id);
    if (!node) return;
    if (node.target.type === "work") select(node.target.id);
    else if (node.target.type === "browse")
      jump(
        "",
        !trail.length && allScopes.includes(id)
          ? scopeTrail(id)
          : [...trail, id],
      );
    else update({ detail: id });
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
  const nodeActions = (node: BrowserNode) => (
    <NodeActions node={node} preview={preview} />
  );
  const details = tree.nodes.get(params.get("detail") || "");
  return (
    <>
      <Work
        data={data}
        filter={filter}
        changeFilter={changeFilter}
        select={select}
        favorite={favorite}
        openSettings={openSettings}
        saveView={saveView}
        breadcrumbs={breadcrumbs}
        browseScope={browseScope}
        itemIds={itemIds}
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
                open: drill,
                actions: nodeActions,
                kind,
                kinds: [...new Set(children.map((node) => node.kind))],
                changeKind: (value) => update({ kind: value }),
                summary: parent ? (
                  <NodeFacts node={parent} limit={6} />
                ) : undefined,
                detailAction: parent?.repository ? (
                  <button
                    className="button"
                    onClick={() =>
                      navigate(
                        `/repos/${encodeURIComponent(parent.repository!)}?tab=Overview`,
                      )
                    }
                  >
                    Repository details <ArrowUpRight size={12} />
                  </button>
                ) : undefined,
              }
        }
      />
      {details && (
        <Modal
          title={details.title}
          onClose={() => update({ detail: "" })}
          className="detail-drawer"
        >
          <div className="detail-header">{details.kind}</div>
          <div className="detail-body">
            <h2>
              <ObjectLink
                href={details.url}
                kind={
                  details.kind === "Security advisory"
                    ? "advisory"
                    : "deployment"
                }
              >
                {details.title}
              </ObjectLink>
            </h2>
            <p className="muted">{details.subtitle}</p>
            <NodeFacts node={details} limit={details.facts.length} />
            {details.url && (
              <a href={safeUrl(details.url)} target="_blank" rel="noreferrer">
                Open source <ArrowUpRight size={14} />
              </a>
            )}
          </div>
        </Modal>
      )}
    </>
  );
}
