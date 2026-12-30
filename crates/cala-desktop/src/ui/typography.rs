//! Desktop text roles. Fixed UI text chooses a role, not a size-dependent weight.
//! Unweighted roles inherit emphasis from their row (selection, unread, etc.).
use gpui::{FontWeight, Pixels, Styled, px};

#[derive(Clone, Copy)]
pub(crate) struct Style {
    size: f32,
    leading: f32,
    weight: Option<FontWeight>,
}

impl Style {
    const fn new(size: f32, leading: f32) -> Self {
        Self {
            size,
            leading,
            weight: None,
        }
    }

    const fn weight(self, weight: FontWeight) -> Self {
        Self {
            weight: Some(weight),
            ..self
        }
    }

    const fn line(self, leading: f32) -> Self {
        Self { leading, ..self }
    }

    pub fn size(self) -> Pixels {
        px(self.size)
    }
    pub fn leading(self) -> Pixels {
        px(self.leading)
    }
}

pub(crate) trait Typography: Styled {
    fn typography(self, style: Style) -> Self {
        let view = self.text_size(style.size()).line_height(style.leading());
        match style.weight {
            Some(weight) => view.font_weight(weight),
            None => view,
        }
    }
}
impl<T: Styled> Typography for T {}

// At the midpoint fontconfig can select bold for CJK when Chromium keeps regular.
pub const ACTION_WEIGHT: FontWeight = if cfg!(target_os = "linux") {
    FontWeight::MEDIUM
} else {
    FontWeight(550.)
};
pub const SUBTLE: FontWeight = FontWeight(450.);
pub const AUTHOR_WEIGHT: FontWeight = FontWeight(560.);
pub const HEAVY: FontWeight = FontWeight(650.);

// Desktop scale, shared with materials.css.
pub const META: Style = Style::new(11., 14.);
pub const CONTROL: Style = Style::new(12., 15.);
pub const BODY: Style = Style::new(13., 16.);
pub const PROMPT: Style = Style::new(15., 20.);
pub const TITLE: Style = PROMPT.weight(FontWeight::SEMIBOLD);
pub const SECTION_TEXT: Style = Style::new(17., 22.);
pub const SECTION: Style = SECTION_TEXT.weight(FontWeight::SEMIBOLD);
pub const PAGE: Style = Style::new(22., 26.).weight(FontWeight::SEMIBOLD);

// Compact controls and actions.
pub const BADGE: Style = META.weight(FontWeight::MEDIUM);
pub const TIMESTAMP: Style = META.line(META.size);
pub const PROJECT_COUNT: Style = TIMESTAMP.weight(ACTION_WEIGHT);
pub const SESSION_COUNT: Style = TIMESTAMP.weight(FontWeight::SEMIBOLD);
pub const SPACE_ICON: Style = LARGE.line(18.);
pub const META_ACTION: Style = META.weight(ACTION_WEIGHT);
pub const META_TITLE: Style = META.weight(FontWeight::SEMIBOLD);
pub const CONTROL_VALUE: Style = CONTROL.weight(FontWeight::MEDIUM);
pub const CONTROL_TITLE: Style = CONTROL.weight(FontWeight::SEMIBOLD);
pub const CONTROL_BOLD: Style = CONTROL.weight(FontWeight::BOLD);
pub const CONTROL_HINT: Style = CONTROL.weight(SUBTLE);
pub const CONTROL_ACTION: Style = CONTROL.weight(ACTION_WEIGHT);
pub const BODY_VALUE: Style = BODY.weight(FontWeight::MEDIUM);
pub const BODY_TITLE: Style = BODY.weight(FontWeight::SEMIBOLD);
pub const BODY_HINT: Style = BODY.weight(SUBTLE);
pub const ACTION: Style = BODY.weight(ACTION_WEIGHT);
pub const ITEM: Style = Style::new(14., 17.);
pub const ITEM_VALUE: Style = ITEM.weight(FontWeight::MEDIUM);
pub const ITEM_ACTION: Style = ITEM.weight(ACTION_WEIGHT);
pub const PROMPT_VALUE: Style = PROMPT.weight(FontWeight::MEDIUM);
pub const LARGE: Style = Style::new(16., 20.);
pub const LARGE_TITLE: Style = LARGE.weight(FontWeight::SEMIBOLD);
pub const PANEL_TITLE: Style = Style::new(19., 23.).weight(FontWeight::SEMIBOLD);

