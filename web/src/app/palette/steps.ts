import { Plus, Trash2 } from "lucide-react";
import {
  command,
  type Category,
  type Context,
  type Entry,
  type Step,
} from "./catalog";
import { dateEntries } from "./commands";
import { index, parse, rank } from "./search";

export type Frame = {
  step?: Step;
  subject?: Entry;
  query: string;
  selected?: string;
  category: Category;
  scroll: number;
};
export const initial: Frame = { query: "", category: "All", scroll: 0 };
export const prompts: Record<Step, string> = {
  actions: "Search actions…",
  repositories: "Choose a repository…",
  developers: "Choose a developer…",
  dates: "Choose a date range…",
  custom: "Custom date range",
  add: "Enter owner/name or a GitHub URL…",
  remove: "Search tracked repositories…",
  preview: "Preview",
};

export function stepResults(
  ctx: Context,
  frame: Frame,
  entries: Entry[],
  actions: Entry[],
) {
  const { step, query } = frame;
  let title = frame.subject?.title ?? "";
  let options: Entry[] = [];
  let empty = "No matching options";
  if (step === "add" || step === "remove") {
    const name = query
      .trim()
      .replace(/^https:\/\/github\.com\//i, "")
      .replace(/\/$/, "")
      .toLowerCase();
    const caption = ctx.draftMode ? "Settings draft" : "Save to workspace";
    title = caption;
    if (step === "add") {
      const valid =
        /^[a-z0-9][a-z0-9-]*\/[a-z0-9_.-]+$/.test(name) &&
        ![".", ".."].includes(name.split("/")[1]);
      const exists = ctx.repositories.some(
        (repo) => repo.toLowerCase() === name,
      );
      empty = exists
        ? "Already included."
        : "Enter the repository as owner/name.";
      if (valid && !exists)
        options = [
          command("confirm", `Add ${name}`, Plus, {
            description: ctx.draftMode
              ? "Apply changes in Settings to start tracking this repository."
              : "Track this repository in the current workspace.",
            run: () => ctx.editRepository(step, name),
          }),
        ];
    } else {
      empty = "No tracked repositories match.";
      options = ctx.repositories
        .filter((repo) => repo.toLowerCase().includes(name))
        .map((repo) =>
          command(repo, `Remove ${repo}`, Trash2, {
            description:
              "Stop tracking this repository and remove its release branch override.",
            run: () => ctx.editRepository(step, repo),
          }),
        );
    }
  } else {
    if (step === "actions") {
      options = actions;
      title = "Actions";
    }
    if (step === "dates") {
      title = "Date ranges";
      options = dateEntries();
    }
    if (step === "developers") {
      title = "Developers";
      options = entries.filter((e) => e.person || e.id === "everyone");
    }
    if (step === "repositories") {
      title = "Repositories";
      empty = ctx.repositories.length
        ? "No matching repositories"
        : "No tracked repositories";
      options = entries.filter((e) => e.kind === "Repository");
    }
    if (query.trim())
      options = rank(
        index(options),
        { ...parse("", "All"), text: query.trim() },
        ctx,
      );
  }
  return { groups: new Map([[title, options]]), empty };
}
