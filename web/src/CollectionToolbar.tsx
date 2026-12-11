import type { ComponentProps, ReactNode } from "react";
import { SlidersHorizontal, Filter } from "lucide-react";
import { useTableDensity } from "./TablePreferences";
import ViewTabs from "./ViewTabs";
import SearchFilter, { queryTokens } from "./work/SearchFilter";
import { Menu, MenuChoices, MenuToggle, Spinner } from "./ui";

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
  activeFilters = [],
  clearFilters,
  label,
  displayLabel,
}: {
  view?: ComponentProps<typeof ViewTabs>;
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
  activeFilters?: { label: string; clear: () => void }[];
  clearFilters?: () => void;
  label?: string;
  displayLabel?: string;
}) {
  const { compact, setCompact } = useTableDensity();
  const tokens = queryTokens(search?.value || "");
  return (
    <>
      <div className="filterbar work-filterbar consolidated-toolbar">
        {leading}
        {view && <ViewTabs {...view} />}
        {search && <SearchFilter {...search} />}
        {chips}
        {loading && <Spinner />}
        <div className="work-filter-actions">
          {actions}
          {(facets || filters) && (
            <Menu
              label="Filters"
              active={tokens.length > 0 || activeFilters.length > 0}
              icon={<Filter size={13} />}
            >
              {filters}
              {Object.entries(facets || {}).map(([field, values]) => (
                <div key={field}>
                  <div className="menu-label">{field.toUpperCase()}</div>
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
            <MenuToggle checked={compact} onChange={setCompact}>
              Compact layout
            </MenuToggle>
            {group && (
              <>
                <div className="menu-label">GROUP BY</div>
                <MenuChoices {...group} onChange={group.change} />
              </>
            )}
            {sort && (
              <>
                <div className="menu-label">ORDER BY</div>
                <MenuChoices {...sort} onChange={sort.change} />
              </>
            )}
            {display}
          </Menu>
        </div>
      </div>
      {(activeFilters.length > 0 || search?.value) && (
        <div
          className="work-active-filters"
          aria-label={
            label ? `Active ${label.toLowerCase()} filters` : "Active filters"
          }
        >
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
          <button
            className="button subtle"
            onClick={clearFilters || (() => search?.change(""))}
          >
            Clear filters
          </button>
        </div>
      )}
    </>
  );
}
