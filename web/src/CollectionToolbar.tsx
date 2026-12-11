import type { ComponentProps, ReactNode } from "react";
import { AlignLeft, ArrowDownWideNarrow, Filter } from "lucide-react";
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
}: {
  view?: ComponentProps<typeof ViewTabs>;
  search: ComponentProps<typeof SearchFilter>;
  display?: ReactNode;
  chips?: ReactNode;
  actions?: ReactNode;
  loading?: boolean;
  group?: Choice<G>;
  sort?: Choice<S>;
  facets?: Record<string, string[]>;
  facetLabel?: (field: string, value: string) => ReactNode;
}) {
  const tokens = queryTokens(search.value);
  return (
    <>
      {(view || display) && (
        <div className="work-toolbar">
          {view && <ViewTabs {...view} />}
          {display}
        </div>
      )}
      <div className="filterbar work-filterbar">
        <SearchFilter {...search} />
        {chips}
        {loading && <Spinner />}
        <div className="work-filter-actions">
          {actions}
          {facets && (
            <Menu label="Filters" icon={<Filter size={13} />}>
              {Object.entries(facets).map(([field, values]) => (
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
                          search.change(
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
          {group && (
            <Menu
              label={`Group: ${group.value}`}
              icon={<AlignLeft size={13} />}
            >
              <MenuChoices {...group} onChange={group.change} />
            </Menu>
          )}
          {sort && (
            <Menu
              label={
                sort.options.find((o) => o.value === sort.value)?.label ||
                sort.value
              }
              icon={<ArrowDownWideNarrow size={13} />}
            >
              <MenuChoices {...sort} onChange={sort.change} />
            </Menu>
          )}
        </div>
      </div>
    </>
  );
}
