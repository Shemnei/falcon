import CollectionToolbar, {
  type DeveloperScope,
} from "../components/collection/CollectionToolbar";
import { useState } from "react";
import { CalendarDays } from "lucide-react";
import { rangeLabel, recentRange } from "./report";
import type { AppState } from "../types";
import { stages, stageName } from "../types";
import {
  Menu,
  MenuChoices,
  MenuItem,
  Modal,
} from "../components/primitives/controls";

export default function MetricFilters({
  data,
  params,
  start,
  end,
  loading,
  developer,
  change,
  reset,
}: {
  data: AppState;
  params: URLSearchParams;
  start: string;
  end: string;
  loading: boolean;
  developer: DeveloperScope;
  change: (patch: Record<string, string>) => void;
  reset: () => void;
}) {
  const [range, setRange] = useState<{ start: string; end: string } | null>(
    null,
  );
  const source = params.get("source") || "";
  const scopes = [
    ...new Set([
      ...(!source || source === "GitHub"
        ? data.settings.config.repositories
        : []),
      ...(!source || source === "Jira"
        ? (data.settings.config.jira?.projects ?? [])
        : []),
      ...(!source || source === "Linear"
        ? (data.settings.config.linear?.teams ?? [])
        : []),
    ]),
  ];
  const definitions = [
    {
      key: "source",
      label: "Service",
      all: "All services",
      values: ["GitHub", "Jira", "Linear"],
    },
    {
      key: "scope",
      label: "Scope",
      all: "All scopes",
      values: scopes,
    },
    {
      key: "status",
      label: "Status",
      all: "Any status",
      values: stages,
    },
    {
      key: "kind",
      label: "Work type",
      all: "All work types",
      values: ["PullRequest", "Ticket"],
    },
  ];
  const display = (key: string, value: string) =>
    key === "status"
      ? stageName(value as (typeof stages)[number])
      : key === "kind"
        ? value === "Ticket"
          ? "Tickets"
          : "Pull requests"
        : value;
  const explicitRange = !!(params.get("start") || params.get("end"));
  const activeFilters = definitions
    .filter((d) => params.get(d.key))
    .map((d) => ({
      label: `${d.label}: ${display(d.key, params.get(d.key)!)}`,
      clear: () =>
        change({ [d.key]: "", ...(d.key === "source" ? { scope: "" } : {}) }),
    }));
  return (
    <>
      <CollectionToolbar
        label="Metrics"
        developer={developer}
        loading={loading}
        activeFilters={activeFilters}
        clearFilters={reset}
        search={{
          value: params.get("text") || "",
          label: "Search metrics work",
          hint: "Search recorded work",
          suggestions: [],
          guide: "work",
          placeholder: "Search recorded work…",
          change: (text) => change({ text }),
        }}
        actions={
          <Menu
            label={explicitRange ? rangeLabel(start, end) : "Last 30 days"}
            ariaLabel="Metrics date range"
            active={explicitRange}
            icon={<CalendarDays size={13} />}
          >
            {explicitRange && (
              <MenuItem onClick={() => change({ start: "", end: "" })}>
                Reset date range
              </MenuItem>
            )}
            {[7, 30, 90].map((days) => (
              <MenuItem key={days} onClick={() => change(recentRange(days))}>
                Last {days} days
              </MenuItem>
            ))}
            <div className="menu-divider" />
            <MenuItem
              onClick={() =>
                setRange({
                  start: start || new Date().toISOString().slice(0, 10),
                  end: end || new Date().toISOString().slice(0, 10),
                })
              }
            >
              Custom range…
            </MenuItem>
          </Menu>
        }
        filters={
          <>
            {definitions.map((filter) => {
              const value = params.get(filter.key) || "";
              const select = (value: string) =>
                change({
                  [filter.key]: value,
                  ...(filter.key === "source" ? { scope: "" } : {}),
                });
              return (
                <div key={filter.key}>
                  <div className="menu-label">{filter.label}</div>
                  <MenuChoices
                    label={filter.label}
                    value={value}
                    onChange={select}
                    options={[
                      { value: "", label: filter.all },
                      ...filter.values.map((option) => ({
                        value: option,
                        label: display(filter.key, option),
                      })),
                    ]}
                  />
                </div>
              );
            })}
          </>
        }
      />
      {range && (
        <Modal
          title="Metric date range"
          onClose={() => setRange(null)}
          className="save-view-modal"
        >
          <h2>Date range</h2>
          <p className="section-description">
            UTC observation dates, up to 366 days.
          </p>
          <RangeForm
            initial={range}
            cancel={() => setRange(null)}
            apply={(dates) => {
              change(dates);
              setRange(null);
            }}
          />
        </Modal>
      )}
    </>
  );
}

type Dates = { start: string; end: string };
export function RangeForm({
  initial,
  apply,
  cancel,
}: {
  initial: Dates;
  apply: (dates: Dates) => void;
  cancel: () => void;
}) {
  const [range, setRange] = useState(initial);
  const customValid =
    range.start &&
    range.end &&
    range.start <= range.end &&
    (Date.parse(range.end) - Date.parse(range.start)) / 86400000 <= 365;
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        if (customValid) {
          apply(range);
        }
      }}
    >
      <label className="field">
        From
        <input
          type="date"
          aria-label="Metrics from"
          required
          value={range.start}
          onChange={(e) => setRange({ ...range, start: e.target.value })}
        />
      </label>
      <label className="field">
        To
        <input
          type="date"
          aria-label="Metrics to"
          required
          value={range.end}
          onChange={(e) => setRange({ ...range, end: e.target.value })}
        />
      </label>
      {!customValid && (
        <p className="error">
          Choose an ordered date range of at most 366 days.
        </p>
      )}
      <div className="button-row">
        <button className="button" type="button" onClick={cancel}>
          Cancel
        </button>
        <button
          className="button primary"
          type="submit"
          disabled={!customValid}
        >
          Apply range
        </button>
      </div>
    </form>
  );
}
