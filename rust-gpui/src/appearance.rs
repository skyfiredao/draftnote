use serde::Serialize;

#[derive(Copy, Clone, Debug, PartialEq, Serialize)]
pub struct Color {
    pub rgb: u32,
    pub alpha: f32,
}

impl Color {
    pub const fn rgb(rgb: u32) -> Self {
        Self { rgb, alpha: 1.0 }
    }

    pub const fn rgba(rgb: u32, alpha: f32) -> Self {
        Self { rgb, alpha }
    }

    pub fn over_rgb(self, background: u32) -> Self {
        let alpha = (self.alpha.clamp(0., 1.) * 255.).round();
        let mut rgb = 0;
        for shift in [16, 8, 0] {
            let source = ((self.rgb >> shift) & 255) as f32;
            let target = ((background >> shift) & 255) as f32;
            let premultiplied = (source * alpha / 255.).round();
            let channel = (premultiplied + target * (255. - alpha) / 255.).round() as u32;
            rgb |= channel.min(255) << shift;
        }
        Self::rgb(rgb)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Serialize)]
pub struct Palette {
    pub bg: Color,
    pub editor_bg: Color,
    pub nav_bg: Color,
    pub list_bg: Color,
    pub list_stripe_a: Color,
    pub list_stripe_b: Color,
    pub border: Color,
    pub text: Color,
    pub text_muted: Color,
    pub list_selected: Color,
    pub list_selected_text: Color,
    pub hover: Color,
    pub icon: Color,
    pub toolbar_bg: Color,
    pub menu_bg: Color,
    pub menu_fg: Color,
    pub menu_hover: Color,
    pub menu_border: Color,
    pub link: Color,
    pub find_hl: Color,
    pub find_hl_text: Color,
    pub find_tick: Color,
    pub find_track: Color,
    pub sel_bg: Color,
    pub sel_text: Color,
    pub search_input_bg: Color,
    pub danger: Color,
    pub stripe_sh: Color,
    pub stripe_json: Color,
    pub syntax_comment: Color,
    pub syntax_punct: Color,
    pub syntax_key: Color,
    pub syntax_string: Color,
    pub syntax_number: Color,
    pub syntax_func: Color,
    pub syntax_prop: Color,
    pub syntax_var: Color,
    pub syntax_op: Color,
    pub gutter_bg: Color,
    pub gutter_text: Color,
    pub caret: Color,
    pub nav_icon_accent: Color,
    pub nav_icon_muted: Color,
    pub tag_header_bg: Color,
    pub tag_header_text: Color,
    pub logo_disc: Color,
    pub tag_pill_bg: Color,
    pub tag_pill_border: Color,
    pub conflict_marker_fg: Color,
    pub conflict_marker_bg: Color,
    pub conflict_body_bg: Color,
    pub diff_add_fg: Color,
    pub diff_add_bg: Color,
    pub diff_del_fg: Color,
    pub diff_del_bg: Color,
}

