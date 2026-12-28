# 2026-12-28 — Interface languages

The window can be shown in another language than English. The first one is Simplified Chinese.

## Added

- **Preferences → Interface → Language**: Match System (the default), English or 简体中文. The window, its menus and Preferences
  change at once, without a restart.
- **Simplified Chinese**, for the whole window: the settings, the menus, the messages of the engine, and the names a
  screen reader reads. It starts from the translation offered in
  [pull request 58](https://github.com/juansebsol/re-pixel/pull/58) and storytold/craft-i18n pull request 1078. The new and
  changed texts were written with AI help. **Nobody who reads Chinese has checked it yet.**
- **`cargo xtask texts`** lists, for each language, the texts without a translation and the translations nothing uses.
- **[translations.md](../translations.md)**: how to correct a translation, add a language or add a text.

## How it works

- The translations are in `crates/ui-egui/locales/` and compiled in, so every build has them
  ([decision 0009](../decisions/0009-translations-in-this-repository.md)).
- Sentences that were joined from translated pieces ("Enhancing" + name + "tile" + …) are now whole sentences with places for
  their values, so each language can order them its own way. Counts have the forms each language needs.
- The engine's messages stay in English, which the command line and automation read. The window translates the ones it knows
  and shows any other in English.
- Chinese, Japanese and Korean share characters that each writes in its own shape. A chosen Chinese interface picks the
  Chinese shapes.
- A screen reader now hears the split divider's name in the interface's language.

## Not changed

- The English interface reads as before.
- `repixel-cli` answers in English.

## Tests

- In the window: Chinese is chosen in Preferences and applied, the window and the framework's own buttons change, and
  English is chosen again.
- Every row of every translation file can be used.
- The engine's refusals are known to the interface, and an unknown message is shown as it is.

## Not tested

- Windows and Linux.
- A language with much longer words than English, and one read from right to left. Neither is offered.
