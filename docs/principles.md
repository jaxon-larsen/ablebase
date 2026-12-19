# Product and engineering principles

Use these decisions when changing matching, scoring, packing, settings, storage, or the Desktop and CLI contract. See the [documentation index](README.md) for the current behavior and open proposals.

## 1. Build for many kinds of résumés

Keep the engine general. Individual project preferences, job-search strategy, and decisions about what to submit belong to the person or their companion tools. Make reusable choices available through templates, library settings, presets, and explicit options.

## 2. Put domain knowledge in data

Store aliases, skill flags, vocabulary, and headings with the library or preset. Use one word-boundary matcher. Resolve ambiguous names with flags and skill confirmation. Check licenses before adding public vocabularies.

## 3. Prefer the simplest design that solves the problem

Fix observed problems first. Require a quality benchmark before expanding the model set or replacing the packer. Avoid per-term patches, parallel engines, and automatic rewriting of job descriptions or evidence.

## 4. Confirm the skill set before ranking

Lexical matching proposes skills. A person or an explicit acceptance command confirms the set. An empty confirmation is meaningful. Model preparation is explicit. Optional local reranking applies to evidence after confirmation. A model failure leaves lexical ranking in place and produces a visible warning.

## 5. Share one contract across Desktop and CLI

Both clients use the same proposal, confirmation semantics, packing rules, draft editor, and exporters. Keep the JSON reference, TypeScript types, and tests in sync with that contract.

## 6. Make editing available to automation

Any résumé adjustment available in Desktop should be possible non-interactively. Cover skill selection, evidence placement, ordering, per-draft display changes, library edits, and rebuilding saved drafts.

## 7. Make failures visible

Reject invalid requests before saving partial changes. Report skipped listings, invalid stored settings, missing references, and unavailable models. Reading settings must not rewrite the library. Keep migrations explicit and report repairs that could not run.

## 8. Preserve an absolute lexical fit gate

Resolve aliases before measuring fit. A weak match should fall back to general priorities while retaining the confirmed skill constraints. Keep evidence scores on an absolute scale. Optional semantic scoring cannot decide whether a job fits.

## 9. Separate facts, selection, and presentation

Store library facts as entered. The selection records what belongs on a particular résumé. Presentation controls wording, display fields, and layout. For example, retain the supplied GPA text and let the draft control its visibility.

A saved draft keeps its choices on remeasurement. Adding evidence or rebuilding automatic choices requires an explicit request. Keep placement and visibility independent. Export the saved draft offline by default. Check links when requested.

## 10. Keep private data out of version control

Use synthetic fixtures for tests and documentation. Keep local libraries, real job descriptions, and snapshots under ignored `dogfood/` inside this checkout. Save reusable plans and recommendations in [docs/](README.md) without personal details or machine-specific paths.

## 11. Use verified evidence

Never invent résumé text or seed unearned skills. Private notes stay out of résumé output. Use selected bullets for printable details about awards and certifications.

## 12. Judge quality on representative work

Review real applications privately and cover repeatable failures with synthetic examples. Check relevance, editing effort, fit, and exported output. Keep manual tuning available without optimizing for one person's historical PDF.

## 13. Remove obsolete behavior

A release does not create a requirement to preserve obsolete interfaces. When replacing a command, model, setting, or implementation, remove the superseded path, its unused options, and its documentation. Update callers and tests together. Do not add compatibility aliases, silent fallbacks, or parallel implementations solely to keep old behavior working.

Preserve user evidence and saved drafts with focused data migrations. Test that existing data survives the transition. If a migration cannot complete safely, report what needs attention.

## Review checklist

Use this list before treating a change as complete.

- Generality: defaults and fixtures stay useful for many kinds of résumés. Personal preferences belong in library data, presets, or explicit options.
- Reversible editing: draft changes can be previewed, discarded, or undone without rewriting shared library facts unless the caller confirms a library edit.
- Desktop/CLI consistency: the same operation, confirmation, and failure behavior is available in both clients and covered by the shared contract tests.
- Obsolete behavior: superseded commands, settings, tests, and docs are removed together. Do not leave a silent fallback or compatibility alias for the old path.
