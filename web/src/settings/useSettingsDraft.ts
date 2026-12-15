import { useState, useEffect, useImperativeHandle, type Ref } from "react";
import { request } from "../api";
import { editRepository, type RepoAction } from "./commands";
import type { AppState, Draft, Provider, SettingsPage } from "../types";
const editable = ({ config, preferences }: Draft) => ({
  GitHub: [config.repositories, config.release_branches],
  Jira: config.jira,
  Linear: config.linear,
  Developers: config.users,
  Views: [preferences.views, preferences.default_view],
});
function validationSection(message: string): SettingsPage | undefined {
  if (/repository|release branch/i.test(message)) return "GitHub";
  if (/jira/i.test(message)) return "Jira";
  if (/linear/i.test(message)) return "Linear";
  if (/developer/i.test(message)) return "Developers";
  if (/view/i.test(message)) return "Views";
}
export interface SettingsHandle {
  dirty: boolean;
  requestLeave: (route: string | null) => void;
  views: Draft["preferences"]["views"];
  repositories: string[];
  edit: (action: RepoAction, name: string) => void;
  startup: (name: string) => void;
}
export type UpdateDraft = (update: (draft: Draft) => void) => void;
export function useSettingsDraft(
  initial: AppState,
  ref: Ref<SettingsHandle>,
  onSaved: (state: AppState) => void,
  onLeave: (route: string | null) => void,
) {
  const [draft, setDraft] = useState<Draft>(() =>
    structuredClone({
      config: initial.settings.config,
      preferences: initial.settings.preferences,
    }),
  );
  const [baseline, setBaseline] = useState(() => JSON.stringify(draft));
  const [revision, setRevision] = useState(initial.settings.revision);
  const [epoch, setEpoch] = useState(initial.settings.epoch);
  const [error, setError] = useState("");
  const [validation, setValidation] = useState("");
  const [overlaps, setOverlaps] = useState<Record<Provider, string[]>[]>([]);
  const [destination, setDestination] = useState<string | null>(null);
  const [validating, setValidating] = useState(true);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [discards, setDiscards] = useState(0);
  const dirty = JSON.stringify(draft) !== baseline;
  useEffect(() => {
    if (!dirty && !saving) return;
    const warn = (event: BeforeUnloadEvent) => {
      event.preventDefault();
      event.returnValue = true;
    };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [dirty, saving]);
  const previous: Draft = JSON.parse(baseline);
  const original = editable(previous);
  const changed = new Set<string>(
    Object.entries(editable(draft))
      .filter(
        ([key, value]) =>
          JSON.stringify(value) !==
          JSON.stringify(original[key as keyof typeof original]),
      )
      .map(([key]) => key),
  );
  const invalid = validationSection(validation);
  const totals: Partial<Record<SettingsPage, number>> = {
    GitHub: draft.config.repositories.length,
    Jira: draft.config.jira?.projects.length,
    Linear: draft.config.linear?.teams.length,
    Developers: draft.config.users.length,
    Views: Object.keys(draft.preferences.views).length,
  };
  const scopes = (d: Draft) => [
    ...d.config.repositories.map((s) => `GitHub:${s}`),
    ...(d.config.jira?.projects || []).map((s) => `Jira:${s}`),
    ...(d.config.linear?.teams || []).map((s) => `Linear:${s}`),
  ];
  const before = new Set(scopes(previous)),
    after = new Set(scopes(draft));
  const added = [...after].filter((s) => !before.has(s)).length;
  const removed = [...before].filter((s) => !after.has(s)).length;
  const refresh = async (
    provider: Provider,
    scopes: string[],
    full = false,
    retry_failed = false,
  ) => {
    setError("");
    try {
      await request("sync", {
        scopes: scopes.map((scope) => ({ source: provider, scope })),
        full,
        retry_failed,
      });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  const update: UpdateDraft = (fn) => {
    setSaved(false);
    setDraft((current) => {
      const next = structuredClone(current);
      fn(next);
      return next;
    });
  };
  useImperativeHandle(ref, () => ({
    dirty: dirty || saving,
    requestLeave: setDestination,
    views: draft.preferences.views,
    repositories: draft.config.repositories,
    startup(name) {
      if (saving || !Object.hasOwn(draft.preferences.views, name))
        throw new Error("This view isn't available in the current draft.");
      update((d) => {
        d.preferences.default_view = name;
      });
    },
    edit(action, name) {
      if (saving)
        throw new Error("Settings are being saved. Try again shortly.");
      update((d) => editRepository(d, action, name));
    },
  }));
  useEffect(() => {
    setValidating(true);
    setOverlaps([]);
    const abort = new AbortController();
    const timer = setTimeout(() => {
      request<{ overlaps: Record<Provider, string[]>[] }>(
        "settings/validate",
        draft,
        "POST",
        abort.signal,
      )
        .then((result) => {
          if (abort.signal.aborted) return;
          setOverlaps(result.overlaps);
          setValidation("");
        })
        .catch((e) => {
          if (!abort.signal.aborted) setValidation(e.message);
        })
        .finally(() => {
          if (!abort.signal.aborted) setValidating(false);
        });
    }, 180);
    return () => {
      clearTimeout(timer);
      abort.abort();
    };
  }, [draft]);
  const apply = async () => {
    setSaving(true);
    setError("");
    try {
      const result = await request<AppState>(
        "settings",
        { epoch, revision, draft },
        "PUT",
      );
      setRevision(result.settings.revision);
      setEpoch(result.settings.epoch);
      const { config, preferences } = result.settings;
      const committed = { config, preferences };
      setBaseline(JSON.stringify(committed));
      setDraft((current) => (current === draft ? committed : current));
      onSaved(result);
      setSaved(true);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };
  // Only continue once React has reconciled any edits made during the PUT.
  useEffect(() => {
    if (destination && !saving && !dirty) onLeave(destination);
  }, [destination, saving, dirty, onLeave]);
  const stay = () => {
    setDestination(null);
    onLeave(null);
  };
  const discard = () => {
    setDraft(previous);
    setSaved(false);
    setDiscards((n) => n + 1);
    setValidation("");
    setError("");
  };
  return {
    draft,
    changed,
    totals,
    saving,
    validating,
    validation,
    invalid,
    overlaps,
    added,
    removed,
    destination,
    dirty,
    saved,
    error,
    discards,
    update,
    apply,
    stay,
    discard,
    refresh,
  };
}
