---
title: Helix Mode - Zed
description: Helix-style keybindings and selection-first modal editing in Zed.
---

# Helix Mode

_Work in progress. Not all Helix keybindings are implemented yet._

Zed's Helix mode is an emulation layer that brings Helix-style keybindings and
modal editing to Zed. It reuses Zed's modal editing infrastructure and parts of
the [Vim implementation](./vim.md), but `helix_mode` and `vim_mode` are separate
settings. Enabling one through the Settings Editor or its toggle action disables
the other modal editing families.

For a guide on Vim-related features that are also available in Helix mode, please refer to our [Vim mode documentation](./vim.md).

To check the current status of Helix mode, or to request a missing Helix feature, see the ["Are we Helix yet?" discussion](https://github.com/zed-industries/zed/discussions/33580).

For a detailed list of Helix's default keybindings, please visit the [official Helix documentation](https://docs.helix-editor.com/keymap.html).

## Core differences

Any text object that works with `m i` or `m a` also works with `]` and `[`, so for example `] (` selects the next pair of parentheses after the cursor.
