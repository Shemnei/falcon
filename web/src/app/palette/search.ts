import { useMemo } from "react";
import { ArrowRight, CornerDownLeft, Search } from "lucide-react";
import { request } from "../../api";
import {
  queryTokens,
  workSuggestions,
} from "../../components/collection/SearchFilter";
import { viewRoute } from "../../navigation";
import type { Matrix } from "../../operations/contracts";
import { defaultFilter, type WorkResult } from "../../types";
import { useResource } from "../../useResource";
import {
  command,
  workEntries,
  type Category,
  type Context,
  type Entry,
} from "./catalog";
import { repoId, workId } from "./history";

const scopes: Record<string, [Category, string?]> = {
  ">": ["Commands"],
  work: ["Work"],
  pr: ["Work", "Pull request"],
  ticket: ["Work", "Ticket"],
  repo: ["Repositories", "Repository"],
  person: ["People"],
  release: ["Delivery", "Release"],
  deploy: ["Delivery", "Deployment"],
  dep: ["Delivery", "Dependency"],
  security: ["Delivery", "Security advisory"],
  metrics: ["Commands", "Metrics"],
  settings: ["Commands", "Settings"],
  view: ["Commands", "Saved view"],
};
const prefix =
  /^\s*(>|(work|pr|ticket|repo|person|release|deploy|dep|security|metrics|settings|view):)\s*/i;
export function parse(input: string, category: Category) {
  const match = prefix.exec(input);
  const key = (match?.[2] ?? match?.[1] ?? "").toLowerCase();
  // A standalone repo: is a repository lookup. In a query it is a server field.
  const field =
    key === "repo" &&
    (["Work", "Delivery"].includes(category) ||
      /\s-?\w[\w-]*:/.test(input.trim()));
  const scoped = !!match && !field;
  const [active, kind] = scoped ? scopes[key] : [category];
  const text = (scoped ? input.slice(match[0].length) : input).trim();
  const typed = key === "pr" || key === "ticket";
  const delivery =
    /(?:^|\s)-?(?:(?:env|has|deployment|depends-on):|is:(?:blocked|deployed)\b)/i.test(
      text,
    );
  const work =
    /(?:^|\s)-?(?:source|scope|status|kind|author|reviewer|requested|dev|ci|is):/i.test(
      text,
    ) || /(?:^|\s)(?:OR(?:\s|$)|-[^\s])|"/.test(text);
  const repo = /(?:^|\s)-?repo:/i.test(text);
  const query =
    typed && text && !text.includes("://")
      ? `kind:${key} ` +
        queryTokens(text)
          .map((term) => (term === "OR" ? `OR kind:${key}` : term))
          .join(" ")
      : text;
  const structured =
    (work || delivery || repo) &&
    (!scoped || key === "work" || typed) &&
    ["All", "Work", "Delivery"].includes(active);
  const incomplete = structured && /(?:^|\s)-?[\w-]+:$/.test(text);
  return {
    active,
    kind,
    text,
    query,
    scoped,
    structured,
    prefix: scoped ? match[0] : "",
    work:
      !incomplete &&
      ["All", "Work"].includes(active) &&
      !text.includes("://") &&
      (structured ? !delivery || active === "Work" : text.length >= 3),
    delivery:
      !incomplete &&
      structured &&
      (delivery || (repo && !work) || active === "Delivery") &&
      ["All", "Delivery"].includes(active),
  };
}
type Search = ReturnType<typeof parse>;

