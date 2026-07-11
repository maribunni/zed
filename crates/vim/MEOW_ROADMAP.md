# Meow implementation roadmap

Zed's first Meow slice provides distinct NORMAL and INSERT modes, optional
typed selections with history, and a supported subset of the official QWERTY
example. It uses Zed's editor, anchor, clipboard, and modal infrastructure
without translating Meow commands into Vim operators.

The current boundary mapping is intentionally provisional: Meow word maps to
Zed `Object::Subword`, Meow symbol maps to Zed `Object::Word`, and both use
`ignore_punctuation: false`. Syntax-aware Meow boundary parity belongs in phase 2.

Each phase should include focused GPUI tests for its selection direction,
history behavior, boundary failures, and interactions with INSERT. New commands
remain unbound until their behavior is implemented and tested.

## Phase 1: Numeric expansion and numbered overlays

- Add numeric input state that expands the next supported selection command.
- Render numbered selection targets with Zed's navigation overlay primitives.
- Keep count cancellation and selection-history restoration deterministic.

## Phase 2: Find/till, blocks, joins, things, visit/search, and syntax-aware boundaries

- Add Meow find and till, block selection, join, thing, visit, and search
  commands.
- Replace the provisional word and symbol mapping where Meow semantics require
  different punctuation or syntax behavior.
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
