use crate::{Vim, state::Mode};
use editor::{
    Anchor, Bias, DisplayPoint, Editor, NavigationOverlayKey, NavigationOverlayLabel,
    NavigationTargetOverlay, SelectionEffects,
    actions::{NewlineAbove, NewlineBelow, Undo as EditorUndo},
    display_map::{DisplayRow, DisplaySnapshot, ToDisplayPoint},
    movement,
};
use gpui::{Action, App, ClipboardItem, Context, Hsla, Window, actions, px};
use language::{CharClassifier, CharKind, Point, Selection, SelectionGoal};
use multi_buffer::{MultiBufferOffset, MultiBufferSnapshot};
use schemars::JsonSchema;
use serde::Deserialize;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use theme::ActiveTheme as _;

actions!(
    meow,
    [
        /// Moves the active head left.
        Left,
        /// Moves the active head right.
        Right,
        /// Moves the active head to the next display line.
        Next,
        /// Moves the active head to the previous display line.
        Prev,
        /// Creates or extends a character selection to the left.
        LeftExpand,
        /// Creates or extends a character selection to the right.
        RightExpand,
        /// Creates or extends a character selection to the next display line.
        NextExpand,
        /// Creates or extends a character selection to the previous display line.
        PrevExpand,
        /// Selects the subword at the active head.
        MarkWord,
        /// Selects the word at the active head.
        MarkSymbol,
        /// Selects or extends to the end of the next subword.
        NextWord,
        /// Selects or extends to the end of the next word.
        NextSymbol,
        /// Selects or extends backward to the start of the previous subword.
        BackWord,
        /// Selects or extends backward to the start of the previous word.
        BackSymbol,
        /// Selects or expands by logical lines.
        Line,
        /// Reverses the active selection.
        Reverse,
        /// Cancels the active selection and its history.
        CancelSelection,
        /// Restores the previous selection.
        PopSelection,
        /// Leaves the current Meow state unchanged.
        Ignore,
        /// Inserts at the start of the selection.
        Insert,
        /// Inserts at the end of the selection.
        Append,
        /// Changes the selection or the next grapheme.
        Change,
        /// Opens a logical line above and enters insert mode.
        OpenAbove,
        /// Opens a logical line below and enters insert mode.
        OpenBelow,
        /// Leaves Meow insert mode.
        InsertExit,
        /// Deletes one grapheme at the active head.
        Delete,
        /// Deletes one grapheme before the active head.
        BackwardDelete,
        /// Cuts the selection or kills to the end of the line.
        Kill,
        /// Copies and deactivates the selection.
        Save,
        /// Inserts clipboard text at the active head.
        Yank,
        /// Replaces the selection with clipboard text.
        Replace,
        /// Cancels the selection workflow and undoes the latest edit.
        Undo,
    ]
);

/// Expands the current numbered Meow selection by the given count.
#[derive(Clone, Deserialize, JsonSchema, PartialEq, Action)]
#[action(namespace = meow)]
pub struct Expand(pub usize);

enum MeowExpansionNavigationOverlay {}

const MEOW_EXPANSION_OVERLAY_KEY: NavigationOverlayKey =
    NavigationOverlayKey::unique::<MeowExpansionNavigationOverlay>();
const MEOW_EXPANSION_HINT_COUNT: usize = 30;
const MEOW_EXPANSION_HINT_DURATION: Duration = Duration::from_secs(1);
static NEXT_MEOW_EXPANSION_OVERLAY_GENERATION: AtomicU64 = AtomicU64::new(1);

