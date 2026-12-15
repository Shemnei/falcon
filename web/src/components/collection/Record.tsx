import * as Menu from "@radix-ui/react-context-menu";
import {
  cloneElement,
  useEffect,
  useLayoutEffect,
  useRef,
  type ReactElement,
  type HTMLAttributes,
  type RefAttributes,
} from "react";
import { recordActions } from "./recordActions";
import { currentParams, itemRoute } from "../../navigation";
import type { Item } from "../../types";

export interface RecordTarget {
  id: string;
  href: string;
  inspect: () => void;
  dismiss?: () => void;
  selected?: boolean;
  source?: string;
  identifier?: string;
  actions?: { label: string; run: () => void }[];
}
export function historicalTarget(
  item: { id: string; key: string },
  open: (id: string) => void,
): RecordTarget {
  const params = currentParams();
  return {
    id: item.id,
    identifier: item.key,
    href:
      "#" + itemRoute({ context: "history", id: item.id, params, full: true }),
    inspect: () => open(item.id),
    selected: params.get("item") === item.id,
  };
}
export function workTarget(
  item: Item,
  select: (id: string) => void,
  favorite?: (id: string) => void,
  starred = false,
): RecordTarget {
  return {
    id: item.id,
    identifier: item.key,
    href: "#" + itemRoute({ context: "current", id: item.id }),
    inspect: () => select(item.id),
    selected: currentParams().get("item") === item.id,
    source: item.url,
    actions: [
      {
        label: "Trace dependencies",
        run: () => {
          location.hash = `/dependencies?${new URLSearchParams({ root: item.id, perspective: "work" })}`;
        },
      },
      ...(favorite
        ? [
            {
              label: starred ? "Remove from favorites" : "Add to favorites",
              run: () => favorite(item.id),
            },
          ]
        : []),
    ],
  };
}
const interactive =
  "a,button:not(.table-title,.card-title,.service-name),input,select,textarea,summary,[contenteditable=true]";
export function ObjectRecord({
  target,
  children,
}: {
  target: RecordTarget;
  children: ReactElement<
    HTMLAttributes<HTMLElement> & RefAttributes<HTMLElement>
  >;
}) {
  const { id, href, inspect, selected, identifier, actions, source } = target;
  const element = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const row = element.current;
    if (
      !selected ||
      !row ||
      row.closest(".react-flow") ||
      row === document.activeElement
    )
      return;
    // A view change or deep link can mount a selected record far below the fold.
    const collection = row.closest("table, .board");
    if (
      collection?.querySelector('[data-record][aria-selected="true"]') === row
    )
      row.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [selected, id]);
  const open = () => {
    location.hash = href;
  };
  const tab = () => window.open(href, "_blank", "noopener");
  const { openSource, copyLink, copyIdentifier } = recordActions({
    href,
    source,
    identifier: identifier ?? id,
  });
  const row = cloneElement(children, {
    ref: element,
    "aria-selected": selected ?? false,
    tabIndex: 0,
    onClick: (e) => {
      if (!e.defaultPrevented && !(e.target as Element).closest(interactive)) {
        e.currentTarget.focus({ preventScroll: true });
        inspect();
      }
    },
    onDoubleClick: (e) => {
      if (!(e.target as Element).closest(interactive)) open();
    },
    onAuxClick: (e) => {
      if (e.button === 1 && !(e.target as Element).closest(interactive)) {
        e.preventDefault();
        tab();
      }
    },
    onMouseDown: (e) => {
      if (e.button === 1 && !(e.target as Element).closest(interactive))
        e.preventDefault();
    },
    onKeyDown: (e) => {
      if ((e.target as Element).closest(interactive)) return;
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        if (e.key === "Enter") open();
        else if (selected && target.dismiss) target.dismiss();
        else if (selected)
          document
            .querySelector<HTMLButtonElement>(
              '.inspector [aria-label="Close inspector"]',
            )
            ?.click();
        else inspect();
      }
    },
  });
  return (
    <Menu.Root>
      <Menu.Trigger asChild data-record={id}>
        {row}
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content className="menu">
          <Menu.Item className="menu-item" onSelect={inspect}>
            Inspect
          </Menu.Item>
          <Menu.Item className="menu-item" onSelect={open}>
            Open detail
          </Menu.Item>
          <Menu.Item className="menu-item" onSelect={tab}>
            Open in new tab
          </Menu.Item>
          {openSource && (
            <Menu.Item className="menu-item" onSelect={openSource}>
              Open source ↗
            </Menu.Item>
          )}
          {actions?.map(({ label, run }) => (
            <Menu.Item className="menu-item" key={label} onSelect={run}>
              {label}
            </Menu.Item>
          ))}
          <Menu.Separator className="menu-divider" />
          <Menu.Item className="menu-item" onSelect={copyIdentifier}>
            Copy identifier
          </Menu.Item>
          <Menu.Item className="menu-item" onSelect={copyLink}>
            Copy link
          </Menu.Item>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  );
}

export function useRecordKeys() {
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (
        e.defaultPrevented ||
        e.metaKey ||
        e.ctrlKey ||
        e.altKey ||
        !["j", "k", "Enter", " "].includes(e.key) ||
        document.querySelector("[role=dialog],[role=menu]")
      )
        return;
      const target = e.target as HTMLElement;
      if (target.closest("input,textarea,select,[contenteditable=true]"))
        return;
      const active = target.closest<HTMLElement>("[data-record]");
      const inspector = target.closest(".inspector");
      if (!active && (inspector || target.closest(".react-flow"))) return;
      const scope = inspector ?? document.querySelector(".workspace-content");
      if (!scope) return;
      const rows = Array.from(
        scope.querySelectorAll<HTMLElement>("[data-record]"),
      ).filter((r) => r.getClientRects().length);
      if (!rows.length) return;
      const selected = rows.findIndex((r) => r.ariaSelected === "true");
      const index = active ? rows.indexOf(active) : selected;
      if (e.key === "j" || e.key === "k") {
        const row =
          rows[
            Math.max(
              0,
              Math.min(rows.length - 1, index + (e.key === "j" ? 1 : -1)),
            )
          ];
        row.focus({ preventScroll: true });
        if (!row.closest(".react-flow"))
          row.scrollIntoView({ block: "nearest", inline: "nearest" });
        if (selected >= 0) row.click();
      } else if (target === document.body) {
        const row = rows[Math.max(index, 0)];
        row.focus({ preventScroll: true });
        row.dispatchEvent(
          new KeyboardEvent("keydown", {
            key: e.key,
            bubbles: true,
            cancelable: true,
          }),
        );
      } else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);
}
