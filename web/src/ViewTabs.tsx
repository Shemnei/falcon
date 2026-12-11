import { Columns3, List, Network } from "lucide-react";
import type { View } from "./types";

export default function ViewTabs({
  view,
  change,
  label = "Work view",
}: {
  view: View;
  change: (view: View) => void;
  label?: string;
}) {
  return (
    <div className="view-tabs" role="tablist" aria-label={label}>
      {(
        [
          { name: "Kanban", icon: Columns3 },
          { name: "List", icon: List },
          { name: "Graph", icon: Network },
        ] as const
      ).map((tab) => (
        <button
          key={tab.name}
          role="tab"
          aria-selected={view === tab.name}
          onClick={() => change(tab.name)}
        >
          <tab.icon size={15} />
          {tab.name}
        </button>
      ))}
    </div>
  );
}
