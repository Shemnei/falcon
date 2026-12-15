import { useState } from "react";
import { request } from "../api";
import type { Draft } from "../types";
import type { UpdateDraft } from "./useSettingsDraft";
export function Advanced({
  draft,
  update,
}: {
  draft: Draft;
  update: UpdateDraft;
}) {
  const [exported, setExported] = useState("");
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const importConfig = async () => {
    try {
      const config = JSON.parse(text);
      const candidate: Draft = { ...draft, config };
      const validated = await request<{ draft: Draft }>(
        "settings/validate",
        candidate,
      );
      update((d) => {
        d.config = validated.draft.config;
        for (const view of [
          d.preferences.filter,
          ...Object.values(d.preferences.views).flatMap((v) =>
            v.filter ? [v.filter] : [],
          ),
        ])
          if (
            view.developer &&
            !d.config.users.some((u) => u.name === view.developer)
          )
            view.developer = null;
      });
      setError("");
      setMessage("Imported into the draft. Apply changes to save.");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <>
      <p className="section-description">
        Import and export connection configuration. Tokens and local favorites
        are never included.
      </p>
      <div className="setting-card">
        <h3>Export workspace configuration</h3>
        <div className="button-row">
          <button
            className="button"
            onClick={() => setExported(JSON.stringify(draft.config, null, 2))}
            data-setting="export"
          >
            Export draft
          </button>
          <button
            className="button"
            disabled={!exported}
            onClick={() => {
              navigator.clipboard
                .writeText(exported)
                .then(() => setMessage("Copied to clipboard."))
                .catch(() =>
                  setError(
                    "Clipboard unavailable. Select and copy the text manually.",
                  ),
                );
            }}
          >
            Copy JSON
          </button>
        </div>
        {exported && (
          <textarea
            readOnly
            aria-label="Exported configuration"
            className="code-editor"
            value={exported}
            rows={8}
          />
        )}
      </div>
      <details className="setting-card">
        <summary>Import configuration</summary>
        <textarea
          className="code-editor"
          aria-label="Configuration JSON"
          data-setting="config-json"
          placeholder="Paste configuration JSON here…"
          rows={18}
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
        <button
          className="button"
          disabled={!text.trim()}
          onClick={importConfig}
        >
          Import into draft
        </button>
      </details>
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      {message && <p className="field-help">{message}</p>}
    </>
  );
}
