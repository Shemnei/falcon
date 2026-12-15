import { useEffect, useCallback, useRef, useState } from "react";
import type { AppState, SavedView, SettingsPage } from "../types";
import { settingsRoute, settingsSection } from "../settings/commands";
import type { SettingsHandle } from "../settings/useSettingsDraft";
import { repoHref } from "../objectLinks";
import {
  inspectionPatch,
  itemRoute,
  updateRoute,
  viewRoute,
} from "../navigation";
import { destinations } from "./sections";
function currentLocation() {
  const hash = window.location.hash || "#/delivery";
  const [path, query] = hash.split("?");
  if (path !== "#/work") return hash;
  const params = new URLSearchParams(query);
  if (!params.has("trail") || params.has("detail")) return hash;
  try {
    const trail = JSON.parse(params.get("trail")!);
    if (
      !Array.isArray(trail) ||
      trail.length !== 2 ||
      trail[0] !== JSON.stringify(["service", "GitHub"])
    )
      return hash;
    const [kind, source, name] = JSON.parse(trail[1]);
    if (kind !== "scope" || source !== "GitHub" || typeof name !== "string")
      return hash;
    const target =
      repoHref(name) +
      (params.has("item")
        ? `&item=${encodeURIComponent(params.get("item")!)}`
        : "");
    return target;
  } catch {
    return hash;
  }
}
function parseRoute(location: string) {
  const path = location.split("?")[0].slice(1);
  const params = new URLSearchParams(location.split("?")[1] || "");
  const settings =
    path === "/settings" || path.startsWith("/settings/")
      ? settingsSection(path)
      : null;
  const destination = destinations.find((d) => d.route === path);
  const operations = [
    "/delivery",
    "/releases",
    "/deployments",
    "/dependencies",
    "/security",
    "/blockers",
  ].includes(path);
  const page = operations
    ? path.slice(1)
    : settings
      ? "settings"
      : path.startsWith("/repos/")
        ? "repository"
        : path.startsWith("/items/")
          ? "item"
          : path === "/metrics"
            ? "metrics"
            : path === "/inbox"
              ? "inbox"
              : "work";
  const decode = (value: string) => {
    try {
      return decodeURIComponent(value);
    } catch {
      return value;
    }
  };
  const repoName = page === "repository" ? decode(path.slice(7)) : null;
  const fullItem = page === "item" ? decode(path.slice(7)) : null;
  const returnTo = params.get("returnTo");
  const selectedId = params.get("item");
  const previewRepo = page === "work" ? params.get("repo") : null;
  let trailRepo: string | undefined;
  if (page === "work" && params.has("trail"))
    try {
      const trail = JSON.parse(params.get("trail")!);
      const [kind, source, scope] = JSON.parse(trail[1]);
      if (kind === "scope" && source === "GitHub" && typeof scope === "string")
        trailRepo = scope;
    } catch {
      /* Partial and invalid trails have no repository. */
    }
  const requestedRepo = repoName || previewRepo || trailRepo;
  const browsing =
    page === "repository" ||
    (page === "work" &&
      (params.has("trail") ||
        ["services", "scopes"].includes(params.get("level") || "")));
  return {
    location,
    path,
    params,
    settings,
    destination,
    operations,
    page,
    repoName,
    fullItem,
    returnTo,
    selectedId,
    previewRepo,
    requestedRepo,
    hierarchy: !!trailRepo,
    browsing,
  };
}
export function useRouter(data: AppState | null) {
  const settingsRef = useRef<SettingsHandle>(null);
  const [jump, setJump] = useState<{
    page: SettingsPage;
    target: string;
    person?: string;
  } | null>(null);
  const [location, setLocation] = useState(currentLocation);
  // Hash traversals arrive after the browser has moved. Remember the accepted
  // entry so Stay can undo a traversal without deleting the forward stack.
  const entry = useRef<number>(history.state?.falconEntry ?? 0);
  const guard = useCallback((route: string) => {
    if (!settingsRef.current?.dirty) return false;
    const leaving = !/^#\/settings(?:[/?]|$)/.test(route);
    settingsRef.current.requestLeave(leaving ? route : null);
    return leaving;
  }, []);
  const started = useRef(false);
  useEffect(() => {
    if (!data || started.current) return;
    started.current = true;
    const { default_view, views } = data.settings.preferences;
    if (!window.location.hash && default_view && views[default_view]) {
      const next = "#" + viewRoute(views[default_view]);
      history.replaceState(history.state, "", next);
      setLocation(next);
    }
  }, [data]);
  useEffect(() => {
    const hash = () => {
      const current = currentLocation();
      if (history.state?.falconEntry == null)
        history.replaceState({ falconEntry: entry.current + 1 }, "");
      if (guard(current)) return;
      entry.current = history.state.falconEntry;
      if (window.location.hash && window.location.hash !== current)
        history.replaceState(history.state, "", current);
      setLocation(current);
      setJump((j) =>
        j && current.split("?")[0] === `#${settingsRoute(j.page)}` ? j : null,
      );
    };
    hash();
    window.addEventListener("hashchange", hash);
    return () => window.removeEventListener("hashchange", hash);
  }, [guard]);
  const route = parseRoute(location);
  const { path, params } = route;
  const navigate = (next: string) => {
    if (guard("#" + next.replace(/^#/, ""))) return;
    window.location.hash = next;
    setLocation(currentLocation());
  };
  const applyView = (view: SavedView) => navigate(viewRoute(view));
  const select = (id: string | null) => {
    navigate(updateRoute(path || "/work", params, inspectionPatch(id ?? "")));
  };
  const openItem = (id: string) =>
    navigate(itemRoute({ context: "current", id }));
  const openRepo = (name: string) =>
    navigate(`/repos/${encodeURIComponent(name)}?tab=Overview`);
  const preview = (name: string) => {
    navigate(updateRoute(path, params, inspectionPatch("", { repo: name })));
  };
  const replace = (route: string) => {
    history.replaceState(history.state, "", "#" + route);
    setLocation(currentLocation());
  };
  const onLeave = (next: string | null) => {
    if (!next) {
      const delta = entry.current - history.state.falconEntry;
      if (delta) history.go(delta);
      return;
    }
    if (currentLocation() !== next)
      history.pushState({ falconEntry: entry.current + 1 }, "", next);
    entry.current = history.state.falconEntry;
    setLocation(currentLocation());
    setJump(null);
  };
  function showSettings(page: SettingsPage, target: string, person?: string) {
    setJump({ page, target, person });
    navigate(settingsRoute(page));
  }
  return {
    ...route,
    settingsRef,
    jump,
    navigate,
    replace,
    applyView,
    select,
    openItem,
    openRepo,
    preview,
    onLeave,
    showSettings,
  };
}
export type Router = ReturnType<typeof useRouter>;
