//! Android-only parts of the GUI:
//!
//! - the insets the activity reports (status and navigation bars, the
//!   camera cutout, the soft keyboard), which egui keeps content clear of
//!   (`Context::content_rect`); winit only reads them on iOS;
//! - typing on the soft keyboard: GameActivity hands the keyboard's text
//!   over as a whole (the IME edits a copy of it), which winit drops, so
//!   it's read here and passed on as typed text and backspaces. The field
//!   being typed into is kept in view above the keyboard.

use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicU32, Ordering},
};

use android_activity::AndroidApp;
use eframe::egui;

/// Left, top, right, bottom, in physical pixels.
static INSETS: Mutex<[f32; 4]> = Mutex::new([0.0; 4]);
static APP: OnceLock<(AndroidApp, egui::Context)> = OnceLock::new();
/// The keyboard's Enter/Done presses not yet passed on.
static ENTERS: AtomicU32 = AtomicU32::new(0);
static TYPED: Mutex<Typed> = Mutex::new(Typed { sent: String::new(), focus: None });
/// The keyboard request the focused text field last made ([`hold_keyboard`]).
static LAST_IME: Mutex<Option<egui::output::IMEOutput>> = Mutex::new(None);
/// What [`keep_focus_in_view`] last saw: the focused widget, the visible area.
static IN_VIEW: Mutex<Option<(Option<egui::Id>, egui::Rect)>> = Mutex::new(None);

/// The keyboard's text as passed on so far, for the field that has focus.
struct Typed {
    sent: String,
    focus: Option<egui::Id>,
}

pub fn install(app: AndroidApp, ctx: &egui::Context) {
    let _ = APP.set((app, ctx.clone()));
}

fn wake() {
    if let Some((_, ctx)) = APP.get() {
        ctx.request_repaint();
    }
}

/// `MainActivity.onInsets`: the screen area that's covered changed.
pub fn set_insets(px: [f32; 4]) {
    *INSETS.lock().unwrap_or_else(|e| e.into_inner()) = px;
    wake();
}

/// `MainActivity.onEditorAction`: Enter (or Done) on the soft keyboard.
pub fn editor_action() {
    ENTERS.fetch_add(1, Ordering::Relaxed);
    wake();
}

/// Adds this frame's insets and soft-keyboard typing to egui's input.
pub fn input(ctx: &egui::Context, raw: &mut egui::RawInput) {
    let ppp = ctx.pixels_per_point();
    let [left, top, right, bottom] = INSETS.lock().unwrap_or_else(|e| e.into_inner()).map(|v| v / ppp);
    raw.safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 { left, right, top, bottom }));

    let Some((app, _)) = APP.get() else { return };
    let mut typed = TYPED.lock().unwrap_or_else(|e| e.into_inner());
    let focus = ctx.memory(|m| m.focused());
    // winit asks for the keyboard "implicitly", which Android may ignore,
    // and only when a field first takes focus. Ask outright, and again when
    // the field is tapped after the keyboard was put away.
    let tapped_field = focus.and_then(|id| ctx.read_response(id)).is_some_and(|field| {
        raw.events
            .iter()
            .any(|e| matches!(e, egui::Event::PointerButton { pos, pressed: false, .. } if field.rect.contains(*pos)))
    });
    if ctx.text_edit_focused() && (focus != typed.focus || tapped_field) {
        app.show_soft_input(false);
    }
    let text = app.text_input_state().text;
    if focus != typed.focus {
        // Another field: what the keyboard holds so far was typed elsewhere;
        // only what it adds from here on goes to this field.
        typed.focus = focus;
        typed.sent = text;
    } else if text != typed.sent {
        // Suggestions and autocorrect rewrite the end of the text: erase
        // back to where it still matches, then type the rest.
        let same = typed.sent.chars().zip(text.chars()).take_while(|(a, b)| a == b).count();
        for _ in same..typed.sent.chars().count() {
            key(raw, egui::Key::Backspace);
        }
        let new: String = text.chars().skip(same).collect();
        for (i, line) in new.split('\n').enumerate() {
            if i > 0 {
                key(raw, egui::Key::Enter);
            }
            if !line.is_empty() {
                raw.events.push(egui::Event::Text(line.to_string()));
            }
        }
        typed.sent = text;
    }
    for _ in 0..ENTERS.swap(0, Ordering::Relaxed) {
        key(raw, egui::Key::Enter);
    }
}

