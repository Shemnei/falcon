import {
  PanelsTopLeft,
  Tags,
  Rocket,
  Network,
  Layers3,
  Inbox,
  ShieldAlert,
  ChartNoAxesCombined,
  Workflow,
  OctagonAlert,
} from "lucide-react";
export const sections = [
  {
    name: "Delivery",
    pages: [
      { label: "Overview", route: "/delivery", icon: PanelsTopLeft },
      { label: "Releases", route: "/releases", icon: Tags },
      { label: "Deployments", route: "/deployments", icon: Rocket },
      {
        label: "Browse services",
        route: "/work?level=services",
        icon: Workflow,
      },
    ],
  },
  {
    name: "Personal work",
    pages: [
      { label: "Inbox", route: "/inbox", icon: Inbox },
      { label: "Issues & PRs", route: "/work", icon: Layers3 },
    ],
  },
  {
    name: "Dependencies & security",
    pages: [
      { label: "Dependencies", route: "/dependencies", icon: Network },
      { label: "Blockers", route: "/blockers", icon: OctagonAlert },
      { label: "Security", route: "/security", icon: ShieldAlert },
    ],
  },
  {
    name: "Insights",
    pages: [{ label: "Metrics", route: "/metrics", icon: ChartNoAxesCombined }],
  },
];
export const destinations = sections.flatMap((s) => s.pages);
