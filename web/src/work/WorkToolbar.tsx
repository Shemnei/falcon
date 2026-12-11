import type { Filter } from "../types";
import { MenuChoices, MenuToggle } from "../ui";
import CollectionToolbar from "../CollectionToolbar";
import { workSuggestions } from "./SearchFilter";

export default function WorkToolbar({
  filter,
  changeFilter,
  scopes,
  developers,
  hasWork,
  hierarchy,
  loading,
  fixedCollection = false,
}: {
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
    ...(filter.developer
      ? [
          {
            label: `Developer: ${filter.developer}`,
            clear: () => changeFilter({ developer: null }),
          },
        ]
      : []),
    ...(!hierarchy && !fixedCollection && filter.scope
      ? [
          {
            label: `Scope: ${filter.scope}`,
            clear: () => changeFilter({ scope: "" }),
          },
        ]
      : []),
    ...(filter.favorites_only
      ? [
          {
            label: "Favorites only",
            clear: () => changeFilter({ favorites_only: false }),
          },
        ]
      : []),
    ...(filter.include_done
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
        activeFilters={chips}
        clearFilters={() => {
          hierarchy?.changeKind("");
          changeFilter({
            text: "",
            developer: null,
            ...(!hierarchy && !fixedCollection ? { scope: "" } : {}),
            favorites_only: false,
            include_done: false,
          });
        }}
        view={{ view: filter.view, change: (view) => changeFilter({ view }) }}
        loading={loading}
        search={{
          value: filter.text,
          change: (text) => changeFilter({ text }),
          suggestions: workSuggestions(scopes, developers),
          label: hierarchy ? "Filter items" : "Filter work",
        }}
        filters={
          <>
            {hasWork && (
              <>
                <div className="menu-label">DEVELOPER</div>
                <MenuChoices
                  label="Developer"
                  value={filter.developer || ""}
                  onChange={(developer) =>
                    changeFilter({ developer: developer || null })
                  }
                  options={[
                    { value: "", label: "All developers" },
                    ...developers.map((value) => ({ value, label: value })),
                  ]}
                />
                {!hierarchy && !fixedCollection && (
                  <>
                    <div className="menu-label">SCOPE</div>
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
                <div className="menu-label">ITEM KIND</div>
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
            {hasWork && (
              <>
                <div className="menu-label">GROUP BY</div>
                <MenuChoices
                  label="Work grouping"
                  value={filter.group}
                  onChange={(group) => changeFilter({ group })}
                  options={(
                    ["Stage", "Developer", "Scope", "Readiness"] as const
                  ).map((value) => ({ value, label: value }))}
                />
                <div className="menu-label">ORDER BY</div>
                <MenuChoices
                  label="Work ordering"
                  value={filter.sort}
                  onChange={(sort) => changeFilter({ sort })}
                  options={[
                    { value: "Updated", label: "Recently updated" },
                    { value: "OldestUpdate", label: "Oldest update" },
                    { value: "Title", label: "Title" },
                  ]}
                />
                {!fixedCollection && (
                  <>
                    <div className="menu-label">PERSPECTIVE</div>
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
