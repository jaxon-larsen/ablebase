# Direction principles

Standing direction for Ablebase. Distilled from product guidance on 2026-12-03. Follow these when changing scoring, matching, packing, settings, or the Desktop/CLI contract. Later guidance in this file wins over older plan text that still talks about Skillsbase engine parity.

## 1. Generalize to many resume types

Ablebase is a general evidence library and resume builder. Do not optimize for reproducing how Skillsbase used to build a resume.

**Why:** Optimizing for “the same resume Skillsbase used to emit” fights easy generalization to other fields and resume types.

**This means:** Byte-for-byte old-library parity, precision skill tie-breaks, and fill-order tuning aimed at Skillsbase output are not goals. Keep flexible mechanisms; put field-specific knowledge in presets and library data.

## 2. Domain knowledge lives in data, not special-case code

Aliases, match flags, headings, and other field knowledge belong on skill entries, library settings, and presets (for example a tech-starter preset). The engine should stay general.

**Why:** Hardcoded term lists and matcher patches are unmaintainable, and a wrong match should not require a code change.

**This means:** Drop per-term engine rules for tokens like `go` / `ai` / `r` / `c`. Keep simple word-boundary matching. Ambiguity lives in skill data (`aliases`, optional flags such as `case_sensitive`) plus user confirmation. Seed other fields with other presets later (public vocabularies only after a license check).

## 3. Prefer simplification over more machinery

Before adding behavior, ask what could be drastically simplified in the app — not just in a given diff. Do not add unmaintainable junk.

**Why:** Overdesigned scoring and one-off rules make the product harder to generalize and to trust.

**This means:** Do not start an ILP packer rewrite, LLM job-description rewriting, soft-role resurrection, larger embedding models before a quality harness exists, or new matcher special cases “just in case.” Land real product bugs; do not expand nostalgia tests.

## 4. Match lexically; a person (or Accept-all) decides

Matching is lexical (vocabulary plus flags) and proposes a skill set. A person or Accept-all fixes it at confirm, and pack uses the confirmed set. Opt-in embeddings rank bullets and evidence only after confirm. Explicit model preparation handles downloads. A build with semantic ranking enabled falls back to lexical ranking with a warning if its local model fails. Build is match → confirm → pack, on one path both UIs call.

**Why:** A small embedding model can't reliably tell apart senses of a short word like “Go,” so it shouldn't decide skill identity. Fixing a wrong match by hand is cheaper and easier to maintain than engine rules that try to make it right.

**This means:** No embedding scores decide the match proposal, and no per-term special cases. Bots use the same explicit Accept-all (`--accept-matches` or equivalent) and fix things with `selection.patch` afterward. Lexical ranking is the default. Missing embeddings produce a visible fallback warning when semantic ranking is enabled.

## 5. Desktop and CLI share one contract

Design every API as if strangers will call it tomorrow. Both UIs call match, present the same proposal, and send confirmed ids into pack.

**Why:** Desktop-only shortcuts and CLI-only auto-accept produce different resumes and unteachable automation.

**This means:** No Desktop-only scoring, no CLI-only accept semantics the GUI lacks. Accept-all is first-class and identical in both. Docs and TypeScript types describe one contract.

## 6. Everything Desktop can tune, the CLI can do non-interactively

If a person can adjust a resume in the Desktop app, a bot must be able to do the same through the CLI, without a GUI.

**Why:** Resumes will be imperfect and need tuning, and apply bots have to make those edits. If bots cannot edit resumes, that is a product gap to fix.

**This means:** Picking or swapping bullets, adding or removing skills, confirming a match proposal, per-build overrides (for example education graduation month), reordering sections, editing library entries, and rebuilding from a saved selection must all work through the JSON/CLI API.

## 7. Fail loudly; never silently mutate or invent fit

Do not quietly rewrite libraries, skip inputs, or pretend a tailored ranking or an embedding run happened when it did not.

**Why:** Silent fallbacks and silent settings rewrites make results differ across machines and hide bugs.

**This means:** `settings.get` does not rewrite on read (migrate once on open, or surface a dirty/migration state). Do not silently skip empty job listings. If semantic ranking is enabled and embeddings cannot load for a tailored build, warn and continue with the same fallback in Desktop and CLI. Do not invent a tailored rank when lexical fit is near zero.

## 8. Absolute scores and a lexical fit gate

Evidence scores stay on an absolute scale. When lexical fit is near zero, pack with general-mode priorities instead of inventing a tailored ranking.

**Why:** Relative (per-job max) scores force a winner even on irrelevant postings.

**This means:** Keep the absolute-scale fit gate. Aliases and vocabulary expansion run before the fit check. Embeddings never decide general-vs-tailored, and they never promote a score past the absolute floor/cap.

## 9. Keep library facts, application selection, and layout apart

The library stores reusable facts. Application logic chooses and packs evidence for a job. Layout decides how a resume looks on paper.

**Why:** Mixing these layers produces guessed GPA scales, density formulas in the scorer, and filler word lists as Rust constants.

**This means:** Store GPA as the user entered it; any “ / 4.0” formatting belongs to presentation. Skill count bounds and section titles are layout settings. Filler and alias lists are settings or presets, not engine constants.

## 10. Personal data stays out of the repo, inside the project folder

Dogfood libraries, real job descriptions, and before-snapshots stay local and gitignored. The repo ships mechanisms and synthetic fixtures only.

**Why:** Personal resume text and contact details must not land in commits, and they should not sit loose next to the checkout.

**This means:** Put snapshots under gitignored `dogfood/` in the Ablebase project (for example `dogfood/before/`), not straight in `C:\Users\Jaxon\coding\`. Never commit personal job names, skill denylists, graduation months, or machine-local paths into source, presets, demo fixtures, or CI goldens.

## 11. Do not invent wording or seed skills without evidence

Ablebase prints verified library evidence only. Private notes are commentary, not resume text.

**Why:** Invented bullets, titles, or unearned skills break the evidence-only promise.

**This means:** Do not seed skills that lack library evidence. Do not print private notes. Awards and certifications print bullets only when those bullets are selected. An LLM that rewrites job text or resume wording is out of scope.

## 12. The release bar is quality, not parity — and tuning is expected

v0.1 is ready when dogfood builds on real postings are at least as good as Skillsbase, judged by a person, not by byte-for-byte match to old output. Resumes will still be imperfect and need tuning.

**Why:** A useful cutover is output quality on real applications, not a frozen Skillsbase clone.

**This means:** Tune on the local dogfood library through the shared confirm-and-edit path, not by patching the engine for one posting. Ship when that path is trusted, not when a golden file matches an old PDF.

## 13. Pre-release: tear out bad designs instead of carrying legacy shims

Ablebase is unreleased. Do not keep legacy model fallbacks, compatibility aliases, dual code paths, or protocol/settings shims just to preserve pre-release APIs or old configurations. Only user library data migrations are preserved.

**Why:** Supporting discarded designs and legacy fallbacks while building the product adds bloat, hides bugs, and slows iteration. Backward compatibility for external callers starts after release.

**This means:** Replace old engines, models, settings fields, and UI/API paths directly when a better design wins. Keep SQLite migrations only as needed to retain existing user evidence and drafts; delete legacy model IDs, compatibility branches, and unused knobs cleanly.
