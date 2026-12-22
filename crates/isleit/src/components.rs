//! Reusable Liquid Glass + FigCraft Lucide Pro UI Components for ISLEit.
//!
//! Includes:
//! - `icons`: 31 precision Lucide Pro 24x24 vector icons exported from FigCraft.
//! - `draw_tabular_time`: Equal-width tabular digit cells + mathematically centered hardware colons.
//! - `LiquidTabDock`: iOS 26 Liquid Glass recessed capsule with stacked icon+label tabs,
//!   gliding lens pill, < / > chevrons, and detached circular Liquid Glass Settings button.
//! - `draw_slider`, `draw_switch`, `draw_pill_btn`, `draw_sparkline`, `draw_spectrum_bars`.

use hi_core::settings::IslandShape;
use hi_glass::canvas::{Canvas, Color, FontWeight, GlassKind, TextAlign};

use crate::state::WidgetTab;
use crate::theme::Palette;

/// FigCraft 2x assets retained for shape previews, dashed dropzone, dividers, and shell frame.
#[allow(dead_code)]
pub mod kit {
    pub const DOCK_CAPSULE_DARK: &[u8] = include_bytes!("../assets/components/dock_capsule_dark.png");
    pub const DOCK_CAPSULE_LIGHT: &[u8] = include_bytes!("../assets/components/dock_capsule_light.png");
    pub const DOCK_LENS_DARK: &[u8] = include_bytes!("../assets/components/dock_lens_dark.png");
    pub const DOCK_LENS_LIGHT: &[u8] = include_bytes!("../assets/components/dock_lens_light.png");
    pub const DOCK_TAB_HOVER_DARK: &[u8] = include_bytes!("../assets/components/dock_tab_hover_dark.png");
    pub const DOCK_TAB_HOVER_LIGHT: &[u8] = include_bytes!("../assets/components/dock_tab_hover_light.png");
    pub const SIDEBAR_PILL_DARK: &[u8] = include_bytes!("../assets/components/sidebar_pill_dark.png");
    pub const SIDEBAR_PILL_LIGHT: &[u8] = include_bytes!("../assets/components/sidebar_pill_light.png");
    pub const CARD_DARK: &[u8] = include_bytes!("../assets/components/card_dark.png");
    pub const CARD_LIGHT: &[u8] = include_bytes!("../assets/components/card_light.png");
    pub const CARD_SELECTED_DARK: &[u8] = include_bytes!("../assets/components/card_selected_dark.png");
    pub const CARD_SELECTED_LIGHT: &[u8] = include_bytes!("../assets/components/card_selected_light.png");
    pub const DROPZONE_DARK: &[u8] = include_bytes!("../assets/components/dropzone_dark.png");
    pub const DROPZONE_LIGHT: &[u8] = include_bytes!("../assets/components/dropzone_light.png");
    pub const INPUT_FIELD_DARK: &[u8] = include_bytes!("../assets/components/input_field_dark.png");
    pub const INPUT_FIELD_LIGHT: &[u8] = include_bytes!("../assets/components/input_field_light.png");
    pub const HUD_TOAST_DARK: &[u8] = include_bytes!("../assets/components/hud_toast_dark.png");
    pub const HUD_TOAST_LIGHT: &[u8] = include_bytes!("../assets/components/hud_toast_light.png");
    pub const ROW_HOVER_DARK: &[u8] = include_bytes!("../assets/components/row_hover_dark.png");
    pub const ROW_HOVER_LIGHT: &[u8] = include_bytes!("../assets/components/row_hover_light.png");

    pub const PILL_BTN_DARK: &[u8] = include_bytes!("../assets/components/pill_btn_dark.png");
    pub const PILL_BTN_HOVER_DARK: &[u8] = include_bytes!("../assets/components/pill_btn_hover_dark.png");
    pub const PILL_BTN_LIGHT: &[u8] = include_bytes!("../assets/components/pill_btn_light.png");
    pub const PILL_BTN_HOVER_LIGHT: &[u8] = include_bytes!("../assets/components/pill_btn_hover_light.png");
    pub const PILL_PRIMARY_DARK: &[u8] = include_bytes!("../assets/components/pill_primary_dark.png");
    pub const PILL_PRIMARY_HOVER_DARK: &[u8] = include_bytes!("../assets/components/pill_primary_hover_dark.png");
    pub const PILL_PRIMARY_LIGHT: &[u8] = include_bytes!("../assets/components/pill_primary_light.png");
    pub const PILL_PRIMARY_HOVER_LIGHT: &[u8] = include_bytes!("../assets/components/pill_primary_hover_light.png");
    pub const PILL_TINTED_DARK: &[u8] = include_bytes!("../assets/components/pill_tinted_dark.png");
    pub const PILL_TINTED_LIGHT: &[u8] = include_bytes!("../assets/components/pill_tinted_light.png");
    pub const PILL_DANGER_HOVER_DARK: &[u8] = include_bytes!("../assets/components/pill_danger_hover_dark.png");
    pub const PILL_DANGER_HOVER_LIGHT: &[u8] = include_bytes!("../assets/components/pill_danger_hover_light.png");

    pub const CIRCLE_BTN_DARK: &[u8] = include_bytes!("../assets/components/circle_btn_dark.png");
    pub const CIRCLE_BTN_HOVER_DARK: &[u8] = include_bytes!("../assets/components/circle_btn_hover_dark.png");
    pub const CIRCLE_BTN_LIGHT: &[u8] = include_bytes!("../assets/components/circle_btn_light.png");
    pub const CIRCLE_BTN_HOVER_LIGHT: &[u8] = include_bytes!("../assets/components/circle_btn_hover_light.png");
    pub const CIRCLE_BTN_DANGER_DARK: &[u8] = include_bytes!("../assets/components/circle_btn_danger_dark.png");
    pub const CIRCLE_BTN_DANGER_LIGHT: &[u8] = include_bytes!("../assets/components/circle_btn_danger_light.png");
    pub const PLAY_DISC_DARK: &[u8] = include_bytes!("../assets/components/play_disc_dark.png");
    pub const PLAY_DISC_HOVER_DARK: &[u8] = include_bytes!("../assets/components/play_disc_hover_dark.png");
    pub const PLAY_DISC_LIGHT: &[u8] = include_bytes!("../assets/components/play_disc_light.png");
    pub const PLAY_DISC_HOVER_LIGHT: &[u8] = include_bytes!("../assets/components/play_disc_hover_light.png");

    pub const TRACK_RECESSED_DARK: &[u8] = include_bytes!("../assets/components/track_recessed_dark.png");
    pub const TRACK_RECESSED_LIGHT: &[u8] = include_bytes!("../assets/components/track_recessed_light.png");
    pub const FILL_ACCENT: &[u8] = include_bytes!("../assets/components/fill_accent.png");
    pub const FILL_GREEN: &[u8] = include_bytes!("../assets/components/fill_green.png");
    pub const FILL_AMBER: &[u8] = include_bytes!("../assets/components/fill_amber.png");
    pub const FILL_DANGER: &[u8] = include_bytes!("../assets/components/fill_danger.png");

