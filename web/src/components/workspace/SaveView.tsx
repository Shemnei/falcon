import { useState } from "react";
import { Modal, Spinner } from "../primitives/controls";

export default function SaveView({
  names,
  save,
  close,
}: {
  names: string[];
  save: (name: string) => Promise<void>;
  close: () => void;
}) {
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const duplicate = names.includes(name.trim());
  return (
    <Modal
      title="Save view"
      onClose={() => {
        if (!saving) close();
      }}
      className="save-view-modal"
    >
      <form
        onSubmit={async (event) => {
          event.preventDefault();
          if (saving || !name.trim() || duplicate) return;
          setSaving(true);
          setError("");
          try {
            await save(name.trim());
            close();
          } catch (error) {
            setError(error instanceof Error ? error.message : String(error));
          } finally {
            setSaving(false);
          }
        }}
      >
        <div className="eyebrow">MAKE IT YOURS</div>
        <h2>Save this view</h2>
        <p className="section-description">
          Keep this perspective, your filters, and grouping a click away.
        </p>
        <label className="field">
          <span>View name</span>
          <input
            autoFocus
            placeholder="e.g. Daily standup"
            value={name}
            disabled={saving}
            onChange={(event) => setName(event.target.value)}
          />
        </label>
        {duplicate && (
          <p className="error">A view with this name already exists.</p>
        )}
        {error && (
          <p className="error" role="alert">
            {error}
          </p>
        )}
        <div className="button-row">
          <button
            type="button"
            className="button"
            disabled={saving}
            onClick={close}
          >
            Cancel
          </button>
          <button
            type="submit"
            className="button primary"
            disabled={saving || !name.trim() || duplicate}
          >
            {saving && <Spinner />} Save view
          </button>
        </div>
      </form>
    </Modal>
  );
}