pub(crate) const NAMESPACE: &str = "meow";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MeowSelectionKind {
    Char,
    Word,
    Symbol,
    Line,
    Transient,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct MeowSelectionMetadata {
    kind: MeowSelectionKind,
    expandable: bool,
}

#[derive(Clone, Debug)]
struct MeowSelectionSnapshot {
    selection: Selection<Anchor>,
    metadata: Option<MeowSelectionMetadata>,
    expansion: Option<MeowExpansion>,
}

#[derive(Clone, Debug)]
struct MeowTypedSelection {
    selection: Selection<Anchor>,
    metadata: MeowSelectionMetadata,
}

#[derive(Clone, Copy, Debug)]
struct ChangePriorSelection {
    metadata: Option<MeowSelectionMetadata>,
    expansion: Option<MeowExpansion>,
    reversed: bool,
    was_selection: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MeowExpansion {
    Word,
    Symbol,
    Line,
}

impl MeowExpansion {
    fn selection_kind(self) -> MeowSelectionKind {
        match self {
            Self::Word => MeowSelectionKind::Word,
            Self::Symbol => MeowSelectionKind::Symbol,
            Self::Line => MeowSelectionKind::Line,
        }
    }
}

#[derive(Default)]
pub(crate) struct MeowState {
    current: Option<MeowTypedSelection>,
    history: Vec<MeowSelectionSnapshot>,
    expansion: Option<MeowExpansion>,
    expansion_overlay_generation: u64,
    insert_start: Option<Anchor>,
    select_inserted_on_exit: bool,
    change_prior: Option<ChangePriorSelection>,
    changing_selection: bool,
    pub(crate) selection_active: bool,
}

#[derive(Clone, Copy)]
enum MeowDirection {
    Left,
    Right,
    Next,
    Prev,
}

impl Vim {
    pub(crate) fn register_meow(editor: &mut Editor, cx: &mut Context<Self>) {
        Self::action(editor, cx, |vim, _: &Left, window, cx| {
            vim.meow_move(MeowDirection::Left, false, window, cx)
        });
        Self::action(editor, cx, |vim, _: &Right, window, cx| {
            vim.meow_move(MeowDirection::Right, false, window, cx)
        });
        Self::action(editor, cx, |vim, _: &Next, window, cx| {
            vim.meow_move(MeowDirection::Next, false, window, cx)
        });
        Self::action(editor, cx, |vim, _: &Prev, window, cx| {
            vim.meow_move(MeowDirection::Prev, false, window, cx)
        });
        Self::action(editor, cx, |vim, _: &LeftExpand, window, cx| {
            vim.meow_move(MeowDirection::Left, true, window, cx)
        });
        Self::action(editor, cx, |vim, _: &RightExpand, window, cx| {
            vim.meow_move(MeowDirection::Right, true, window, cx)
        });
        Self::action(editor, cx, |vim, _: &NextExpand, window, cx| {
            vim.meow_move(MeowDirection::Next, true, window, cx)
        });
        Self::action(editor, cx, |vim, _: &PrevExpand, window, cx| {
            vim.meow_move(MeowDirection::Prev, true, window, cx)
        });
        Self::action(editor, cx, |vim, _: &MarkWord, window, cx| {
            vim.meow_mark(MeowSelectionKind::Word, window, cx)
        });
        Self::action(editor, cx, |vim, _: &MarkSymbol, window, cx| {
            vim.meow_mark(MeowSelectionKind::Symbol, window, cx)
        });
        Self::action(editor, cx, |vim, _: &NextWord, window, cx| {
            vim.meow_select_word(MeowSelectionKind::Word, true, window, cx)
        });
        Self::action(editor, cx, |vim, _: &NextSymbol, window, cx| {
            vim.meow_select_word(MeowSelectionKind::Symbol, true, window, cx)
        });
        Self::action(editor, cx, |vim, _: &BackWord, window, cx| {
            vim.meow_select_word(MeowSelectionKind::Word, false, window, cx)
        });
        Self::action(editor, cx, |vim, _: &BackSymbol, window, cx| {
            vim.meow_select_word(MeowSelectionKind::Symbol, false, window, cx)
        });
        Self::action(editor, cx, |vim, _: &Line, window, cx| {
            vim.meow_line(window, cx)
        });
        Self::action(editor, cx, |vim, action: &Expand, window, cx| {
            vim.meow_expand(action.0, window, cx)
        });
        Self::action(editor, cx, |vim, _: &Reverse, window, cx| {
            vim.meow_reverse(window, cx)
        });
        Self::action(editor, cx, |vim, _: &CancelSelection, window, cx| {
            vim.meow_cancel_selection(window, cx)
        });
        Self::action(editor, cx, |vim, _: &PopSelection, window, cx| {
            vim.meow_pop_selection(window, cx)
        });
        Self::action(editor, cx, |_, _: &Ignore, _, _| {});
        Self::action(editor, cx, |vim, _: &Insert, window, cx| {
            vim.meow_insert(false, window, cx)
        });
        Self::action(editor, cx, |vim, _: &Append, window, cx| {
            vim.meow_insert(true, window, cx)
        });
        Self::action(editor, cx, |vim, _: &Change, window, cx| {
            vim.meow_change(window, cx)
        });
        Self::action(editor, cx, |vim, _: &OpenAbove, window, cx| {
            vim.meow_open_line(false, window, cx)
        });
        Self::action(editor, cx, |vim, _: &OpenBelow, window, cx| {
            vim.meow_open_line(true, window, cx)
        });
        Self::action(editor, cx, |vim, _: &InsertExit, window, cx| {
            vim.meow_insert_exit(window, cx)
        });
        Self::action(editor, cx, |vim, _: &Delete, window, cx| {
            vim.meow_delete(false, window, cx)
        });
        Self::action(editor, cx, |vim, _: &BackwardDelete, window, cx| {
            vim.meow_delete(true, window, cx)
        });
        Self::action(editor, cx, |vim, _: &Kill, window, cx| {
            vim.meow_kill(window, cx)
        });
        Self::action(editor, cx, |vim, _: &Save, window, cx| {
            vim.meow_save(window, cx)
        });
        Self::action(editor, cx, |vim, _: &Yank, window, cx| {
            vim.meow_yank(window, cx)
        });
        Self::action(editor, cx, |vim, _: &Replace, window, cx| {
            vim.meow_replace(window, cx)
        });
        Self::action(editor, cx, |vim, _: &Undo, window, cx| {
            vim.meow_undo(window, cx)
        });
    }

    fn meow_set_expansion(
        &mut self,
        expansion: Option<MeowExpansion>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.meow.expansion = expansion;
        if expansion.is_some() && self.mode == Mode::MeowNormal {
            self.meow_refresh_expansion_hints(window, cx);
        } else {
            self.meow_clear_expansion_hints(cx);
        }
    }

    pub(crate) fn meow_clear_expansion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.meow_set_expansion(None, window, cx);
    }

    fn meow_clear_expansion_hints(&mut self, cx: &mut Context<Self>) {
        self.meow.expansion_overlay_generation = 0;
        self.update_editor(cx, |_, editor, cx| {
            editor.clear_navigation_overlays(MEOW_EXPANSION_OVERLAY_KEY, cx);
        });
    }

    fn meow_refresh_expansion_hints(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(expansion), Some(current)) = (self.meow.expansion, self.meow.current.as_ref())
        else {
            self.meow_clear_expansion_hints(cx);
            return;
        };
        let selection = current.selection.clone();
        let overlays = self.update_editor(cx, |_, editor, cx| {
            build_meow_expansion_overlays(editor, &selection, expansion, window, cx)
        });
        let Some(overlays) = overlays else {
            self.meow_clear_expansion_hints(cx);
            return;
        };
        if overlays.is_empty() {
            self.meow_clear_expansion_hints(cx);
            return;
        }

        let generation = NEXT_MEOW_EXPANSION_OVERLAY_GENERATION.fetch_add(1, Ordering::Relaxed);
        self.meow.expansion_overlay_generation = generation;
        self.update_editor(cx, |_, editor, cx| {
            editor.set_navigation_overlays(MEOW_EXPANSION_OVERLAY_KEY, overlays, cx);
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(MEOW_EXPANSION_HINT_DURATION)
                .await;
            this.update(cx, |vim, cx| {
                if vim.meow.expansion_overlay_generation == generation {
                    vim.meow.expansion_overlay_generation = 0;
                    vim.update_editor(cx, |_, editor, cx| {
                        editor.clear_navigation_overlays(MEOW_EXPANSION_OVERLAY_KEY, cx);
                    });
                }
            })
            .ok();
        })
        .detach();
    }

    fn meow_expand(&mut self, count: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != Mode::MeowNormal {
            return;
        }
        let Some(selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let (Some(expansion), Some(current)) = (self.meow.expansion, self.meow.current.as_ref())
        else {
            return;
        };
        if current.metadata.kind != expansion.selection_kind()
            || !same_selection(&current.selection, &selection)
        {
            return;
        }

        let count = if count == 0 { 10 } else { count };
        let Some(Some(new_selection)) = self.update_editor(cx, |_, editor, cx| {
            let map = editor.display_snapshot(cx);
            expand_meow_selection(&map, selection.clone(), expansion, count)
        }) else {
            return;
        };

        self.meow_install_selection(
            selection,
            new_selection,
            MeowSelectionMetadata {
                kind: expansion.selection_kind(),
                expandable: true,
            },
            true,
            window,
            cx,
        );
        self.meow_set_expansion(Some(expansion), window, cx);
    }

    pub(crate) fn meow_selections_changed(
        &mut self,
        selection: &Selection<Anchor>,
        is_multicursor: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.meow.selection_active = !anchor_selection_is_empty(selection);
        if self.meow.changing_selection {
            return;
        }
        if is_multicursor
            || self
                .meow
                .current
                .as_ref()
                .is_some_and(|current| !same_selection(&current.selection, selection))
        {
            self.meow.current = None;
            self.meow.history.clear();
            self.meow_set_expansion(None, window, cx);
        }
    }

    fn meow_prepare_selection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Selection<Anchor>> {
        let (selection, count) = self.update_editor(cx, |_, editor, _| {
            (
                editor.selections.newest_anchor().clone(),
                editor.selections.count(),
            )
        })?;

        if count > 1 {
            self.update_editor(cx, |_, editor, cx| {
                editor.change_selections(SelectionEffects::no_scroll(), window, cx, |selections| {
                    selections.select_anchors(vec![selection.clone()])
                });
            });
            self.meow.current = None;
            self.meow.history.clear();
            self.meow_set_expansion(None, window, cx);
        } else if self
            .meow
            .current
            .as_ref()
            .is_some_and(|current| !same_selection(&current.selection, &selection))
        {
            self.meow.current = None;
            self.meow.history.clear();
            self.meow_set_expansion(None, window, cx);
        }
        self.meow.selection_active = !anchor_selection_is_empty(&selection);
        Some(selection)
    }

    fn meow_snapshot(&self, selection: Selection<Anchor>) -> MeowSelectionSnapshot {
        let metadata = self.meow.current.as_ref().and_then(|current| {
            same_selection(&current.selection, &selection).then_some(current.metadata)
        });
        MeowSelectionSnapshot {
            selection,
            metadata,
            expansion: self.meow.expansion,
        }
    }

    fn meow_set_selection(
        &mut self,
        selection: Selection<Anchor>,
        metadata: Option<MeowSelectionMetadata>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.meow.selection_active = !anchor_selection_is_empty(&selection);
        self.meow.current = metadata.map(|metadata| MeowTypedSelection {
            selection: selection.clone(),
            metadata,
        });
        self.meow.changing_selection = true;
        let actual_selection = self.update_editor(cx, |_, editor, cx| {
            editor.change_selections(SelectionEffects::no_scroll(), window, cx, |selections| {
                selections.select_anchors(vec![selection.clone()])
            });
            editor.selections.newest_anchor().clone()
        });
        self.meow.changing_selection = false;
        if let (Some(actual_selection), Some(current)) = (actual_selection, &mut self.meow.current)
        {
            current.selection = actual_selection;
        }
        self.sync_vim_settings(window, cx);
    }

    fn meow_install_selection(
        &mut self,
        previous: Selection<Anchor>,
        selection: Selection<Anchor>,
        metadata: MeowSelectionMetadata,
        push_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if push_history {
            let snapshot = self.meow_snapshot(previous);
            if self
                .meow
                .history
                .last()
                .is_none_or(|current| !same_snapshot(current, &snapshot))
            {
                self.meow.history.push(snapshot);
            }
        }
        self.meow_set_selection(selection, Some(metadata), window, cx);
    }

    fn meow_move(
        &mut self,
        direction: MeowDirection,
        expand: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode != Mode::MeowNormal {
            return;
        }
        let Some(selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let continuing_character_selection = self.meow.current.as_ref().is_some_and(|current| {
            current.metadata.kind == MeowSelectionKind::Char && current.metadata.expandable
        });
        let should_select = expand || continuing_character_selection;
        let push_history = expand;

        let base_selection = if should_select {
            selection.clone()
        } else {
            let mut selection = selection.clone();
            selection.collapse_to(selection.head(), selection.goal);
            self.meow.current = None;
            self.meow.history.clear();
            self.meow_set_expansion(None, window, cx);
            selection
        };

        let Some(new_selection) = self.update_editor(cx, |_, editor, cx| {
            let map = editor.display_snapshot(cx);
            move_selection(editor, &map, base_selection, direction, window, cx)
        }) else {
            return;
        };

        if same_selection(&selection, &new_selection) {
            return;
        }
        if should_select {
            self.meow_install_selection(
                selection,
                new_selection,
                MeowSelectionMetadata {
                    kind: MeowSelectionKind::Char,
                    expandable: true,
                },
                push_history,
                window,
                cx,
            );
        } else {
            let mut new_selection = new_selection;
            let goal = new_selection.goal;
            new_selection.collapse_to(new_selection.head(), goal);
            self.meow_set_selection(new_selection, None, window, cx);
        }
        self.meow_set_expansion(None, window, cx);
    }

    fn meow_mark(&mut self, kind: MeowSelectionKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != Mode::MeowNormal {
            return;
        }
        let Some(selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let Some(Some(new_selection)) = self.update_editor(cx, |_, editor, cx| {
            let map = editor.display_snapshot(cx);
            let display_selection = selection.map(|anchor| anchor.to_display_point(&map));
            let snapshot = map.buffer_snapshot();
            let head = snapshot.point_to_offset(display_selection.head().to_point(&map));
            let bounds = thing_bounds(snapshot, head, kind)?;
            let start = snapshot
                .offset_to_point(bounds.start)
                .to_display_point(&map);
            let end = snapshot.offset_to_point(bounds.end).to_display_point(&map);
            let mut new_selection = display_selection;
            new_selection.set_head_tail(end, start, SelectionGoal::None);
            Some(anchor_selection(&map, new_selection))
        }) else {
            return;
        };
        self.meow_install_selection(
            selection,
            new_selection,
            MeowSelectionMetadata {
                kind,
                expandable: true,
            },
            true,
            window,
            cx,
        );
        self.meow_set_expansion(None, window, cx);
    }

    fn meow_select_word(
        &mut self,
        kind: MeowSelectionKind,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode != Mode::MeowNormal {
            return;
        }
        let Some(selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let kind_matches = self
            .meow
            .current
            .as_ref()
            .is_some_and(|current| current.metadata.kind == kind);
        let continuing = kind_matches
            && self
                .meow
                .current
                .as_ref()
                .is_some_and(|current| current.metadata.expandable);
        let Some(Some(new_selection)) = self.update_editor(cx, |_, editor, cx| {
            let map = editor.display_snapshot(cx);
            let mut display_selection = selection.map(|anchor| anchor.to_display_point(&map));
            if continuing && display_selection.reversed == forward {
                display_selection.reversed = !display_selection.reversed;
            }
            let snapshot = map.buffer_snapshot();
            let head = snapshot.point_to_offset(display_selection.head().to_point(&map));
            let destination = if forward {
                next_thing_end(snapshot, head, kind)?
            } else {
                prev_thing_start(snapshot, head, kind)?
            };
            let new_head = snapshot.offset_to_point(destination).to_display_point(&map);
            if continuing {
                display_selection.set_head(new_head, SelectionGoal::None);
            } else {
                let tail = fix_selection_tail(snapshot, head, destination, kind, forward);
                let tail = snapshot.offset_to_point(tail).to_display_point(&map);
                display_selection.set_head_tail(new_head, tail, SelectionGoal::None);
            }
            Some(anchor_selection(&map, display_selection))
        }) else {
            return;
        };
        // Like Meow's `meow--cancel-selection` in `meow-next-thing`: a selection of a
        // different type doesn't stack onto the history, it replaces it with the caret
        // the new selection started from.
        let mut previous = selection;
        if !kind_matches {
            self.meow.history.clear();
            self.meow.current = None;
            self.meow.expansion = None;
            previous.collapse_to(previous.head(), SelectionGoal::None);
        }
        self.meow_install_selection(
            previous,
            new_selection,
            MeowSelectionMetadata {
                kind,
                expandable: continuing,
            },
            true,
            window,
            cx,
        );
        let expansion = match kind {
            MeowSelectionKind::Word => MeowExpansion::Word,
            MeowSelectionKind::Symbol => MeowExpansion::Symbol,
            _ => return,
        };
        self.meow_set_expansion(Some(expansion), window, cx);
    }

    fn meow_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != Mode::MeowNormal {
            return;
        }
        let Some(selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let continuing = self.meow.current.as_ref().is_some_and(|current| {
            current.metadata.kind == MeowSelectionKind::Line && current.metadata.expandable
        });
        let Some(Some(new_selection)) = self.update_editor(cx, |_, editor, cx| {
            let map = editor.display_snapshot(cx);
            let mut display_selection = selection.map(|anchor| anchor.to_display_point(&map));
            if continuing {
                let head = display_selection.head();
                let new_head = if display_selection.reversed {
                    let line_start = map.prev_line_boundary(head.to_point(&map)).1;
                    if line_start == DisplayPoint::zero() {
                        line_start
                    } else {
                        map.prev_line_boundary(movement::left(&map, line_start).to_point(&map))
                            .1
                    }
                } else {
                    let line_end = map.next_line_boundary(head.to_point(&map)).1;
                    if line_end == map.max_point() {
                        line_end
                    } else {
                        map.next_line_boundary(movement::right(&map, line_end).to_point(&map))
                            .1
                    }
                };
                if new_head == head {
                    return None;
                }
                display_selection.set_head(new_head, SelectionGoal::None);
            } else {
                let head = display_selection.head();
                let start = map.prev_line_boundary(head.to_point(&map)).1;
                let end = map.next_line_boundary(head.to_point(&map)).1;
                display_selection.set_head_tail(end, start, SelectionGoal::None);
            }
            Some(anchor_selection(&map, display_selection))
        }) else {
            return;
        };
        self.meow_install_selection(
            selection,
            new_selection,
            MeowSelectionMetadata {
                kind: MeowSelectionKind::Line,
                expandable: true,
            },
            true,
            window,
            cx,
        );
        self.meow_set_expansion(Some(MeowExpansion::Line), window, cx);
    }

    fn meow_reverse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        if anchor_selection_is_empty(&selection) && self.meow.current.is_none() {
            return;
        }
        let mut reversed = selection;
        reverse_anchor_selection(&mut reversed);
        let metadata = self.meow.current.as_ref().map(|current| current.metadata);
        self.meow_set_selection(reversed, metadata, window, cx);
        let expansion = self.meow.expansion;
        self.meow_set_expansion(expansion, window, cx);
    }

    fn meow_cancel_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        selection.collapse_to(selection.head(), SelectionGoal::None);
        self.meow.current = None;
        self.meow.history.clear();
        self.meow.change_prior = None;
        self.meow_set_selection(selection, None, window, cx);
        self.meow_set_expansion(None, window, cx);
    }

    fn meow_pop_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.meow_prepare_selection(window, cx).is_none() {
            return;
        }
        let Some(previous) = self.meow.history.pop() else {
            return;
        };
        let expansion = previous.expansion;
        self.meow_set_selection(previous.selection, previous.metadata, window, cx);
        self.meow_set_expansion(expansion, window, cx);
    }

    fn meow_insert(&mut self, append: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let position = if anchor_selection_is_empty(&selection) {
            selection.head()
        } else if append {
            selection.end
        } else {
            selection.start
        };
        selection.collapse_to(position, SelectionGoal::None);
        self.meow_set_expansion(None, window, cx);
        self.meow = MeowState::default();
        self.meow_set_selection(selection, None, window, cx);
        self.switch_mode(Mode::Insert, false, window, cx);
    }

    fn meow_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let snapshot = self.meow_snapshot(selection.clone());
        let has_selection = snapshot.metadata.is_some() || !anchor_selection_is_empty(&selection);
        let Some(Some((range, start))) = self.update_editor(cx, |_, editor, cx| {
            if editor.read_only(cx) {
                return None;
            }
            let map = editor.display_snapshot(cx);
            let display_selection = selection.map(|anchor| anchor.to_display_point(&map));
            let range = if has_selection {
                display_selection.start..display_selection.end
            } else {
                let head = display_selection.head();
                let end = movement::right(&map, head);
                (end != head).then_some(head..end)?
            };
            if !display_range_is_editable(&map, &range) {
                return None;
            }
            let anchors = map.buffer_snapshot();
            let start = anchors.anchor_before(range.start.to_point(&map));
            Some((
                start..anchors.anchor_before(range.end.to_point(&map)),
                start,
            ))
        }) else {
            return;
        };

        self.meow.change_prior = Some(ChangePriorSelection {
            metadata: snapshot.metadata,
            expansion: snapshot.expansion,
            reversed: selection.reversed,
            was_selection: has_selection,
        });
        self.meow_set_expansion(None, window, cx);
        self.meow.insert_start = Some(start);
        self.meow.select_inserted_on_exit = true;
        self.meow.current = None;
        self.meow.selection_active = true;
        self.update_editor(cx, |_, editor, cx| {
            editor.change_selections(SelectionEffects::no_scroll(), window, cx, |selections| {
                selections.select_anchor_ranges([range])
            });
        });
        self.switch_mode(Mode::Insert, false, window, cx);
        self.update_editor(cx, |_, editor, cx| editor.insert("", window, cx));
    }

    fn meow_open_line(&mut self, below: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let Some(true) = self.update_editor(cx, |_, editor, cx| {
            if editor.read_only(cx) {
                return false;
            }
            let map = editor.display_snapshot(cx);
            let point = selection.head().to_display_point(&map);
            display_range_is_editable(&map, &(point..point))
        }) else {
            return;
        };
        selection.collapse_to(selection.head(), SelectionGoal::None);
        self.meow_set_expansion(None, window, cx);
        self.meow = MeowState::default();
        self.meow_set_selection(selection, None, window, cx);
        self.switch_mode(Mode::Insert, false, window, cx);
        self.update_editor(cx, |_, editor, cx| {
            if below {
                editor.newline_below(&NewlineBelow, window, cx);
            } else {
                editor.newline_above(&NewlineAbove, window, cx);
            }
        });
    }

    fn meow_insert_exit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode != Mode::Insert {
            return;
        }
        let end = self.update_editor(cx, |_, editor, _| editor.selections.newest_anchor().head());
        let start = self.meow.insert_start.take();
        let select_inserted = self.meow.select_inserted_on_exit;
        self.meow.select_inserted_on_exit = false;
        self.switch_mode(Mode::MeowNormal, false, window, cx);

        let (Some(start), Some(end)) = (start, end) else {
            self.meow.current = None;
            self.meow.selection_active = false;
            self.sync_vim_settings(window, cx);
            return;
        };
        if !select_inserted {
            return;
        }

        let Some((selection, range_is_empty)) = self.update_editor(cx, |_, editor, cx| {
            let snapshot = editor.buffer().read(cx).snapshot(cx);
            let (range_start, range_end) = if start.cmp(&end, &snapshot).is_le() {
                (start, end)
            } else {
                (end, start)
            };
            let mut selection = editor.selections.newest_anchor().clone();
            selection.start = range_start;
            selection.end = range_end;
            selection.reversed = false;
            selection.goal = SelectionGoal::None;
            let empty = anchor_selection_is_empty(&selection);
            (selection, empty)
        }) else {
            return;
        };

        if let Some(prior) = self.meow.change_prior.take() {
            let mut prior_selection = selection.clone();
            if prior.was_selection {
                prior_selection.reversed = prior.reversed;
            } else {
                prior_selection.collapse_to(prior_selection.start, SelectionGoal::None);
            }
            self.meow.history.push(MeowSelectionSnapshot {
                selection: prior_selection,
                metadata: prior.metadata,
                expansion: prior.expansion,
            });
        }

        if range_is_empty {
            let mut caret = selection;
            caret.collapse_to(caret.head(), SelectionGoal::None);
            self.meow_set_selection(caret, None, window, cx);
        } else {
            self.meow_set_selection(
                selection,
                Some(MeowSelectionMetadata {
                    kind: MeowSelectionKind::Transient,
                    expandable: false,
                }),
                window,
                cx,
            );
        }
    }

    fn meow_delete(&mut self, backward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let Some(Some(range)) = self.update_editor(cx, |_, editor, cx| {
            if editor.read_only(cx) {
                return None;
            }
            let map = editor.display_snapshot(cx);
            let head = selection.head().to_display_point(&map);
            let other = if backward {
                movement::left(&map, head)
            } else {
                movement::right(&map, head)
            };
            if other == head {
                return None;
            }
            let (start, end) = if other < head {
                (other, head)
            } else {
                (head, other)
            };
            if !display_range_is_editable(&map, &(start..end)) {
                return None;
            }
            Some(
                map.buffer_snapshot().anchor_before(start.to_point(&map))
                    ..map.buffer_snapshot().anchor_before(end.to_point(&map)),
            )
        }) else {
            return;
        };
        self.meow_replace_range(range, "", window, cx);
    }

    fn meow_kill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let metadata = self.meow.current.as_ref().map(|current| current.metadata);
        let Some(Some((range, text))) = self.update_editor(cx, |_, editor, cx| {
            if editor.read_only(cx) {
                return None;
            }
            let map = editor.display_snapshot(cx);
            let display_selection = selection.map(|anchor| anchor.to_display_point(&map));
            let range = if metadata.is_some_and(|metadata| metadata.kind == MeowSelectionKind::Line)
            {
                let range = selection_range(&map, &display_selection, metadata, true);
                (range.start != range.end).then_some(range)?
            } else if display_selection.is_empty() {
                let head = display_selection.head();
                let mut end = map.next_line_boundary(head.to_point(&map)).1;
                if end == head && end != map.max_point() {
                    end = movement::right(&map, end);
                }
                (end != head).then_some(head..end)?
            } else {
                selection_range(&map, &display_selection, metadata, true)
            };
            if !display_range_is_editable(&map, &range) {
                return None;
            }
            let anchors = map.buffer_snapshot();
            let range = anchors.anchor_before(range.start.to_point(&map))
                ..anchors.anchor_before(range.end.to_point(&map));
            let text = editor
                .buffer()
                .read(cx)
                .snapshot(cx)
                .text_for_range(range.clone())
                .collect::<String>();
            Some((range, text))
        }) else {
            return;
        };
        if text.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.meow_replace_range(range, "", window, cx);
    }

    fn meow_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let metadata = self.meow.current.as_ref().map(|current| current.metadata);
        if anchor_selection_is_empty(&selection)
            && !metadata.is_some_and(|metadata| metadata.kind == MeowSelectionKind::Line)
        {
            return;
        }
        let Some(Some((text, collapse_position))) = self.update_editor(cx, |_, editor, cx| {
            let map = editor.display_snapshot(cx);
            let display_selection = selection.map(|anchor| anchor.to_display_point(&map));
            let range = selection_range(&map, &display_selection, metadata, true);
            let anchors = map.buffer_snapshot();
            let anchor_range = anchors.anchor_before(range.start.to_point(&map))
                ..anchors.anchor_before(range.end.to_point(&map));
            let text = editor
                .buffer()
                .read(cx)
                .snapshot(cx)
                .text_for_range(anchor_range)
                .collect::<String>();
            let collapse_position = if metadata.is_some_and(|metadata| {
                metadata.kind == MeowSelectionKind::Line && !display_selection.reversed
            }) {
                anchors.anchor_before(range.end.to_point(&map))
            } else {
                selection.head()
            };
            Some((text, collapse_position))
        }) else {
            return;
        };
        if text.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let mut collapsed = selection;
        collapsed.collapse_to(collapse_position, SelectionGoal::None);
        self.meow_finish_edit(collapsed, window, cx);
    }

    fn meow_yank(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let Some(text) = clipboard_text(cx) else {
            return;
        };
        let Some(true) = self.update_editor(cx, |_, editor, cx| {
            if editor.read_only(cx) {
                return false;
            }
            let map = editor.display_snapshot(cx);
            let point = selection.head().to_display_point(&map);
            display_range_is_editable(&map, &(point..point))
        }) else {
            return;
        };
        self.meow.current = None;
        self.meow.history.clear();
        self.meow.changing_selection = true;
        let new_selection = self.update_editor(cx, |_, editor, cx| {
            let map = editor.display_snapshot(cx);
            let point = editor.selections.newest_display(&map).head().to_point(&map);
            let end_anchor = editor.buffer().read(cx).snapshot(cx).anchor_after(point);
            editor.transact(window, cx, |editor, _, cx| {
                editor.edit([(point..point, text)], cx);
            });
            let mut new_selection = editor.selections.newest_anchor().clone();
            new_selection.collapse_to(end_anchor, SelectionGoal::None);
            editor.change_selections(SelectionEffects::no_scroll(), window, cx, |selections| {
                selections.select_anchors(vec![new_selection.clone()])
            });
            new_selection
        });
        self.meow.changing_selection = false;
        if let Some(new_selection) = new_selection {
            self.meow_finish_edit(new_selection, window, cx);
        }
    }

    fn meow_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.meow_prepare_selection(window, cx) else {
            return;
        };
        let has_selection = self
            .meow
            .current
            .as_ref()
            .is_some_and(|current| same_selection(&current.selection, &selection))
            || !anchor_selection_is_empty(&selection);
        if !has_selection {
            return;
        }
        let Some(text) = clipboard_text(cx) else {
            return;
        };
        let text = text.trim_end_matches(['\r', '\n']).to_owned();
        if text.is_empty() {
            return;
        }
        let Some(true) = self.update_editor(cx, |_, editor, cx| {
            if editor.read_only(cx) {
                return false;
            }
            let map = editor.display_snapshot(cx);
            let display_selection = selection.map(|anchor| anchor.to_display_point(&map));
            display_range_is_editable(&map, &(display_selection.start..display_selection.end))
        }) else {
            return;
        };
        self.meow_replace_range(selection.range(), &text, window, cx);
    }

    fn meow_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.meow_cancel_selection(window, cx);
        self.update_editor(cx, |_, editor, cx| {
            editor.undo(&EditorUndo, window, cx);
        });
        // Like Emacs undo, the caret follows the undone edit instead of staying put.
        if let Some(mut selection) =
            self.update_editor(cx, |_, editor, _| editor.selections.newest_anchor().clone())
        {
            selection.collapse_to(selection.head(), SelectionGoal::None);
            self.meow_set_selection(selection, None, window, cx);
        }
    }

    fn meow_replace_range(
        &mut self,
        range: std::ops::Range<Anchor>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.update_editor(cx, |_, editor, cx| {
            editor.change_selections(SelectionEffects::no_scroll(), window, cx, |selections| {
                selections.select_anchor_ranges([range])
            });
            editor.insert(text, window, cx);
        });
        self.meow_clear_after_edit(window, cx);
    }

    fn meow_clear_after_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selection =
            self.update_editor(cx, |_, editor, _| editor.selections.newest_anchor().clone());
        if let Some(selection) = selection {
            self.meow_finish_edit(selection, window, cx);
        }
    }

    fn meow_finish_edit(
        &mut self,
        selection: Selection<Anchor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.meow_set_expansion(None, window, cx);
        self.meow = MeowState::default();
        self.meow_set_selection(selection, None, window, cx);
    }
}