    pub const SWITCH_TRACK_DARK: &[u8] = include_bytes!("../assets/components/switch_track_dark.png");
    pub const SWITCH_TRACK_LIGHT: &[u8] = include_bytes!("../assets/components/switch_track_light.png");
    pub const SWITCH_TRACK_ON_DARK: &[u8] = include_bytes!("../assets/components/switch_track_on_dark.png");
    pub const SWITCH_TRACK_ON_LIGHT: &[u8] = include_bytes!("../assets/components/switch_track_on_light.png");
    pub const GLASS_KNOB: &[u8] = include_bytes!("../assets/components/glass_knob.png");
    pub const GRABBER_DARK: &[u8] = include_bytes!("../assets/components/grabber_dark.png");
    pub const GRABBER_LIGHT: &[u8] = include_bytes!("../assets/components/grabber_light.png");
    pub const SCROLLBAR_THUMB_DARK: &[u8] = include_bytes!("../assets/components/scrollbar_thumb_dark.png");
    pub const SCROLLBAR_THUMB_LIGHT: &[u8] = include_bytes!("../assets/components/scrollbar_thumb_light.png");
    pub const NAV_DOT_DARK: &[u8] = include_bytes!("../assets/components/nav_dot_dark.png");
    pub const NAV_DOT_LIGHT: &[u8] = include_bytes!("../assets/components/nav_dot_light.png");
    pub const NAV_DOT_ACTIVE_DARK: &[u8] = include_bytes!("../assets/components/nav_dot_active_dark.png");
    pub const NAV_DOT_ACTIVE_LIGHT: &[u8] = include_bytes!("../assets/components/nav_dot_active_light.png");
    pub const MEDIA_TILE_DARK: &[u8] = include_bytes!("../assets/components/media_tile_dark.png");
    pub const MEDIA_TILE_LIGHT: &[u8] = include_bytes!("../assets/components/media_tile_light.png");
    pub const WATCH_BEZEL_DARK: &[u8] = include_bytes!("../assets/components/watch_bezel_dark.png");
    pub const WATCH_BEZEL_LIGHT: &[u8] = include_bytes!("../assets/components/watch_bezel_light.png");
    pub const FOCUS_WELL_DARK: &[u8] = include_bytes!("../assets/components/focus_well_dark.png");
    pub const FOCUS_WELL_LIGHT: &[u8] = include_bytes!("../assets/components/focus_well_light.png");

    pub const SHAPE_PILL_ACTIVE: &[u8] = include_bytes!("../assets/components/shape_pill_active.png");
    pub const SHAPE_PILL_DARK: &[u8] = include_bytes!("../assets/components/shape_pill_dark.png");
    pub const SHAPE_PILL_LIGHT: &[u8] = include_bytes!("../assets/components/shape_pill_light.png");
    pub const SHAPE_NOTCH_ACTIVE: &[u8] = include_bytes!("../assets/components/shape_notch_active.png");
    pub const SHAPE_NOTCH_DARK: &[u8] = include_bytes!("../assets/components/shape_notch_dark.png");
    pub const SHAPE_NOTCH_LIGHT: &[u8] = include_bytes!("../assets/components/shape_notch_light.png");
    pub const SHAPE_SLIM_ACTIVE: &[u8] = include_bytes!("../assets/components/shape_slim_active.png");
    pub const SHAPE_SLIM_DARK: &[u8] = include_bytes!("../assets/components/shape_slim_dark.png");
    pub const SHAPE_SLIM_LIGHT: &[u8] = include_bytes!("../assets/components/shape_slim_light.png");
    pub const SHAPE_DOCK_ACTIVE: &[u8] = include_bytes!("../assets/components/shape_dock_active.png");
    pub const SHAPE_DOCK_DARK: &[u8] = include_bytes!("../assets/components/shape_dock_dark.png");
    pub const SHAPE_DOCK_LIGHT: &[u8] = include_bytes!("../assets/components/shape_dock_light.png");

    pub const SWATCH_FILL_MASK: &[u8] = include_bytes!("../assets/components/swatch_fill_mask.png");
    pub const SWATCH_BEZEL_DARK: &[u8] = include_bytes!("../assets/components/swatch_bezel_dark.png");
    pub const SWATCH_BEZEL_LIGHT: &[u8] = include_bytes!("../assets/components/swatch_bezel_light.png");
    pub const LED_ORB_MASK: &[u8] = include_bytes!("../assets/components/led_orb_mask.png");
    pub const SPECTRUM_BAR_MASK: &[u8] = include_bytes!("../assets/components/spectrum_bar_mask.png");
    pub const MINI_WATCH_BEZEL_DARK: &[u8] = include_bytes!("../assets/components/mini_watch_bezel_dark.png");
    pub const MINI_WATCH_BEZEL_LIGHT: &[u8] = include_bytes!("../assets/components/mini_watch_bezel_light.png");
    pub const FOCUS_RING_MINI_DARK: &[u8] = include_bytes!("../assets/components/focus_ring_mini_dark.png");
    pub const FOCUS_RING_MINI_LIGHT: &[u8] = include_bytes!("../assets/components/focus_ring_mini_light.png");
    pub const SETTINGS_SHELL_DARK: &[u8] = include_bytes!("../assets/components/settings_shell_dark.png");
    pub const SETTINGS_SHELL_LIGHT: &[u8] = include_bytes!("../assets/components/settings_shell_light.png");
    pub const SETTINGS_SIDEBAR_DARK: &[u8] = include_bytes!("../assets/components/settings_sidebar_dark.png");
    pub const SETTINGS_SIDEBAR_LIGHT: &[u8] = include_bytes!("../assets/components/settings_sidebar_light.png");
    pub const ISLAND_WASH_DARK: &[u8] = include_bytes!("../assets/components/island_wash_dark.png");
    pub const ISLAND_WASH_LIGHT: &[u8] = include_bytes!("../assets/components/island_wash_light.png");
    pub const DIVIDER_DARK: &[u8] = include_bytes!("../assets/components/divider_dark.png");
    pub const DIVIDER_LIGHT: &[u8] = include_bytes!("../assets/components/divider_light.png");
}

#[allow(dead_code)]
pub mod peripherals {
    use hi_glass::canvas::Canvas;
    use crate::theme::Palette;