pub fn tab(selected: bool) -> Style {
    if selected {
        CONTROL_TITLE
    } else {
        CONTROL_HINT
    }
}

// Forms, menus and settings.
pub const NOTE: Style = META.line(16.5);
pub const NOTE_ACTION: Style = NOTE.weight(ACTION_WEIGHT);
pub const CAPTION: Style = CONTROL.line(18.);
pub const CAPTION_VALUE: Style = CAPTION.weight(FontWeight::MEDIUM);
pub const CAPTION_BOLD: Style = CAPTION.weight(FontWeight::BOLD);
pub const CAPTION_TITLE: Style = CAPTION.weight(FontWeight::SEMIBOLD);
pub const BUTTON: Style = CAPTION.weight(ACTION_WEIGHT);
pub const FIELD: Style = BODY.line(19.5);
pub const FIELD_LABEL: Style = FIELD.weight(FontWeight::MEDIUM);
pub const FORM_LABEL: Style = Style::new(12.8, 19.2).weight(FontWeight::SEMIBOLD);
pub const FIELD_TITLE: Style = FIELD.weight(FontWeight::SEMIBOLD);
pub const SETTINGS_HEADING: Style = BODY_TITLE;
pub const PRIMARY_BUTTON: Style = FIELD_TITLE;
pub const FIELD_ACTION: Style = FIELD.weight(ACTION_WEIGHT);
pub const FIELD_BOLD: Style = FIELD.weight(FontWeight::BOLD);
pub const MENU_OPTION: Style = CONTROL.line(20.);
pub const VERSION: Style = CONTROL.line(19.);
pub const ROW: Style = ITEM.line(21.);
pub const ROW_ACTION: Style = ROW.weight(ACTION_WEIGHT);
pub const ROW_TITLE: Style = ROW.weight(FontWeight::SEMIBOLD);
pub const GROUP_TITLE: Style = ROW.weight(FontWeight::BOLD);
pub const MESSAGE: Style = PROMPT.line(22.5);
pub const MESSAGE_TITLE: Style = MESSAGE.weight(FontWeight::SEMIBOLD);
pub const VERSION_ACTION: Style = VERSION.weight(ACTION_WEIGHT);
pub const BRANCH_NAME: Style = PICKER.weight(ACTION_WEIGHT);
pub const TAB_COUNT: Style = LIST_META.weight(FontWeight::MEDIUM);
pub const ACTIVE_TAB_COUNT: Style = LIST_META.weight(FontWeight::SEMIBOLD);
pub const DIALOG_TITLE: Style = SECTION.line(25.5);
pub const DIALOG_TEXT: Style = SECTION_TEXT.line(25.5);
pub const BRAND: Style = LARGE.line(24.);
pub const BRAND_TITLE: Style = BRAND.weight(FontWeight::SEMIBOLD);
// The large setup tabs use native semibold. The 550 control stroke is too heavy here.
pub const SETUP_TAB: Style = BRAND_TITLE;
pub const SETUP_HEADING: Style = Style::new(24., 31.2).weight(FontWeight::SEMIBOLD);
pub const DIRECTORY_LINK: Style = Style::new(12.48, 18.72);
pub const DRAFT_LINE: f32 = FIELD.leading;
pub const PROJECT_ICON: Style = Style::new(22.4, 33.6);
pub const EMOJI: Style = Style::new(19.2, 24.);
pub const EMOJI_TRIGGER: Style = Style::new(22., 33.);
pub const FINE_PRINT: Style = Style::new(10., 12.);
pub const FINE_NOTE: Style = FINE_PRINT.line(15.);
pub const SETUP_STATUS: Style = Style::new(10.4, 15.6);
pub const SETUP_VERSION: Style = CONTROL.line(16.8);
pub const INSTALL_STATUS: Style = Style::new(9.6, 14.4);