// Match abbreviations and single edits within a word, never across unrelated fields.
function close(word: string, token: string) {
  if (token.length < 4 || Math.abs(word.length - token.length) > 1)
    return false;
  let i = 0;
  while (i < word.length && word[i] === token[i]) i++;
  if (word.length !== token.length)
    return (
      word.slice(i + Number(word.length > token.length)) ===
      token.slice(i + Number(token.length > word.length))
    );
  return (
    word.slice(i + 1) === token.slice(i + 1) ||
    (word[i] === token[i + 1] &&
      word[i + 1] === token[i] &&
      word.slice(i + 2) === token.slice(i + 2))
  );
}
const clean = (text: string) =>
  text
    .toLowerCase()
    .replace(/[?#].*$/, "")
    .replace(/\/$/, "");
export function index(entries: Entry[]) {
  return entries.map((entry) => {
    const title = entry.title.toLowerCase(),
      id = entry.identifier?.toLowerCase() ?? "";
    const label = title + " " + id;
    const tokens = label.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
    return {
      entry,
      title,
      id,
      tokens,
      short: tokens.map((t) => t[0]).join(""),
      source: clean(entry.source ?? ""),
      meta: [entry.kind, entry.caption, entry.keywords].join(" ").toLowerCase(),
    };
  });
}
export type Index = ReturnType<typeof index>;
function score(row: Index[number], query: string, terms: string[]) {
  if (!query) return 1;
  if (query.includes("://"))
    return row.source && row.source === clean(query) ? 2000 : 0;
  if (
    row.id === query ||
    row.title === query ||
    row.entry.item?.id.toLowerCase() === query
  )
    return 1500;
  if (row.title.replace(/^(metrics|settings): /, "") === query) return 1300;
  if (query.startsWith("#") && row.id.endsWith(query)) return 1400;
  let value = 0;
  for (const word of terms) {
    if (row.title.startsWith(word) || row.id.startsWith(word)) value += 100;
    else if (
      row.tokens.includes(word) ||
      (word.startsWith("#") && row.id.endsWith(word))
    )
      value += 95;
    else if (row.title.includes(word) || row.id.includes(word)) value += 75;
    else if (row.meta.includes(word)) value += 43;
    else if (word.length >= 2 && row.short.startsWith(word)) value += 30;
    else if (row.tokens.some((t) => close(t, word))) value += 18;
    else return 0;
  }
  return value / terms.length + (row.title.includes(query) ? 18 : 0);
}
export function rank(rows: Index, search: Search, ctx: Context) {
  const { active, kind, text } = search;
  const q = text.toLowerCase().replaceAll('"', "").trim();
  const terms = q.split(/\s+/);
  const matches: { entry: Entry; weight: number }[] = [];
  for (const row of rows) {
    const { entry } = row;
    if (active !== "All" && entry.category !== active) continue;
    if (kind && entry.kind !== kind) continue;
    const value = score(row, q, terms);
    if (!value) continue;
    const boost =
      (entry.favorite ? 9 : 0) +
      (ctx.recent.ids.includes(entry.id) ? 7 : 0) +
      (ctx.repoName && entry.repo === ctx.repoName ? 6 : 0) +
      (entry.category.toLowerCase() === ctx.page ? 4 : 0);
    matches.push({ entry, weight: value + boost });
  }
  return matches.sort((a, b) => b.weight - a.weight).map((r) => r.entry);
}

export function start(entries: Entry[], ctx: Context) {
  const byId = new Map(entries.map((e) => [e.id, e]));
  const groups = new Map<string, Entry[]>();
  const add = (name: string, keys: string[], limit: number) => {
    const list: Entry[] = [];
    for (const key of keys) {
      const e = byId.get(key);
      if (e && !e.disabled) {
        list.push(e);
        byId.delete(key);
      }
      if (list.length === limit) break;
    }
    if (list.length) groups.set(name, list);
  };
  const focus = ctx.selectedId
    ? workId(ctx.selectedId)
    : ctx.repoName
      ? repoId(ctx.repoName)
      : "";
  add("Recent", ctx.recent.ids, 4);
  add("Favorites", ctx.data.settings.preferences.favorites.map(workId), 3);
  const suggested: Record<string, string[]> = {
    metrics: ["dates", "metrics:Reviews", "interval:Weekly"],
    work: ["people", "work:List", "completed"],
    settings: ["add", "settings:Developers:profiles", "settings:Storage:jobs"],
    repository: ["people", "/dependencies"],
    inbox: ["people", "/blockers"],
  };
  const first =
    entries.find(
      (e) => e.item?.stage !== "Done" && e.item?.kind === "PullRequest",
    )?.item ?? entries.find((e) => e.item)?.item;
  add(
    "Suggested",
    [
      focus,
      ...(suggested[ctx.page] ?? ["/releases", "failed", "/dependencies"]),
    ],
    3,
  );
  add(
    "Saved views",
    Object.keys(ctx.views).map((name) => `view:${name}`),
    3,
  );
  add(
    "Quick access",
    [
      first ? workId(first.id) : "",
      ...ctx.data.settings.config.repositories.map(repoId),
      "/work",
      "/metrics",
      "/inbox",
    ],
    4,
  );
  add("Quick actions", ["refresh", "repos", "save", "theme", "help"], 5);
  return groups;
}

export function useMatches(ctx: Context, search: Search, catalog: Index) {
  const { query, work, delivery, structured, active, text } = search;
  const { data } = ctx;
  const version = `${data.data.epoch}:${data.data.revision}:${data.settings.revision}`;
  const filter = { ...defaultFilter, include_done: true, text: query };
  const pinned = [
    ...(ctx.selectedId ? [ctx.selectedId] : []),
    ...ctx.recent.ids.flatMap((id) => {
      try {
        const value = JSON.parse(id);
        return value[0] === "work" && typeof value[1] === "string"
          ? [value[1]]
          : [];
      } catch {
        return [];
      }
    }),
    ...data.settings.preferences.favorites.slice(0, 20),
  ];
  const body = {
    text,
    kind:
      search.kind === "Pull request"
        ? "PullRequest"
        : search.kind === "Ticket"
          ? "Ticket"
          : undefined,
    pinned,
  };
  const candidates = useResource(
    !structured && ["All", "Work"].includes(active)
      ? JSON.stringify(body)
      : null,
    version,
    (signal) =>
      request<import("../../types").Item[]>("palette", body, "POST", signal),
    text ? 70 : 0,
  );
  const rows = useMemo(
    () => [...index(workEntries(data, candidates.data ?? [])), ...catalog],
    [catalog, candidates.data, data.settings],
  );
  const suggestions = useMemo(() => {
    const { repositories, jira, linear, users } = data.settings.config;
    const options = [...repositories.map((r) => `repo:${r}`)];
    if (active !== "Delivery")
      options.push(
        ...workSuggestions(
          [
            ...repositories,
            ...(jira?.projects ?? []),
            ...(linear?.teams ?? []),
          ],
          users.map((u) => u.name),
        ),
        ...users.flatMap((u) =>
          u.github.flatMap((id) =>
            ["author", "reviewer", "requested"].map((s) => `${s}:${id}`),
          ),
        ),
      );
    if (active !== "Work") {
      options.push(
        "env:",
        "deployment:failed",
        "is:blocked",
        "is:deployed",
        "has:dependency-change",
        "depends-on:",
      );
      for (const { entry } of rows) {
        if (entry.kind === "Environment") options.push(`env:${entry.title}`);
        if (entry.kind === "Dependency")
          options.push(`depends-on:${entry.title}`);
      }
    }
    return [...new Set(options)];
  }, [rows, data.settings.config, active]);
  const home = !text && active === "All";
  const ranked = useMemo(
    () => (home || structured ? [] : rank(rows, search, ctx)),
    [rows, search, ctx, home, structured],
  );
  const result = useResource(
    work &&
      query &&
      (structured ||
        (!candidates.loading &&
          !ranked.some(
            (e) => e.item?.title.toLowerCase() === text.toLowerCase(),
          )))
      ? query
      : null,
    version,
    (signal) =>
      request<WorkResult>("query", { ...filter, limit: 50 }, "POST", signal),
    180,
  );
  const matrix = useResource(
    delivery && query ? query : null,
    `${version}:${data.delivery.revision}`,
    (signal) =>
      request<Matrix>(
        `delivery/matrix?${new URLSearchParams({ q: query, kind: "candidate" })}`,
        undefined,
        "GET",
        signal,
      ),
    180,
  );
  const groups = useMemo(() => {
    if (home)
      return start(
        rows.map((r) => r.entry),
        ctx,
      );
    const groups = new Map<string, Entry[]>();
    if (ranked.length)
      groups.set(text ? "Best matches" : (search.kind ?? active), ranked);
    if (structured) {
      const links: Entry[] = [];
      if (work)
        links.push(
          command("open-work", "Search in Work", Search, {
            href: viewRoute({ path: "/work", params: {}, filter }),
            caption: `${query} · All developers, including completed`,
          }),
        );
      if (delivery)
        links.push(
          command("open-delivery", "Search in Delivery", Search, {
            href: `/delivery?${new URLSearchParams({ q: query })}`,
            caption: query,
          }),
        );
      if (links.length) groups.set("Full search", links);
    }
    const ids = new Set(ranked.map((e) => e.id));
    if (result.data) {
      const items = workEntries(
        data,
        result.data.rows.map((r) => r.item),
      ).filter(
        (e): e is Entry =>
          !!e && !ids.has(e.id) && (!search.kind || search.kind === e.kind),
      );
      if (items.length)
        groups.set(
          structured ? `Work · ${result.data.total}` : "More work matches",
          items,
        );
    }
    if (matrix.data?.rows.length)
      groups.set(
        `Delivery · ${matrix.data.total}`,
        matrix.data.rows.map((r) =>
          command("matrix:" + r.id, r.repo, CornerDownLeft, {
            kind: "Delivery",
            caption: `${r.tag ?? "Candidate"} · ${r.status}`,
            href: `/delivery?${new URLSearchParams({ q: query, inspect: r.id })}`,
            description: r.gaps.join(" · "),
          }),
        ),
      );
    const last = queryTokens(text).at(-1) ?? "";
    const token = last.replace(/^-/, "").toLowerCase();
    if (
      token &&
      ["All", "Work", "Delivery"].includes(active) &&
      (!search.scoped || active === "Work")
    ) {
      const options = suggestions
        .filter(
          (v) => v.toLowerCase().startsWith(token) && v.toLowerCase() !== token,
        )
        .slice(0, 5)
        .map((v) =>
          command("complete:" + v, v, ArrowRight, {
            kind: "Suggestion",
            complete:
              search.prefix +
              text.slice(0, -last.length) +
              (last.startsWith("-") ? "-" : "") +
              v,
          }),
        );
      if (options.length) groups.set("Suggestions", options);
    }
    return groups;
  }, [rows, search, result.data, matrix.data, ctx, ranked, suggestions, home]);
  return {
    groups,
    awaitingWork: candidates.loading,
    loading: result.loading || matrix.loading || candidates.loading,
    failed:
      result.error || candidates.error
        ? "Work"
        : matrix.error
          ? "Delivery"
          : "",
    retry: candidates.error
      ? candidates.retry
      : result.error
        ? result.retry
        : matrix.retry,
  };
}
