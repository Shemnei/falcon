import type { UpdateDraft } from "./useSettingsDraft";
import { useEffect, useRef, useState } from "react";
import { Plus, Search, Trash2, UserRound } from "lucide-react";
import type { Discovery, Draft, Provider } from "../types";
import { request } from "../api";
import { Empty, Spinner } from "../components/primitives/controls";
import CollectionTable from "../components/collection/CollectionTable";
import { Field, StringList } from "./Fields";

export default function Developers({
  jump,
  overlaps,
  draft,
  update,
  demo,
}: {
  jump: { person?: string } | null;
  overlaps: Record<Provider, string[]>[];
  draft: Draft;
  update: UpdateDraft;
  demo: boolean;
}) {
  const [selected, setSelected] = useState(0);
  const [checked, setChecked] = useState<string[]>([]);
  const [importText, setImportText] = useState("");
  const [importError, setImportError] = useState("");
  const [importing, setImporting] = useState(false);
  const remove = (indices: string[]) => {
    const removing = new Set(indices.map(Number));
    const names = new Set(
      draft.config.users.filter((_, i) => removing.has(i)).map((u) => u.name),
    );
    update((d) => {
      d.config.users = d.config.users.filter((_, i) => !removing.has(i));
      for (const view of [
        d.preferences.filter,
        ...Object.values(d.preferences.views).flatMap((v) =>
          v.filter ? [v.filter] : [],
        ),
      ])
        if (view.developer && names.has(view.developer)) view.developer = null;
    });
    setChecked([]);
    setSelected(0);
  };
  const importUsers = async () => {
    setImporting(true);
    setImportError("");
    try {
      const users: unknown = JSON.parse(importText);
      if (!Array.isArray(users))
        throw new Error("Expected a JSON array of developer profiles.");
      const candidate = {
        ...draft,
        config: { ...draft.config, users: [...draft.config.users, ...users] },
      };
      const result = await request<{ draft: Draft }>(
        "settings/validate",
        candidate,
        "POST",
      );
      update((d) => {
        d.config.users.push(
          ...result.draft.config.users.slice(draft.config.users.length),
        );
      });
      setImportText("");
    } catch (e) {
      setImportError(e instanceof Error ? e.message : String(e));
    } finally {
      setImporting(false);
    }
  };
  const user = draft.config.users[selected];
  const editor = useRef<HTMLDivElement>(null);
  const edit = (index: number) => {
    setSelected(index);
    requestAnimationFrame(() =>
      editor.current?.querySelector("input")?.focus(),
    );
  };
  useEffect(() => {
    if (!jump?.person) return;
    const index = draft.config.users.findIndex((u) => u.name === jump.person);
    if (index >= 0) edit(index);
  }, [jump]);
  const add = () => {
    let number = 1;
    while (draft.config.users.some((u) => u.name === `Developer ${number}`))
      number++;
    update((d) => {
      d.config.users.push({
        name: `Developer ${number}`,
        github: [],
        jira: [],
        linear: [],
      });
    });
    edit(draft.config.users.length);
  };
  return (
    <div className="developer-layout">
      <div className="profile-directory">
        <div className="developer-tabs">
          <button
            data-setting="profiles"
            className="button primary"
            onClick={add}
          >
            <Plus size={14} /> Add developer
          </button>
          {!!checked.length && (
            <button
              className="button danger"
              disabled={!checked.length}
              onClick={() => remove(checked)}
            >
              Remove {checked.length} selected
            </button>
          )}
        </div>
        <CollectionTable
          label="developers"
          entries={draft.config.users.map((person, index) => ({
            id: String(index),
            label: person.name || "Unnamed",
            description:
              [
                person.github.length &&
                  `@${person.github[0]}${person.github.length > 1 ? ` +${person.github.length - 1}` : ""}`,
                person.jira.length && "Jira",
                person.linear.length && "Linear",
              ]
                .filter(Boolean)
                .join(" · ") || "No identities linked",
            keywords: [...person.github, ...person.jira, ...person.linear].join(
              " ",
            ),
          }))}
          selected={checked}
          change={setChecked}
          current={String(selected)}
          open={(id) => edit(Number(id))}
        />
        <details>
          <summary>Import developer profiles</summary>
          <p className="field-help">
            Append a JSON array of profiles with name, github, jira, and linear
            fields. Existing names must be unique.
          </p>
          <textarea
            aria-label="Developer profiles JSON"
            data-setting="profiles-import"
            rows={5}
            value={importText}
            placeholder={
              '[{"name":"Alex","github":["alex"],"jira":[],"linear":[]}]'
            }
            onChange={(e) => setImportText(e.target.value)}
          />
          <button
            className="button"
            disabled={importing || !importText.trim()}
            onClick={importUsers}
          >
            Import profiles into draft
          </button>
          {importError && (
            <p role="alert" className="error">
              {importError}
            </p>
          )}
        </details>
      </div>
      <div ref={editor} className="profile-editor">
        {!user ? (
          <Empty icon={<UserRound size={25} />} title="Who’s working on what?">
            Add your first developer to connect their source identities.
          </Empty>
        ) : (
          <>
            <div className="setting-card">
              <div className="setting-card-title">
                <h3>
                  <UserRound size={16} /> {user.name || "Unnamed developer"}
                </h3>
                <button
                  className="icon-button danger"
                  aria-label="Remove developer"
                  onClick={() => remove([String(selected)])}
                >
                  <Trash2 size={15} />
                </button>
              </div>
              <Field label="Display name">
                <input
                  value={user.name}
                  onChange={(e) =>
                    update((d) => {
                      const previous = d.config.users[selected].name;
                      d.config.users[selected].name = e.target.value;
                      for (const view of [
                        d.preferences.filter,
                        ...Object.values(d.preferences.views).flatMap((v) =>
                          v.filter ? [v.filter] : [],
                        ),
                      ])
                        if (view.developer === previous)
                          view.developer = e.target.value;
                    })
                  }
                />
              </Field>
            </div>
            {(["GitHub", "Jira", "Linear"] as Provider[]).map((provider) => (
              <Identity
                key={`${selected}:${provider}`}
                draft={draft}
                demo={demo}
                provider={provider}
                index={selected}
                duplicates={overlaps[selected]?.[provider] ?? []}
                update={update}
              />
            ))}
          </>
        )}
        <p className="settings-hint">
          Profiles group identities for filters and metrics. Source credentials
          are managed separately.
        </p>
      </div>
    </div>
  );
}
function Identity({
  draft,
  duplicates,
  demo,
  provider,
  index,
  update,
}: {
  draft: Draft;
  duplicates: string[];
  demo: boolean;
  provider: Provider;
  index: number;
  update: UpdateDraft;
}) {
  const [query, setQuery] = useState("");
  const [result, setResult] = useState<Discovery | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const abort = useRef<AbortController | null>(null);
  useEffect(() => () => abort.current?.abort(), []);
  const key = provider.toLowerCase() as "github" | "jira" | "linear";
  const values = draft.config.users[index][key];
  const setValues = (values: string[]) =>
    update((d) => {
      d.config.users[index][key] = values;
    });
  const search = async (cursor?: string) => {
    abort.current?.abort();
    const controller = new AbortController();
    abort.current = controller;
    setBusy(true);
    setError("");
    try {
      const next = await request<Discovery>(
        "discover",
        {
          provider,
          config: draft.config,
          operation: { Identities: query },
          cursor,
        },
        "POST",
        controller.signal,
      );
      if (controller.signal.aborted) return;
      setResult((previous) => ({
        ...next,
        choices: [
          ...new Map(
            [...(cursor ? previous?.choices || [] : []), ...next.choices].map(
              (c) => [c.id, c],
            ),
          ).values(),
        ],
      }));
    } catch (e) {
      if (!controller.signal.aborted)
        setError(e instanceof Error ? e.message : String(e));
    } finally {
      if (!controller.signal.aborted) setBusy(false);
    }
  };
  return (
    <div className="setting-card">
      <h3>{provider} identities</h3>
      {!!duplicates.length && (
        <p className="field-help amber">
          Shared identity with {duplicates.slice(0, 5).join(", ")}
          {duplicates.length > 5 ? ` and ${duplicates.length - 5} others` : ""}.
          These profiles will overlap in filters and metrics.
        </p>
      )}
      <StringList
        values={values}
        onChange={setValues}
        placeholder={
          provider === "GitHub"
            ? "GitHub login"
            : provider === "Jira"
              ? "Jira account ID"
              : "Linear user UUID"
        }
      />
      <div className="input-action identity-search">
        <input
          aria-label={`Search ${provider} identities`}
          data-setting={`identity-${provider}`}
          disabled={demo}
          placeholder={demo ? "Live search disabled in demo" : "Find by name…"}
          value={query}
          onChange={(e) => {
            abort.current?.abort();
            setBusy(false);
            setQuery(e.target.value);
            setResult(null);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && query.trim()) void search();
          }}
        />
        <button
          className="button"
          disabled={demo || busy || !query.trim()}
          onClick={() => search()}
        >
          {busy ? <Spinner /> : <Search size={14} />} Search
        </button>
      </div>
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      {result && (
        <div>
          <CollectionTable
            label={`${provider} identities`}
            entries={result.choices.map((choice) => ({
              ...choice,
              description: choice.id,
            }))}
            selected={values}
            change={setValues}
            inclusion
          />
          <p className="field-help">{result.message}</p>
          {result.next_cursor && (
            <button
              className="button"
              disabled={busy}
              onClick={() => search(result.next_cursor!)}
            >
              Load more identities
            </button>
          )}
        </div>
      )}
    </div>
  );
}
