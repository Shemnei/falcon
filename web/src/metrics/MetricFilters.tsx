import { useState } from "react";
import { CalendarDays, Filter, CircleDot, Layers, X } from "lucide-react";
import type { AppState } from "../types";
import { stages, stageName } from "../types";
import { Menu, MenuChoices, MenuItem, Modal, Spinner } from "../ui";

export default function MetricFilters({
  data,
  params,
  start,
  end,
  loading,
  observations,
  change,
  reset,
}: {
  data: AppState;
  params: URLSearchParams;
  start: string;
  end: string;
  loading: boolean;
  observations: number;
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
      icon: Filter,
    },
    {
      key: "scope",
      label: "Scope",
      all: "All scopes",
      values: scopes,
      icon: Layers,
    },
    {
      key: "status",
      label: "Status",
      all: "Any status",
      values: stages,
      icon: CircleDot,
    },
    {
      key: "kind",
      label: "Work type",
      all: "All work types",
      values: ["PullRequest", "Ticket"],
      icon: Layers,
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
  const preset = (days: number) => {
    const end = new Date();
    const start = new Date(end);
    start.setUTCDate(start.getUTCDate() - days + 1);
    change({
      start: start.toISOString().slice(0, 10),
      end: end.toISOString().slice(0, 10),
    });
  };
  const explicitRange = !!(params.get("start") || params.get("end"));
  const customValid =
    range &&
    range.start &&
    range.end &&
    range.start <= range.end &&
    (Date.parse(range.end) - Date.parse(range.start)) / 86400000 <= 365;
  const active = [
    "start",
    "end",
    "source",
    "scope",
    "status",
    "kind",
    "text",
  ].some((key) => params.has(key));
  return (
    <>
      <div className="filterbar metrics-filterbar">
        <Menu
          label={
            explicitRange ? `${start || "…"} – ${end || "…"}` : "Last 30 days"
          }
          ariaLabel="Metrics date range"
          active={explicitRange}
          icon={<CalendarDays size={13} />}
        >
          {[7, 30, 90].map((days) => (
            <MenuItem key={days} onClick={() => preset(days)}>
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
        {definitions.map((filter) => {
          const value = params.get(filter.key) || "";
          const select = (value: string) =>
            change({
              [filter.key]: value,
              ...(filter.key === "source" ? { scope: "" } : {}),
            });
          return (
            <Menu
              key={filter.key}
              label={
                value
                  ? `${filter.label}: ${display(filter.key, value)}`
                  : filter.all
              }
              ariaLabel={`Metrics ${filter.label.toLowerCase()}`}
              active={!!value}
              icon={<filter.icon size={13} />}
            >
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
            </Menu>
          );
        })}
        {active && (
          <button
            className="button subtle"
            onClick={reset}
            aria-label="Reset filters"
          >
            <X size={13} /> Clear
          </button>
        )}
        <span className="filter-summary">
          {loading && <Spinner />}
          {observations} observations
        </span>
      </div>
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
          <form
            onSubmit={(event) => {
              event.preventDefault();
              if (customValid) {
                change(range);
                setRange(null);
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
              <button
                className="button"
                type="button"
                onClick={() => setRange(null)}
              >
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
        </Modal>
      )}
    </>
  );
}
