# Translations

RePixel's interface is written in English and shown in the language chosen in Preferences → Interface → **Language**:
Match System (the default), English, or one of the languages below. A text without a translation shows in English.
`repixel-cli` and automation always answer in English.

| Language | Folder | Offered | Checked by someone who reads it |
|---|---|---|---|
| Simplified Chinese | `zh-hans` | yes, since 0.7.0 | not yet; corrections are welcome |

## Where the texts are

Each language is a folder in [`crates/ui-egui/locales/`](../crates/ui-egui/locales/) with two files, both compiled into the app:

- `repixel.tsv`: RePixel's own texts.
- `common.tsv`: the words every Craft app shares ("Cancel", "Open", "Zoom In"), copied from
  [storytold/craft-i18n](https://github.com/storytold/craft-i18n). Do not edit it here. To update it, copy the newer file and
  note its commit in [ATTRIBUTION.md](../ATTRIBUTION.md).

A text is looked up in `repixel.tsv` first, then in `common.tsv`. Why they are kept here:
[decision 0009](decisions/0009-translations-in-this-repository.md).

## Correct a translation

Change the third column of its row in `repixel.tsv`. The columns are separated by tabs: a context (usually empty), the
English text and the translation.

- Keep every `{name}` and `{}`: a value goes there. Put it where the sentence needs it.
- Keep a "…" at the end.
- `\n` is a line break.
- A row that starts with `@plural` is a count. Its English has two forms, separated by `|`. The translation has as many as
  the language needs: one in Chinese.
- Write from the meaning of the English. Never copy from another product.

## Add a language

1. Copy `common.tsv` for the language from craft-i18n into a new folder, and start a `repixel.tsv` beside it.
2. Add the folder to `CATALOGS` in [`tr.rs`](../crates/ui-egui/src/tr.rs).
3. Run `cargo xtask texts` to see what is missing, and translate it.
4. Add its code to `OFFERED` in `tr.rs`, which puts it in Preferences, once it is almost complete and someone who reads the
   language has checked it in the app. Taking a code out of `OFFERED` hides the language again.

## Add or change a text in the code

- Use a method of `Tr`: `t` for a plain text, `with` for one value (`{}`), `fill` for several (`{name}`) and `count` for a
  number of things.
- Write whole sentences. Never join translated pieces: other languages order them differently.
- What the engine says is English, for the command line and automation too. A message with a value in it also needs its
  sentence in `MESSAGES` in [`messages.rs`](../crates/ui-egui/src/messages.rs), or it shows in English.
- Add the English only. `cargo xtask texts` lists what each language is missing. A missing translation never fails a check.
