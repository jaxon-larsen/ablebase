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
| Test, publish, or troubleshoot a release | [Release checklist](releases.md) |

Run `node scripts/check-docs.mjs` from the repository root to check local inline Markdown links, headings, explicit HTML anchors and that the [CLI reference](cli.md) mentions every API command. CI runs the same check.

## Principles and plans

- [Product and engineering principles](principles.md) guide design decisions across Desktop and CLI.
- [Résumé output investigation and fix plan](resume-output-plan.md) records v0.4.1 reproduction results, priorities and acceptance tests for selection and export.
- [Product proposals](upgrades.md) collect unbuilt ideas to evaluate, including import, layouts, usability checks, speed and ranking experiments.

Keep project plans in this directory and link them here. Check each proposal against the [principles](principles.md) before adding it, especially [principle 13](principles.md#13-remove-obsolete-behavior). When work ships, update the relevant guide and remove the completed proposal. Before removing a plan, move its unbuilt ideas to [product proposals](upgrades.md). Keep personal data, local measurements containing private evidence, and temporary test output in the ignored `dogfood/` directory.
