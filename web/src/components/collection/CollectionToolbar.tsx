import type { ComponentProps, ReactNode } from "react";
import { SlidersHorizontal, Filter } from "lucide-react";
import { densities, useDensity } from "./Preferences";
import type { View } from "../../types";
import ViewTabs from "./ViewTabs";
import SearchFilter, { queryTokens } from "./SearchFilter";
import {
  ChoiceGroup,
  Menu,
  MenuChoices,
  MenuToggle,
  Spinner,
} from "../primitives/controls";

export type DeveloperScope = {
  value: string | null;
  names: string[];
  change: (name: string | null) => void;
};

type Choice<T extends string> = {
  value: T;
  options: readonly { value: T; label: string }[];
  change: (value: T) => void;
  label: string;
};
export const facetToken = (field: string, value: string) =>
  `${field}:${/\s/.test(value) ? JSON.stringify(value) : value}`;
export const normalizedToken = (s: string) =>
  s.replaceAll('"', "").toLowerCase();
export default function CollectionToolbar<G extends string, S extends string>({
  view,
  search,
  display,
  chips,
  actions,
  loading,
  group,
  sort,
  facets,
  facetLabel,
  leading,
  filters,
  developer,
  activeFilters = [],
  clearFilters,
  label,
  displayLabel,
}: {
  view?: { view: View; change: (value: View) => void; label?: string };
  search?: ComponentProps<typeof SearchFilter>;
  display?: ReactNode;
  chips?: ReactNode;
  actions?: ReactNode;
  loading?: boolean;
  group?: Choice<G>;
  sort?: Choice<S>;
  facets?: Record<string, string[]>;
  facetLabel?: (field: string, value: string) => ReactNode;
  leading?: ReactNode;
  filters?: ReactNode;
  developer?: DeveloperScope;
  activeFilters?: { label: string; clear: () => void }[];
  clearFilters?: () => void;
  label?: string;
  displayLabel?: string;
}) {
  const { density, setDensity } = useDensity();
  const tokens = queryTokens(search?.value || "");
  const filtered = activeFilters.length > 0 || tokens.length > 0;
  return (
    <>
      <div className="filterbar work-filterbar consolidated-toolbar">
        {leading}
        {view && (
          <ViewTabs
            label="Work view"
            options={["Kanban", "List", "Graph"] as const}
            {...view}
          />
        )}
        {search && (
          <div className="collection-search">
            <SearchFilter {...search} />
          </div>
        )}
        {chips}
        {loading && <Spinner />}
        <div className="work-filter-actions">
          {actions}
          {(facets || filters || developer) && (
            <Menu
              label="Filters"
              active={filtered || !!developer?.value}
              icon={<Filter size={13} />}
            >
              {developer && (
                <ChoiceGroup
                  label="Developer"
                  values={[["", "All developers"], ...developer.names]}
                  value={developer.value ?? ""}
                  change={(name) => developer.change(name || null)}
                />
              )}
              {filters}
              {Object.entries(facets || {}).map(([field, values]) => (
                <div key={field}>
                  <div className="menu-label">
                    {field[0].toUpperCase() + field.slice(1)}
                  </div>
                  {values.map((value) => {
                    const token = facetToken(field, value);
                    const same = (t: string) =>
                      normalizedToken(t) === normalizedToken(token);
                    const checked = tokens.some(same);
                    return (
                      <MenuToggle
                        key={value}
                        checked={checked}
                        onChange={() =>
                          search?.change(
                            (checked
                              ? tokens.filter((t) => !same(t))
                              : [...tokens, token]
                            ).join(" "),
                          )
                        }
                      >
                        {facetLabel?.(field, value) ?? value}
                      </MenuToggle>
                    );
                  })}
                </div>
              ))}
            </Menu>
          )}
          <Menu
            label="Display"
            ariaLabel={displayLabel}
            icon={<SlidersHorizontal size={14} />}
          >
            <div className="menu-label">Density</div>
            <MenuChoices
              label="Density"
              options={densities.map((value) => ({ value, label: value }))}
              value={density}
              onChange={setDensity}
            />
            {group && (
              <>
                <div className="menu-label">Group by</div>
                <MenuChoices {...group} onChange={group.change} />
              </>
            )}
            {sort && (
              <>
                <div className="menu-label">Order by</div>
                <MenuChoices {...sort} onChange={sort.change} />
              </>
            )}
            {display}
          </Menu>
        </div>
      </div>
      {(filtered || developer?.value) && (
        <div
          className="work-active-filters"
          aria-label={
            label ? `Active ${label.toLowerCase()} filters` : "Active filters"
          }
        >
          {developer?.value && (
            <button
              className="tag"
              aria-label={`Remove Developer: ${developer.value}`}
              onClick={() => developer.change(null)}
            >
              Developer: {developer.value} ×
            </button>
          )}
          {tokens.map((token, index) => (
            <button
              className="tag"
              key={`${index}:${token}`}
              aria-label={`Remove ${token}`}
              onClick={() =>
                search?.change(tokens.filter((_, i) => i !== index).join(" "))
              }
            >
              {token} ×
            </button>
          ))}
          {activeFilters.map(({ label, clear }) => (
            <button
              className="tag"
              key={label}
              aria-label={`Remove ${label}`}
              onClick={clear}
            >
              {label} ×
            </button>
          ))}
          {filtered && (
            <button
              className="button subtle"
              onClick={clearFilters || (() => search?.change(""))}
            >
              Clear filters
            </button>
          )}
        </div>
      )}
    </>
  );
}