pub(crate) fn clear_meow_expansion_overlays(editor: &mut Editor, cx: &mut Context<Editor>) {
    editor.clear_navigation_overlays(MEOW_EXPANSION_OVERLAY_KEY, cx);
}

fn expand_meow_selection(
    map: &DisplaySnapshot,
    selection: Selection<Anchor>,
    expansion: MeowExpansion,
    count: usize,
) -> Option<Selection<Anchor>> {
    let mut selection = selection.map(|anchor| anchor.to_display_point(map));
    let mut head = selection.head();
    let mut moved = false;
    for _ in 0..count {
        let Some(destination) =
            meow_expansion_destination(map, head, expansion, selection.reversed)
        else {
            break;
        };
        if destination == head {
            break;
        }
        head = destination;
        moved = true;
    }
    if !moved {
        return None;
    }
    selection.set_head(head, SelectionGoal::None);
    Some(anchor_selection(map, selection))
}

fn meow_expansion_destination(
    map: &DisplaySnapshot,
    head: DisplayPoint,
    expansion: MeowExpansion,
    backward: bool,
) -> Option<DisplayPoint> {
    match expansion {
        MeowExpansion::Word | MeowExpansion::Symbol => {
            let snapshot = map.buffer_snapshot();
            let offset = snapshot.point_to_offset(head.to_point(map));
            let kind = expansion.selection_kind();
            let destination = if backward {
                prev_thing_start(snapshot, offset, kind)?
            } else {
                next_thing_end(snapshot, offset, kind)?
            };
            Some(snapshot.offset_to_point(destination).to_display_point(map))
        }
        MeowExpansion::Line => {
            if backward {
                let line_start = map.prev_line_boundary(head.to_point(map)).1;
                if line_start == DisplayPoint::zero() {
                    Some(line_start)
                } else {
                    Some(
                        map.prev_line_boundary(movement::left(map, line_start).to_point(map))
                            .1,
                    )
                }
            } else {
                let line_end = map.next_line_boundary(head.to_point(map)).1;
                if line_end == map.max_point() {
                    Some(line_end)
                } else {
                    Some(
                        map.next_line_boundary(movement::right(map, line_end).to_point(map))
                            .1,
                    )
                }
            }
        }
    }
}

