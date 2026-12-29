# 0009 Translations are kept in this repository, in craft-i18n's format

Date: 2026-12-28. Status: proposed (accepted when the repository owner merges it).

## Context

The interface was in English only. It was already looked up through the Craft library's translator (`craft::i18n`), but with
no translations behind it.

The Craft apps keep their translations in one shared repository, storytold/craft-i18n, and shared rule 16 asks for that.
Each app pins one commit of it, and its build script reads the files from a checkout beside the app. For RePixel this has
three problems:
- RePixel is an independent project, so every correction to its own texts would wait for a review in a repository its owner
  cannot merge to.
- Every build that should have translations would need the checkout: CI, the package builds, and the Mac release, which is
  built by hand. A build without it would silently be in English only.
- The text and its translation could not change together in one pull request.

## Decision

1. **Craft's translator is used as it is.** Lookups, plurals, language matching and the framework's own widgets all go
   through `craft::i18n`. RePixel has no translation library of its own.
2. **The files are in this repository**, in craft-i18n's format and layout: `common.tsv`, an unchanged copy of the words the
   Craft apps share, and `repixel.tsv`, RePixel's own. They are compiled in with `include_str!`, so there is no build script
   and no checkout.
3. **A language is offered once it is almost complete and checked by someone who reads it.** `OFFERED` in `tr.rs` decides
   it, separately from whether its files are there.
4. **Missing translations are reported, never enforced**, as rule 16 asks: `cargo xtask texts` lists them.
5. **The engine stays in English.** The command line and automation read its messages. The interface translates the ones it
   knows (`messages.rs`) and shows any other as it is.

This departs from rule 16 in one point: translations are added here, not in storytold/craft-i18n.

## Consequences

- Every build has every translation.
- `common.tsv` has to be copied again to get newer shared words.
- An engine message that is reworded shows in English until `messages.rs` follows. A test covers the engine's refusals.
- If RePixel moves to Storytold, the `repixel.tsv` files can move to craft-i18n unchanged.
