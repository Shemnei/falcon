import {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useState,
  useRef,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { ArrowLeft, X } from "lucide-react";
import { IconButton } from "../primitives/Buttons";
import { useLocal } from "./useLocal";

const Host = createContext<HTMLElement | null>(null);
const History = createContext<(() => void) | undefined>(undefined);
type Inspection = {
  id: string;
  route: string;
  scroll: Map<string, [number, number]>;
  record?: string;
};
const panes = [".detail-body", ".inspector-body", ".table-wrap", ".board"];

// A returning inspector can mount before its item and lazy relationship table.
function restoreInspection(host: HTMLElement, entry: Inspection) {
  const pending = new Map(entry.scroll);
  let record = entry.record;
  const observer = new MutationObserver(restore);
  function restore() {
    for (const [pane, [x, y]] of pending) {
      const el = host.querySelector<HTMLElement>(pane);
      if (
        !el ||
        el.scrollHeight - el.clientHeight < y ||
        el.scrollWidth - el.clientWidth < x
      )
        continue;
      el.scrollTo(x, y);
      pending.delete(pane);
    }
    if (record) {
      const row = host.querySelector<HTMLElement>(
        `[data-record="${CSS.escape(record)}"]`,
      );
      if (row) {
        row.focus({ preventScroll: true });
        record = undefined;
      }
    }
    if (!pending.size && !record) observer.disconnect();
  }
  const cancel = () => observer.disconnect();
  observer.observe(host, { childList: true, subtree: true });
  host.addEventListener("pointerdown", cancel);
  host.addEventListener("keydown", cancel);
  restore();
  return () => {
    cancel();
    host.removeEventListener("pointerdown", cancel);
    host.removeEventListener("keydown", cancel);
  };
}
export function SplitPane({ children }: { children: ReactNode }) {
  const [host, setHost] = useState<HTMLDivElement | null>(null);
  const trail = useRef<Inspection[]>([]);
  const origin = useRef<HTMLElement | null>(null);
  const route = location.hash;
  const [path, query] = route.split("?");
  const params = new URLSearchParams(query);
  const id = ["item", "repo", "detail", "inspect"]
    .map((k) => params.get(k))
    .find(Boolean);
  const entries = trail.current;
  const previous = entries.at(-1);
  const related =
    !!id && previous?.route.split("?")[0] === path && !params.has("full");
  const index = related ? entries.findIndex((e) => e.id === id) : -1;
  const back = related ? entries.at(index < 0 ? -1 : index - 1) : undefined;
  useLayoutEffect(() => {
    // A work inspector can expand temporarily and return to the same selection.
    if (path.startsWith("#/items/") && params.has("returnTo")) return;
    const saved = entries[index];
    const returning = saved?.route === route;
    if (
      previous &&
      !id &&
      previous.route.split("?")[0] === path &&
      origin.current?.isConnected
    ) {
      origin.current.focus({ preventScroll: true });
    }
    if (!related) entries.length = 0;
    if (index >= 0) entries.length = index;
    if (!id || params.has("full")) return;
    const entry = returning ? saved : { id, route, scroll: new Map() };
    entries.push(entry);
    if (returning && host) return restoreInspection(host, entry);
  }, [route, host]);
  return (
    <Host.Provider value={host}>
      <History.Provider
        value={
          index !== 0 && back
            ? () => {
                location.hash = back.route;
              }
            : undefined
        }
      >
        <div className="workspace-stage">
          <div
            className="workspace-content"
            onFocusCapture={({ target }) => {
              const row = target.closest<HTMLElement>("[data-record]");
              if (!host?.contains(target)) {
                if (row) origin.current = row;
              } else {
                const current = entries.at(-1);
                if (row && current) current.record = row.dataset.record;
              }
            }}
            onScrollCapture={({ target }) => {
              if (!(target instanceof HTMLElement) || !host?.contains(target))
                return;
              const pane = panes.find((p) => target.matches(p));
              if (pane)
                entries
                  .at(-1)
                  ?.scroll.set(pane, [target.scrollLeft, target.scrollTop]);
            }}
          >
            {children}
          </div>
          <div className="inspector-slot" ref={setHost} />
        </div>
      </History.Provider>
    </Host.Provider>
  );
}
const clamp = (width: number) =>
  Math.round(Math.max(300, Math.min(width, 840)));
export function Inspector({
  title,
  children,
  close,
  back,
  actions,
  details = false,
}: {
  title: ReactNode;
  children: ReactNode;
  close: () => void;
  back?: () => void;
  actions?: ReactNode;
  details?: boolean;
}) {
  const host = useContext(Host);
  const previous = useContext(History);
  back ??= previous;
  const [width, resize] = useLocal(
    "falcon:inspector",
    520,
    (v): v is number => typeof v === "number" && clamp(v) === v,
  );
  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if (
        event.defaultPrevented ||
        document.querySelector("[role=dialog],[role=menu]")
      )
        return;
      if (event.key === "F6" && host) {
        const next = host.contains(document.activeElement)
          ? document.querySelector<HTMLElement>(
              '.workspace-content [data-record][aria-selected="true"]',
            )
          : host.querySelector<HTMLElement>(
              ".inspector-head :is(a[href],button:not(:disabled))",
            );
        if (next) {
          event.preventDefault();
          next.focus({ preventScroll: true });
        }
      } else if (event.key === "Escape") {
        event.preventDefault();
        close();
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [close, host]);
  if (!host) return null;
  return createPortal(
    <aside aria-label="Inspector" className="inspector" style={{ width }}>
      <div
        role="separator"
        aria-label="Resize inspector"
        aria-orientation="vertical"
        aria-valuemin={300}
        aria-valuemax={840}
        aria-valuenow={width}
        tabIndex={0}
        className="resize-handle"
        onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
        onPointerMove={(e) => {
          if (e.currentTarget.hasPointerCapture(e.pointerId))
            resize(clamp(host.getBoundingClientRect().right - e.clientX));
        }}
        onKeyDown={(e) => {
          if (["ArrowLeft", "ArrowRight"].includes(e.key)) {
            e.preventDefault();
            resize(clamp(width + (e.key === "ArrowLeft" ? 16 : -16)));
          }
        }}
      />
      <div className="inspector-head">
        {back && (
          <IconButton label="Previous inspection" onClick={back}>
            <ArrowLeft size={15} />
          </IconButton>
        )}
        <strong title={typeof title === "string" ? title : undefined}>
          {title}
        </strong>
        {actions}
        <IconButton label="Close inspector" onClick={close}>
          <X size={15} />
        </IconButton>
      </div>
      <div
        key={typeof title === "string" ? title : undefined}
        className={details ? "inspector-detail" : "inspector-body"}
      >
        {children}
      </div>
    </aside>,
    host,
  );
}