fn build_meow_expansion_overlays(
    editor: &Editor,
    selection: &Selection<Anchor>,
    expansion: MeowExpansion,
    window: &mut Window,
    cx: &mut App,
) -> Vec<NavigationTargetOverlay> {
    let snapshot = editor.snapshot(window, cx);
    let map = &snapshot.display_snapshot;
    let visible_range = meow_expansion_visible_range(editor, &snapshot, map, cx);
    build_meow_expansion_overlays_in_range(
        map,
        selection,
        expansion,
        visible_range,
        cx.theme().colors().text_accent,
    )
}

fn build_meow_expansion_overlays_in_range(
    map: &DisplaySnapshot,
    selection: &Selection<Anchor>,
    expansion: MeowExpansion,
    visible_range: std::ops::Range<Point>,
    base_text_color: Hsla,
) -> Vec<NavigationTargetOverlay> {
    let buffer = map.buffer_snapshot();
    let mut head = selection.head().to_display_point(map);
    let backward = selection.reversed;
    let mut overlays = Vec::new();

    for index in 1..=MEOW_EXPANSION_HINT_COUNT {
        let Some(destination) = meow_expansion_destination(map, head, expansion, backward) else {
            break;
        };
        if destination == head {
            break;
        }
        head = destination;
        let point = destination.to_point(map);
        if point < visible_range.start || point > visible_range.end {
            break;
        }

        let target = buffer.anchor_before(point);
        let covered_end = movement::right(map, destination);
        let covered_text_range = (covered_end != destination)
            .then(|| target..buffer.anchor_before(covered_end.to_point(map)));
        let mut text_color = base_text_color;
        text_color.a *= match index {
            1..=10 => 1.0,
            11..=20 => 0.7,
            _ => 0.45,
        };
        overlays.push(NavigationTargetOverlay {
            target_range: target..target,
            label: NavigationOverlayLabel {
                text: (index % 10).to_string().into(),
                text_color,
                x_offset: px(0.0),
                scale_factor: 1.0,
            },
            covered_text_range,
        });
    }

    overlays
}