    pub const ROG_GLADIUS3_DARK: &[u8] = include_bytes!("../assets/peripherals/rog_gladius3_dark.png");
    pub const ROG_GLADIUS3_LIGHT: &[u8] = include_bytes!("../assets/peripherals/rog_gladius3_light.png");
    pub const TUF_HEADSET_DARK: &[u8] = include_bytes!("../assets/peripherals/tuf_headset_dark.png");
    pub const TUF_HEADSET_LIGHT: &[u8] = include_bytes!("../assets/peripherals/tuf_headset_light.png");
    pub const EARBUDS_DARK: &[u8] = include_bytes!("../assets/peripherals/earbuds_dark.png");
    pub const EARBUDS_LIGHT: &[u8] = include_bytes!("../assets/peripherals/earbuds_light.png");
    pub const GAMING_MOUSE_DARK: &[u8] = include_bytes!("../assets/peripherals/gaming_mouse_dark.png");
    pub const GAMING_MOUSE_LIGHT: &[u8] = include_bytes!("../assets/peripherals/gaming_mouse_light.png");
    pub const HEADSET_DARK: &[u8] = include_bytes!("../assets/peripherals/headset_dark.png");
    pub const HEADSET_LIGHT: &[u8] = include_bytes!("../assets/peripherals/headset_light.png");
    pub const KEYBOARD_DARK: &[u8] = include_bytes!("../assets/peripherals/keyboard_dark.png");
    pub const KEYBOARD_LIGHT: &[u8] = include_bytes!("../assets/peripherals/keyboard_light.png");
    pub const GAMEPAD_DARK: &[u8] = include_bytes!("../assets/peripherals/gamepad_dark.png");
    pub const GAMEPAD_LIGHT: &[u8] = include_bytes!("../assets/peripherals/gamepad_light.png");
    pub const SPEAKER_DARK: &[u8] = include_bytes!("../assets/peripherals/speaker_dark.png");
    pub const SPEAKER_LIGHT: &[u8] = include_bytes!("../assets/peripherals/speaker_light.png");
    pub const PHONE_DARK: &[u8] = include_bytes!("../assets/peripherals/phone_dark.png");
    pub const PHONE_LIGHT: &[u8] = include_bytes!("../assets/peripherals/phone_light.png");
    pub const LAPTOP_DARK: &[u8] = include_bytes!("../assets/peripherals/laptop_dark.png");
    pub const LAPTOP_LIGHT: &[u8] = include_bytes!("../assets/peripherals/laptop_light.png");
    pub const UPS_DARK: &[u8] = include_bytes!("../assets/peripherals/ups_dark.png");
    pub const UPS_LIGHT: &[u8] = include_bytes!("../assets/peripherals/ups_light.png");
    pub const BLUETOOTH_DARK: &[u8] = include_bytes!("../assets/peripherals/bluetooth_dark.png");
    pub const BLUETOOTH_LIGHT: &[u8] = include_bytes!("../assets/peripherals/bluetooth_light.png");

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum PeripheralModel {
        RogGladius3,
        TufHeadset,
        Earbuds,
        GamingMouse,
        Headset,
        Keyboard,
        Gamepad,
        Speaker,
        Phone,
        Laptop,
        Ups,
        Bluetooth,
    }

