import {
  Filter as FilterIcon,
  Layers,
  SlidersHorizontal,
  Star,
} from "lucide-react";
import type { Filter } from "../types";
import { Menu, MenuChoices, MenuToggle } from "../ui";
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
  const sorts = [
    { value: "Updated", label: "Recently updated" },
    { value: "OldestUpdate", label: "Oldest update" },
    { value: "Title", label: "Title" },
  ] as const;
  return (
    <>
      <CollectionToolbar
        view={{ view: filter.view, change: (view) => changeFilter({ view }) }}
        loading={loading}
        group={
          hasWork
            ? {
                label: "Work grouping",
                value: filter.group,
                change: (group) => changeFilter({ group }),
                options: (
                  ["Stage", "Developer", "Scope", "Readiness"] as const
                ).map((value) => ({ value, label: value })),
              }
            : undefined
        }
        sort={
          hasWork
            ? {
                label: "Work ordering",
                value: filter.sort,
                change: (sort) => changeFilter({ sort }),
                options: sorts,
              }
            : undefined
        }
        search={{
          value: filter.text,
          change: (text) => changeFilter({ text }),
          suggestions: workSuggestions(scopes, developers),
          label: hierarchy ? "Filter items" : "Filter work",
        }}
        display={
          hasWork && (
            <Menu label="Display" icon={<SlidersHorizontal size={14} />}>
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
                  <div className="menu-divider" />
                </>
              )}
              <MenuToggle
                checked={filter.include_done}
                onChange={(include_done) => changeFilter({ include_done })}
              >
                Show completed
              </MenuToggle>
              <MenuToggle
                checked={filter.favorites_only}
                onChange={(favorites_only) => changeFilter({ favorites_only })}
              >
                Favorites only
              </MenuToggle>
            </Menu>
          )
        }
        chips={
          <>
            {filter.scope && (
              <button
                className="tag"
                onClick={() => changeFilter({ scope: "" })}
              >
                Scope: {filter.scope} ×
              </button>
            )}
            {filter.include_done && (
              <button
                className="tag"
                onClick={() => changeFilter({ include_done: false })}
              >
                Including completed ×
              </button>
            )}
          </>
        }
        actions={
          <>
            {hierarchy && (
              <Menu
                label={hierarchy.kind || "All kinds"}
                ariaLabel="Item kind"
                active={!!hierarchy.kind}
                icon={<Layers size={13} />}
              >
                <MenuChoices
                  label="Item kind"
                  value={hierarchy.kind}
                  onChange={hierarchy.changeKind}
                  options={[
                    { value: "", label: "All kinds" },
                    ...hierarchy.kinds.map((kind) => ({
                      value: kind,
                      label: kind,
                    })),
                  ]}
                />
              </Menu>
            )}
            {hasWork && (
              <>
                <button
                  className={`button ${filter.favorites_only ? "selected" : ""}`}
                  aria-pressed={filter.favorites_only}
                  onClick={() =>
                    changeFilter({ favorites_only: !filter.favorites_only })
                  }
                >
                  <Star size={13} /> Favorites only
                </button>
                {!hierarchy && !fixedCollection && (
                  <Menu
                    label={filter.scope || "All scopes"}
                    icon={<FilterIcon size={13} />}
                  >
                    <MenuChoices
                      label="Scope"
                      value={filter.scope}
                      onChange={(scope) => changeFilter({ scope })}
                      options={[
                        { value: "", label: "All scopes" },
                        ...scopes.map((scope) => ({
                          value: scope,
                          label: scope,
                        })),
                      ]}
                    />
                  </Menu>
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
