# Meow implementation roadmap

Zed's first Meow slice provides distinct NORMAL and INSERT modes, optional
typed selections with history, and a supported subset of the official QWERTY
example. It uses Zed's editor, anchor, clipboard, and modal infrastructure
without translating Meow commands into Vim operators.

Word and symbol boundaries follow the Emacs standard syntax table: a word is a
run of word-syntax characters (alphanumerics, `$`, `%`), a symbol additionally
spans the symbol constituents `_-+*/&|<>=` plus Zed's language-aware word
characters, and the word and symbol motions skip punctuation like Emacs
`forward-word` and `forward-symbol`. Per-language `word_characters` stand in
for major-mode syntax tables.

Each phase should include focused GPUI tests for its selection direction,
history behavior, boundary failures, and interactions with INSERT. New commands
remain unbound until their behavior is implemented and tested.

## Phase 1: Numeric expansion and numbered overlays (complete)

- Digits expand the active word, symbol, or line selection in its current
  direction, with `0` selecting the tenth target.
- Up to 30 numbered targets use Zed's navigation overlay primitives.
- Timed hint removal and selection-history restoration are deterministic.

## Phase 2: Find/till, blocks, joins, things, visit/search, and syntax-aware boundaries

- Add Meow find and till, block selection, join, thing, visit, and search
  commands.
- Push the marked word or symbol into search state and highlight its other
  occurrences, as `meow-mark-word` and `meow-mark-symbol` do once search
  exists.
- Preserve optional-selection history across successful selectors and leave
  state unchanged when no target exists.

## Phase 3: Full kill-ring, fallback, repeat, replace-pop, and macro parity

- Introduce a Meow-compatible kill ring instead of treating the system
  clipboard as the complete kill history.
- Add command fallback, repeat, replace-pop, and macro recording and replay.
- Define clipboard synchronization without losing kill-ring ordering.

## Phase 4: MOTION state

- Add a distinct MOTION state, context value, indicator behavior, actions, and
  default bindings.
- Keep MOTION transitions separate from Vim operator and NORMAL state.

## Phase 5: KEYPAD translation and leader dispatch

- Add KEYPAD translation with explicit entry, cancellation, and nested dispatch
  behavior.
- Route leader commands through Meow actions without enabling Vim's command
  interceptor.

## Phase 6: Secondary selections and BEACON batch editing

- Preserve and operate on secondary selections instead of collapsing to the
  newest selection.
- Add BEACON target creation, cancellation, and batch edit behavior.
- Define selection history for primary and secondary selections as one atomic
  workflow.

## Phase 7: Alternate layouts, configuration, theming, cheatsheet/tutor, and richer multi-selection integration

- Add alternate layout presets and user configuration for Meow-specific
  behavior.
- Add dedicated theme surfaces plus a discoverable cheatsheet and tutor.
- Integrate Meow selections with Zed's broader multi-selection workflows while
  retaining Meow direction and selection metadata.
