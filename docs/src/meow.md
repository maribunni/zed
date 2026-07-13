---
title: Meow Mode - Zed
description: Meow-style selection editing in Zed with NORMAL and INSERT modes.
---

# Meow Mode

_Work in progress. Zed currently implements a focused subset of Meow._

Zed's Meow mode is a first-class modal editing mode with Meow's optional
selection model. It reuses Zed's modal editing infrastructure, but it is not a
keymap layered on Vim or Helix. NORMAL mode starts with a caret and creates a
selection only when a selection command needs one.

The built-in preset follows part of Meow's
[official QWERTY example](https://github.com/meow-edit/meow/blob/96648fa6398222e1376422d01f5249afa2a25680/KEYBINDING_QWERTY.org#L29-L90).
Commands not listed on this page are not part of the current preset.

## Enabling Meow mode {#enabling-meow-mode}

Open the Settings Editor with {#kb zed::OpenSettings}, search for `meow_mode`,
and enable it. You can also run {#action workspace::ToggleMeowMode} from the
command palette.

Or add this to your settings.json:

```json [settings]
{
  "meow_mode": true
}
```

Meow, Vim, and Helix are separate modal editing families. Enabling one through
the Settings Editor or a toggle action disables the other two. If a settings
file enables more than one, Meow takes precedence over Helix, which takes
precedence over Vim.

## Selection model {#selection-model}

Meow NORMAL mode keeps the direction and type of its current selection. It also
keeps a selection history so you can step back through selection changes.

- Lowercase `h`, `j`, `k`, and `l` move a caret. They extend an existing
  expandable character selection. For other selection types, they cancel the
  selection workflow before moving from its active head.
- Uppercase `H`, `J`, `K`, and `L` create or extend an expandable character
  selection.
- `w` and `W` mark the word or symbol under the active head, and do nothing
  when the head is not on one. `e`, `E`, `b`, and `B` select to the end of the
  next or the start of the previous word or symbol.
- `x` selects a logical line without its newline. Repeating `x` expands the
  selection by another logical line in its current direction.
- After `e`, `E`, `b`, `B`, or `x`, digits expand the selection by that many
  additional targets in its current direction. `0` means ten. Numbered hints
  temporarily show up to 30 reachable targets in the visible editor; `z`
  restores the whole pre-expansion selection in one step.

- `;` reverses the selection without adding history. `z` restores the previous
  selection, including its direction and type. `g` collapses the selection at
  its active head and clears its history.

Boundaries follow the Emacs standard syntax table, which Meow uses by default. A
word is a run of word characters (alphanumerics, `$`, and `%`), so it splits at
`_`, `-`, and punctuation but not inside `camelCase`. A symbol additionally
spans the symbol constituents `_-+*/&|<>=` and the language's extra word
characters, so `W` on `user-full-name` selects all of it. Like Emacs
`forward-word` and `forward-symbol`, the `e`, `E`, `b`, and `B` selections skip
punctuation and never include it.

### Navigation and selection bindings {#navigation-and-selection-bindings}

| Key          | Action                          | Behavior                                      |
| ------------ | ------------------------------- | --------------------------------------------- |
| `h`          | {#action meow::Left}            | Move or extend left                           |
| `j`          | {#action meow::Next}            | Move or extend to the next display line       |
| `k`          | {#action meow::Prev}            | Move or extend to the previous display line   |
| `l`          | {#action meow::Right}           | Move or extend right                          |
| `H`          | {#action meow::LeftExpand}      | Create or extend a character selection left   |
| `J`          | {#action meow::NextExpand}      | Create or extend to the next display line     |
| `K`          | {#action meow::PrevExpand}      | Create or extend to the previous display line |
| `L`          | {#action meow::RightExpand}     | Create or extend a character selection right  |
| `w`          | {#action meow::MarkWord}        | Mark the current word                         |
| `W`          | {#action meow::MarkSymbol}      | Mark the current symbol                       |
| `e`          | {#action meow::NextWord}        | Select forward by word                        |
| `E`          | {#action meow::NextSymbol}      | Select forward by symbol                      |
| `b`          | {#action meow::BackWord}        | Select backward by word                       |
| `1`–`9`, `0` | {#action meow::Expand}          | Expand by the numbered target (`0` means ten) |
| `B`          | {#action meow::BackSymbol}      | Select backward by symbol                     |
| `x`          | {#action meow::Line}            | Select or expand by logical line              |
| `;`          | {#action meow::Reverse}         | Reverse the active selection                  |
| `g`          | {#action meow::CancelSelection} | Cancel the selection and its history          |
| `z`          | {#action meow::PopSelection}    | Restore the previous selection                |

## Editing {#editing}

Meow editing commands operate at the active head or on the optional selection.
Successful edit and clipboard commands finish the current selection workflow.

| Key      | Action                         | Behavior                                                        |
| -------- | ------------------------------ | --------------------------------------------------------------- |
| `i`      | {#action meow::Insert}         | Enter INSERT at the selection start                             |
| `a`      | {#action meow::Append}         | Enter INSERT at the selection end                               |
| `c`      | {#action meow::Change}         | Delete the selection, or one forward grapheme, and enter INSERT |
| `I`      | {#action meow::OpenAbove}      | Open a logical line above and enter INSERT                      |
| `A`      | {#action meow::OpenBelow}      | Open a logical line below and enter INSERT                      |
| `d`      | {#action meow::Delete}         | Delete one forward grapheme at the active head                  |
| `D`      | {#action meow::BackwardDelete} | Delete one backward grapheme at the active head                 |
| `s`      | {#action meow::Kill}           | Cut the selection, or kill to the end of the line               |
| `y`      | {#action meow::Save}           | Copy and deactivate the selection                               |
| `p`      | {#action meow::Yank}           | Insert clipboard text at the active head                        |
| `r`      | {#action meow::Replace}        | Replace the selection with clipboard text                       |
| `u`      | {#action meow::Undo}           | Cancel the selection workflow and undo                          |
| `Escape` | {#action meow::InsertExit}     | Leave INSERT                                                    |

With no selection, `i` and `a` enter INSERT at the same position. After `c`,
leaving INSERT selects non-empty replacement text as a transient selection.
`I` and `A` leave a caret when you exit INSERT.

`d` and `D` always delete one grapheme and never delete the whole selection.
For a forward line selection, `s` and `y` include its newline. `p` inserts at
the active head instead of replacing selected text. `r` requires a selection
and removes trailing newlines from clipboard text before replacing it.

In NORMAL mode, `Escape` runs {#action meow::Ignore} and is intentionally inert
when no menu or other overlay handles it. In INSERT, `Escape` runs
{#action meow::InsertExit}.

## Key binding contexts {#key-binding-contexts}

Meow adds its own contexts to an editor:

| Context               | Meaning                               |
| --------------------- | ------------------------------------- |
| `MeowControl`         | Meow NORMAL bindings can take control |
| `meow_mode == normal` | Meow NORMAL mode                      |
| `meow_mode == insert` | Meow INSERT mode                      |

Meow does not export `VimControl` or a `vim_mode` value. Use its contexts when
adding bindings to your `keymap.json`:

```json [keymap]
[
  {
    "context": "MeowControl && meow_mode == normal && !menu",
    "bindings": {
      "q": "meow::CancelSelection"
    }
  }
]
```

The Keymap Editor lists built-in Meow bindings in a separate Meow category.

## Current limitations {#current-limitations}

- Unsupported commands from the official QWERTY example have no Meow binding.
- MOTION, KEYPAD, and BEACON states are not implemented.
- Find and till, blocks, joins, things, visit and search commands, and
  syntax-aware Meow boundaries are not implemented.
- Meow currently uses the system clipboard. It does not have a full kill ring,
  fallback commands, repeat, replace-pop, or Meow macro behavior.
- When Meow takes control of an editor with multiple selections, it keeps only
  the newest selection. A single mouse selection remains available as an
  untyped selection, but incompatible movement cancels it.
- Alternate layout presets, dedicated theme settings, and a built-in
  cheatsheet or tutor are not implemented. You can customize the QWERTY preset
  through your `keymap.json`.

For Meow's complete behavior, see the
[official Meow repository](https://github.com/meow-edit/meow).
