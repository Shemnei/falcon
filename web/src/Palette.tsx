import { Command } from "cmdk";
import { useMemo, useState } from "react";
import { browserTree } from "./browser/model";
import { repoHref } from "./objectLinks";
import {
  sections,
  settingCommands,
  type RepoAction,
} from "./settings/commands";
import {
  ArrowUpRight,
  Box,
  Layers,
  GitPullRequest,
  LayoutDashboard,
  Search,
  Settings,
  Users,
  Workflow,
} from "lucide-react";
import type {
  AppState,
  DeliveryReport,
  Filter,
  SettingsPage,
  View,
  Group,
} from "./types";

function jumpTargets(data: AppState, reports: DeliveryReport[]) {
  const tree = browserTree(data, reports);
  const seen = new Set<string>();
  const targets: {
    id: string;
    title: string;
    kind: string;
    context: string;
    href: string;
  }[] = [];
  function visit(id: string, trail: string[], parents: string[]) {
    const node = tree.nodes.get(id);
    if (!node || node.target.type === "work" || seen.has(id)) return;
    seen.add(id);
    const next = [...trail, id];
    const params = new URLSearchParams({
      trail: JSON.stringify(node.target.type === "detail" ? trail : next),
    });
    if (node.target.type === "detail") params.set("detail", id);
    targets.push({
      id,
      title: node.title,
      kind: node.kind,
      context: parents.join(" / "),
      href:
        node.kind === "Repository" ? repoHref(node.title) : `#/work?${params}`,
    });
    for (const child of node.children)
      visit(child, next, [...parents, node.title]);
  }
  for (const root of tree.roots) visit(root, [], []);
  return targets;
}