fn meow_expansion_visible_range(
    editor: &Editor,
    snapshot: &editor::EditorSnapshot,
    map: &DisplaySnapshot,
    cx: &App,
) -> std::ops::Range<Point> {
    let visible_range = editor.multi_buffer_visible_range(map, cx);
    if editor.visible_line_count().is_some() || visible_range.start != visible_range.end {
        return visible_range;
    }

    let top_row = snapshot.scroll_position().y.floor().max(0.0) as u32;
    let visible_rows = map
        .max_point()
        .row()
        .0
        .saturating_sub(top_row)
        .saturating_add(1);
    let start = DisplayPoint::new(DisplayRow(top_row), 0);
    let end = DisplayPoint::new(DisplayRow(top_row.saturating_add(visible_rows)), 0);
    map.display_point_to_point(start, Bias::Left)..map.display_point_to_point(end, Bias::Right)
}

fn move_selection(
    editor: &Editor,
    map: &DisplaySnapshot,
    selection: Selection<Anchor>,
    direction: MeowDirection,
    window: &mut Window,
    cx: &mut App,
) -> Selection<Anchor> {
    let mut selection = selection.map(|anchor| anchor.to_display_point(map));
    let head = selection.head();
    let (new_head, goal) = match direction {
        MeowDirection::Left => (movement::left(map, head), SelectionGoal::None),
        MeowDirection::Right => (movement::right(map, head), SelectionGoal::None),
        MeowDirection::Next => movement::down(
            map,
            head,
            selection.goal,
            false,
            &editor.text_layout_details(window, cx),
        ),
        MeowDirection::Prev => movement::up(
            map,
            head,
            selection.goal,
            false,
            &editor.text_layout_details(window, cx),
        ),
    };
    selection.set_head(new_head, goal);
    anchor_selection(map, selection)
}

fn anchor_selection(
    map: &DisplaySnapshot,
    selection: Selection<DisplayPoint>,
) -> Selection<Anchor> {
    selection.map(|point| map.buffer_snapshot().anchor_before(point.to_point(map)))
}

// Boundaries follow the Emacs standard syntax table (`init_syntax_once` in Emacs'
// syntax.c): a word is a run of word-syntax characters (alphanumerics plus `$` and
// `%`), so it splits at `_`, `-`, and punctuation but not at camelCase humps. A
// symbol additionally spans the table's symbol constituents (`_-+*/&|<>=`) and, as a
// stand-in for major-mode syntax tables, the language's extra word characters.
const EMACS_SYMBOL_CONSTITUENTS: &[char] = &['_', '-', '+', '*', '/', '&', '|', '<', '>', '='];

fn is_word_char(character: char) -> bool {
    character.is_alphanumeric() || character == '$' || character == '%'
}

fn is_symbol_char(classifier: &CharClassifier, character: char) -> bool {
    is_word_char(character)
        || EMACS_SYMBOL_CONSTITUENTS.contains(&character)
        || classifier.kind(character) == CharKind::Word
}

fn is_thing_char(classifier: &CharClassifier, kind: MeowSelectionKind, character: char) -> bool {
    match kind {
        MeowSelectionKind::Word => is_word_char(character),
        MeowSelectionKind::Symbol => is_symbol_char(classifier, character),
        MeowSelectionKind::Char | MeowSelectionKind::Line | MeowSelectionKind::Transient => false,
    }
}

/// The end of the next word or symbol, skipping any non-matching characters
/// (including punctuation) first, like Emacs `forward-word` / `forward-symbol`.
fn next_thing_end(
    snapshot: &MultiBufferSnapshot,
    offset: MultiBufferOffset,
    kind: MeowSelectionKind,
) -> Option<MultiBufferOffset> {
    let classifier = snapshot.char_classifier_at(offset);
    let mut end = offset;
    let mut in_thing = false;
    for character in snapshot.chars_at(offset) {
        let is_thing = is_thing_char(&classifier, kind, character);
        if in_thing && !is_thing {
            break;
        }
        end += character.len_utf8();
        in_thing |= is_thing;
    }
    in_thing.then_some(end)
}

/// The start of the previous word or symbol, mirroring [`next_thing_end`].
fn prev_thing_start(
    snapshot: &MultiBufferSnapshot,
    offset: MultiBufferOffset,
    kind: MeowSelectionKind,
) -> Option<MultiBufferOffset> {
    let classifier = snapshot.char_classifier_at(offset);
    let mut start = offset;
    let mut in_thing = false;
    for character in snapshot.reversed_chars_at(offset) {
        let is_thing = is_thing_char(&classifier, kind, character);
        if in_thing && !is_thing {
            break;
        }
        start -= character.len_utf8();
        in_thing |= is_thing;
    }
    in_thing.then_some(start)
}

/// The word or symbol containing `offset`, or ending exactly at it, like Emacs
/// `bounds-of-thing-at-point`. Returns `None` on whitespace or punctuation.
fn thing_bounds(
    snapshot: &MultiBufferSnapshot,
    offset: MultiBufferOffset,
    kind: MeowSelectionKind,
) -> Option<std::ops::Range<MultiBufferOffset>> {
    let classifier = snapshot.char_classifier_at(offset);
    let mut start = offset;
    for character in snapshot.reversed_chars_at(offset) {
        if is_thing_char(&classifier, kind, character) {
            start -= character.len_utf8();
        } else {
            break;
        }
    }
    let mut end = offset;
    for character in snapshot.chars_at(offset) {
        if is_thing_char(&classifier, kind, character) {
            end += character.len_utf8();
        } else {
            break;
        }
    }
    (start < end).then_some(start..end)
}

/// Where a fresh (non-expanding) word or symbol selection starts, like Meow's
/// `meow--fix-thing-selection-mark`: the tail is clamped to the near boundary of the
/// destination thing, then extended back toward `origin` over whitespace, word, and
/// symbol characters. Punctuation between `origin` and the thing is never included.
fn fix_selection_tail(
    snapshot: &MultiBufferSnapshot,
    origin: MultiBufferOffset,
    destination: MultiBufferOffset,
    kind: MeowSelectionKind,
    forward: bool,
) -> MultiBufferOffset {
    let classifier = snapshot.char_classifier_at(destination);
    if forward {
        let mut tail = destination;
        for character in snapshot.reversed_chars_at(destination) {
            if is_thing_char(&classifier, kind, character) {
                tail -= character.len_utf8();
            } else {
                break;
            }
        }
        tail = tail.max(origin);
        for character in snapshot.reversed_chars_at(tail) {
            if tail <= origin
                || !(character.is_whitespace() || is_symbol_char(&classifier, character))
            {
                break;
            }
            tail -= character.len_utf8();
        }
        tail.max(origin)
    } else {
        let mut tail = destination;
        for character in snapshot.chars_at(destination) {
            if is_thing_char(&classifier, kind, character) {
                tail += character.len_utf8();
            } else {
                break;
            }
        }
        tail = tail.min(origin);
        for character in snapshot.chars_at(tail) {
            if tail >= origin
                || !(character.is_whitespace() || is_symbol_char(&classifier, character))
            {
                break;
            }
            tail += character.len_utf8();
        }
        tail.min(origin)
    }
}