fn key(raw: &mut egui::RawInput, key: egui::Key) {
    for pressed in [true, false] {
        raw.events.push(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
    }
}

/// When the keyboard opens or another field takes focus, scrolls the
/// focused field into view if it's covered. Call inside the scroll area,
/// which takes only requests made within it.
pub fn keep_focus_in_view(ui: &egui::Ui) {
    let ctx = ui.ctx();
    let now = (ctx.memory(|m| m.focused()), ui.clip_rect());
    let mut seen = IN_VIEW.lock().unwrap_or_else(|e| e.into_inner());
    if seen.replace(now) == Some(now) {
        return;
    }
    if let (Some(id), visible) = now
        && let Some(field) = ctx.read_response(id)
        && !visible.contains_rect(field.rect)
    {
        field.scroll_to_me(Some(egui::Align::Center));
    }
}

/// egui asks for the keyboard only while the focused field is on screen.
/// As the keyboard slides up it covers the field for a moment (until it's
/// scrolled into view), and winit closed the keyboard again: on phones it
/// flickered open and shut. So the request stands while a text field has
/// focus. Call after drawing.
pub fn hold_keyboard(ctx: &egui::Context) {
    let focused = ctx.text_edit_focused();
    let mut last = LAST_IME.lock().unwrap_or_else(|e| e.into_inner());
    ctx.output_mut(|o| match (o.ime, focused) {
        (Some(ime), _) => *last = Some(ime),
        (None, true) => o.ime = *last,
        (None, false) => *last = None,
    });
}

/// LCARS setup stays in the main console; Android owns the permission screens.
pub fn hosting_panel(ui: &mut egui::Ui) {
    use super::theme::{self, pal};
    let (sharing, control, message) = slipstream_platform::android::status();
    ui.label(
        egui::RichText::new(if sharing { "SCREEN SHARING ACTIVE" } else { "PHONE HOST · READY TO SET UP" })
            .font(theme::display(18.0))
            .color(if sharing { pal::GREEN() } else { pal::CYAN() }),
    );
    ui.label(
        egui::RichText::new(if control {
            "Remote input enabled. Connect again after changing this permission."
        } else {
            "1 · Enable Slipstream Remote control in Accessibility for taps, swipes and typing."
        })
        .color(pal::DIM()),
    );
    let mut action = None;
    if !control && theme::pill(ui, "Enable remote control", pal::BLUE()).clicked() {
        action = Some(0);
    }
    if !control {
        ui.label(egui::RichText::new("If Android blocks the switch: App info → menu → Allow restricted settings, then return to Accessibility.").small().color(pal::DIM()));
        if theme::pill(ui, "App info", pal::LAVENDER()).clicked() {
            action = Some(3);
        }
    }
    ui.label(egui::RichText::new("2 · Start sharing, approve Android's prompt, then connect from your PC with the ID and password above. Without accessibility, sharing is view-only.").color(pal::TEXT()));
    if theme::pill(
        ui,
        if sharing { "Stop sharing" } else { "Start sharing" },
        if sharing { pal::RED() } else { pal::GREEN() },
    )
    .clicked()
    {
        action = Some(if sharing { 2 } else { 1 });
    }
    ui.label(
        egui::RichText::new("Sharing runs in the background. Tap its notification to return.")
            .small()
            .color(pal::DIM()),
    );
    if let Some(action) = action
        && let Err(e) = slipstream_platform::android::action(action)
    {
        ui.label(egui::RichText::new(format!("Could not open phone setup: {e}")).color(pal::RED()));
    }
    if !message.is_empty() {
        ui.label(egui::RichText::new(message).small().color(pal::DIM()));
    }
    ui.add_space(10.0);
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
}
