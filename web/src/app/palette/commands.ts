import {
  Bookmark,
  BookmarkPlus,
  CalendarDays,
  ChartNoAxesCombined,
  CircleCheck,
  Columns3,
  Copy,
  ExternalLink,
  Filter,
  FolderGit2,
  GitPullRequest,
  House,
  Keyboard,
  Layers,
  List,
  ListFilter,
  Moon,
  Network,
  PanelLeft,
  PanelRight,
  Plus,
  RefreshCw,
  Rocket,
  Settings,
  Star,
  Sun,
  Tags,
  Trash2,
  Users,
  type LucideIcon,
} from "lucide-react";
import { useMemo } from "react";
import { request } from "../../api";
import { recordActions } from "../../components/collection/recordActions";
import { densities, useDensity } from "../../components/collection/Preferences";
import {
  breakdowns,
  metricViews,
  metricTab,
  recentRange,
} from "../../metrics/report";
import {
  currentParams,
  inspectionPatch,
  itemRoute,
  updateRoute,
  viewRoute,
} from "../../navigation";
import { repoHref } from "../../objectLinks";
import { graphHref } from "../../operations/contracts";
import { sections, settingCommands } from "../../settings/commands";
import { describe } from "../../settings/SavedViews";
import type { Filter as WorkFilter, Item } from "../../types";
import { destinations } from "../sections";
import { command, type Context, type Entry } from "./catalog";
import { modifier } from "./history";

export function metricsHref(patch: Record<string, string>) {
  const params = location.hash.startsWith("#/metrics")
    ? currentParams()
    : new URLSearchParams();
  for (const key of [...params.keys()])
    if (key.endsWith(".page")) params.delete(key);
  return updateRoute(
    "/metrics",
    params,
    inspectionPatch("", {
      label: "",
      full: "",
      prMeasure: "",
      contributor: "",
      prGroup: "",
      measure: "",
      ...patch,
    }),
  );
}
function developer(ctx: Context, name: string | null) {
  if (["metrics", "inbox", "repository", "work"].includes(ctx.page))
    ctx.changeFilter({ developer: name });
  else ctx.navigate(`/work?developer=${encodeURIComponent(name ?? "")}`);
}
export const refreshReason = (ctx: Context) =>
  ctx.data.settings.demo_mode
    ? "Live refresh is disabled in the demo"
    : ctx.data.refresh.syncing
      ? "Refresh in progress"
      : undefined;