    pub fn classify(name: &str, kind: &str) -> PeripheralModel {
        let lower = name.trim().to_ascii_lowercase();
        let k = kind.trim().to_ascii_lowercase();

        if lower.contains("gladius")
            || (lower.contains("rog")
                && (k == "mouse"
                    || lower.contains("mouse")
                    || lower.contains("keris")
                    || lower.contains("harpe")
                    || lower.contains("chakram")
                    || lower.contains("spatha")))
        {
            return PeripheralModel::RogGladius3;
        }
        if lower.contains("tuf")
            && (k == "headset"
                || k == "headphones"
                || lower.contains("headset")
                || lower.contains("h1")
                || lower.contains("h3")
                || lower.contains("h5")
                || lower.contains("h7"))
        {
            return PeripheralModel::TufHeadset;
        }
        let is_earbuds = lower.contains("maxstar")
            || lower.contains("mqt")
            || lower.contains("earbud")
            || lower.contains("earphone")
            || lower.contains("airpod")
            || lower.contains("buds")
            || lower.contains("tws")
            || lower.contains("in-ear")
            || lower.contains("open-ear")
            || lower.contains("wf-")
            || lower.contains("nothing ear")
            || lower.contains("freebuds")
            || lower.contains("soundcore")
            || lower.contains("qcy")
            || lower.contains("tozo")
            || lower.contains("monster");
        if is_earbuds && matches!(k.as_str(), "headset" | "headphones" | "earbuds" | "bluetooth" | "speaker") {
            return PeripheralModel::Earbuds;
        }

        match k.as_str() {
            "mouse" => PeripheralModel::GamingMouse,
            "headset" | "headphones" => PeripheralModel::Headset,
            "earbuds" => PeripheralModel::Earbuds,
            "keyboard" => PeripheralModel::Keyboard,
            "gamepad" | "controller" => PeripheralModel::Gamepad,
            "speaker" => PeripheralModel::Speaker,
            "phone" | "smartphone" => PeripheralModel::Phone,
            "laptop" | "system" | "pc" => PeripheralModel::Laptop,
            "ups" => PeripheralModel::Ups,
            _ => PeripheralModel::Bluetooth,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(c: &mut Canvas<'_>, name: &str, kind: &str, x: f32, y: f32, size: f32, pal: &Palette, alpha: f32) {
        let model = classify(name, kind);
        let (id, bytes) = match (model, pal.is_dark) {
            (PeripheralModel::RogGladius3, true) => ("periph/rog_gladius3_dark", ROG_GLADIUS3_DARK),
            (PeripheralModel::RogGladius3, false) => ("periph/rog_gladius3_light", ROG_GLADIUS3_LIGHT),
            (PeripheralModel::TufHeadset, true) => ("periph/tuf_headset_dark", TUF_HEADSET_DARK),
            (PeripheralModel::TufHeadset, false) => ("periph/tuf_headset_light", TUF_HEADSET_LIGHT),
            (PeripheralModel::Earbuds, true) => ("periph/earbuds_dark", EARBUDS_DARK),
            (PeripheralModel::Earbuds, false) => ("periph/earbuds_light", EARBUDS_LIGHT),
            (PeripheralModel::GamingMouse, true) => ("periph/gaming_mouse_dark", GAMING_MOUSE_DARK),
            (PeripheralModel::GamingMouse, false) => ("periph/gaming_mouse_light", GAMING_MOUSE_LIGHT),
            (PeripheralModel::Headset, true) => ("periph/headset_dark", HEADSET_DARK),
            (PeripheralModel::Headset, false) => ("periph/headset_light", HEADSET_LIGHT),
            (PeripheralModel::Keyboard, true) => ("periph/keyboard_dark", KEYBOARD_DARK),
            (PeripheralModel::Keyboard, false) => ("periph/keyboard_light", KEYBOARD_LIGHT),
            (PeripheralModel::Gamepad, true) => ("periph/gamepad_dark", GAMEPAD_DARK),
            (PeripheralModel::Gamepad, false) => ("periph/gamepad_light", GAMEPAD_LIGHT),
            (PeripheralModel::Speaker, true) => ("periph/speaker_dark", SPEAKER_DARK),
            (PeripheralModel::Speaker, false) => ("periph/speaker_light", SPEAKER_LIGHT),
            (PeripheralModel::Phone, true) => ("periph/phone_dark", PHONE_DARK),
            (PeripheralModel::Phone, false) => ("periph/phone_light", PHONE_LIGHT),
            (PeripheralModel::Laptop, true) => ("periph/laptop_dark", LAPTOP_DARK),
            (PeripheralModel::Laptop, false) => ("periph/laptop_light", LAPTOP_LIGHT),
            (PeripheralModel::Ups, true) => ("periph/ups_dark", UPS_DARK),
            (PeripheralModel::Ups, false) => ("periph/ups_light", UPS_LIGHT),
            (PeripheralModel::Bluetooth, true) => ("periph/bluetooth_dark", BLUETOOTH_DARK),
            (PeripheralModel::Bluetooth, false) => ("periph/bluetooth_light", BLUETOOTH_LIGHT),
        };
        c.draw_png_sprite(id, bytes, x, y, size, size, alpha);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_peripheral_icon(
    c: &mut Canvas<'_>,
    name: &str,
    kind: &str,
    x: f32,
    y: f32,
    size: f32,
    pal: &Palette,
    alpha: f32,
) {
    peripherals::draw(c, name, kind, x, y, size, pal, alpha);
}

#[allow(dead_code)]
pub mod icons {
    use hi_glass::canvas::{Canvas, Color};

    #[derive(Clone, Copy)]
    pub struct IconDef {
        pub id: &'static str,
        pub png: &'static [u8],
    }

    pub const SETTINGS: IconDef = IconDef { id: "icon/settings", png: include_bytes!("../assets/icons_png/settings.png") };
    pub const MIC: IconDef = IconDef { id: "icon/mic", png: include_bytes!("../assets/icons_png/mic.png") };
    pub const MIC_OFF: IconDef = IconDef { id: "icon/micoff", png: include_bytes!("../assets/icons_png/micoff.png") };
    pub const VOLUME_2: IconDef = IconDef { id: "icon/volume2", png: include_bytes!("../assets/icons_png/volume2.png") };
    pub const VOLUME_1: IconDef = IconDef { id: "icon/volume1", png: include_bytes!("../assets/icons_png/volume1.png") };
    pub const VOLUME_X: IconDef = IconDef { id: "icon/volumex", png: include_bytes!("../assets/icons_png/volumex.png") };
    pub const AUDIO_LINES: IconDef = IconDef { id: "icon/audio_lines", png: include_bytes!("../assets/icons_png/audio_lines.png") };
    pub const PLAY: IconDef = IconDef { id: "icon/play", png: include_bytes!("../assets/icons_png/play.png") };
    pub const PAUSE: IconDef = IconDef { id: "icon/pause", png: include_bytes!("../assets/icons_png/pause.png") };
    pub const COPY: IconDef = IconDef { id: "icon/copy", png: include_bytes!("../assets/icons_png/copy.png") };
    pub const CHECK: IconDef = IconDef { id: "icon/check", png: include_bytes!("../assets/icons_png/check.png") };
    pub const REFRESH: IconDef = IconDef { id: "icon/refresh", png: include_bytes!("../assets/icons_png/refresh.png") };
    pub const ROTATE_CCW: IconDef = IconDef { id: "icon/rotate_ccw", png: include_bytes!("../assets/icons_png/rotate_ccw.png") };
    pub const SLIDERS: IconDef = IconDef { id: "icon/sliders", png: include_bytes!("../assets/icons_png/sliders.png") };
    pub const PLUS: IconDef = IconDef { id: "icon/plus", png: include_bytes!("../assets/icons_png/plus.png") };
    pub const X: IconDef = IconDef { id: "icon/x", png: include_bytes!("../assets/icons_png/x.png") };
    pub const CHEVRON_LEFT: IconDef = IconDef { id: "icon/chevron_left", png: include_bytes!("../assets/icons_png/chevron_left.png") };
    pub const CHEVRON_RIGHT: IconDef = IconDef { id: "icon/chevron_right", png: include_bytes!("../assets/icons_png/chevron_right.png") };
    pub const SPARKLES: IconDef = IconDef { id: "icon/sparkles", png: include_bytes!("../assets/icons_png/sparkles.png") };
    pub const CPU: IconDef = IconDef { id: "icon/cpu", png: include_bytes!("../assets/icons_png/cpu.png") };
    pub const MESSAGE_SQUARE: IconDef = IconDef { id: "icon/message_square", png: include_bytes!("../assets/icons_png/message_square.png") };
    pub const EXTERNAL_LINK: IconDef = IconDef { id: "icon/external_link", png: include_bytes!("../assets/icons_png/external_link.png") };
    pub const PIN: IconDef = IconDef { id: "icon/pin", png: include_bytes!("../assets/icons_png/pin.png") };
    pub const PIN_OFF: IconDef = IconDef { id: "icon/pin_off", png: include_bytes!("../assets/icons_png/pin_off.png") };
    pub const ZAP: IconDef = IconDef { id: "icon/zap", png: include_bytes!("../assets/icons_png/zap.png") };
    pub const ACTIVITY: IconDef = IconDef { id: "icon/activity", png: include_bytes!("../assets/icons_png/activity.png") };
    pub const BELL: IconDef = IconDef { id: "icon/bell", png: include_bytes!("../assets/icons_png/bell.png") };
    pub const TRASH: IconDef = IconDef { id: "icon/trash", png: include_bytes!("../assets/icons_png/trash.png") };
    pub const DOWNLOAD: IconDef = IconDef { id: "icon/download", png: include_bytes!("../assets/icons_png/download.png") };
    pub const LAYERS: IconDef = IconDef { id: "icon/layers", png: include_bytes!("../assets/icons_png/layers.png") };
    pub const GLOBE: IconDef = IconDef { id: "icon/globe", png: include_bytes!("../assets/icons_png/globe.png") };
    pub const MOUSE: IconDef = IconDef { id: "icon/mouse", png: include_bytes!("../assets/icons_png/mouse.png") };
    pub const HEADPHONES: IconDef = IconDef { id: "icon/headphones", png: include_bytes!("../assets/icons_png/headphones.png") };
    pub const KEYBOARD: IconDef = IconDef { id: "icon/keyboard", png: include_bytes!("../assets/icons_png/keyboard.png") };
    pub const GAMEPAD: IconDef = IconDef { id: "icon/gamepad", png: include_bytes!("../assets/icons_png/gamepad.png") };
    pub const LAPTOP: IconDef = IconDef { id: "icon/laptop", png: include_bytes!("../assets/icons_png/laptop.png") };
    pub const SMARTPHONE: IconDef = IconDef { id: "icon/smartphone", png: include_bytes!("../assets/icons_png/smartphone.png") };
    pub const SPEAKER: IconDef = IconDef { id: "icon/speaker", png: include_bytes!("../assets/icons_png/speaker.png") };
    pub const BLUETOOTH: IconDef = IconDef { id: "icon/bluetooth", png: include_bytes!("../assets/icons_png/bluetooth.png") };
    pub const UPLOAD: IconDef = IconDef { id: "icon/upload", png: include_bytes!("../assets/icons_png/upload.png") };
    pub const CHEVRON_UP: IconDef = IconDef { id: "icon/chevron_up", png: include_bytes!("../assets/icons_png/chevron_up.png") };
    pub const FILE: IconDef = IconDef { id: "icon/file", png: include_bytes!("../assets/icons_png/file.png") };
    pub const FOLDER: IconDef = IconDef { id: "icon/folder", png: include_bytes!("../assets/icons_png/folder.png") };

    pub fn draw(c: &mut Canvas<'_>, icon: IconDef, x: f32, y: f32, size: f32, color: Color) {
        c.draw_png_tinted(icon.id, icon.png, x, y, size, size, color);
    }

    pub fn draw_rotated(
        c: &mut Canvas<'_>,
        icon: IconDef,
        cx: f32,
        cy: f32,
        size: f32,
        angle_deg: f32,
        color: Color,
    ) {
        c.draw_png_tinted_rotated(icon.id, icon.png, cx, cy, size, size, angle_deg, color);
    }
}

pub fn tab_icon(tab: WidgetTab) -> icons::IconDef {
    match tab {
        WidgetTab::Live => icons::ACTIVITY,
        WidgetTab::Media => icons::AUDIO_LINES,
        WidgetTab::Battery => icons::ZAP,
        WidgetTab::Focus => icons::SPARKLES,
        WidgetTab::Mixer => icons::SLIDERS,
        WidgetTab::Shelf => icons::LAYERS,
        WidgetTab::Clipboard => icons::COPY,
        WidgetTab::Notes => icons::MESSAGE_SQUARE,
        WidgetTab::Inbox => icons::BELL,
        WidgetTab::Plugins => icons::CPU,
        WidgetTab::Clock => icons::GLOBE,
    }
}

/// Computes exact width for a tabular time string (`HH:MM`, `HH:MM:SS`, `MM:SS`).
#[cfg_attr(not(test), allow(dead_code))]
pub fn tabular_time_width(text: &str, size: f32) -> f32 {
    let digit_w = size * 0.68;
    let colon_w = (digit_w * 0.44).clamp(size * 0.24, size * 0.42);
    text.chars()
        .map(|ch| if ch == ':' { colon_w } else { digit_w })
        .sum()
}

/// Renders a time string with equal-width tabular digit cells and mathematically centered
/// dual-dot hardware colons (eliminating uneven proportional font kerning around `:`).
#[allow(clippy::too_many_arguments)]
pub fn draw_tabular_time(
    c: &mut Canvas<'_>,
    font: &str,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    weight: FontWeight,
    color: Color,
    colon_color: Color,
    glow: Option<([f32; 3], f32)>,
    min_flip: f32,
    sec_flip: f32,
    align: TextAlign,
) -> f32 {
    let measured_zero = c.measure_text_width(font, "0", size, weight);
    let digit_w = measured_zero.max(size * 0.64) + size * 0.08;
    let colon_w = (digit_w * 0.44).clamp(size * 0.24, size * 0.42);
    let total_w: f32 = text
        .chars()
        .map(|ch| if ch == ':' { colon_w } else { digit_w })
        .sum();
    let mut cx = match align {
        TextAlign::Left => x,
        TextAlign::Center => x + (w - total_w) * 0.5,
        TextAlign::Right => x + (w - total_w),
    };
    let cy = y + h * 0.5;
    let dot_r = (size * 0.082).clamp(1.15, 2.3);
    let dot_dy = (size * 0.165).clamp(2.2, 5.0);

    let mut seg_idx = 0usize;
    let mut buf = [0u8; 4];
    for ch in text.chars() {
        if ch == ':' {
            let dot_x = cx + colon_w * 0.5;
            draw_status_led(c, dot_x, cy - dot_dy, dot_r, colon_color);
            draw_status_led(c, dot_x, cy + dot_dy, dot_r, colon_color);
            cx += colon_w;
            seg_idx += 1;
        } else {
            let flip = match seg_idx {
                1 => min_flip,
                2 => sec_flip,
                _ => 1.0,
            };
            let s = ch.encode_utf8(&mut buf);
            if flip >= 0.99 {
                c.draw_glow_text_font(font, s, cx, y, digit_w, h, size, weight, color, glow, TextAlign::Center);
            } else {
                let ease = 1.0 - (1.0 - flip).powi(3);
                let dy = (1.0 - ease) * (size * 0.36);
                c.push_clip_rect(cx, y, digit_w, h);
                c.draw_glow_text_font(
                    font,
                    s,
                    cx,
                    y + dy,
                    digit_w,
                    h,
                    size,
                    weight,
                    color.with_alpha(color.a * ease),
                    glow,
                    TextAlign::Center,
                );
                c.pop_clip_rect();
            }
            cx += digit_w;
        }
    }
    total_w
}

#[allow(clippy::too_many_arguments)]
pub fn draw_sparkline(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, samples: &[f32], col: Color, is_dark: bool) {
    if samples.len() < 2 {
        return;
    }
    let well_col = if is_dark {
        Color::rgba(0.06, 0.07, 0.08, col.a * 0.72)
    } else {
        Color::rgba(0.86, 0.85, 0.83, col.a * 0.55)
    };
    c.draw_liquid_glass_box(x - 2.0, y - 1.0, w + 4.0, h + 2.0, 4.0, well_col, GlassKind::Concave, 0.0, is_dark, 0.36);

    let n = samples.len();
    let pts: Vec<(f32, f32)> = samples
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let px = x + (i as f32 / (n - 1) as f32) * w;
            let py = y + h - v.clamp(0.0, 1.0) * (h - 3.0) - 1.5;
            (px, py)
        })
        .collect();
    c.fill_area_curve(&pts, y + h, col.with_alpha(col.a * 0.24));
    c.draw_polyline(&pts, 2.8, col.with_alpha(col.a * 0.22));
    c.draw_polyline(&pts, 1.35, col);
    if let Some(&(lx, ly)) = pts.last() {
        c.draw_liquid_orb(lx, ly, 2.0, col, true, 0.4, is_dark);
    }
}

pub fn draw_spectrum_bars(c: &mut Canvas<'_>, x: f32, cy: f32, w: f32, max_h: f32, levels: &[f32], col: Color) {
    let bars = levels.len().max(1);
    let gap = 2.0;
    let bw = ((w - gap * (bars as f32 - 1.0)) / bars as f32).max(2.2);
    for (i, &lvl) in levels.iter().enumerate() {
        let bh = (max_h * lvl.clamp(0.10, 1.0)).max(3.5);
        let bx = x + i as f32 * (bw + gap);
        c.draw_liquid_tube(bx, cy - bh * 0.5, bw, bh, col, col.a);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_mini_clock(
    c: &mut Canvas<'_>,
    cx: f32,
    cy: f32,
    r: f32,
    hour: u32,
    min: u32,
    sec_f: f32,
    ink: Color,
    accent: Color,
    is_dark: bool,
) {
    let a = ink.a.clamp(0.0, 1.0);
    let well = if is_dark {
        Color::rgba(0.07, 0.08, 0.09, a)
    } else {
        Color::rgba(0.92, 0.90, 0.86, a)
    };
    c.draw_liquid_glass_box(cx - r, cy - r, r * 2.0, r * 2.0, r, well, GlassKind::Concave, 0.0, is_dark, 0.44);
    let h_ang = (((hour % 12) as f32 + min as f32 / 60.0) * 30.0 - 90.0).to_radians();
    let m_ang = ((min as f32 + sec_f / 60.0) * 6.0 - 90.0).to_radians();
    let s_ang = (sec_f * 6.0 - 90.0).to_radians();
    c.draw_line(cx, cy, cx + r * 0.50 * h_ang.cos(), cy + r * 0.50 * h_ang.sin(), (r * 0.17).clamp(1.3, 2.2), ink);
    c.draw_line(cx, cy, cx + r * 0.72 * m_ang.cos(), cy + r * 0.72 * m_ang.sin(), (r * 0.13).clamp(1.1, 1.8), ink);
    c.draw_line(cx, cy, cx + r * 0.78 * s_ang.cos(), cy + r * 0.78 * s_ang.sin(), 1.0, accent);
    c.draw_liquid_orb(cx, cy, (r * 0.15).clamp(1.3, 2.1), accent, true, 0.3, is_dark);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_watch_dial(
    c: &mut Canvas<'_>,
    cx: f32,
    cy: f32,
    r: f32,
    hour: u32,
    min: u32,
    sec_f: f32,
    ink: Color,
    accent: Color,
    is_dark: bool,
) {
    let a = ink.a.clamp(0.0, 1.0);
    let bezel = if is_dark {
        Color::rgba(0.14, 0.15, 0.17, a)
    } else {
        Color::rgba(0.95, 0.93, 0.89, a)
    };
    let well = if is_dark {
        Color::rgba(0.06, 0.07, 0.08, a)
    } else {
        Color::rgba(0.89, 0.87, 0.83, a)
    };
    c.draw_liquid_glass_box(cx - r - 2.0, cy - r - 2.0, (r + 2.0) * 2.0, (r + 2.0) * 2.0, r + 2.0, bezel, GlassKind::Convex, 0.15, is_dark, 0.30);
    c.draw_liquid_glass_box(cx - r + 1.5, cy - r + 1.5, (r - 1.5) * 2.0, (r - 1.5) * 2.0, r - 1.5, well, GlassKind::Concave, 0.0, is_dark, 0.48);

    for i in 0..12 {
        let ang = (i as f32 * 30.0 - 90.0).to_radians();
        let major = i % 3 == 0;
        let inner = if major { r * 0.70 } else { r * 0.80 };
        c.draw_line(
            cx + inner * ang.cos(),
            cy + inner * ang.sin(),
            cx + r * 0.89 * ang.cos(),
            cy + r * 0.89 * ang.sin(),
            if major { 1.6 } else { 0.9 },
            ink.with_alpha(ink.a * if major { 0.72 } else { 0.42 }),
        );
    }
    let h_ang = (((hour % 12) as f32 + min as f32 / 60.0) * 30.0 - 90.0).to_radians();
    let m_ang = ((min as f32 + sec_f / 60.0) * 6.0 - 90.0).to_radians();
    let s_ang = (sec_f * 6.0 - 90.0).to_radians();
    let sh = Color::rgba(0.0, 0.0, 0.0, if is_dark { 0.35 } else { 0.18 } * a);
    c.draw_line(cx + 0.6, cy + 1.0, cx + 0.6 + r * 0.48 * h_ang.cos(), cy + 1.0 + r * 0.48 * h_ang.sin(), (r * 0.16).clamp(1.5, 2.5), sh);
    c.draw_line(cx + 0.6, cy + 1.0, cx + 0.6 + r * 0.70 * m_ang.cos(), cy + 1.0 + r * 0.70 * m_ang.sin(), (r * 0.12).clamp(1.2, 2.0), sh);

    c.draw_line(cx, cy, cx + r * 0.48 * h_ang.cos(), cy + r * 0.48 * h_ang.sin(), (r * 0.15).clamp(1.4, 2.4), ink);
    c.draw_line(cx, cy, cx + r * 0.70 * m_ang.cos(), cy + r * 0.70 * m_ang.sin(), (r * 0.11).clamp(1.1, 1.9), ink);
    c.draw_line(cx - r * 0.18 * s_ang.cos(), cy - r * 0.18 * s_ang.sin(), cx + r * 0.76 * s_ang.cos(), cy + r * 0.76 * s_ang.sin(), 1.15, accent);
    c.draw_liquid_orb(cx, cy, (r * 0.14).clamp(1.4, 2.2), accent, true, 0.4, is_dark);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillStyle {
    Primary,
    Tinted,
    Glass,
    DangerHover,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarTone {
    Accent,
    Green,
    Amber,
    Danger,
}

impl BarTone {
    pub fn from_pct(pct: u8, charging: bool) -> Self {
        if charging || pct > 50 {
            Self::Green
        } else if pct <= 20 {
            Self::Danger
        } else {
            Self::Amber
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_glass_pill_btn(
    c: &mut Canvas<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    style: PillStyle,
    hovered: bool,
    pal: &Palette,
    a: f32,
) {
    let hov = if hovered { 1.0 } else { 0.0 };
    let r = h * 0.5;
    let text_col = match style {
        PillStyle::Primary => {
            c.draw_liquid_glass_box(x, y, w, h, r, pal.accent.with_alpha(a), GlassKind::Jewel, hov, pal.is_dark, 0.70);
            Color::rgba(1.0, 0.99, 0.98, a)
        }
        PillStyle::Tinted => {
            c.draw_liquid_glass_box(x, y, w, h, r, pal.accent.with_alpha(a), GlassKind::Jewel, hov, pal.is_dark, if pal.is_dark { 0.68 } else { 0.72 });
            Color::rgba(1.0, 0.99, 0.98, a)
        }
        PillStyle::DangerHover => {
            c.draw_liquid_glass_box(x, y, w, h, r, pal.danger.with_alpha(a), GlassKind::Jewel, hov, pal.is_dark, 0.62);
            Color::rgba(1.0, 0.99, 0.98, a)
        }
        PillStyle::Glass => {
            let tint = if pal.is_dark {
                Color::rgba(0.18, 0.19, 0.21, a)
            } else {
                Color::rgba(0.97, 0.96, 0.94, a)
            };
            c.draw_liquid_glass_box(x, y, w, h, r, tint, GlassKind::Convex, hov, pal.is_dark, if pal.is_dark { 0.34 } else { 0.56 });
            pal.big_text.with_alpha(a)
        }
    };
    let font_sz = if w < 70.0 { 9.5 } else { 10.2 };
    c.draw_text_font(&pal.ui_font, label, x + 4.0, y, (w - 8.0).max(4.0), h, font_sz, FontWeight::SemiBold, text_col, TextAlign::Center);
}

pub fn draw_dock_capsule(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.06, 0.07, 0.08, a)
    } else {
        Color::rgba(0.88, 0.87, 0.84, a)
    };
    c.draw_liquid_glass_box(x, y, w, h, h * 0.5, tint, GlassKind::Concave, 0.0, pal.is_dark, if pal.is_dark { 0.46 } else { 0.44 });
}

pub fn draw_dock_lens(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.24, 0.25, 0.28, a)
    } else {
        Color::rgba(1.0, 1.0, 1.0, a)
    };
    c.draw_liquid_glass_box(x, y, w, h, h * 0.5, tint, GlassKind::Convex, 0.65, pal.is_dark, if pal.is_dark { 0.30 } else { 0.66 });
}

pub fn draw_dock_tab_hover(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.24, 0.25, 0.28, a)
    } else {
        Color::rgba(1.0, 1.0, 1.0, a)
    };
    c.draw_liquid_glass_box(x, y, w, h, h * 0.5, tint, GlassKind::Convex, 0.25, pal.is_dark, 0.18);
}

pub fn draw_sidebar_pill(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.22, 0.23, 0.26, a)
    } else {
        Color::rgba(1.0, 1.0, 1.0, a)
    };
    c.draw_liquid_glass_box(x, y, w, h, h * 0.5, tint, GlassKind::Convex, 0.50, pal.is_dark, if pal.is_dark { 0.34 } else { 0.68 });
    c.draw_liquid_tube(x + 4.0, y + 8.0, 3.0, h - 16.0, pal.accent, a);
}

pub fn draw_circle_glass_btn(c: &mut Canvas<'_>, x: f32, y: f32, d: f32, hovered: bool, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.18, 0.19, 0.22, a)
    } else {
        Color::rgba(0.98, 0.97, 0.95, a)
    };
    c.draw_liquid_glass_box(x, y, d, d, d * 0.5, tint, GlassKind::Convex, if hovered { 1.0 } else { 0.0 }, pal.is_dark, if pal.is_dark { 0.34 } else { 0.58 });
}

pub fn draw_circle_danger_btn(c: &mut Canvas<'_>, x: f32, y: f32, d: f32, pal: &Palette, a: f32) {
    c.draw_liquid_glass_box(x, y, d, d, d * 0.5, pal.danger.with_alpha(a), GlassKind::Jewel, 0.45, pal.is_dark, 0.52);
}

pub fn draw_play_disc(c: &mut Canvas<'_>, x: f32, y: f32, d: f32, hovered: bool, pal: &Palette, a: f32) {
    c.draw_liquid_glass_box(
        x,
        y,
        d,
        d,
        d * 0.5,
        pal.accent.with_alpha(a),
        GlassKind::Jewel,
        if hovered { 1.0 } else { 0.18 },
        pal.is_dark,
        0.74,
    );
}

pub fn draw_glass_card(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.10, 0.11, 0.13, a)
    } else {
        Color::rgba(0.96, 0.95, 0.92, a)
    };
    c.draw_liquid_glass_box(x, y, w, h, 12.0, tint, GlassKind::Concave, 0.0, pal.is_dark, if pal.is_dark { 0.42 } else { 0.52 });
}