fn selection_range(
    map: &DisplaySnapshot,
    selection: &Selection<DisplayPoint>,
    metadata: Option<MeowSelectionMetadata>,
    include_forward_line_newline: bool,
) -> std::ops::Range<DisplayPoint> {
    let mut range = selection.start..selection.end;
    if include_forward_line_newline
        && !selection.reversed
        && metadata.is_some_and(|metadata| metadata.kind == MeowSelectionKind::Line)
        && range.end != map.max_point()
    {
        range.end = movement::right(map, range.end);
    }
    range
}

fn display_range_is_editable(map: &DisplaySnapshot, range: &std::ops::Range<DisplayPoint>) -> bool {
    [range.start, range.end].into_iter().all(|point| {
        map.buffer_snapshot()
            .point_to_buffer_point(point.to_point(map))
            .is_some_and(|(snapshot, _)| snapshot.capability.editable())
    })
}

fn clipboard_text(cx: &App) -> Option<String> {
    cx.read_from_clipboard()
        .and_then(|item| item.text())
        .filter(|text| !text.is_empty())
}

fn same_selection(left: &Selection<Anchor>, right: &Selection<Anchor>) -> bool {
    left.start == right.start
        && left.end == right.end
        && left.reversed == right.reversed
        && left.goal == right.goal
}

fn same_snapshot(left: &MeowSelectionSnapshot, right: &MeowSelectionSnapshot) -> bool {
    left.metadata == right.metadata
        && left.expansion == right.expansion
        && left.selection.start == right.selection.start
        && left.selection.end == right.selection.end
        && left.selection.reversed == right.selection.reversed
}

fn anchor_selection_is_empty(selection: &Selection<Anchor>) -> bool {
    selection.start == selection.end
}

