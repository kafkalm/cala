use crate::{TextareaState, ui::contains_han};
use gpui::{prelude::*, *};
use std::ops::Range;

// With its floating candidate window, fcitx5 can send an XIM commit without
// first marking text in the editor. gpui-base then merges the word into the
// preceding Latin run and Undo erases both. Keep this one edit atomic. Inline
// compositions already have a transaction, managed by TextareaState.
struct Composer {
    field: Entity<TextareaState>,
    editor: ElementInputHandler<TextareaState>,
}

macro_rules! forward {
    ($( $method:ident ($($arg:ident : $ty:ty),*) $(-> $ret:ty)?; )*) => {
        $(fn $method(&mut self, $($arg:$ty,)* w:&mut Window, cx:&mut App) $(-> $ret)? {
            self.editor.$method($($arg,)* w, cx)
        })*
    };
}

impl InputHandler for Composer {
    forward! {
        selected_text_range(ignore_disabled: bool) -> Option<UTF16Selection>;
        marked_text_range() -> Option<Range<usize>>;
        text_for_range(range: Range<usize>, adjusted: &mut Option<Range<usize>>) -> Option<String>;
        replace_and_mark_text_in_range(range: Option<Range<usize>>, text: &str, selection: Option<Range<usize>>);
        unmark_text();
        paste(item: ClipboardItem);
        bounds_for_range(range: Range<usize>) -> Option<Bounds<Pixels>>;
        selection_bounds_for_range(range: Range<usize>) -> Vec<Bounds<Pixels>>;
        character_index_for_point(point: Point<Pixels>) -> Option<usize>;
        set_selected_text_range(range: Range<usize>);
        element_bounds() -> Option<Bounds<Pixels>>;
        text_length_utf16() -> Option<usize>;
        accepts_text_input() -> bool;
        text_input_editable_range() -> Option<Range<usize>>;
        prefers_ime_for_printable_keys() -> bool;
        text_input_configuration() -> TextInputConfiguration;
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut App,
    ) {
        if !contains_han(text) || self.field.read(cx).is_composing() {
            return self.editor.replace_text_in_range(range, text, w, cx);
        }
        self.field.update(cx, |field, cx| {
            field.begin_undo_group();
            field.replace_text_in_range(range, text, w, cx);
            field.end_undo_group();
        });
    }
}

// Register after the textarea's own handler, using its layout and focus.
pub fn commits(field: &Entity<TextareaState>) -> impl IntoElement {
    let field = field.clone();
    canvas(
        |_, _, _| (),
        move |_, _, w, cx| {
            let focus = field.focus_handle(cx);
            let state = field.read(cx);
            if focus.is_focused(w) && state.is_editable() {
                let editor = ElementInputHandler::new(state.input_bounds(), field.clone());
                w.handle_input(&focus, Composer { field, editor }, cx);
            }
        },
    )
    .absolute()
}
