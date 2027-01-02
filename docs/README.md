# Ablebase documentation

Start with the [installation and demo](../README.md) or go straight to the guide for your task. Development commands are in the README [Develop](../README.md#develop) section and in [AGENTS.md](../AGENTS.md).

| Task | Guide |
| --- | --- |
| Add evidence, link entries or configure skill matching | [Library entries](builder.md#edit-library-entries) and [matching](scoring.md#matching) |
| Create a résumé, choose sections and review the first save | [Start a draft](builder.md#start-a-draft) |
| Edit wording, reorder sections and export PDF or Word | [Saved drafts](builder.md#what-happens-to-a-saved-draft) and [before sharing](builder.md#before-sharing) |
| Revert a shared edit or check what will be public | [Change history](builder.md#review-shared-changes) and [portfolio preview](builder.md#preview-a-portfolio) |
| Edit drafts, review differences and save shared evidence | [API 3 editing and review](cli.md#editing-and-review-in-api-3) |
| Automate a draft edit and verify the result | [Bot walkthrough](bot-cli.md) |
| Find a command, JSON parameter, or exit code | [CLI and JSON API](cli.md) |
| Locate a library or change its defaults | [Architecture and settings](architecture.md) |
| Understand stored data, backups, and migrations | [Storage and interchange](schema.md) |
| Understand a match, score, or ranking fallback | [Matching and scoring](scoring.md) |
| Understand page estimates, fit, and refill | [Packing and page budgets](packer.md) |
| Review current architecture or run release checks | [Architecture and settings](architecture.md) and [release checklist](releases.md) |
| Test, publish, or troubleshoot a release | [Release checklist](releases.md) |

Run `node scripts/check-docs.mjs` from the repository root to check local inline Markdown links, headings and explicit HTML anchors. CI runs the same check.

## Decisions and plans

- [Résumé output investigation and fix plan](resume-output-plan.md) records v0.4.1 reproduction results, priorities and acceptance tests for conversion, selection and export.
- [Desktop simplification plan](desktop-simplification.md) records the unified workspace and remaining usability checks and records separate Library measurements.
- [Product and engineering principles](principles.md) guide design decisions across Desktop and CLI.
- [Functionality inventory](functionality-inventory.md) records the 0.3.2 baseline used to design the 0.4 cutover. For current controls use the [builder guide](builder.md).
- [Desktop design specification](workflow-proposal.md) records the decisions behind the cutover and later changes to creation, sharing and recovery.
- [Desktop redesign migration plan](migration-plan.md) maps existing workflows, commands and edits to implementation phases, compatibility decisions, acceptance checks and rollback.
- [Architecture cutover record](architecture-cutover.md) documents the completed 0.3 cutover decisions, historical measurements, and API command table checked by `scripts/check-docs.mjs`. For current behavior and future work, use the guides above and [builder review](builder-review.md).
- [Release and CI improvement plan](release-ci-plan.md) records timing evidence, implemented workflow changes, and remaining release verification.
- [Builder assessment and next steps](builder-review.md) compares the cutover with the original design goals and outlines remaining work.
- [Product proposals](upgrades.md) collect ideas to evaluate, including import/onboarding, folder-backed storage, and ranking experiments.
- [Quality audit](quality-audit.md) records the pre-0.3.0 audit used to guide reliability checks during the cutover.

Keep project plans in this directory and link them here. When work ships, update the relevant guide and remove the completed proposal. Keep personal data, local measurements containing private evidence, and temporary test output in the ignored `dogfood/` directory.
