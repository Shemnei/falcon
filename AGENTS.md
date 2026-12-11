# Project conventions

Falcon is pre-release. Prefer direct, breaking integration when it gives the project a cleaner model. Update producers, consumers, fixtures, tests, and documentation together; remove superseded paths. Do not retain obsolete contracts behind compatibility wrappers, aliases, or fallback implementations.

Source adapters collect evidence. Rust core owns metric definitions, attribution, filtering, coverage, and aggregation. API report models carry values and drilldown evidence; UI components own formatting and interaction.
