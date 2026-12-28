# 2026-12-27 — Choose the graphics card the models run on

[GitHub issue #50](https://github.com/juansebsol/re-pixel/issues/50) and
[request 1](../community-requests.md#1-choose-which-graphics-card-runs-the-models): on a computer with several graphics
cards the graphics library picked one, and nothing in RePixel could change that.

## Added

- **Preferences → Models → Graphics card:** Automatic or one of the computer's cards, by name. It shows where there is more
  than one card. Reset Section goes back to Automatic.
- **`repixel-cli models card`** lists the cards; `models card NAME` chooses one, by its name or a part only it has;
  `models card --automatic` goes back.
- **Commands** `models.card`, `models.set_card` and `models.reset_card`, which both of them use.

## How it works

- Automatic is the default and is what ran before: Burn's own choice.
- A chosen card is used by every model that runs on the graphics card. Fine detail's and Dust's memory check reads that
  card's memory.
- The card is tried when it is chosen. One that does not answer is refused, and the choice before stays.
- Models in memory are let go of on a change, so the next picture loads its model on the new card. No restart is needed.
- The choice cannot change while a picture is being enhanced or a model is downloading.
- What is remembered is the card, not its number in the list, which changes when a card is added or removed: its PCI ids,
  its place on the bus and its name. It is kept in `graphics-card.json` in the default models folder, so the app and
  `repixel-cli` share it.
- When the chosen card is not in the computer, RePixel says so and uses Automatic. It uses the card again when it starts
  with it there.
- The cards are listed from the graphics drivers without opening any of them, and only when Preferences opens, the command
  asks, or a chosen card has to be found at the start.

## Tests

- Cards are numbered as Burn opens them, with software cards left out and a card listed by two drivers offered once.
- A remembered card is found after the order changes, in another slot, and beside a second one of its make; one taken out
  is not found.
- The command line keeps a choice for the next run, says when the card is gone, and finds it again.
- Preferences says that the chosen card is gone, and goes back to Automatic by keyboard.

## Checked on a Mac

- Colorize and Fine detail run on the chosen card alone: with the graphics library's default card made unusable, Automatic
  fails and both models still finish on the chosen card.
- Fine detail's result can differ slightly from run to run, on Automatic and on a chosen card alike, and both gave the same
  files in some runs. Burn picks its methods by timing them, and in a run that differed it had picked other ones.
- The Models page with two cards, and with a chosen card that is gone, using the debug switch in
  [development.md](../development.md).

## Limits

- It does not split a picture over several cards, and does not change the card that draws the window.
- Two cards of the same make on a system that reports no place on the bus are told apart by their order only.

## Not verified

- A computer with two cards: this was written on a Mac with one.
- Windows and Linux.
