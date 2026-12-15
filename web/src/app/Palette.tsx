import * as Dialog from "@radix-ui/react-dialog";
import {
  ArrowLeft,
  ArrowRight,
  ChevronRight,
  CornerDownLeft,
  Eye,
  Search,
  SearchX,
  Star,
  X,
} from "lucide-react";
import { RangeForm } from "../metrics/MetricFilters";
import { recentRange } from "../metrics/report";
import { currentParams } from "../navigation";
import { Spinner } from "../components/primitives/controls";
import { categories, type Context, type Entry } from "./palette/catalog";
import { metricsHref } from "./palette/commands";
import { prompts } from "./palette/steps";
import { limit } from "./palette/useCatalog";
import { usePalette } from "./palette/usePalette";
import Preview from "./palette/Preview";
function Results({
  groups,
  selected,
  select,
  activate,
}: {
  groups: Map<string, Entry[]>;
  selected?: string;
  select: (entry: Entry) => void;
  activate: (entry: Entry) => void;
}) {
  let position = 0;
  return [...groups].map(
    ([label, entries]) =>
      entries.length > 0 && (
        <div role="group" aria-label={label} key={label}>
          <h3>
            {label}
            {entries.length > limit && ` · Top ${limit} of ${entries.length}`}
          </h3>
          {entries.slice(0, limit).map((entry) => {
            const { id, title, kind, icon: Icon, caption } = entry;
            const active = selected === id;
            return (
              <div
                key={id}
                role="option"
                id={`palette-option-${position++}`}
                aria-selected={active}
                aria-disabled={!!entry.disabled}
                aria-label={[title, caption].filter(Boolean).join(" · ")}
                onPointerMove={(event) => {
                  if (event.pointerType === "mouse" && !active) select(entry);
                }}
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => activate(entry)}
              >
                <span className="palette-icon" data-category={entry.category}>
                  <Icon size={16} />
                </span>
                <span className="palette-title">
                  <span>{title}</span>
                  {(caption || entry.disabled) && (
                    <small>{entry.disabled || caption}</small>
                  )}
                </span>
                {entry.favorite && (
                  <Star
                    className="palette-star"
                    size={13}
                    fill="currentColor"
                  />
                )}
                {entry.hint ? (
                  <kbd>{entry.hint}</kbd>
                ) : (
                  kind !== "Command" && (
                    <small className="palette-kind">{kind}</small>
                  )
                )}
                {entry.step ? (
                  <ChevronRight size={15} />
                ) : active && !entry.hint ? (
                  <CornerDownLeft size={14} />
                ) : (
                  !entry.hint && <span className="palette-spacer" />
                )}
              </div>
            );
          })}
        </div>
      ),
  );
}