pub fn draw_glass_card_selected(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, a: f32) {
    c.draw_liquid_glass_box(x, y, w, h, 12.0, pal.accent.with_alpha(a), GlassKind::Concave, 0.85, pal.is_dark, 0.24);
}

pub fn draw_dropzone(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.08, 0.09, 0.10, a)
    } else {
        Color::rgba(0.92, 0.91, 0.88, a)
    };
    c.draw_liquid_glass_box(x, y, w, h, 14.0, tint, GlassKind::Concave, 0.0, pal.is_dark, 0.36);
    let (id, bytes) = if pal.is_dark {
        ("kit/dropzone_dark", kit::DROPZONE_DARK)
    } else {
        ("kit/dropzone_light", kit::DROPZONE_LIGHT)
    };
    c.draw_png_9slice(id, bytes, x, y, w, h, 14.0, 14.0, 2.0, a * 0.75);
}

pub fn draw_input_field(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.07, 0.08, 0.09, a)
    } else {
        Color::rgba(0.94, 0.93, 0.90, a)
    };
    c.draw_liquid_glass_box(x, y, w, h, 8.0, tint, GlassKind::Concave, 0.0, pal.is_dark, 0.45);
}

pub fn draw_hud_toast(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.18, 0.19, 0.22, a)
    } else {
        Color::rgba(0.98, 0.97, 0.95, a)
    };
    c.draw_liquid_glass_box(x, y, w, h, h * 0.5, tint, GlassKind::Convex, 0.35, pal.is_dark, if pal.is_dark { 0.45 } else { 0.72 });
}

