import { useEffect, useState } from "react";
export function useWorkspace() {
  const [help, setHelp] = useState(false);
  const [palette, setPalette] = useState(false);
  useEffect(() => {
    let prefix = 0;
    const handler = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (!event.repeat && !event.isComposing) setPalette((p) => !p);
        return;
      }
      if (
        event.ctrlKey ||
        event.metaKey ||
        event.altKey ||
        document.querySelector("[role=dialog],[role=menu]") ||
        (event.target as Element)?.closest?.(
          "input,textarea,select,[contenteditable=true]",
        )
      )
        return;
      const target = (
        { d: "/delivery", x: "/dependencies", r: "/releases" } as Record<
          string,
          string
        >
      )[event.key];
      if (target && Date.now() - prefix < 1000) window.location.hash = target;
      prefix = event.key === "g" ? Date.now() : 0;
      if (event.key === "?") setHelp(true);
      if (event.key === "/") {
        const search =
          document.querySelector<HTMLInputElement>(
            ".inspector .work-search input",
          ) ??
          document.querySelector<HTMLInputElement>(
            ".main-area .work-search input",
          );
        if (search) {
          event.preventDefault();
          search.focus();
        }
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);
  return {
    help,
    setHelp,
    palette,
    setPalette,
  };
}
