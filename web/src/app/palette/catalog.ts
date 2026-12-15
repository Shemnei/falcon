import {
  Box,
  Boxes,
  CircleDot,
  GitPullRequest,
  Layers,
  Package,
  Rocket,
  ShieldAlert,
  Tags,
  Ticket,
  Users,
  Waypoints,
  type LucideIcon,
} from "lucide-react";
import { browserTree, type BrowserNode } from "../../browser/model";
import { itemRoute } from "../../navigation";
import { repoHref } from "../../objectLinks";
import type {
  AppState,
  DeliveryReport,
  Developer,
  Filter,
  Item,
  SavedView,
  SettingsPage,
} from "../../types";
import type { RepoAction } from "../../settings/commands";
import { workId, type useRecent } from "./history";

export interface Context {
  data: AppState;
  views: Record<string, SavedView>;
  unsaved: boolean;
  filter: Filter;
  page: string;
  repoName: string | null;
  selectedId: string | null;
  recent: ReturnType<typeof useRecent>;
  theme: string;
  collapsed: boolean;
  draftMode: boolean;
  repositories: string[];
  close: () => void;
  notify: (message: string) => void;
  navigate: (path: string) => void;
  changeFilter: (patch: Partial<Filter>) => void;
  openSettings: (
    page: SettingsPage,
    target?: string,
    person?: string,
  ) => Promise<void>;
  sync: () => Promise<void>;
  editRepository: (action: RepoAction, name: string) => Promise<void>;
  saveView: () => void;
  startup: (name: string) => Promise<void>;
  favorite: (id: string) => Promise<void>;
  toggleTheme: () => void;
  toggleSidebar: () => void;
  help: () => void;
}
export const categories = [
  "All",
  "Work",
  "Repositories",
  "Delivery",
  "People",
  "Commands",
] as const;
export type Category = (typeof categories)[number];
export type Step =
  | "actions"
  | "repositories"
  | "developers"
  | "dates"
  | "custom"
  | "add"
  | "remove"
  | "preview";
export interface Entry {
  id: string;
  title: string;
  kind: string;
  category: Category;
  icon: LucideIcon;
  caption?: string;
  keywords?: string;
  identifier?: string;
  description?: string;
  hint?: string;
  success?: string;
  linked?: Item;
  item?: Item;
  node?: BrowserNode;
  repo?: string;
  person?: Developer;
  favorite?: boolean;
  href?: string;
  source?: string;
  disabled?: string;
  step?: Step;
  complete?: string;
  run?: () => void | Promise<void>;
}
const icons: Record<BrowserNode["kind"], LucideIcon> = {
  Service: Layers,
  Repository: Box,
  Project: Boxes,
  Team: Users,
  Release: Tags,
  Environment: Waypoints,
  Deployment: Rocket,
  Dependency: Package,
  "Security advisory": ShieldAlert,
  Ticket,
  "Pull request": GitPullRequest,
};

export function entities(data: AppState, reports: DeliveryReport[]) {
  const tree = browserTree(data, reports);
  const entries: Entry[] = [];
  const seen = new Set<string>();
  function visit(
    id: string,
    trail: string[],
    parents: string[],
    repository?: string,
  ) {
    const node = tree.nodes.get(id);
    if (!node || node.target.type === "work" || seen.has(id)) return;
    seen.add(id);
    const { title, kind, subtitle } = node;
    const repo = node.repository ?? repository;
    const next = [...trail, id];
    const params = new URLSearchParams({
      trail: JSON.stringify(node.target.type === "detail" ? trail : next),
      text: "",
    });
    if (node.target.type === "detail") {
      params.set("detail", id);
      params.set("full", "1");
    }
    const scope = ["Service", "Repository", "Team", "Project"].includes(kind);
    const caption = scope
      ? subtitle
      : [...parents.slice(1), subtitle].filter(Boolean).join(" · ");
    entries.push({
      id,
      title,
      kind,
      node,
      repo,
      identifier: title,
      icon: icons[kind],
      category: scope ? "Repositories" : "Delivery",
      caption,
      keywords: [
        node.group,
        ...parents,
        ...node.facts.map((f) => f.value),
      ].join(" "),
      href: kind === "Repository" ? repoHref(title) : `#/work?${params}`,
      source: kind === "Repository" ? `https://github.com/${title}` : node.url,
    });
    for (const child of node.children)
      visit(child, next, [...parents, title], repo);
  }
  for (const id of tree.roots) visit(id, [], []);
  return entries;
}

export function workEntries(data: AppState, items: Item[]) {
  const { preferences } = data.settings;
  const favorites = new Set(preferences.favorites);
  return items.map((item): Entry => {
    const pr = item.kind === "PullRequest";
    return {
      id: workId(item.id),
      category: "Work",
      title: item.title,
      icon: pr ? GitPullRequest : Ticket,
      kind: pr ? "Pull request" : "Ticket",
      caption: `${item.key} · ${item.source}`,
      identifier: item.key,
      source: item.url,
      item,
      favorite: favorites.has(item.id),
      repo: item.source === "GitHub" ? item.scope : undefined,
      keywords: [
        pr ? "pr" : "issue",
        item.scope,
        ...item.people,
        ...(item.profiles ?? []),
      ].join(" "),
      href: itemRoute({ context: "current", id: item.id }),
    };
  });
}

export function workLinks({ items, edges }: import("../../types").Snapshot) {
  const byId = new Map(items.map((item) => [item.id, item]));
  const links = new Map<string, Set<Item>>();
  function add(from: string, to: string) {
    const item = byId.get(to);
    if (!item) return;
    if (!links.has(from)) links.set(from, new Set());
    links.get(from)!.add(item);
  }
  for (const { from, to } of edges) {
    add(from, to);
    add(to, from);
  }
  return links;
}

export function command(
  id: string,
  title: string,
  icon: LucideIcon = CircleDot,
  options: Partial<Entry> = {},
): Entry {
  return { id, title, icon, kind: "Command", category: "Commands", ...options };
}