export default function Palette({
  open,
  close,
  data,
  reports,
  filter,
  changeFilter,
  openItem,
  navigate,
  openSettings,
  sync,
  repositories,
  editRepository,
  draftMode,
}: {
  open: boolean;
  close: () => void;
  data: AppState;
  reports?: DeliveryReport[];
  filter: Filter;
  changeFilter: (filter: Partial<Filter>) => void;
  openItem: (id: string) => void;
  navigate: (path: string) => void;
  openSettings: (page: SettingsPage, target?: string) => void;
  sync: () => void;
  repositories: string[];
  editRepository: (action: RepoAction, name: string) => Promise<void>;
  draftMode: boolean;
}) {
  const [query, setQuery] = useState("");
  const [action, setAction] = useState<RepoAction | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const name = query
    .trim()
    .replace(/^https:\/\/github\.com\//i, "")
    .replace(/\/$/, "")
    .toLowerCase();
  const valid =
    /^[a-z0-9][a-z0-9-]*\/[a-z0-9_.-]+$/i.test(name) &&
    ![".", ".."].includes(name.split("/")[1]);
  const existing = repositories.some((r) => r.toLowerCase() === name);
  const change = async (repo: string) => {
    if (!action || saving) return;
    setSaving(true);
    setError("");
    try {
      await editRepository(action, repo);
      close();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };
  const targets = useMemo(
    () => jumpTargets(data, reports ?? []),
    [data.data.snapshot, data.settings.config, reports],
  );
  const words = query.toLowerCase().trim().split(/\s+/);
  const matches = targets.filter((t) =>
    words.every((w) =>
      `${t.title} ${t.kind} ${t.context}`.toLowerCase().includes(w),
    ),
  );
  const run = (action: () => void) => () => {
    close();
    action();
  };
  return (
    <Command.Dialog
      open={open}
      onOpenChange={(value) => {
        if (!value) close();
      }}
      label="Command palette"
      shouldFilter={!action}
      className="command-dialog"
    >
      <div className="command-input">
        <Search size={19} />
        <Command.Input
          value={query}
          onValueChange={(value) => {
            setQuery(value);
            setError("");
          }}
          readOnly={saving}
          placeholder={
            action === "add"
              ? "Enter owner/repository or a GitHub URL…"
              : action === "remove"
                ? "Search tracked repositories…"
                : "Search settings, commands, or work…"
          }
          autoFocus
        />
        <kbd>esc</kbd>
      </div>
      <Command.List>
        <Command.Empty>
          No matching destinations, work items, or commands.
        </Command.Empty>
        {action ? (
          <Command.Group
            heading={`${action === "add" ? "Add" : "Remove"} GitHub repository · ${draftMode ? "Settings draft" : "Save to workspace"}`}
          >
            {action === "add" ? (
              valid && !existing ? (
                <Command.Item
                  disabled={saving}
                  onSelect={() => void change(name)}
                >
                  Add {name}
                </Command.Item>
              ) : (
                <p className="field-help">
                  {existing
                    ? "Already included."
                    : "Enter the repository as owner/name."}
                </p>
              )
            ) : (
              repositories
                .filter((r) => r.toLowerCase().includes(name))
                .slice(0, 50)
                .map((r) => (
                  <Command.Item
                    key={r}
                    disabled={saving}
                    onSelect={() => void change(r)}
                  >
                    Remove {r}
                  </Command.Item>
                ))
            )}
            {action === "remove" &&
              !repositories.some((r) => r.toLowerCase().includes(name)) && (
                <p className="field-help">No tracked repositories match.</p>
              )}
            {error && (
              <p role="alert" className="error">
                {error}
              </p>
            )}
          </Command.Group>
        ) : (
          <>
            <>
              {([true, false] as const).map((repos) => (
                <Command.Group
                  key={String(repos)}
                  heading={repos ? "Repositories" : "Entities"}
                >
                  {matches
                    .filter((t) => (t.kind === "Repository") === repos)
                    .slice(0, query.trim() ? 40 : 5)
                    .map((t) => (
                      <Command.Item
                        key={t.id}
                        value={t.id}
                        keywords={[t.title, t.kind, t.context]}
                        onSelect={run(() => navigate(t.href))}
                      >
                        {repos ? <Box size={16} /> : <Layers size={16} />}
                        <span>
                          {t.title}
                          <small>
                            {[t.kind, t.context].filter(Boolean).join(" · ")}
                          </small>
                        </span>
                        <ArrowUpRight size={13} />
                      </Command.Item>
                    ))}
                </Command.Group>
              ))}
              <Command.Group heading="Navigate">
                <Command.Item onSelect={run(() => navigate("/work"))}>
                  <LayoutDashboard size={16} /> Work overview
                </Command.Item>
                <Command.Item
                  onSelect={run(() => navigate("/work?level=services"))}
                >
                  <Workflow size={16} /> Browse services
                </Command.Item>
                <Command.Item onSelect={run(() => navigate("/metrics"))}>
                  Metrics
                </Command.Item>
                {(["Kanban", "List", "Graph"] as View[]).map((view) => (
                  <Command.Item
                    key={view}
                    onSelect={run(() => {
                      changeFilter({ view });
                      navigate("/work");
                    })}
                  >
                    <LayoutDashboard size={16} /> View: {view}
                  </Command.Item>
                ))}
              </Command.Group>
              <Command.Group heading="Developer">
                <Command.Item
                  onSelect={run(() => changeFilter({ developer: null }))}
                >
                  <Users size={16} /> All developers
                </Command.Item>
                {data.settings.config.users.map((user) => (
                  <Command.Item
                    key={user.name}
                    onSelect={run(() => changeFilter({ developer: user.name }))}
                  >
                    <Users size={16} /> Developer: {user.name}
                  </Command.Item>
                ))}
              </Command.Group>
              <Command.Group heading="Actions">
                <Command.Item
                  disabled={data.refresh.syncing}
                  onSelect={run(sync)}
                >
                  Refresh sources
                </Command.Item>
                <Command.Item
                  onSelect={run(() =>
                    changeFilter({ include_done: !filter.include_done }),
                  )}
                >
                  Toggle completed work
                </Command.Item>
                <Command.Item
                  onSelect={run(() =>
                    changeFilter({ favorites_only: !filter.favorites_only }),
                  )}
                >
                  Toggle favorites
                </Command.Item>
                <Command.Item
                  onSelect={run(() =>
                    changeFilter({ tickets_first: !filter.tickets_first }),
                  )}
                >
                  Switch ticket / PR perspective
                </Command.Item>
                {(["Stage", "Developer", "Scope", "Readiness"] as Group[]).map(
                  (group) => (
                    <Command.Item
                      key={group}
                      onSelect={run(() => changeFilter({ group }))}
                    >
                      Group by {group}
                    </Command.Item>
                  ),
                )}
              </Command.Group>
              <Command.Group heading="Saved views">
                {Object.entries(data.settings.preferences.views).map(
                  ([name, view]) => (
                    <Command.Item
                      key={name}
                      onSelect={run(() => {
                        changeFilter(view);
                        navigate("/work");
                      })}
                    >
                      {name}
                    </Command.Item>
                  ),
                )}
              </Command.Group>
              <Command.Group heading="Work items">
                {data.data.snapshot.items.map((item) => (
                  <Command.Item
                    key={item.id}
                    value={`${item.key} ${item.title}`}
                    onSelect={run(() => openItem(item.id))}
                  >
                    <GitPullRequest size={16} />
                    <span>
                      {item.title}
                      <small>{item.key}</small>
                    </span>
                    <ArrowUpRight size={13} />
                  </Command.Item>
                ))}
              </Command.Group>
            </>
            <Command.Group heading="Settings">
              {(["add", "remove"] as const).map((a) => (
                <Command.Item
                  key={a}
                  keywords={[`${a} repo`, `${a} repository`]}
                  onSelect={() => {
                    setAction(a);
                    setQuery("");
                  }}
                >
                  <GitPullRequest size={16} />
                  {a === "add"
                    ? "Add GitHub repository"
                    : "Remove GitHub repository"}
                </Command.Item>
              ))}
              {settingCommands.map(({ page, label, target, aliases }) => (
                <Command.Item
                  key={`${page}:${label}`}
                  value={target ? `${sections[page]}: ${label}` : label}
                  keywords={[aliases]}
                  onSelect={run(() => openSettings(page, target))}
                >
                  <Settings size={16} /> {target ? `${sections[page]}: ` : ""}
                  {label}
                </Command.Item>
              ))}
            </Command.Group>
          </>
        )}
      </Command.List>
      <div className="command-footer">
        <span>
          <kbd>↑</kbd>
          <kbd>↓</kbd> to navigate
        </span>
        <span>
          <kbd>↵</kbd> to open
        </span>
        <span>Falcon command center</span>
      </div>
    </Command.Dialog>
  );
}
