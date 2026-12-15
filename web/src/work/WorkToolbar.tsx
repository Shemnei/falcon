import type { Filter } from "../types";
import { MenuChoices, MenuToggle } from "../components/primitives/controls";
import CollectionToolbar from "../components/collection/CollectionToolbar";
import { workSuggestions } from "../components/collection/SearchFilter";

export default function WorkToolbar({
  columns,
  focus,
  reset,
  filter,
  changeFilter,
  scopes,
  developers,
  hasWork,
  hierarchy,
  loading,
  fixedCollection = false,
}: {
  columns: React.ReactNode;
  focus?: { label: string; clear: () => void };
  reset: () => void;
  filter: Filter;
  changeFilter: (patch: Partial<Filter>) => void;
  scopes: string[];
  developers: string[];
  hasWork: boolean;
  hierarchy?: {
    kind: string;
    kinds: string[];
    changeKind: (kind: string) => void;
  };
  loading: boolean;
  fixedCollection?: boolean;
}) {
  const chips = [
    ...(focus ? [focus] : []),
    ...(!hierarchy && !fixedCollection && filter.scope
      ? [
          {
            label: `Scope: ${filter.scope}`,
            clear: () => changeFilter({ scope: "" }),
          },
        ]
      : []),
    ...(hasWork && filter.favorites_only
      ? [
          {
            label: "Favorites only",
            clear: () => changeFilter({ favorites_only: false }),
          },
        ]
      : []),
    ...(hasWork && filter.include_done
      ? [
          {
            label: "Including completed",
            clear: () => changeFilter({ include_done: false }),
          },
        ]
      : []),
    ...(hierarchy?.kind
      ? [
          {
            label: `Kind: ${hierarchy.kind}`,
            clear: () => hierarchy.changeKind(""),
          },
        ]
      : []),
  ];
  return (
    <>
      <CollectionToolbar
        label="Work"
        developer={
          hasWork
            ? {
                value: filter.developer,
                names: developers,
                change: (developer) => changeFilter({ developer }),
              }
            : undefined
        }
        activeFilters={chips}
        clearFilters={reset}
        view={{ view: filter.view, change: (view) => changeFilter({ view }) }}
        loading={loading}
        search={{
          value: filter.text,
          change: (text) => changeFilter({ text }),
          suggestions: workSuggestions(scopes, developers),
          label: hierarchy ? "Filter items" : "Filter work",
          placeholder: hierarchy
            ? "Find items at this level…"
            : "Search issues & PRs…",
        }}
        filters={
          <>
            {hasWork && (
              <>
                {!hierarchy && !fixedCollection && (
                  <>
                    <div className="menu-label">Scope</div>
                    <MenuChoices
                      label="Scope"
                      value={filter.scope}
                      onChange={(scope) => changeFilter({ scope })}
                      options={[
                        { value: "", label: "All scopes" },
                        ...scopes.map((value) => ({ value, label: value })),
                      ]}
                    />
                  </>
                )}
                <div className="menu-divider" />
                <MenuToggle
                  checked={filter.include_done}
                  onChange={(include_done) => changeFilter({ include_done })}
                >
                  Show completed
                </MenuToggle>
                <MenuToggle
                  checked={filter.favorites_only}
                  onChange={(favorites_only) =>
                    changeFilter({ favorites_only })
                  }
                >
                  Favorites only
                </MenuToggle>
              </>
            )}
            {hierarchy && (
              <>
                <div className="menu-label">Item kind</div>
                <MenuChoices
                  label="Item kind"
                  value={hierarchy.kind}
                  onChange={hierarchy.changeKind}
                  options={[
                    { value: "", label: "All kinds" },
                    ...hierarchy.kinds.map((value) => ({
                      value,
                      label: value,
                    })),
                  ]}
                />
              </>
            )}
          </>
        }
        display={
          <>
            {columns}
            {hasWork && (
              <>
                <div className="menu-label">Group by</div>
                <MenuChoices
                  label="Work grouping"
                  value={filter.group}
                  onChange={(group) => changeFilter({ group })}
                  options={(
                    ["Stage", "Developer", "Scope", "Readiness"] as const
                  ).map((value) => ({ value, label: value }))}
                />
                <div className="menu-label">Order by</div>
                <MenuChoices
                  label="Work ordering"
                  value={filter.sort}
                  onChange={(sort) => changeFilter({ sort })}
                  options={[
                    { value: "Updated", label: "Recently updated" },
                    { value: "OldestUpdate", label: "Oldest update" },
                    { value: "Title", label: "Title" },
                    { value: "TitleDescending", label: "Title (Z–A)" },
                  ]}
                />
                {!fixedCollection && (
                  <>
                    <div className="menu-label">Perspective</div>
                    <MenuChoices
                      label="Perspective"
                      value={filter.tickets_first ? "tickets" : "prs"}
                      onChange={(value) =>
                        changeFilter({ tickets_first: value === "tickets" })
                      }
                      options={[
                        { value: "tickets", label: "Tickets first" },
                        { value: "prs", label: "Pull requests first" },
                      ]}
                    />
                  </>
                )}
              </>
            )}
          </>
        }
      />
      {hierarchy && hasWork && (
        <p className="coverage">
          Developer, favorites, completion, grouping and ordering apply to work
          items. Other entries are grouped by category and ordered by name.
        </p>
      )}
    </>
  );
}