// Cards and sessions.
pub const INLINE_META: Style = META.line(16.);
pub const META_HEADING: Style = META_TITLE.line(16.);
pub const META_VALUE: Style = BADGE.line(16.);
pub const CARD_META: Style = META;
pub const INLINE: Style = CONTROL.line(16.);
pub const CARD_DETAIL: Style = INLINE.weight(FontWeight::NORMAL);
pub const CARD_PROJECT: Style = INLINE.weight(FontWeight::MEDIUM);
pub const CARD_TITLE: Style = TITLE;
pub const FORK_LABEL: Style = Style::new(12.8, 16.).weight(ACTION_WEIGHT);
pub const STATUS: Style = INLINE.weight(FontWeight::MEDIUM);
pub const QUOTA_VALUE: Style = CONTROL_TITLE.line(16.);
pub const PICKER: Style = BODY.line(15.);
pub const SPACE_NAME: Style = PICKER.weight(FontWeight::MEDIUM);
pub const EXTENSION_NAME: Style = BODY_VALUE;
pub const CARD_CHIP: Style = INLINE_META.weight(FontWeight::NORMAL);
pub const CARD_PREVIEW: Style = DETAIL_TEXT;
pub const CARD_CODE: Style = Style::new(11.28, CARD_PREVIEW.leading);
pub const AUTHOR_HEIGHT: f32 = chat(META.size).leading;
pub const CHAT_TIME: Style = META.line(AUTHOR_HEIGHT);
pub const CHAT_AUTHOR: Style = CHAT_TIME.weight(FontWeight::MEDIUM);
pub const CHILD_SESSION: Style = BODY.weight(FontWeight::NORMAL);
pub const SESSION_TITLE: Style = Style::new(18., 24.).weight(FontWeight::SEMIBOLD);
pub const EXPANDED_TITLE: Style = Style::new(15.2, 21.6).weight(FontWeight::SEMIBOLD);
pub const LIST_DETAIL: Style = CONTROL.line(17.);
pub const LIST_META: Style = META.line(15.);

// Metrics and pairing.
pub const METRIC: Style = CONTROL.line(12.).weight(FontWeight::MEDIUM);
pub const METRIC_LABEL: Style = CONTROL.line(12.).weight(SUBTLE);
pub const METRIC_TOTAL: Style = Style::new(20., 30.).weight(ACTION_WEIGHT);
pub const STAT_TOTAL: Style = Style::new(26., 34.).weight(FontWeight::SEMIBOLD);
pub const STAT_COMPACT: Style = Style::new(20., 26.).weight(FontWeight::SEMIBOLD);
pub const SYMBOL: Style = Style::new(9., 11.);
pub const SYMBOL_ACTION: Style = SYMBOL.weight(ACTION_WEIGHT);
pub const SMALL_SYMBOL: Style = Style::new(8., 10.);
pub const PAIR_SEPARATOR: Style = Style::new(20., 24.).weight(FontWeight::SEMIBOLD);
pub const PAIR_DIGIT: Style = Style::new(32., 39.).weight(FontWeight::SEMIBOLD);
pub const INVITE_TITLE: Style = Style::new(18., 30.8).weight(FontWeight::SEMIBOLD);
pub const MODAL_TITLE: Style = MESSAGE.weight(HEAVY);
pub const SOURCE_NAME: Style = FIELD.weight(FontWeight(580.));