export function useCommands(ctx: Context): Entry[] {
  const { density, setDensity } = useDensity();
  return useMemo(
    () => commands(ctx, density, setDensity),
    [ctx, density, setDensity],
  );
}
function commands(
  ctx: Context,
  density: string,
  setDensity: ReturnType<typeof useDensity>["setDensity"],
): Entry[] {
  const { filter, page, data, openSettings } = ctx;
  const work = (patch: Partial<WorkFilter>) => () => {
    if (!ctx.unsaved) ctx.changeFilter(patch);
    if (page !== "work")
      ctx.navigate(
        viewRoute({
          path: "/work",
          params: {},
          filter: { ...filter, ...patch },
        }),
      );
  };
  const settings = settingCommands.map(({ page, label, target, aliases }) =>
    command(
      `settings:${page}:${target}`,
      target ? `${sections[page]}: ${label}` : label,
      Settings,
      {
        kind: "Settings",
        keywords: aliases,
        description: `Open ${sections[page]} in Settings${target ? ` and focus ${label.toLowerCase()}` : ""}.`,
        run: () => openSettings(page, target),
      },
    ),
  );
  const navigation = destinations.map(({ label, route, icon }) =>
    command(route, route === "/delivery" ? "Delivery overview" : label, icon, {
      kind: "Page",
      href: route,
      keywords:
        route === "/work"
          ? "work tickets issues pull requests"
          : route.slice(1),
      description: `Go to ${label} in Falcon.`,
    }),
  );
  const metrics = (tab: string, label: string, keywords = "") =>
    command(`metrics:${tab}`, `Metrics: ${label}`, ChartNoAxesCombined, {
      kind: "Metrics",
      keywords,
      href: metricsHref({ tab }),
      description: `Explore ${label.toLowerCase()} with the selected reporting filters.`,
    });
  const evidence = (review: boolean, measure: string) => {
    const tab = review ? "Reviews" : "Pull requests";
    return command(
      `evidence:${measure}`,
      `${tab}: ${measure}`,
      review ? ChartNoAxesCombined : GitPullRequest,
      {
        kind: "Metrics",
        keywords: "metrics evidence timing",
        description: `Show the historical ${tab.toLowerCase()} behind this measure.`,
        href: metricsHref({ tab, [review ? "measure" : "prMeasure"]: measure }),
      },
    );
  };
  const matching = ctx.page === "metrics" ? currentParams().get("tab") : null;
  return [
    ...navigation,
    ...Object.entries(ctx.views).map(([name, view]) =>
      command(`view:${name}`, name, Bookmark, {
        kind: "Saved view",
        href: viewRoute(view),
        caption: describe(view),
        identifier: name,
      }),
    ),
    command("people", "Filter by developer", Users, {
      step: "developers",
      caption: filter.developer ?? "All developers",
      description:
        "Select a developer across Work, Inbox, repositories and Metrics.",
    }),
    command("everyone", "All developers", Users, {
      keywords: "clear developer",
      run: () => developer(ctx, null),
    }),
    ...data.settings.config.users.map((person) =>
      command(`person:${person.name}`, person.name, Users, {
        person,
        category: "People",
        kind: "Developer",
        caption:
          [
            ...person.github.map((u) => "@" + u),
            ...person.jira,
            ...person.linear,
          ].join(" · ") || "No linked accounts",
        identifier: person.name,
        keywords:
          "developer filter " +
          [...person.github, ...person.jira, ...person.linear].join(" "),
        run: () => developer(ctx, person.name),
      }),
    ),
    command("repos", "Open repository", FolderGit2, {
      step: "repositories",
      description: "Choose a repository, then a section to open.",
      keywords: "browse repos",
    }),
    command("failed", "Show failed deployments", Rocket, {
      href: "/deployments?q=deployment%3Afailed",
      keywords: "delivery failures",
      description:
        "Find services with a failed deployment in the delivery matrix.",
    }),
    command("refresh", "Refresh sources", RefreshCw, {
      run: ctx.sync,
      disabled: refreshReason(ctx),
      keywords: "sync reload update",
      description: "Refresh all applied sources and their tracked scopes.",
    }),
    command("save", "Save current view", BookmarkPlus, {
      run: ctx.saveView,
      disabled: ctx.draftMode ? "Open a workspace to save a view" : undefined,
      description:
        "Save the current page, filters and display options for quick access.",
    }),
    command(
      "theme",
      `Switch to ${ctx.theme === "dark" ? "light" : "dark"} mode`,
      ctx.theme === "dark" ? Sun : Moon,
      {
        keywords: "theme appearance display",
        run: ctx.toggleTheme,
        description: "Change the color theme on this device.",
      },
    ),
    command(
      "sidebar",
      `${ctx.collapsed ? "Expand" : "Collapse"} sidebar`,
      PanelLeft,
      {
        run: ctx.toggleSidebar,
        keywords: "toggle navigation",
        description: "Adjust the navigation rail on desktop.",
      },
    ),
    ...densities.map((value) =>
      command(`density:${value}`, `Density: ${value}`, ListFilter, {
        keywords: "display layout",
        run: () => setDensity(value),
        description: `Set the spacing of lists, controls and cards. Currently ${density.toLowerCase()}.`,
      }),
    ),
    command("help", "Keyboard shortcuts", Keyboard, {
      run: ctx.help,
      keywords: "help keys",
    }),
    command("clear-recent", "Clear recent history", Trash2, {
      run: ctx.recent.clear,
      success: "Recent history cleared",
      description:
        "Clear recently visited destinations for this workspace on this device.",
    }),
    ...(
      [
        ["Kanban", Columns3],
        ["List", List],
        ["Graph", Network],
      ] as const
    ).map(([view, icon]) =>
      command(`work:${view}`, `Switch to ${view} view`, icon, {
        keywords: "work switch layout",
        run: work({ view }),
        description: `Show work in ${view} view. Currently ${filter.view}.`,
      }),
    ),
    ...(["Stage", "Developer", "Scope", "Readiness"] as const).map((group) =>
      command(`group:${group}`, `Group by ${group}`, Layers, {
        run: work({ group }),
        keywords: "work",
        description: `Group work by ${group.toLowerCase()}. Currently grouped by ${filter.group.toLowerCase()}.`,
      }),
    ),
    command(
      "completed",
      `${filter.include_done ? "Hide" : "Show"} completed work`,
      CircleCheck,
      {
        run: work({ include_done: !filter.include_done }),
        keywords: "toggle completed done",
      },
    ),
    command(
      "favorites",
      filter.favorites_only ? "Show all work" : "Show favorites only",
      Star,
      {
        run: work({ favorites_only: !filter.favorites_only }),
        keywords: "toggle favorites starred work",
      },
    ),
    command(
      "perspective",
      filter.tickets_first ? "Show pull requests first" : "Show tickets first",
      GitPullRequest,
      {
        run: work({ tickets_first: !filter.tickets_first }),
        keywords: "switch ticket PR perspective",
      },
    ),
    command("clear", "Clear work filters", Filter, {
      keywords: "reset filters",
      run: () => {
        const patch = {
          developer: null,
          scope: "",
          text: "",
          favorites_only: false,
          include_done: false,
        };
        if (!ctx.unsaved) ctx.changeFilter(patch);
        ctx.navigate(
          viewRoute({
            path: "/work",
            params: {},
            filter: { ...filter, ...patch },
          }),
        );
      },
    }),
    ...metricViews
      .filter((view) => view !== "Breakdowns")
      .map((view) =>
        metrics(
          metricTab(view),
          view,
          view === "Reviews"
            ? "review time timing approval duration"
            : view === "Pull requests"
              ? "pr merge time diff"
              : "analytics",
        ),
      ),
    ...breakdowns.map((tab) => metrics(tab, `Breakdowns · ${tab}`)),
    command("dates", "Change metrics date range", CalendarDays, {
      kind: "Metrics",
      step: "dates",
      keywords: "last 7 30 90 days custom",
      description:
        "Select a preset or enter a custom range of up to 366 UTC days.",
    }),
    ...["Daily", "Weekly"].map((interval) =>
      command(
        `interval:${interval}`,
        `Metrics: ${interval} trends`,
        ChartNoAxesCombined,
        {
          kind: "Metrics",
          href: metricsHref({
            interval: interval === "Weekly" ? "weekly" : "",
            tab:
              matching && !["Reviews", "Pull requests"].includes(matching)
                ? matching
                : "Overview",
          }),
        },
      ),
    ),
    ...[
      "Opened",
      "Closed (including merged)",
      "Merged",
      "Time to merge",
      "Lines added",
      "Lines removed",
    ].map((label) => evidence(false, label)),
    ...[
      "Lines in reviewed PRs",
      "Time to first review",
      "Request to response",
      "Review duration",
      "Time to approval",
      "Review time per line",
    ].map((label) => evidence(true, label)),
    ...(["add", "remove"] as const).map((step) =>
      command(
        step,
        `${step === "add" ? "Add" : "Remove"} GitHub repository`,
        step === "add" ? Plus : Trash2,
        {
          kind: "Settings",
          step,
          keywords: `${step} repo`,
          description: ctx.draftMode
            ? "Edit the open Settings draft."
            : "Save changes directly to this workspace.",
        },
      ),
    ),
    ...settings,
  ];
}

