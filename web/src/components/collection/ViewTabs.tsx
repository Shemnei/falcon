import { Columns3, List, Network, Table2 } from "lucide-react";
import {
  Fragment,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";

const icons: Record<string, typeof List> = {
  Kanban: Columns3,
  List,
  Graph: Network,
  Table: Table2,
};
export default function ViewTabs<T extends string>({
  view,
  change,
  label,
  options,
  render,
  className = "",
  id,
  panel,
  group,
}: {
  view: T;
  change: (view: T) => void;
  label: string;
  options: readonly T[];
  render?: (name: T) => ReactNode;
  className?: string;
  id?: string;
  panel?: (name: T) => string;
  group?: (name: T) => string;
}) {
  const list = useRef<HTMLDivElement>(null);
  const [vertical, setVertical] = useState(!!group);
  useLayoutEffect(() => {
    const tabs = list.current;
    if (!tabs) return;
    const reveal = () => {
      if (!group) {
        const selected = tabs.querySelector<HTMLElement>(
          '[aria-selected="true"]',
        );
        if (selected && tabs.scrollWidth > tabs.clientWidth) {
          const left =
            selected.getBoundingClientRect().left -
            tabs.getBoundingClientRect().left;
          tabs.scrollLeft +=
            Math.min(0, left) +
            Math.max(0, left + selected.offsetWidth - tabs.clientWidth);
        }
        return;
      }
      setVertical(getComputedStyle(tabs).flexDirection === "column");
      tabs
        .querySelector('[aria-selected="true"]')
        ?.scrollIntoView({ block: "nearest", inline: "nearest" });
    };
    const observer = new ResizeObserver(reveal);
    observer.observe(tabs);
    reveal();
    return () => observer.disconnect();
  }, [group, view]);
  return (
    <div
      ref={list}
      className={`view-tabs ${className}`}
      role="tablist"
      aria-label={label}
      aria-orientation={vertical ? "vertical" : "horizontal"}
    >
      {options.map((name, i) => {
        const Icon = icons[name];
        return (
          <Fragment key={name}>
            {group && (i === 0 || group(name) !== group(options[i - 1])) && (
              <span className="tab-section" aria-hidden="true">
                {group(name)}
              </span>
            )}
            <button
              type="button"
              role="tab"
              id={id ? `${id}-${name}` : undefined}
              aria-controls={panel?.(name)}
              tabIndex={view === name ? 0 : -1}
              aria-selected={view === name}
              onClick={() => change(name)}
              onKeyDown={(e) => {
                const next = (
                  {
                    ArrowLeft: i - 1,
                    ArrowRight: i + 1,
                    ...(vertical ? { ArrowUp: i - 1, ArrowDown: i + 1 } : {}),
                    Home: 0,
                    End: options.length - 1,
                  } as Record<string, number>
                )[e.key];
                if (next === undefined) return;
                e.preventDefault();
                const index = (next + options.length) % options.length;
                e.currentTarget.parentElement
                  ?.querySelectorAll("button")
                  [index].focus();
                change(options[index]);
              }}
            >
              {Icon && <Icon size={15} />}
              {render?.(name) ?? name}
            </button>
          </Fragment>
        );
      })}
    </div>
  );
}