export default function Palette(ctx: Context) {
  const { close } = ctx;
  const {
    step,
    subject,
    query,
    busy,
    error,
    input,
    list,
    panel,
    previous,
    back,
    change,
    keydown,
    switchCategory,
    select,
    activate,
    run,
    push,
    primary,
    search,
    target,
    options,
    detail,
    actions,
    groups,
    results,
    selected,
    activeId,
    canAct,
    preview,
    loading,
    failed,
    source,
    retry,
  } = usePalette(ctx);
  const range = recentRange(30);
  const params = currentParams();
  return (
    <Dialog.Root
      open
      onOpenChange={(open) => {
        if (!open && !busy) close();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="palette-scrim" />
        <Dialog.Content
          className="palette"
          ref={panel}
          onEscapeKeyDown={(event) => {
            event.preventDefault();
            back();
          }}
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            input.current?.focus();
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            if (
              previous.current instanceof HTMLElement &&
              document.activeElement === document.body
            )
              previous.current.focus({ preventScroll: true });
          }}
        >
          <Dialog.Title className="sr-only">Command palette</Dialog.Title>
          <Dialog.Description className="sr-only">
            Use arrow keys to select, Enter to open, right arrow for actions and
            Escape to go back. Tab switches categories.
          </Dialog.Description>
          <header className="palette-search">
            {step ? (
              <button aria-label="Back" onClick={back}>
                <ArrowLeft size={19} />
              </button>
            ) : (
              <Search size={20} />
            )}
            {step === "custom" || step === "preview" ? (
              <strong>{prompts[step]}</strong>
            ) : (
              <input
                ref={input}
                role="combobox"
                aria-label={step ? prompts[step] : "Search Falcon"}
                aria-controls="palette-results"
                aria-activedescendant={activeId}
                aria-expanded="true"
                aria-autocomplete="list"
                autoComplete="off"
                spellCheck={false}
                readOnly={busy}
                placeholder={
                  step ? prompts[step] : "Search Falcon or type > for commands…"
                }
                value={query}
                onChange={(event) => change(event.target.value)}
                onKeyDown={keydown}
              />
            )}
            {(loading || busy || detail.loading) && <Spinner />}
            {query && (
              <button aria-label="Clear search" onClick={() => change("")}>
                <X size={15} />
              </button>
            )}
            <button
              aria-label={step ? "Go back" : "Close command palette"}
              onClick={back}
            >
              <kbd>Esc</kbd>
            </button>
          </header>
          {!step ? (
            <div
              className="palette-tabs"
              role="group"
              aria-label="Search categories"
            >
              {categories.map((category) => (
                <button
                  key={category}
                  aria-pressed={search.active === category}
                  onClick={() => switchCategory(category)}
                >
                  {category}
                </button>
              ))}
              <kbd>Tab</kbd>
            </div>
          ) : (
            !preview &&
            step !== "custom" && (
              <div className="palette-crumb">{subject?.title}</div>
            )
          )}
          {step === "custom" ? (
            <div className="palette-dates">
              <h2>Metrics date range</h2>
              <p>UTC observation dates, up to 366 days.</p>
              <RangeForm
                initial={{
                  start: params.get("start") || range.start,
                  end: params.get("end") || range.end,
                }}
                cancel={back}
                apply={(dates) => {
                  ctx.navigate(metricsHref(dates));
                  close();
                }}
              />
            </div>
          ) : (
            <>
              <div className={`palette-body${preview ? " expanded" : ""}`}>
                {!preview && (
                  <div className="palette-list" ref={list}>
                    <div
                      role="listbox"
                      aria-label="Results"
                      id="palette-results"
                      aria-busy={loading}
                    >
                      <Results
                        groups={groups}
                        selected={selected?.id}
                        select={select}
                        activate={activate}
                      />
                    </div>
                    {!results.length && !failed && (
                      <div className="palette-empty" role="status">
                        {loading ? (
                          <>
                            <Spinner /> Searching…
                          </>
                        ) : (
                          <>
                            <SearchX size={24} />
                            {options?.empty ?? "No matching results"}
                            {!step && (
                              <button onClick={() => change("", "All")}>
                                Clear search
                              </button>
                            )}
                          </>
                        )}
                      </div>
                    )}
                    {failed && (
                      <div className="palette-warning" role="alert">
                        {failed} search unavailable.{" "}
                        <button onClick={retry}>Retry</button>
                      </div>
                    )}
                  </div>
                )}
                {target ? (
                  <Preview
                    key={target.id}
                    entry={target}
                    detail={detail}
                    busy={busy}
                    actions={step === "actions" ? [] : actions}
                    run={run}
                  />
                ) : (
                  <aside className="palette-preview">
                    <h3>Search tips</h3>
                    <p>Try a work key, a GitHub URL or a developer name.</p>
                    <p>
                      <code>pr:</code> Pull requests
                      <br />
                      <code>repo:</code> Repositories
                      <br />
                      <code>dep:</code> Dependencies
                      <br />
                      <code>&gt;</code> Commands
                    </p>
                  </aside>
                )}
              </div>
              {error && (
                <div role="alert" className="palette-warning">
                  {error}
                </div>
              )}
              <footer className="palette-footer">
                <span>
                  <kbd>↑</kbd>
                  <kbd>↓</kbd> Navigate
                </span>
                {ctx.unsaved && (
                  <small className="palette-draft">
                    Workspace links open in a new tab
                  </small>
                )}
                {source && (
                  <button onClick={() => run(source)}>
                    <kbd>⇧ ↵</kbd> Source
                  </button>
                )}
                <div />
                {target && !step && (
                  <button
                    className="palette-peek"
                    onClick={() => push("preview", target)}
                  >
                    <Eye size={16} /> Preview
                  </button>
                )}
                {canAct && target && (
                  <button onClick={() => push("actions", target)}>
                    Actions <ArrowRight size={14} />
                  </button>
                )}
                <button
                  className="palette-primary"
                  disabled={busy || !selected || !!selected.disabled}
                  onClick={() => run(selected)}
                >
                  {primary}
                  <CornerDownLeft size={14} />
                </button>
              </footer>
            </>
          )}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