export function dateEntries() {
  return [
    ...[7, 30, 90].map((days) =>
      command(`days:${days}`, `Last ${days} days`, CalendarDays, {
        href: metricsHref(recentRange(days)),
      }),
    ),
    command("custom", "Custom range…", CalendarDays, { step: "custom" }),
  ];
}

export function actionsFor(
  ctx: Context,
  entry: Entry,
  linked?: Set<Item>,
  detail?: Item,
) {
  const { item, repo, person, node } = entry;
  const { openSource, copyLink, copyIdentifier } = recordActions(entry);
  const actions: Entry[] = [];
  const go = (title: string, icon: LucideIcon, href: string) =>
    actions.push(command(title, title, icon, { href }));
  if (item) {
    const inspect = ["metrics", "item", "settings"].includes(ctx.page)
      ? `/work?${new URLSearchParams({ item: item.id })}`
      : updateRoute(
          location.hash.split("?")[0] || "/delivery",
          currentParams(),
          inspectionPatch(item.id, { full: "", inspect: "" }),
        );
    go("Inspect in workspace", PanelRight, inspect);
    actions.push(
      command(
        "favorite",
        entry.favorite ? "Remove from favorites" : "Add to favorites",
        Star,
        {
          run: () => ctx.favorite(item.id),
          success: entry.favorite
            ? "Removed from favorites"
            : "Added to favorites",
          disabled: ctx.draftMode
            ? "Close Settings to change favorites"
            : undefined,
        },
      ),
    );
    go("Show relationships", Network, `${entry.href}?detailTab=Relationships`);
    go("Trace dependencies", Network, graphHref(item.id, "work"));
    const authors = detail?.author_profiles ?? [];
    for (const name of authors)
      go(
        authors.length === 1
          ? "View author metrics"
          : `View author metrics: ${name}`,
        ChartNoAxesCombined,
        metricsHref({
          tab: "Developer",
          label: name,
          developer: name,
        }),
      );
    if (linked)
      for (const other of [...linked].slice(0, 8))
        actions.push(
          command(`linked:${other.id}`, `Open linked ${other.key}`, Layers, {
            linked: other,
            href: itemRoute({ context: "current", id: other.id }),
            caption: other.title,
          }),
        );
  }
  if (person) {
    go(
      "View developer metrics",
      ChartNoAxesCombined,
      metricsHref({
        tab: "Developer",
        label: person.name,
        developer: person.name,
      }),
    );
    go(
      "Open submitted reviews",
      GitPullRequest,
      metricsHref({ tab: "Reviews", developer: person.name }),
    );
    go(
      "Open work",
      Layers,
      `/work?${new URLSearchParams({ developer: person.name })}`,
    );
    actions.push(
      command("profile", "Edit developer profile", Settings, {
        run: () => ctx.openSettings("Developers", "", person.name),
      }),
    );
  }
  if (entry.kind === "Saved view") {
    actions.push(
      command("manage", "Manage saved views", Settings, {
        run: () => ctx.openSettings("Views", "saved-views"),
      }),
      command("startup", "Set as startup view", House, {
        run: () => ctx.startup(entry.title),
        caption: ctx.draftMode ? "Settings draft" : "Workspace preference",
        success: ctx.draftMode
          ? "Startup view updated in Settings draft"
          : `Startup view: ${entry.title}`,
      }),
    );
  }
  if (node?.kind === "Repository" && repo) {
    go("Pull requests", GitPullRequest, repoHref(repo, "Pull requests"));
    go("Releases", Tags, repoHref(repo, "Releases"));
    go("Deployments", Rocket, repoHref(repo, "Environments"));
    go("Dependencies", Network, graphHref(`service:${repo}`));
    go("Security", Settings, repoHref(repo, "Security"));
    actions.push(
      command("sync-repo", "Refresh repository", RefreshCw, {
        disabled: refreshReason(ctx),
        run: () =>
          request<void>("sync", {
            scopes: [{ scope: repo, source: "GitHub" }],
          }),
      }),
    );
  } else if (repo) go("Open repository", FolderGit2, repoHref(repo));
  if (node?.kind === "Dependency")
    go(
      "Find package usage",
      Network,
      `/dependencies?${new URLSearchParams({ q: node.title, perspective: "packages" })}`,
    );
  if (openSource)
    actions.push(
      command("source", `Open in ${item?.source ?? "GitHub"}`, ExternalLink, {
        hint: "⇧ ↵",
        run: openSource,
      }),
    );
  if (copyLink)
    actions.push(
      command("copy", "Copy link", Copy, {
        hint: `${modifier} C`,
        success: "Link copied",
        run: copyLink,
      }),
    );
  if (copyIdentifier)
    actions.push(
      command("identifier", "Copy identifier", Copy, {
        success: "Identifier copied",
        run: copyIdentifier,
      }),
    );
  const title = person
    ? "Filter by developer"
    : entry.kind === "Repository"
      ? "Overview"
      : entry.href && entry.kind !== "Command"
        ? `Open ${entry.kind.toLowerCase()}`
        : entry.title;
  return [
    { ...entry, id: "primary", title, caption: undefined, hint: "↵" },
    ...actions,
  ];
}