// Bot typography.
pub const BOT_AGENT: Style = BODY.line(18.);
pub const BOT_TITLE: Style = PANEL_TITLE.line(28.5).weight(HEAVY);
pub const BOT_SIDE_TITLE: Style = SECTION.weight(HEAVY);
pub const BOT_WELCOME: Style = PANEL_TITLE.line(26.).weight(FontWeight(620.));
pub const BOT_SECTION: Style = BOT_FILE_SECTION.weight(FontWeight(640.));
pub const BOT_LINK: Style = ITEM.line(23.).weight(FontWeight(590.));
pub const BOT_AUTHOR: Style = FIELD.weight(AUTHOR_WEIGHT);
pub const BOT_ACTION: Style = BODY.weight(FontWeight(570.));
pub const BOT_JOB: Style = LOG_TEXT.weight(ACTION_WEIGHT);
pub const BOT_TIME: Style = bot_message(CONTROL.size);

// Text rows, menus and badges.
pub const TEXT_ROW: Style = BODY.line(20.);
pub const TEXT_ROW_VALUE: Style = TEXT_ROW.weight(FontWeight::MEDIUM);
pub const TEXT_ROW_ACTION: Style = TEXT_ROW.weight(ACTION_WEIGHT);
pub const PANEL_ROW: Style = ITEM.line(20.);
pub const PANEL_ROW_ACTION: Style = PANEL_ROW.weight(ACTION_WEIGHT);
pub const LIST_VALUE: Style = LIST_DETAIL.weight(FontWeight::MEDIUM);
pub const LIST_NAME: Style = BODY_VALUE.line(19.);
pub const LIST_TIME: Style = META.line(17.);
pub const SMALL_NOTE: Style = META.line(18.);
pub const NOTE_BADGE: Style = NOTE.weight(FontWeight::MEDIUM);
pub const SMALL_COUNT: Style = INLINE_META.weight(ACTION_WEIGHT);
pub const COUNT_BADGE: Style = ROW_COUNT.weight(ACTION_WEIGHT);
pub const MINI_BADGE: Style = FINE_PRINT.line(18.);
pub const ROW_COUNT: Style = META.line(20.);
pub const MENU_ACTION: Style = MENU_OPTION.weight(ACTION_WEIGHT);
pub const LETTER_BADGE: Style = CONTROL_TITLE.line(20.);
pub const ITEM_HINT: Style = CONTROL_HINT.line(18.);
pub const FIELD_HINT: Style = FIELD.weight(SUBTLE);
pub const INLINE_VALUE: Style = BODY_VALUE.line(18.);
pub const INLINE_ACTION: Style = ACTION.line(18.);
pub const COMPACT_ITEM: Style = ITEM.line(16.);
pub const DETAIL_TITLE: Style = TITLE.line(22.);

// Settings and workspace.
pub const ACCESS_TITLE: Style = PAGE.line(30.8);
pub const ACCESS_HEADING: Style = LARGE_TITLE.line(22.);
pub const ACCESS_PROMPT: Style = PROMPT.line(22.);
pub const ACCESS_OPTION: Style = TITLE.line(21.75);
pub const ACCESS_DESCRIPTION: Style = ITEM.line(20.3);
pub const ACCOUNT_TITLE: Style = BODY_TITLE.line(22.);
pub const FEEDBACK_TITLE: Style = SECTION_TEXT.line(23.);
pub const FEEDBACK_COUNT: Style = CONTROL_ACTION.line(22.);
pub const FEEDBACK_STATUS: Style = META_ACTION.line(22.);
pub const RADAR_BADGE: Style = META_ACTION.line(18.);
pub const LAUNCH_LABEL: Style = BODY_VALUE.line(38.);
pub const MONTH_TITLE: Style = BODY_TITLE.line(32.);
pub const MONTH_WEEKDAY: Style = CONTROL.line(30.);
pub const STAT_NOTE: Style = META.line(19.5);
pub const STAT_HEADING: Style = SECTION.line(21.);
pub const WORKSPACE_BRAND: Style = CONTROL.line(24.);
pub const WORKSPACE_STATUS: Style = PANEL_TITLE.line(28.5);
pub const WORKSPACE_HINT: Style = CONTROL.line(21.6);