pub fn draw_row_hover(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.24, 0.25, 0.28, a)
    } else {
        Color::rgba(1.0, 1.0, 1.0, a)
    };
    c.draw_liquid_glass_box(x, y, w, h, 8.0, tint, GlassKind::Convex, 0.20, pal.is_dark, 0.20);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_grabber(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, hovered: bool, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.45, 0.46, 0.50, a * if hovered { 0.95 } else { 0.55 })
    } else {
        Color::rgba(0.25, 0.25, 0.28, a * if hovered { 0.80 } else { 0.40 })
    };
    c.draw_liquid_glass_box(x, y, w, h, h * 0.5, tint, GlassKind::Convex, if hovered { 0.8 } else { 0.0 }, pal.is_dark, 0.55);
}

pub fn draw_scrollbar_thumb(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.42, 0.43, 0.48, a)
    } else {
        Color::rgba(0.32, 0.32, 0.36, a)
    };
    c.draw_liquid_glass_box(x, y, w, h, w * 0.5, tint, GlassKind::Convex, 0.0, pal.is_dark, 0.55);
}

pub fn draw_nav_dot(c: &mut Canvas<'_>, x: f32, y: f32, d: f32, pal: &Palette, alpha: f32) {
    let col = if pal.is_dark {
        Color::rgba(0.48, 0.50, 0.54, alpha * 0.82)
    } else {
        Color::rgba(0.45, 0.46, 0.50, alpha * 0.72)
    };
    c.draw_liquid_orb(x + d * 0.5, y + d * 0.5, d * 0.5, col, false, 0.0, pal.is_dark);
}