fn reverse_anchor_selection(selection: &mut Selection<Anchor>) {
    selection.reversed = !selection.reversed;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{VimAddon, test::VimTestContext};
    use db::indoc;
    use editor::HighlightKey;
    use gpui::UpdateGlobal;
    use language::language_settings::SoftWrap;
    use settings::SettingsStore;

    async fn meow_context(cx: &mut gpui::TestAppContext) -> VimTestContext {
        let mut cx = VimTestContext::new(cx, false).await;
        cx.enable_meow();
        cx
    }
    fn meow_expansion_overlay_count(cx: &mut VimTestContext) -> usize {
        cx.update_editor(|editor, window, cx| {
            editor
                .snapshot(window, cx)
                .text_highlight_ranges(HighlightKey::NavigationOverlay(MEOW_EXPANSION_OVERLAY_KEY))
                .map(|ranges| ranges.as_ref().clone().1.len())
                .unwrap_or_default()
        })
    }

    #[gpui::test]
    async fn test_meow_normal_starts_empty_and_character_selection_crosses(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut cx = meow_context(cx).await;
        cx.set_state("aˇbc", Mode::MeowNormal);

        cx.simulate_keystrokes("shift-l shift-l shift-h");
        cx.assert_state("a«bˇ»c", Mode::MeowNormal);

        cx.simulate_keystrokes("shift-h shift-h");
        cx.assert_state("«ˇa»bc", Mode::MeowNormal);

        cx.simulate_keystrokes("escape");
        cx.assert_state("«ˇa»bc", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_word_expansion_differs_from_repeated_selection(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇone two three", Mode::MeowNormal);
        cx.simulate_keystrokes("w e");
        cx.assert_state("«one twoˇ» three", Mode::MeowNormal);
        cx.simulate_keystrokes("z");
        cx.assert_state("«oneˇ» two three", Mode::MeowNormal);
        cx.simulate_keystrokes("z");
        cx.assert_state("ˇone two three", Mode::MeowNormal);

        cx.set_state("ˇone two three", Mode::MeowNormal);
        cx.simulate_keystrokes("e e");
        cx.assert_state("one« twoˇ» three", Mode::MeowNormal);

        cx.set_state("ˇone two three", Mode::MeowNormal);
        cx.simulate_keystrokes("w w w z z");
        cx.assert_state("ˇone two three", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_numeric_expansion_and_history(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇone two three four five", Mode::MeowNormal);
        cx.simulate_keystrokes("e 3");
        cx.assert_state("«one two three fourˇ» five", Mode::MeowNormal);

        cx.simulate_keystrokes("z");
        cx.assert_state("«oneˇ» two three four five", Mode::MeowNormal);
        cx.simulate_keystrokes("1");
        cx.assert_state("«one twoˇ» three four five", Mode::MeowNormal);
        cx.simulate_keystrokes("z z");
        cx.assert_state("ˇone two three four five", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_zero_expands_ten_targets(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state(
            "ˇzero one two three four five six seven eight nine ten eleven",
            Mode::MeowNormal,
        );
        cx.simulate_keystrokes("e 0");
        cx.assert_state(
            "«zero one two three four five six seven eight nine tenˇ» eleven",
            Mode::MeowNormal,
        );
    }

    #[gpui::test]
    async fn test_meow_numeric_expansion_respects_direction_and_selection_kind(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut cx = meow_context(cx).await;
        cx.set_state("alpha-beta gamma-delta epsilon-zetaˇ", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-b 2");
        cx.assert_state("«ˇalpha-beta gamma-delta epsilon-zeta»", Mode::MeowNormal);

        cx.set_state(
            indoc! {"
                ˇone
                two
                three
                four"},
            Mode::MeowNormal,
        );
        cx.simulate_keystrokes("x 2");
        cx.assert_state(
            indoc! {"
                «one
                two
                threeˇ»
                four"},
            Mode::MeowNormal,
        );
    }

    #[gpui::test]
    async fn test_meow_numeric_expansion_clamps_and_failed_expansion_preserves_history(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇone two", Mode::MeowNormal);
        cx.simulate_keystrokes("e 9");
        cx.assert_state("«one twoˇ»", Mode::MeowNormal);
        cx.simulate_keystrokes("z");
        cx.assert_state("«oneˇ» two", Mode::MeowNormal);
        cx.simulate_keystrokes("z");
        cx.assert_state("ˇone two", Mode::MeowNormal);

        cx.set_state("one ˇtwo", Mode::MeowNormal);
        cx.simulate_keystrokes("e 3");
        cx.assert_state("one «twoˇ»", Mode::MeowNormal);
        cx.simulate_keystrokes("z");
        cx.assert_state("one ˇtwo", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_expansion_overlays_expire_without_clearing_semantic_state(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇone two three four", Mode::MeowNormal);
        cx.simulate_keystrokes("e");
        assert!(meow_expansion_overlay_count(&mut cx) > 0);

        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(meow_expansion_overlay_count(&mut cx), 0);

        cx.simulate_keystrokes("1");
        cx.assert_state("«one twoˇ» three four", Mode::MeowNormal);
        assert!(meow_expansion_overlay_count(&mut cx) > 0);

        cx.update_editor(|_, window, cx| {
            window.dispatch_action(crate::SwitchToInsertMode.boxed_clone(), cx);
        });
        cx.assert_state("«one twoˇ» three four", Mode::Insert);
        assert_eq!(meow_expansion_overlay_count(&mut cx), 0);
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn test_meow_stale_overlay_timer_does_not_clear_new_hints(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇone two three four", Mode::MeowNormal);
        cx.simulate_keystrokes("e");
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();

        cx.simulate_keystrokes("1");
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
        assert!(meow_expansion_overlay_count(&mut cx) > 0);

        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
        assert_eq!(meow_expansion_overlay_count(&mut cx), 0);
    }

    #[gpui::test]
    async fn test_meow_expansion_overlay_labels_and_opacity_bands(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state(
            "ˇw00 w01 w02 w03 w04 w05 w06 w07 w08 w09 w10 w11 w12 w13 w14 w15 w16 w17 w18 w19 w20 w21 w22 w23 w24 w25 w26 w27 w28 w29 w30 w31",
            Mode::MeowNormal,
        );
        cx.simulate_keystrokes("e");

        let overlays = cx.update_editor(|editor, window, cx| {
            let (selection, expansion) = {
                let vim = editor
                    .addon::<VimAddon>()
                    .expect("Meow addon should be registered")
                    .entity
                    .read(cx);
                (
                    vim.meow
                        .current
                        .as_ref()
                        .expect("selection should be typed")
                        .selection
                        .clone(),
                    vim.meow.expansion.expect("selection should be expandable"),
                )
            };
            build_meow_expansion_overlays(editor, &selection, expansion, window, cx)
        });

        assert_eq!(overlays.len(), MEOW_EXPANSION_HINT_COUNT);
        assert_eq!(overlays[0].label.text.as_ref(), "1");
        assert_eq!(overlays[8].label.text.as_ref(), "9");
        assert_eq!(overlays[9].label.text.as_ref(), "0");
        assert_eq!(overlays[10].label.text.as_ref(), "1");
        assert!(overlays[0].label.text_color.a > overlays[10].label.text_color.a);
        assert!(overlays[10].label.text_color.a > overlays[20].label.text_color.a);

        let clipped_overlays = cx.update_editor(|editor, _, cx| {
            let (selection, expansion) = {
                let vim = editor
                    .addon::<VimAddon>()
                    .expect("Meow addon should be registered")
                    .entity
                    .read(cx);
                (
                    vim.meow
                        .current
                        .as_ref()
                        .expect("selection should be typed")
                        .selection
                        .clone(),
                    vim.meow.expansion.expect("selection should be expandable"),
                )
            };
            let map = editor.display_snapshot(cx);
            build_meow_expansion_overlays_in_range(
                &map,
                &selection,
                expansion,
                Point::new(0, 0)..Point::new(0, 20),
                cx.theme().colors().text_accent,
            )
        });
        assert_eq!(clipped_overlays.len(), 4);

        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn test_meow_word_and_symbol_use_distinct_boundaries(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇcamelCase next", Mode::MeowNormal);
        cx.simulate_keystrokes("w");
        cx.assert_state("«camelCaseˇ» next", Mode::MeowNormal);

        cx.set_state("ˇfoo_bar baz", Mode::MeowNormal);
        cx.simulate_keystrokes("w");
        cx.assert_state("«fooˇ»_bar baz", Mode::MeowNormal);

        cx.set_state("ˇfoo_bar baz", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-w");
        cx.assert_state("«foo_barˇ» baz", Mode::MeowNormal);

        cx.set_state("user-fˇull-name here", Mode::MeowNormal);
        cx.simulate_keystrokes("w");
        cx.assert_state("user-«fullˇ»-name here", Mode::MeowNormal);

        cx.set_state("user-fˇull-name here", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-w");
        cx.assert_state("«user-full-nameˇ» here", Mode::MeowNormal);

        cx.set_state("ˇuser-full-name here", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-e");
        cx.assert_state("«user-full-nameˇ» here", Mode::MeowNormal);

        cx.set_state("user-full-nameˇ here", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-b");
        cx.assert_state("«ˇuser-full-name» here", Mode::MeowNormal);

        cx.set_state("ˇuser-full-name here", Mode::MeowNormal);
        cx.simulate_keystrokes("e");
        cx.assert_state("«userˇ»-full-name here", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_mark_requires_thing_at_point(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇ... foo", Mode::MeowNormal);
        cx.simulate_keystrokes("w");
        cx.assert_state("ˇ... foo", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-w");
        cx.assert_state("ˇ... foo", Mode::MeowNormal);

        cx.set_state("one ˇ two", Mode::MeowNormal);
        cx.simulate_keystrokes("w");
        cx.assert_state("one ˇ two", Mode::MeowNormal);

        cx.set_state("oneˇ two", Mode::MeowNormal);
        cx.simulate_keystrokes("w");
        cx.assert_state("«oneˇ» two", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_word_selection_skips_punctuation(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("one.ˇ two", Mode::MeowNormal);
        cx.simulate_keystrokes("b");
        cx.assert_state("«ˇone». two", Mode::MeowNormal);

        cx.set_state("ˇone. two", Mode::MeowNormal);
        cx.simulate_keystrokes("e e");
        cx.assert_state("one.« twoˇ»", Mode::MeowNormal);

        cx.set_state("ˇfoo(bar)", Mode::MeowNormal);
        cx.simulate_keystrokes("e e");
        cx.assert_state("foo(«barˇ»)", Mode::MeowNormal);

        cx.set_state("ˇfoo_bar.baz", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-e shift-e");
        cx.assert_state("foo_bar.«bazˇ»", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_selection_type_change_resets_history(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇone two", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-w e");
        cx.assert_state("one« twoˇ»", Mode::MeowNormal);
        cx.simulate_keystrokes("z");
        cx.assert_state("oneˇ two", Mode::MeowNormal);
        cx.simulate_keystrokes("z");
        cx.assert_state("oneˇ two", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_vertical_movement_keeps_goal_column(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("abˇc\nx\ndef", Mode::MeowNormal);
        cx.simulate_keystrokes("j j");
        cx.assert_state("abc\nx\ndeˇf", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_vertical_movement_uses_soft_wrapped_display_lines(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut cx = meow_context(cx).await;
        cx.update(|_, cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.project.all_languages.defaults.soft_wrap = Some(SoftWrap::Bounded);
                    settings
                        .project
                        .all_languages
                        .defaults
                        .preferred_line_length = Some(5);
                });
            });
        });
        cx.set_state("ˇabcdefghij", Mode::MeowNormal);
        cx.run_until_parked();
        cx.simulate_keystrokes("j");
        cx.assert_state("abcdeˇfghij", Mode::MeowNormal);

        cx.set_state("ˇabcdefghij", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-j");
        cx.assert_state("«abcdeˇ»fghij", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_line_reverse_history_and_cancel(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state(
            indoc! {"
                oˇne
                two
                three"},
            Mode::MeowNormal,
        );
        cx.simulate_keystrokes("x x ;");
        cx.assert_state(
            indoc! {"
                «ˇone
                two»
                three"},
            Mode::MeowNormal,
        );
        cx.simulate_keystrokes("z");
        cx.assert_state(
            indoc! {"
                «oneˇ»
                two
                three"},
            Mode::MeowNormal,
        );
        let metadata = cx.update_editor(|editor, _, cx| {
            editor
                .addon::<VimAddon>()
                .and_then(|addon| addon.entity.read(cx).meow.current.as_ref())
                .map(|current| current.metadata)
        });
        assert_eq!(
            metadata,
            Some(MeowSelectionMetadata {
                kind: MeowSelectionKind::Line,
                expandable: true,
            })
        );
        cx.simulate_keystrokes("z");
        cx.assert_state(
            indoc! {"
                oˇne
                two
                three"},
            Mode::MeowNormal,
        );

        cx.simulate_keystrokes("shift-l shift-l g");
        cx.assert_state(
            indoc! {"
                oneˇ
                two
                three"},
            Mode::MeowNormal,
        );
    }

    #[gpui::test]
    async fn test_meow_external_selection_and_multicursor_collapse(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("a«bcˇ»d", Mode::MeowNormal);
        cx.simulate_keystrokes("l");
        cx.assert_state("abcdˇ", Mode::MeowNormal);

        cx.set_state("ˇaˇb", Mode::MeowNormal);
        cx.simulate_keystrokes("l");
        cx.assert_state("abˇ", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_insert_append_and_change_transient(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-l i X escape");
        cx.assert_state("aXˇbc", Mode::MeowNormal);

        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-l a X escape");
        cx.assert_state("abXˇc", Mode::MeowNormal);

        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-l ; i X escape");
        cx.assert_state("aXˇbc", Mode::MeowNormal);

        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-l ; a X escape");
        cx.assert_state("abXˇc", Mode::MeowNormal);

        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-l c X escape");
        cx.assert_state("a«Xˇ»c", Mode::MeowNormal);
        let metadata = cx.update_editor(|editor, _, cx| {
            editor
                .addon::<VimAddon>()
                .and_then(|addon| addon.entity.read(cx).meow.current.as_ref())
                .map(|current| current.metadata)
        });
        assert_eq!(
            metadata,
            Some(MeowSelectionMetadata {
                kind: MeowSelectionKind::Transient,
                expandable: false,
            })
        );
        cx.simulate_keystrokes("z");
        let metadata = cx.update_editor(|editor, _, cx| {
            editor
                .addon::<VimAddon>()
                .and_then(|addon| addon.entity.read(cx).meow.current.as_ref())
                .map(|current| current.metadata)
        });
        assert_eq!(
            metadata,
            Some(MeowSelectionMetadata {
                kind: MeowSelectionKind::Char,
                expandable: true,
            })
        );
        cx.simulate_keystrokes("z");
        cx.assert_state("aˇXc", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_delete_commands_use_active_head_and_unicode_graphemes(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut cx = meow_context(cx).await;
        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-l d");
        cx.assert_state("abˇ", Mode::MeowNormal);

        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-l shift-d");
        cx.assert_state("aˇc", Mode::MeowNormal);

        cx.set_state("ˇ👩‍💻a", Mode::MeowNormal);
        cx.simulate_keystrokes("d");
        cx.assert_state("ˇa", Mode::MeowNormal);

        cx.set_state("«aˇ»", Mode::MeowNormal);
        cx.simulate_keystrokes("d");
        cx.assert_state("«aˇ»", Mode::MeowNormal);

        cx.set_state("ˇ", Mode::MeowNormal);
        cx.simulate_keystrokes("c d shift-d");
        cx.assert_state("ˇ", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_edit_commands_respect_reversed_active_head(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-l ; d");
        cx.assert_state("aˇc", Mode::MeowNormal);

        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-l ; shift-d");
        cx.assert_state("ˇbc", Mode::MeowNormal);

        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-l ; c X escape");
        cx.assert_state("a«Xˇ»c", Mode::MeowNormal);

        cx.write_to_clipboard(ClipboardItem::new_string("X".to_owned()));
        cx.set_state("ˇone two", Mode::MeowNormal);
        cx.simulate_keystrokes("w ; y");
        cx.assert_state("ˇone two", Mode::MeowNormal);
        cx.shared_clipboard().assert_eq("one");

        cx.write_to_clipboard(ClipboardItem::new_string("X".to_owned()));
        cx.set_state("ˇone two", Mode::MeowNormal);
        cx.simulate_keystrokes("w ; p");
        cx.assert_state("Xˇone two", Mode::MeowNormal);

        cx.set_state("ˇone two", Mode::MeowNormal);
        cx.simulate_keystrokes("w ; r");
        cx.assert_state("Xˇ two", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_kill_line_orientation_and_fallback(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇone\ntwo", Mode::MeowNormal);
        cx.simulate_keystrokes("x s");
        cx.assert_state("ˇtwo", Mode::MeowNormal);
        cx.shared_clipboard().assert_eq("one\n");

        cx.set_state("ˇone\ntwo", Mode::MeowNormal);
        cx.simulate_keystrokes("x ; s");
        cx.assert_state("ˇ\ntwo", Mode::MeowNormal);
        cx.shared_clipboard().assert_eq("one");

        cx.set_state("oˇne", Mode::MeowNormal);
        cx.simulate_keystrokes("s");
        cx.assert_state("oˇ", Mode::MeowNormal);
        cx.shared_clipboard().assert_eq("ne");

        cx.set_state("ˇ\nnext", Mode::MeowNormal);
        cx.simulate_keystrokes("x s");
        cx.assert_state("ˇnext", Mode::MeowNormal);
        cx.shared_clipboard().assert_eq("\n");

        cx.write_to_clipboard(ClipboardItem::new_string("unchanged".to_owned()));
        cx.set_state("ˇ\nnext", Mode::MeowNormal);
        cx.simulate_keystrokes("x ; s");
        cx.assert_state("ˇ\nnext", Mode::MeowNormal);
        cx.shared_clipboard().assert_eq("unchanged");
    }

    #[gpui::test]
    async fn test_meow_blank_line_selection_is_present_for_change_and_replace(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇ\nnext", Mode::MeowNormal);
        cx.simulate_keystrokes("x c X escape");
        cx.assert_state("«Xˇ»\nnext", Mode::MeowNormal);

        cx.write_to_clipboard(ClipboardItem::new_string("R".to_owned()));
        cx.set_state("ˇ\nnext", Mode::MeowNormal);
        cx.simulate_keystrokes("x r");
        cx.assert_state("Rˇ\nnext", Mode::MeowNormal);

        cx.set_state("ˇ\nnext", Mode::MeowNormal);
        cx.simulate_keystrokes("x ; r");
        cx.assert_state("Rˇ\nnext", Mode::MeowNormal);

        cx.set_state("next\nˇ", Mode::MeowNormal);
        cx.simulate_keystrokes("x c X escape");
        cx.assert_state("next\n«Xˇ»", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_save_yank_replace_and_empty_clipboard_failure(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇone\ntwo", Mode::MeowNormal);
        cx.simulate_keystrokes("x y");
        cx.assert_state("one\nˇtwo", Mode::MeowNormal);
        cx.shared_clipboard().assert_eq("one\n");

        cx.set_state("ˇ\ntwo", Mode::MeowNormal);
        cx.simulate_keystrokes("x y");
        cx.assert_state("\nˇtwo", Mode::MeowNormal);
        cx.shared_clipboard().assert_eq("\n");

        cx.write_to_clipboard(ClipboardItem::new_string("X".to_owned()));
        cx.set_state("ˇone two", Mode::MeowNormal);
        cx.simulate_keystrokes("w");
        cx.assert_state("«oneˇ» two", Mode::MeowNormal);
        cx.simulate_keystrokes("p");
        cx.assert_state("oneXˇ two", Mode::MeowNormal);

        cx.write_to_clipboard(ClipboardItem::new_string("X\n".to_owned()));
        cx.set_state("ˇone two", Mode::MeowNormal);
        cx.simulate_keystrokes("w r");
        cx.assert_state("Xˇ two", Mode::MeowNormal);

        cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        cx.set_state("ˇone two", Mode::MeowNormal);
        cx.simulate_keystrokes("w p");
        cx.assert_state("«oneˇ» two", Mode::MeowNormal);

        cx.simulate_keystrokes("r");
        cx.assert_state("«oneˇ» two", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_edits_leave_read_only_selection_history_and_clipboard_unchanged(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut cx = meow_context(cx).await;
        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-l");
        cx.assert_state("a«bˇ»c", Mode::MeowNormal);
        cx.write_to_clipboard(ClipboardItem::new_string("unchanged".to_owned()));
        cx.update_editor(|editor, _, _| editor.set_read_only(true));

        cx.simulate_keystrokes("c d shift-d s p r shift-i shift-a");
        cx.assert_state("a«bˇ»c", Mode::MeowNormal);
        cx.shared_clipboard().assert_eq("unchanged");

        cx.update_editor(|editor, _, _| editor.set_read_only(false));
        cx.simulate_keystrokes("z");
        cx.assert_state("aˇbc", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_open_lines_and_undo_clear_selection(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇone", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-i above escape");
        cx.assert_state("aboveˇ\none", Mode::MeowNormal);

        cx.set_state("ˇone", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-a below escape");
        cx.assert_state("one\nbelowˇ", Mode::MeowNormal);

        for keys in [
            "shift-l shift-i above escape",
            "shift-l ; shift-i above escape",
        ] {
            cx.set_state("aˇbc", Mode::MeowNormal);
            cx.simulate_keystrokes(keys);
            cx.assert_state("aboveˇ\nabc", Mode::MeowNormal);
        }

        for keys in [
            "shift-l shift-a below escape",
            "shift-l ; shift-a below escape",
        ] {
            cx.set_state("aˇbc", Mode::MeowNormal);
            cx.simulate_keystrokes(keys);
            cx.assert_state("abc\nbelowˇ", Mode::MeowNormal);
        }

        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("shift-l d u");
        cx.assert_state("abcˇ", Mode::MeowNormal);

        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("i X escape shift-l u z");
        cx.assert_state("aˇbc", Mode::MeowNormal);

        cx.set_state("aˇbc", Mode::MeowNormal);
        cx.simulate_keystrokes("i X escape shift-l ; u z");
        cx.assert_state("aˇbc", Mode::MeowNormal);
    }

    #[gpui::test]
    async fn test_meow_escape_dismisses_debugger_hover(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        let actions = cx.update(|_, cx| {
            let bindings =
                settings::KeymapFile::load_asset_allow_partial_failure("keymaps/meow.json", cx)
                    .expect("Meow keymap should load");
            let contexts = [
                gpui::KeyContext::parse("Editor DebuggerHover MeowControl meow_mode=normal")
                    .expect("context should parse"),
            ];
            gpui::Keymap::new(bindings)
                .bindings_for_input(
                    &[gpui::Keystroke::parse("escape").expect("keystroke should parse")],
                    &contexts,
                )
                .0
                .iter()
                .map(|binding| binding.action().name().to_string())
                .collect::<Vec<_>>()
        });
        assert_eq!(actions.first().map(String::as_str), Some("editor::Cancel"));
    }

    #[gpui::test]
    async fn test_meow_contexts_do_not_export_vim_contexts(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        cx.set_state("ˇone", Mode::MeowNormal);
        let normal_context = cx.update_editor(|editor, _, cx| {
            let mut context = gpui::KeyContext::default();
            editor
                .addon::<VimAddon>()
                .expect("Meow addon should be registered")
                .entity
                .read(cx)
                .extend_key_context(&mut context, cx);
            context
        });
        assert!(normal_context.contains("MeowControl"));
        assert_eq!(
            normal_context.get("meow_mode").map(|value| value.as_ref()),
            Some("normal")
        );
        assert!(!normal_context.contains("VimControl"));
        assert!(!normal_context.contains("vim_mode"));

        cx.simulate_keystrokes("i");
        let insert_context = cx.update_editor(|editor, _, cx| {
            let mut context = gpui::KeyContext::default();
            editor
                .addon::<VimAddon>()
                .expect("Meow addon should be registered")
                .entity
                .read(cx)
                .extend_key_context(&mut context, cx);
            context
        });
        assert!(!insert_context.contains("MeowControl"));
        assert_eq!(
            insert_context.get("meow_mode").map(|value| value.as_ref()),
            Some("insert")
        );
        assert!(!insert_context.contains("VimControl"));
        assert!(!insert_context.contains("vim_mode"));
    }

    #[gpui::test]
    async fn test_meow_live_switching_reattaches_modal_family(cx: &mut gpui::TestAppContext) {
        let mut cx = meow_context(cx).await;
        assert_eq!(cx.mode(), Mode::MeowNormal);

        cx.update(|_, cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.vim_mode = Some(false);
                    settings.helix_mode = Some(true);
                    settings.meow_mode = Some(false);
                });
            });
        });
        cx.run_until_parked();
        assert_eq!(cx.mode(), Mode::HelixNormal);

        cx.update(|_, cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.vim_mode = Some(true);
                    settings.helix_mode = Some(false);
                    settings.meow_mode = Some(false);
                });
            });
        });
        cx.run_until_parked();
        assert_eq!(cx.mode(), Mode::Normal);

        cx.update(|_, cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.vim_mode = Some(false);
                    settings.helix_mode = Some(false);
                    settings.meow_mode = Some(true);
                });
            });
        });
        cx.run_until_parked();
        assert_eq!(cx.mode(), Mode::MeowNormal);
    }
}