// Readable content and code.
pub const PARAGRAPH: Style = BODY.line(21.);
pub const DESCRIPTION: Style = BODY.line(20.15);
pub const DETAIL_TEXT: Style = CONTROL.line(17.4);
pub const LOG_TEXT: Style = CONTROL.line(18.6);
pub const SOURCE_TEXT: Style = CONTROL.line(20.4);
pub const HISTORY_TEXT: Style = BODY.line(21.45);
pub const DOCUMENT_TEXT: Style = ITEM.line(23.8);
pub const PATCH_LINE: Style = BODY.line(22.75);
pub const CHAT_QUOTE: Style = BODY.line(20.8);
pub const SUMMARY_TEXT: Style = BODY.line(16.9);
pub const RELATED_TEXT: Style = CONTROL.line(19.2);
pub const RELATED_BADGE: Style = BADGE.line(14.3);
pub const WORKER_TITLE: Style = CONTROL.line(CONTROL.size * 1.38);
pub const WORKER_DETAIL: Style = META.line(META.size * 1.38);
pub const ATTACHMENT_TYPE: Style = SYMBOL.line(12.6);
pub const FORWARD_TEXT: Style = BODY.line(18.85);
pub const PLANNER_ITEM: Style = ITEM.line(22.);

// Bot views.
pub const BOT_CHOICE: Style = BODY.line(26.);
pub const BOT_FILE_NAME: Style = PLANNER_ITEM.weight(ACTION_WEIGHT);
pub const BOT_FILE_LINK: Style = ACTION.line(21.);
pub const BOT_FILE_TITLE: Style = TITLE.line(25.);
pub const BOT_FILE_SECTION: Style = SECTION.line(24.65);
pub const BOT_FILE_CONTENT: Style = ITEM.line(24.08);
pub const BOT_MESSAGE: Style = bot_message(BODY.size);
pub const BOT_PROMPT: Style = PROMPT.line(23.);
pub const BOT_SUBTITLE: Style = BOT_PROMPT.weight(FontWeight::SEMIBOLD);
pub const BOT_SHORTCUT: Style = CONTROL_ACTION.line(23.);
pub const BOT_PREFERENCES: Style = SECTION.line(26.);
pub const BOT_NOTE: Style = ITEM.line(21.7);
pub const BOT_DESCRIPTION: Style = ITEM.line(24.);
pub const BOT_SCHEDULE: Style = SECTION.line(24.);
pub const BOT_NAV_VALUE: Style = BODY_VALUE.line(18.2);
pub const BOT_NAV_ACTION: Style = ACTION.line(18.2);

// Document and attachment previews.
pub const PREVIEW_HEADING: FontWeight = FontWeight(680.);
pub const DOCUMENT_CODE: Style = CONTROL.line(21.6);
pub const DOCUMENT_TITLE: Style = Style::new(21., 29.4);
pub fn delivery_heading(level: u8) -> Style {
    let size = match level {
        1 => 18.,
        2 => PROMPT.size,
        _ => ITEM.size,
    };
    Style::new(size, size * 1.45)
}