impl Palette {
    pub const fn for_dark(dark: bool) -> Self {
        if dark {
            Self {
                bg: Color::rgb(0x2b2b2b),
                editor_bg: Color::rgb(0x2b2b2b),
                nav_bg: Color::rgb(0x404040),
                list_bg: Color::rgb(0x383838),
                list_stripe_a: Color::rgb(0x3d3d3d),
                list_stripe_b: Color::rgb(0x333333),
                border: Color::rgb(0x4a4a4a),
                text: Color::rgb(0xe8e8e8),
                text_muted: Color::rgb(0x909090),
                list_selected: Color::rgb(0x1f7ae0),
                list_selected_text: Color::rgb(0xffffff),
                hover: Color::rgb(0x484848),
                icon: Color::rgb(0xb8b8b8),
                toolbar_bg: Color::rgb(0x333333),
                menu_bg: Color::rgb(0x525252),
                menu_fg: Color::rgb(0xf0f0f0),
                menu_hover: Color::rgb(0x656565),
                menu_border: Color::rgb(0x1a1a1a),
                link: Color::rgb(0x6db3f2),
                find_hl: Color::rgb(0xffd83b),
                find_hl_text: Color::rgb(0x000000),
                find_tick: Color::rgb(0xffd83b),
                find_track: Color::rgb(0x3a3a3a),
                sel_bg: Color::rgb(0x1f7ae0),
                sel_text: Color::rgb(0xffffff),
                search_input_bg: Color::rgb(0x4a4a4a),
                danger: Color::rgb(0xff5a5a),
                stripe_sh: Color::rgb(0x4a97e6),
                stripe_json: Color::rgb(0xa875db),
                syntax_comment: Color::rgb(0x8b949e),
                syntax_punct: Color::rgb(0x9aa4ad),
                syntax_key: Color::rgb(0xd2a8ff),
                syntax_string: Color::rgb(0xa5d6ff),
                syntax_number: Color::rgb(0x79c0ff),
                syntax_func: Color::rgb(0x79c0ff),
                syntax_prop: Color::rgb(0xff7b72),
                syntax_var: Color::rgb(0xffd580),
                syntax_op: Color::rgb(0xffa657),
                gutter_bg: Color::rgb(0x333333),
                gutter_text: Color::rgb(0xa0a0a0),
                caret: Color::rgb(0xffffff),
                nav_icon_accent: Color::rgb(0x4a9eff),
                nav_icon_muted: Color::rgb(0x909090),
                tag_header_bg: Color::rgba(0x4a9eff, 0.18),
                tag_header_text: Color::rgb(0x6ab0ff),
                logo_disc: Color::rgb(0x4a9eff),
                tag_pill_bg: Color::rgb(0x7a7a7a),
                tag_pill_border: Color::rgb(0xa0a0a0),
                conflict_marker_fg: Color::rgb(0xffb4ab),
                conflict_marker_bg: Color::rgba(0xff786e, 0.28),
                conflict_body_bg: Color::rgba(0xffdd57, 0.12),
                diff_add_fg: Color::rgb(0x7ee787),
                diff_add_bg: Color::rgba(0x2ea043, 0.18),
                diff_del_fg: Color::rgb(0xffa198),
                diff_del_bg: Color::rgba(0xcf3b3b, 0.16),
            }
        } else {
            Self {
                bg: Color::rgb(0xffffff),
                editor_bg: Color::rgb(0xffffff),
                nav_bg: Color::rgb(0xdcdcdc),
                list_bg: Color::rgb(0xebebeb),
                list_stripe_a: Color::rgb(0xefefef),
                list_stripe_b: Color::rgb(0xe5e5e5),
                border: Color::rgb(0xcfcfcf),
                text: Color::rgb(0x1c1c1c),
                text_muted: Color::rgb(0x6c6c6c),
                list_selected: Color::rgb(0x4a8fd8),
                list_selected_text: Color::rgb(0xffffff),
                hover: Color::rgb(0xd0d0d0),
                icon: Color::rgb(0x555555),
                toolbar_bg: Color::rgb(0xf5f5f7),
                menu_bg: Color::rgb(if cfg!(target_os = "windows") {
                    0xffffff
                } else {
                    0x4a4a4a
                }),
                menu_fg: Color::rgb(if cfg!(target_os = "windows") {
                    0x1c1c1c
                } else {
                    0xffffff
                }),
                menu_hover: Color::rgb(if cfg!(target_os = "windows") {
                    0xf0f0f0
                } else {
                    0x5c5c5c
                }),
                menu_border: Color::rgb(if cfg!(target_os = "windows") {
                    0xcfcfcf
                } else {
                    0x1a1a1a
                }),
                link: Color::rgb(0x1a6bc7),
                find_hl: Color::rgb(0xf4c430),
                find_hl_text: Color::rgb(0x1c1c1c),
                find_tick: Color::rgb(0x7a5a00),
                find_track: Color::rgb(0xe8e8e8),
                sel_bg: Color::rgb(0xb8d4ee),

                sel_text: Color::rgb(0x1c1c1c),
                search_input_bg: Color::rgb(0xffffff),
                danger: Color::rgb(0xcc3b3b),
                stripe_sh: Color::rgb(0x2f7bd6),
                stripe_json: Color::rgb(0x8a54c9),
                syntax_comment: Color::rgb(0x7b8a8f),
                syntax_punct: Color::rgb(0x6a737d),
                syntax_key: Color::rgb(0x6f42c1),
                syntax_string: Color::rgb(0x1a7f37),
                syntax_number: Color::rgb(0x0e7c86),
                syntax_func: Color::rgb(0x005cc5),
                syntax_prop: Color::rgb(0xb42318),
                syntax_var: Color::rgb(0xb08800),
                syntax_op: Color::rgb(0x954f00),
                gutter_bg: Color::rgb(0xf5f5f5),
                gutter_text: Color::rgb(0x8a8a8a),
                caret: Color::rgb(0x000000),
                nav_icon_accent: Color::rgb(0x1a6bc7),
                nav_icon_muted: Color::rgb(0x8a8a8a),
                tag_header_bg: Color::rgba(0x1a6bc7, 0.12),
                tag_header_text: Color::rgb(0x1a6bc7),
                logo_disc: Color::rgb(0xed8b4c),
                tag_pill_bg: Color::rgb(0xd0d0d0),

                tag_pill_border: Color::rgba(0x000000, 0.0),
                conflict_marker_fg: Color::rgb(0xb42318),
                conflict_marker_bg: Color::rgba(0xcf3b3b, 0.22),
                conflict_body_bg: Color::rgba(0xffdd57, 0.18),
                diff_add_fg: Color::rgb(0x1a7f37),
                diff_add_bg: Color::rgba(0x2ea043, 0.18),
                diff_del_fg: Color::rgb(0xb42318),
                diff_del_bg: Color::rgba(0xcf3b3b, 0.16),
            }
        }
    }
}

pub mod metrics {
    pub const UI_FONT_SIZE: f32 = 14.0;
    pub const NAV_FONT_SIZE: f32 = 13.5;
    pub const NOTE_FONT_SIZE: f32 = 13.5;
    pub const EDITOR_FONT_SIZE: f32 = 15.0;
    pub const EDITOR_LINE_HEIGHT: f32 = 1.65;
    pub const NAV_WIDTH: f32 = 200.0;
    pub const LIST_WIDTH: f32 = 300.0;
    pub const HEADER_HEIGHT: f32 = 44.0;

    pub const BRAND_SIZE: f32 = 24.0;
    pub const SETTINGS_WIDTH: f32 = 420.0;
    pub const HISTORY_WIDTH: f32 = 860.0;
    pub const HISTORY_LIST_WIDTH: f32 = 280.0;
    pub const EDITOR_PADDING_TOP: f32 = 48.0;
    pub const EDITOR_PADDING_X: f32 = 32.0;
    pub const EDITOR_PADDING_BOTTOM: f32 = 32.0;
    pub const PREVIEW_PADDING_TOP: f32 = 20.0;
}
