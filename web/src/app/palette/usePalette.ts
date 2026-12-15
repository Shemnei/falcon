import { useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  categories,
  type Context,
  type Entry,
  type Step,
  type Category,
} from "./catalog";
import { initial, type Frame } from "./steps";
import { usePaletteResults } from "./useCatalog";
const mobile = () => window.matchMedia("(max-width: 720px)").matches;
export function usePalette(ctx: Context) {
  const { close } = ctx;
  const [stack, setStack] = useState<Frame[]>([]);
  const [frame, setFrame] = useState(initial);
  const { step, subject, query } = frame;
  const root = stack[0] ?? frame;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const previous = useRef(document.activeElement);
  const model = usePaletteResults(ctx, root, frame);
  const {
    search,
    results,
    position,
    selected,
    source,
    actions,
    activeId,
    preview,
    canAct,
    target,
    awaitingWork,
  } = model;
  const pendingEnter = useRef<{ frame: Frame; source: boolean } | null>(null);
  useLayoutEffect(() => {
    const pending = pendingEnter.current;
    if (!pending || awaitingWork) return;
    pendingEnter.current = null;
    if (pending.frame === frame) void run(pending.source ? source : selected);
  }, [awaitingWork, frame, selected, source]);
  const copy = actions.find((a) => a.id === "copy");

  // Follow the best match until the user picks a row; then track its ID across loads.
  useLayoutEffect(() => {
    if (step === "custom")
      panel.current
        ?.querySelector<HTMLInputElement>("input[type=date]")
        ?.focus();
    else if (preview)
      panel.current
        ?.querySelector<HTMLButtonElement>(".palette-shortcuts button")
        ?.focus({ preventScroll: true });
    else input.current?.focus();
    if (list.current) list.current.scrollTop = frame.scroll;
  }, [stack, step, query, frame.category]);
  useLayoutEffect(() => {
    if (frame.selected && activeId)
      document.getElementById(activeId)?.scrollIntoView({ block: "nearest" });
  }, [activeId, frame.selected]);
  useLayoutEffect(() => {
    panel.current
      ?.querySelector("[aria-pressed=true]")
      ?.scrollIntoView({ inline: "nearest", block: "nearest" });
  }, [search.active, step]);

  function push(next: Step, entry: Entry) {
    setStack([
      ...stack,
      {
        ...frame,
        selected: entry.id === "primary" ? selected?.id : entry.id,
        scroll: list.current?.scrollTop ?? 0,
      },
    ]);
    setFrame({ ...initial, step: next, subject: entry });
    setError("");
  }
  function back() {
    if (busy) return;
    if (!stack.length) return close();
    setFrame(stack.at(-1)!);
    setStack(stack.slice(0, -1));
    setError("");
  }
  function change(value: string, category = frame.category) {
    setFrame({
      ...frame,
      category,
      query: value,
      selected: undefined,
      scroll: 0,
    });
    setError("");
  }
  function switchCategory(category: Category) {
    change(search.scoped ? search.text : query, category);
    input.current?.focus();
  }
  function select(entry: Entry) {
    setFrame({ ...frame, selected: entry.id });
  }
  async function run(entry?: Entry) {
    if (!entry || entry.disabled || busy) return;
    if (entry.complete !== undefined) return change(entry.complete);
    if (entry.step)
      return push(
        entry.step,
        entry.id === "primary" && target ? target : entry,
      );
    if (
      step === "repositories" &&
      entry.kind === "Repository" &&
      entry.id !== "primary"
    )
      return push("actions", entry);
    setError("");
    try {
      if (entry.run) {
        setBusy(true);
        await entry.run();
      } else if (entry.href) ctx.navigate(entry.href);
      if (entry.success) ctx.notify(entry.success);
      if (step === "add" || step === "remove")
        ctx.notify(
          ctx.draftMode
            ? "Settings draft updated"
            : step === "add"
              ? "Repository added"
              : "Repository removed",
        );
      close();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setBusy(false);
    }
  }
  function keydown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.nativeEvent.isComposing || busy) return;
    const { key, currentTarget: field, shiftKey } = event;
    const caret = field.selectionStart === field.selectionEnd;
    if (event.metaKey || event.ctrlKey) {
      if (
        key.toLowerCase() === "c" &&
        copy &&
        caret &&
        !window.getSelection()?.toString()
      ) {
        event.preventDefault();
        void run(copy);
      }
      return;
    }
    if (event.altKey) return;
    if (key === "PageUp" || key === "PageDown") {
      event.preventDefault();
      const pane = panel.current?.querySelector(
        mobile() ? ".palette-list" : ".palette-preview",
      );
      if (pane)
        pane.scrollBy(
          0,
          (key === "PageUp" ? -1 : 1) * pane.clientHeight * 0.85,
        );
    } else if (key === "ArrowDown" || key === "ArrowUp") {
      event.preventDefault();
      if (results.length)
        select(
          results[
            (position + (key === "ArrowDown" ? 1 : -1) + results.length) %
              results.length
          ],
        );
    } else if (key === "Enter") {
      event.preventDefault();
      if (!step && query && !frame.selected && awaitingWork) {
        pendingEnter.current = { frame, source: shiftKey };
        return;
      }
      void run(shiftKey ? source : selected);
    } else if (key === "Tab" && !step) {
      event.preventDefault();
      switchCategory(
        categories[
          (categories.indexOf(search.active) +
            (shiftKey ? -1 : 1) +
            categories.length) %
            categories.length
        ],
      );
    } else if (
      key === "ArrowRight" &&
      caret &&
      field.selectionEnd === query.length &&
      !shiftKey &&
      canAct &&
      target
    ) {
      event.preventDefault();
      push("actions", target);
    } else if ((key === "Backspace" || key === "ArrowLeft") && !query && step) {
      event.preventDefault();
      back();
    }
  }
  const primary =
    step === "add"
      ? "Add"
      : step === "remove"
        ? "Remove"
        : selected?.step || step === "repositories"
          ? "Continue"
          : selected?.complete
            ? "Complete"
            : selected?.href
              ? "Open"
              : selected?.person
                ? "Filter"
                : "Run";
  function activate(entry: Entry) {
    if (
      mobile() &&
      !step &&
      (entry.node || entry.item || entry.person || entry.kind === "Saved view")
    )
      push("preview", entry);
    else void run(entry);
  }
  return {
    ...model,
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
  };
}