// Only content, previews and animation vary continuously.
pub const fn chat(size: f32) -> Style {
    Style::new(size, size * 1.6)
}
pub fn chat_code(size: f32) -> Style {
    let code = (size * 0.92).max(CONTROL.size);
    Style::new(code, code * 1.55)
}
pub const fn bot_message(size: f32) -> Style {
    Style::new(size, size * 1.64)
}
pub fn bot_response_leading(side: bool) -> f32 {
    if side { 1.62 } else { 1.72 }
}
pub fn content(size: f32) -> Style {
    Style::new(size, size * 1.5)
}
pub fn font_preview(size: f32) -> Style {
    Style::new(size, MENU_OPTION.leading)
}
pub fn ring_total(size: f32) -> Style {
    content(size).weight(FontWeight::BOLD)
}
pub fn stage_count(scale: f32) -> Style {
    Style {
        size: META.size * scale,
        ..BADGE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_scale_matches_materials() {
        let css = include_str!("../../../../desktop/src/materials.css");
        let pixels = |token: &str| {
            let (_, value) = css.split_once(&format!("--{token}:")).unwrap();
            px(value
                .split_once("rem")
                .unwrap()
                .0
                .trim()
                .parse::<f32>()
                .unwrap()
                * 16.)
        };
        for (name, role) in [
            ("page", PAGE),
            ("section", SECTION),
            ("title", TITLE),
            ("body", BODY),
            ("control", CONTROL),
            ("meta", META),
        ] {
            let mut label = crate::ui::label("", role, gpui::black());
            let style = label.text_style();
            assert_eq!(
                style.font_size,
                Some(pixels(&format!("type-{name}")).into()),
                "{name}"
            );
            assert_eq!(
                style.line_height,
                Some(pixels(&format!("leading-{name}")).into()),
                "{name}"
            );
        }
    }

    #[test]
    fn card_status_and_setup_tabs_keep_their_own_weight() {
        for (text, role, size, leading, weight) in [
            ("+1", CAPTION_BOLD, 12., 18., FontWeight::BOLD),
            ("Project", CARD_PROJECT, 12., 16., FontWeight::MEDIUM),
            ("Merge", CARD_CHIP, 11., 16., FontWeight::NORMAL),
            ("Merge", CARD_DETAIL, 12., 16., FontWeight::NORMAL),
            ("工具", SETUP_TAB, 16., 24., FontWeight::SEMIBOLD),
            ("Title", CARD_TITLE, 15., 20., FontWeight::SEMIBOLD),
            ("Save", PRIMARY_BUTTON, 13., 19.5, FontWeight::SEMIBOLD),
            ("Cancel", BUTTON, 12., 18., ACTION_WEIGHT),
        ] {
            let mut label = crate::ui::label(text, role, gpui::black());
            let style = label.text_style();
            assert_eq!(style.font_size, Some(px(size).into()), "{text}");
            assert_eq!(style.line_height, Some(px(leading).into()), "{text}");
            assert_eq!(style.font_weight, Some(weight), "{text}");
        }
    }

    #[test]
    fn line_heights_follow_the_component() {
        for (role, leading) in [
            (PROJECT_COUNT, 11.),
            (TIMESTAMP, 11.),
            (SESSION_COUNT, 11.),
            (CARD_META, 14.),
            (INLINE_META, 16.),
            (CAPTION, 18.),
            (FIELD, 19.5),
            (NOTE, 16.5),
            (METRIC_TOTAL, 30.),
            (MONTH_TITLE, 32.),
            (MONTH_WEEKDAY, 30.),
            (LAUNCH_LABEL, 38.),
        ] {
            assert_eq!(role.leading(), px(leading));
        }
        for size in [12., 16., 20.] {
            assert_eq!(font_preview(size).leading(), px(20.));
            assert_eq!(chat(size).leading(), px(size * 1.6));
            assert_eq!(content(size).leading(), px(size * 1.5));
        }
    }

    #[test]
    fn fixed_text_metrics_stay_in_typography() {
        fn check(dir: &std::path::Path) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    check(&path);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && !path.ends_with("ui/typography.rs")
                {
                    let source = std::fs::read_to_string(&path).unwrap();
                    for setter in [".text_size(px(", ".line_height(px(", "FontWeight("] {
                        for value in source.split(setter).skip(1) {
                            assert!(
                                !value.trim_start().starts_with(|c: char| c.is_ascii_digit()),
                                "{} uses a literal after {setter}. Choose a text role in ui/typography.rs",
                                path.display()
                            );
                        }
                    }
                }
            }
        }
        check(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    }
}