pub fn draw_nav_dot_active(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, alpha: f32) {
    c.draw_liquid_glass_box(x, y, w, h, w * 0.5, pal.accent.with_alpha(alpha), GlassKind::Jewel, 0.5, pal.is_dark, 0.80);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_shape_preview(
    c: &mut Canvas<'_>,
    shape: IslandShape,
    x: f32,
    y: f32,
    w: f32,
    active: bool,
    pal: &Palette,
    alpha: f32,
) {
    let (id, bytes, sw, sh, oy) = match (shape, active, pal.is_dark) {
        (IslandShape::Floating, true, _) => ("kit/shape_pill_active", kit::SHAPE_PILL_ACTIVE, 44.0, 12.0, 6.0),
        (IslandShape::Floating, false, true) => ("kit/shape_pill_dark", kit::SHAPE_PILL_DARK, 44.0, 12.0, 6.0),
        (IslandShape::Floating, false, false) => ("kit/shape_pill_light", kit::SHAPE_PILL_LIGHT, 44.0, 12.0, 6.0),
        (IslandShape::Notch, true, _) => ("kit/shape_notch_active", kit::SHAPE_NOTCH_ACTIVE, 44.0, 14.0, 1.0),
        (IslandShape::Notch, false, true) => ("kit/shape_notch_dark", kit::SHAPE_NOTCH_DARK, 44.0, 14.0, 1.0),
        (IslandShape::Notch, false, false) => ("kit/shape_notch_light", kit::SHAPE_NOTCH_LIGHT, 44.0, 14.0, 1.0),
        (IslandShape::Minimal, true, _) => ("kit/shape_slim_active", kit::SHAPE_SLIM_ACTIVE, 52.0, 8.0, 1.0),
        (IslandShape::Minimal, false, true) => ("kit/shape_slim_dark", kit::SHAPE_SLIM_DARK, 52.0, 8.0, 1.0),
        (IslandShape::Minimal, false, false) => ("kit/shape_slim_light", kit::SHAPE_SLIM_LIGHT, 52.0, 8.0, 1.0),
        (IslandShape::Dock, true, _) => ("kit/shape_dock_active", kit::SHAPE_DOCK_ACTIVE, 48.0, 14.0, 5.0),
        (IslandShape::Dock, false, true) => ("kit/shape_dock_dark", kit::SHAPE_DOCK_DARK, 48.0, 14.0, 5.0),
        (IslandShape::Dock, false, false) => ("kit/shape_dock_light", kit::SHAPE_DOCK_LIGHT, 48.0, 14.0, 5.0),
    };
    c.draw_png_sprite(id, bytes, x + (w - sw) * 0.5, y + oy, sw, sh, alpha);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_color_swatch(c: &mut Canvas<'_>, x: f32, y: f32, d: f32, color: Color, pal: &Palette, alpha: f32) {
    c.draw_liquid_orb(x + d * 0.5, y + d * 0.5, d * 0.5, color.with_alpha(color.a * alpha), true, 0.25, pal.is_dark);
}

pub fn draw_status_led(c: &mut Canvas<'_>, cx: f32, cy: f32, r: f32, color: Color) {
    if color.a <= 0.002 || r <= 0.0 {
        return;
    }
    c.draw_liquid_orb(cx, cy, r, color, true, 0.35, true);
}

pub fn draw_divider(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, pal: &Palette, alpha: f32) {
    let (id, bytes) = if pal.is_dark {
        ("kit/divider_dark", kit::DIVIDER_DARK)
    } else {
        ("kit/divider_light", kit::DIVIDER_LIGHT)
    };
    c.draw_png_sprite(id, bytes, x, y, w, 1.5, alpha);
}

pub fn draw_settings_shell(c: &mut Canvas<'_>, w: f32, h: f32, pal: &Palette, alpha: f32) {
    let (id, bytes) = if pal.is_dark {
        ("kit/settings_shell_dark", kit::SETTINGS_SHELL_DARK)
    } else {
        ("kit/settings_shell_light", kit::SETTINGS_SHELL_LIGHT)
    };
    c.draw_png_9slice(id, bytes, 0.0, 0.0, w, h, 18.0, 18.0, 2.0, alpha);
}

pub fn draw_settings_sidebar(c: &mut Canvas<'_>, w: f32, h: f32, pal: &Palette, alpha: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.06, 0.07, 0.08, alpha)
    } else {
        Color::rgba(0.88, 0.87, 0.84, alpha)
    };
    c.draw_liquid_glass_box(0.0, 0.0, w, h, 0.0, tint, GlassKind::Concave, 0.0, pal.is_dark, 0.45);
}

#[allow(dead_code)]
pub fn draw_island_wash(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, h: f32, pal: &Palette, alpha: f32) {
    let (id, bytes) = if pal.is_dark {
        ("kit/island_wash_dark", kit::ISLAND_WASH_DARK)
    } else {
        ("kit/island_wash_light", kit::ISLAND_WASH_LIGHT)
    };
    c.draw_png_9slice(id, bytes, x, y, w, h, 16.0, 16.0, 2.0, alpha);
}

pub fn draw_focus_ring_mini(c: &mut Canvas<'_>, cx: f32, cy: f32, r: f32, pal: &Palette, alpha: f32) {
    let well = if pal.is_dark {
        Color::rgba(0.08, 0.09, 0.10, alpha)
    } else {
        Color::rgba(0.85, 0.84, 0.82, alpha)
    };
    c.draw_liquid_glass_box(cx - r, cy - r, r * 2.0, r * 2.0, r, well, GlassKind::Concave, 0.0, pal.is_dark, 0.42);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_progress_bar(
    c: &mut Canvas<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    ratio: f32,
    tone: BarTone,
    pal: &Palette,
    a: f32,
) {
    let track_col = if pal.is_dark {
        Color::rgba(0.07, 0.08, 0.09, a)
    } else {
        Color::rgba(0.84, 0.83, 0.80, a)
    };
    c.draw_liquid_glass_box(x, y, w, h, h * 0.5, track_col, GlassKind::Concave, 0.0, pal.is_dark, 0.46);
    let r = ratio.clamp(0.0, 1.0);
    if r > 0.005 {
        let fill_col = match tone {
            BarTone::Accent => pal.accent,
            BarTone::Green => pal.green,
            BarTone::Amber => pal.gold,
            BarTone::Danger => pal.danger,
        };
        let fw = (w * r).max(h).min(w);
        c.draw_liquid_tube(x, y, fw, h, fill_col, a);
    }
}

pub fn draw_media_tile(c: &mut Canvas<'_>, x: f32, y: f32, s: f32, pal: &Palette, a: f32) {
    let tint = if pal.is_dark {
        Color::rgba(0.08, 0.09, 0.11, a)
    } else {
        Color::rgba(0.92, 0.90, 0.87, a)
    };
    c.draw_liquid_glass_box(x, y, s, s, 12.0, tint, GlassKind::Concave, 0.0, pal.is_dark, 0.46);
}

pub fn draw_focus_well(c: &mut Canvas<'_>, cx: f32, cy: f32, r: f32, pal: &Palette, a: f32) {
    let outer = if pal.is_dark {
        Color::rgba(0.07, 0.08, 0.09, a)
    } else {
        Color::rgba(0.88, 0.86, 0.82, a)
    };
    let inner = if pal.is_dark {
        Color::rgba(0.11, 0.12, 0.14, a)
    } else {
        Color::rgba(0.95, 0.94, 0.91, a)
    };
    c.draw_liquid_glass_box(cx - r, cy - r, r * 2.0, r * 2.0, r, outer, GlassKind::Concave, 0.0, pal.is_dark, 0.48);
    let ir = (r - 9.0).max(8.0);
    c.draw_liquid_glass_box(cx - ir, cy - ir, ir * 2.0, ir * 2.0, ir, inner, GlassKind::Convex, 0.0, pal.is_dark, 0.34);
}

pub fn draw_focus_tip_orb(c: &mut Canvas<'_>, cx: f32, cy: f32, d: f32, a: f32) {
    c.draw_liquid_orb(cx, cy, d * 0.5, Color::rgba(0.98, 0.99, 1.0, a), false, 0.65, true);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_glass_slider(
    c: &mut Canvas<'_>,
    x: f32,
    y: f32,
    w: f32,
    val: f32,
    peak: f32,
    hovered: bool,
    pal: &Palette,
    a: f32,
) {
    let inset = 7.0;
    let tx = x + inset;
    let tw = (w - inset * 2.0).max(8.0);
    let track_h = 7.0;
    let track_y = y + 4.5;
    let v = val.clamp(0.0, 1.0);

    let track_col = if pal.is_dark {
        Color::rgba(0.07, 0.08, 0.09, a)
    } else {
        Color::rgba(0.84, 0.83, 0.80, a)
    };
    c.draw_liquid_glass_box(tx, track_y, tw, track_h, track_h * 0.5, track_col, GlassKind::Concave, 0.0, pal.is_dark, 0.48);
    if peak > 0.01 {
        c.draw_liquid_tube(tx, track_y, (tw * peak.clamp(0.0, 1.0)).max(track_h), track_h, pal.gold, 0.35 * a);
    }
    if v > 0.005 {
        c.draw_liquid_tube(tx, track_y, (tw * v).max(track_h), track_h, pal.accent, a);
    }
    let kx = tx + tw * v;
    let ky = track_y + track_h * 0.5;
    let knob_r = if hovered { 7.8 } else { 6.8 };
    let knob_col = Color::rgba(0.98, 0.99, 1.0, a);
    c.draw_liquid_orb(kx, ky, knob_r, knob_col, false, if hovered { 1.0 } else { 0.2 }, pal.is_dark);
}

pub fn draw_liquid_switch(c: &mut Canvas<'_>, x: f32, y: f32, t: f32, pal: &Palette) {
    let t = t.clamp(0.0, 1.0);
    if t < 0.99 {
        let off_col = if pal.is_dark {
            Color::rgba(0.09, 0.10, 0.12, 1.0 - t * 0.8)
        } else {
            Color::rgba(0.83, 0.82, 0.79, 1.0 - t * 0.8)
        };
        c.draw_liquid_glass_box(x, y, 42.0, 22.0, 11.0, off_col, GlassKind::Concave, 0.0, pal.is_dark, 0.48);
    }
    if t > 0.01 {
        c.draw_liquid_glass_box(x, y, 42.0, 22.0, 11.0, pal.accent.with_alpha(t), GlassKind::Jewel, t * 0.35, pal.is_dark, 0.72);
    }
    let kx = x + 11.0 + t * 20.0;
    let ky = y + 11.0;
    c.draw_liquid_orb(kx, ky, 8.2, Color::rgba(0.99, 0.99, 1.0, 1.0), false, t * 0.3, pal.is_dark);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabular_time_width_is_uniform_for_all_digits() {
        let w1 = tabular_time_width("11:11", 28.0);
        let w2 = tabular_time_width("08:59", 28.0);
        assert!((w1 - w2).abs() < 1e-4);

        let w3 = tabular_time_width("13:55:09", 24.0);
        let w4 = tabular_time_width("00:00:00", 24.0);
        assert!((w3 - w4).abs() < 1e-4);
    }
}
