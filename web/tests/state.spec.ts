import { expect, test } from "@playwright/test";
import { loadedState, stateReducer, type WorkspaceState } from "../src/state";
import type { StateUpdate } from "../src/types";
import { bootstrap, workspace } from "./fixtures";

function permutations<T>(values: T[]): T[][] {
  return values.length
    ? values.flatMap((value, i) =>
        permutations(values.filter((_, j) => i !== j)).map((rest) => [
          value,
          ...rest,
        ]),
      )
    : [[]];
}

test("a restarted server supersedes all old-domain revisions and delayed responses", () => {
  const old = bootstrap(workspace());
  for (const domain of Object.values(old)) domain.revision = 100;
  const restarted = bootstrap(workspace());
  for (const domain of Object.values(restarted)) {
    domain.epoch = 2;
    domain.revision = 0;
  }
  let state = stateReducer(
    { domains: {}, filter: null },
    { type: "receive", update: old },
  );
  state = stateReducer(state, { type: "receive", update: restarted });
  state = stateReducer(state, {
    type: "receive",
    update: old,
    applyFilter: true,
  });
  expect(loadedState(state.domains)).toEqual(restarted);
  state = stateReducer(state, {
    type: "receive",
    update: { refresh: { ...restarted.refresh, epoch: 3 } },
  });
  expect(loadedState(state.domains)).toBeNull();
  state = stateReducer(state, { type: "receive", update: restarted });
  expect(loadedState(state.domains)).toBeNull();
  expect(state.domains.settings).toBeUndefined();
});

test("domain reconciliation is order-independent, including boot, duplicate and stale updates", () => {
  const initial = bootstrap(workspace());
  const fresh = structuredClone(initial);
  fresh.settings.revision = 2;
  fresh.settings.preferences.favorites = ["favorite"];
  fresh.settings.preferences.filter.developer = "Alex Morgan";
  fresh.data.revision = 3;
  fresh.data.snapshot.item_count = 0;
  fresh.delivery.revision = 4;
  fresh.refresh = { ...fresh.refresh, revision: 5, status: "Complete" };
  const updates: StateUpdate[] = [
    initial,
    { settings: fresh.settings },
    { data: fresh.data, delivery: fresh.delivery },
    { refresh: fresh.refresh },
  ];
  for (const ordering of permutations(updates)) {
    let state: WorkspaceState = { domains: {}, filter: null };
    for (const update of ordering)
      state = stateReducer(state, { type: "receive", update });
    expect(loadedState(state.domains)).toEqual(fresh);
    const replayed = stateReducer(
      stateReducer(state, { type: "receive", update: fresh }),
      { type: "receive", update: initial },
    );
    expect(loadedState(replayed.domains)).toEqual(fresh);
  }
});

test("local filters survive remote updates, while accepted settings apply uses the canonical filter", () => {
  const initial = bootstrap(workspace());
  let state = stateReducer(
    { domains: {}, filter: null },
    { type: "receive", update: initial },
  );
  const local = { ...initial.settings.preferences.filter, text: "local edit" };
  state = stateReducer(state, { type: "filter", filter: local });
  const settings = structuredClone(initial.settings);
  settings.revision++;
  settings.preferences.filter.text = "applied draft";
  state = stateReducer(state, { type: "receive", update: { settings } });
  expect(state.filter).toEqual(local);
  // SSE may have already published this revision before the apply response arrives.
  state = stateReducer(state, {
    type: "receive",
    update: { settings },
    applyFilter: true,
  });
  expect(state.filter).toEqual(settings.preferences.filter);
  state = stateReducer(state, {
    type: "receive",
    update: initial,
    applyFilter: true,
  });
  expect(state.filter).toEqual(settings.preferences.filter);
});

test("boot initializes the latest known preferences, not the first partial settings event", () => {
  const initial = bootstrap(workspace());
  let state = stateReducer(
    { domains: {}, filter: null },
    {
      type: "receive",
      update: { settings: initial.settings },
    },
  );
  expect(state.filter).toBeNull();
  const current = structuredClone(initial);
  current.settings.revision++;
  current.settings.preferences.filter.developer = "Sam Rivera";
  state = stateReducer(state, { type: "receive", update: current });
  expect(state.filter?.developer).toBe("Sam Rivera");
});
