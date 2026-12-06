use std::sync::{Arc, LazyLock};

use egui::emath::GuiRounding;
use egui::{
    self, Key, Response, Sense, Stroke, TextEdit, TextStyle, Ui, Vec2, Widget, WidgetText, emath,
    vec2,
};
use nice_plug_core::context::gui::ParamSetter;
use nice_plug_core::params::Param;
use parking_lot::Mutex;

use super::util;

/// When shift+dragging a parameter, one pixel dragged corresponds to this much change in the
/// noramlized parameter.
const GRANULAR_DRAG_MULTIPLIER: f32 = 0.0015;

static DRAG_NORMALIZED_START_VALUE_MEMORY_ID: LazyLock<egui::Id> =
    LazyLock::new(|| egui::Id::unique((file!(), 0)));
static DRAG_AMOUNT_MEMORY_ID: LazyLock<egui::Id> = LazyLock::new(|| egui::Id::unique((file!(), 1)));
static VALUE_ENTRY_MEMORY_ID: LazyLock<egui::Id> = LazyLock::new(|| egui::Id::unique((file!(), 3)));

/// A slider widget similar to [`egui::widgets::Slider`] that knows about nice-plug parameters ranges
/// and can get values for it. The slider supports double click and control click to reset,
/// shift+drag for granular dragging, text value entry by clicking on the value text.
///
/// TODO: Vertical orientation
/// TODO: Check below for more input methods that should be added
/// TODO: Decouple the logic from the drawing so we can also do things like nobs without having to
///       repeat everything
/// TODO: Add WidgetInfo annotations for accessibility
#[must_use = "You should put this widget in an ui with `ui.add(widget);`"]
pub struct ParamSlider<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,

    draw_value: bool,
    slider_width: Option<f32>,

    /// Will be set in the `ui()` function so we can request keyboard input focus on Alt+click.
    keyboard_focus_id: Option<egui::Id>,
}

impl<'a, P: Param> ParamSlider<'a, P> {
    /// Create a new slider for a parameter. Use the other methods to modify the slider before
    /// passing it to [`Ui::add()`].
    pub fn for_param(param: &'a P, setter: &'a ParamSetter<'a>) -> Self {
        Self {
            param,
            setter,

            draw_value: true,
            slider_width: None,

            keyboard_focus_id: None,
        }
    }

    /// Don't draw the text slider's current value after the slider.
    pub fn without_value(mut self) -> Self {
        self.draw_value = false;
        self
    }

    /// Set a custom width for the slider.
    pub fn with_width(mut self, width: f32) -> Self {
        self.slider_width = Some(width);
        self
    }

    fn plain_value(&self) -> P::Plain {
        self.param.modulated_plain_value()
    }

    fn normalized_value(&self) -> f32 {
        self.param.modulated_normalized_value()
    }

    fn string_value(&self) -> String {
        self.param.to_string()
    }

    /// Enable the keyboard entry part of the widget.
    fn begin_keyboard_entry(&self, ui: &Ui) {
        ui.memory_mut(|mem| mem.request_focus(self.keyboard_focus_id.unwrap()));

        // Always initialize the field to the current value, that seems nicer than having to
        // being typing from scratch
        let value_entry_mutex = ui.memory_mut(|mem| {
            mem.data
                .get_temp_mut_or_default::<Arc<Mutex<String>>>(*VALUE_ENTRY_MEMORY_ID)
                .clone()
        });
        *value_entry_mutex.lock() = self.string_value();
    }

    fn keyboard_entry_active(&self, ui: &Ui) -> bool {
        ui.memory(|mem| mem.has_focus(self.keyboard_focus_id.unwrap()))
    }

    /// Begins the gesture of a press on the slider, which [`Self::end_gesture()`] ends.
    fn begin_gesture(&self, ui: &Ui, id: egui::Id) {
        self.setter.begin_set_parameter(self.param);
        Self::set_in_gesture_memory(ui, id, true);
    }

    fn set_normalized_value(&self, normalized: f32) {
        // This snaps to the nearest plain value if the parameter is stepped in some way.
        // TODO: As an optimization, we could add a `const CONTINUOUS: bool` to the parameter to
        //       avoid this normalized->plain->normalized conversion for parameters that don't need
        //       it
        let value = self.param.preview_plain(normalized);
        if value != self.plain_value() {
            self.setter.set_parameter(self.param, value);
        }
    }

    /// Begin and end drag still need to be called when using this. Returns `false` if the string
    /// could no tbe parsed.
    fn set_from_string(&self, string: &str) -> bool {
        match self.param.string_to_normalized_value(string) {
            Some(normalized_value) => {
                self.set_normalized_value(normalized_value);
                true
            }
            None => false,
        }
    }

    /// Begin and end drag still need to be called when using this..
    fn reset_param(&self) {
        self.setter
            .set_parameter(self.param, self.param.default_plain_value());
    }

    fn granular_drag(&self, ui: &Ui, drag_delta: Vec2) {
        // Remember the intial position when we started with the granular drag. This value gets
        // reset whenever we have a normal itneraction with the slider.
        let start_value = if Self::get_drag_amount_memory(ui) == 0.0 {
            Self::set_drag_normalized_start_value_memory(ui, self.normalized_value());
            self.normalized_value()
        } else {
            Self::get_drag_normalized_start_value_memory(ui)
        };

        let total_drag_distance = drag_delta.x + Self::get_drag_amount_memory(ui);
        Self::set_drag_amount_memory(ui, total_drag_distance);

        self.set_normalized_value(
            (start_value + (total_drag_distance * GRANULAR_DRAG_MULTIPLIER)).clamp(0.0, 1.0),
        );
    }

    /// Ends the gesture that [`Self::begin_gesture()`] began.
    fn end_gesture(&self, ui: &Ui, id: egui::Id) {
        self.setter.end_set_parameter(self.param);
        Self::set_in_gesture_memory(ui, id, false);
    }

    fn get_drag_normalized_start_value_memory(ui: &Ui) -> f32 {
        ui.memory(|mem| {
            mem.data
                .get_temp(*DRAG_NORMALIZED_START_VALUE_MEMORY_ID)
                .unwrap_or(0.5)
        })
    }

    fn set_drag_normalized_start_value_memory(ui: &Ui, amount: f32) {
        ui.memory_mut(|mem| {
            mem.data
                .insert_temp(*DRAG_NORMALIZED_START_VALUE_MEMORY_ID, amount)
        });
    }

    fn get_drag_amount_memory(ui: &Ui) -> f32 {
        ui.memory(|mem| mem.data.get_temp(*DRAG_AMOUNT_MEMORY_ID).unwrap_or(0.0))
    }

    fn set_drag_amount_memory(ui: &Ui, amount: f32) {
        ui.memory_mut(|mem| mem.data.insert_temp(*DRAG_AMOUNT_MEMORY_ID, amount));
    }

    /// Whether the slider with this ID has begun a gesture that hasn't ended yet. Each slider keeps
    /// its own, so a gesture of one slider never ends or swallows another's.
    fn get_in_gesture_memory(ui: &Ui, id: egui::Id) -> bool {
        ui.memory(|mem| mem.data.get_temp(id.with("in_gesture")).unwrap_or(false))
    }

    fn set_in_gesture_memory(ui: &Ui, id: egui::Id, in_gesture: bool) {
        ui.memory_mut(|mem| mem.data.insert_temp(id.with("in_gesture"), in_gesture));
    }

    fn slider_ui(&mut self, ui: &Ui, response: &mut Response) {
        // Handle user input
        // TODO: Optionally (since it can be annoying) add scrolling behind a builder option
        //
        // A press on the slider is one gesture, from the moment the button goes down on it until
        // it goes up again, whether the press turns out to be a click or a drag: egui reports
        // `drag_stopped()` only after a drag, so a gesture ended there stayed open after a click,
        // and the next slider's gesture then ended without having begun.
        let id = response.id;
        if response.is_pointer_button_down_on() && !Self::get_in_gesture_memory(ui, id) {
            // When beginning a drag or dragging normally, reset the memory used to keep track of
            // our granular drag
            self.begin_gesture(ui, id);
            Self::set_drag_amount_memory(ui, 0.0);
        }
        if let Some(click_pos) = response.interact_pointer_pos() {
            if ui.input(|i| i.modifiers.command) {
                // Like double clicking, Ctrl+Click should reset the parameter
                self.reset_param();
                response.mark_changed();
            // // FIXME: This releases the focus again when you release the mouse button without
            // //        moving the mouse a bit for some reason
            // } else if ui.input().modifiers.alt && self.draw_value {
            //     // Allow typing in the value on an Alt+Click. Right now this is shown as part of the
            //     // value field, so it only makes sense when we're drawing that.
            //     self.begin_keyboard_entry(ui);
            } else if ui.input(|i| i.modifiers.shift) {
                // And shift dragging should switch to a more granulra input method
                self.granular_drag(ui, response.drag_delta());
                response.mark_changed();
            } else {
                let proportion =
                    emath::remap_clamp(click_pos.x, response.rect.x_range(), 0.0..=1.0) as f64;
                self.set_normalized_value(proportion as f32);
                response.mark_changed();
                Self::set_drag_amount_memory(ui, 0.0);
            }
        }
        if response.double_clicked() {
            // Comes when the second click's button goes up, so it resets within that gesture, or
            // in a gesture of its own if the press began elsewhere.
            if !Self::get_in_gesture_memory(ui, id) {
                self.begin_gesture(ui, id);
            }
            self.reset_param();
            response.mark_changed();
        }
        if !response.is_pointer_button_down_on() && Self::get_in_gesture_memory(ui, id) {
            self.end_gesture(ui, id);
        }

        // And finally draw the thing
        if ui.is_rect_visible(response.rect) {
            // We'll do a flat widget with background -> filled foreground -> slight border
            ui.painter()
                .rect_filled(response.rect, 0.0, ui.visuals().widgets.inactive.bg_fill);

            let filled_proportion = self.normalized_value();
            if filled_proportion > 0.0 {
                let mut filled_rect = response.rect;
                filled_rect.set_width(response.rect.width() * filled_proportion);
                let filled_bg = if response.hovered() {
                    util::add_hsv(ui.visuals().selection.bg_fill, 0.0, -0.1, 0.1)
                } else {
                    ui.visuals().selection.bg_fill
                };
                ui.painter().rect_filled(filled_rect, 0.0, filled_bg);
            }

            ui.painter().rect_stroke(
                response.rect,
                0.0,
                Stroke::new(1.0f32, ui.visuals().widgets.active.bg_fill),
                egui::StrokeKind::Middle,
            );
        }
    }

    fn value_ui(&mut self, ui: &mut Ui) {
        let visuals = ui.visuals().widgets.inactive;
        let should_draw_frame = ui.visuals().button_frame;
        let padding = ui.spacing().button_padding;

        // Either show the parameter's label, or show a text entry field if the parameter's label
        // has been clicked on
        let keyboard_focus_id = self.keyboard_focus_id.unwrap();
        if self.keyboard_entry_active(ui) {
            let value_entry_mutex = ui.memory_mut(|mem| {
                mem.data
                    .get_temp_mut_or_default::<Arc<Mutex<String>>>(*VALUE_ENTRY_MEMORY_ID)
                    .clone()
            });
            let mut value_entry = value_entry_mutex.lock();

            ui.add(
                TextEdit::singleline(&mut *value_entry)
                    .id(keyboard_focus_id)
                    .font(TextStyle::Monospace),
            );
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                // Cancel when pressing escape
                ui.memory_mut(|mem| mem.surrender_focus(keyboard_focus_id));
            } else if ui.input(|i| i.key_pressed(Key::Enter)) {
                // And try to set the value by string when pressing enter, as one gesture
                self.setter.begin_set_parameter(self.param);
                self.set_from_string(&value_entry);
                self.setter.end_set_parameter(self.param);

                ui.memory_mut(|mem| mem.surrender_focus(keyboard_focus_id));
            }
        } else {
            let text = WidgetText::from(self.string_value()).into_galley(
                ui,
                None,
                ui.available_width() - (padding.x * 2.0),
                TextStyle::Button,
            );

            let response = ui.allocate_response(text.size() + (padding * 2.0), Sense::click());
            if response.clicked() {
                self.begin_keyboard_entry(ui);
            }

            if ui.is_rect_visible(response.rect) {
                if should_draw_frame {
                    let fill = visuals.bg_fill;
                    let stroke = if response.hovered() {
                        ui.set_cursor_icon(egui::CursorIcon::Text);
                        visuals.fg_stroke
                    } else {
                        visuals.bg_stroke
                    };
                    ui.painter().rect(
                        response.rect.expand(visuals.expansion),
                        visuals.corner_radius,
                        fill,
                        stroke,
                        egui::StrokeKind::Middle,
                    );
                }

                let text_pos = ui
                    .layout()
                    .align_size_within_rect(text.size(), response.rect.shrink2(padding))
                    .min;

                ui.painter().add(egui::epaint::TextShape::new(
                    text_pos,
                    text,
                    visuals.fg_stroke.color,
                ));
            }
        }
    }
}

impl<P: Param> Widget for ParamSlider<'_, P> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let slider_width = self
            .slider_width
            .unwrap_or_else(|| ui.spacing().slider_width);

        ui.horizontal(|ui| {
            // Allocate space, but add some padding on the top and bottom to make it look a bit slimmer.
            let height = ui
                .text_style_height(&TextStyle::Body)
                .max(ui.spacing().interact_size.y * 0.8);
            let slider_height = (height * 0.8).round_to_pixels(ui.painter().pixels_per_point());
            let mut response = ui
                .vertical(|ui| {
                    ui.allocate_space(vec2(slider_width, (height - slider_height) / 2.0));
                    let response = ui.allocate_response(
                        vec2(slider_width, slider_height),
                        Sense::click_and_drag(),
                    );
                    let (kb_edit_id, _) =
                        ui.allocate_space(vec2(slider_width, (height - slider_height) / 2.0));
                    // Allocate an automatic ID for keeping track of keyboard focus state
                    // FIXME: There doesn't seem to be a way to generate IDs in the public API, not sure how
                    //        you're supposed to do this
                    self.keyboard_focus_id = Some(kb_edit_id);

                    response
                })
                .inner;

            self.slider_ui(ui, &mut response);
            if self.draw_value {
                self.value_ui(ui);
            }

            response
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
    use nice_plug_core::context::PluginApi;
    use nice_plug_core::context::gui::{GuiContext, GuiContextInner};
    use nice_plug_core::params::internals::ParamPtr;
    use nice_plug_core::params::range::FloatRange;
    use nice_plug_core::params::{FloatParam, Param};
    use nice_plug_core::plugin::PluginState;
    use parking_lot::Mutex;

    use super::ParamSlider;

    /// What the slider tells the host, in order: `+` for a begun gesture, `-` for an ended one,
    /// `=` for a set value, each with the parameter's index.
    #[derive(Default)]
    struct Host {
        params: Vec<ParamPtr>,
        calls: Mutex<Vec<String>>,
    }

    impl Host {
        fn note(&self, kind: char, param: ParamPtr) {
            let index = self.params.iter().position(|p| *p == param).unwrap();
            self.calls.lock().push(format!("{kind}{index}"));
        }

        fn take(&self) -> Vec<String> {
            std::mem::take(&mut *self.calls.lock())
        }
    }

    impl GuiContextInner for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Vst3
        }

        unsafe fn raw_begin_set_parameter(&self, param: ParamPtr) {
            self.note('+', param);
        }

        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, _normalized: f32) {
            self.note('=', param);
        }

        unsafe fn raw_end_set_parameter(&self, param: ParamPtr) {
            self.note('-', param);
        }

        fn get_state(&self) -> PluginState {
            unimplemented!()
        }

        fn set_state(&self, _state: PluginState) {}

        fn request_restart(&self) {}
    }

    /// Two sliders, one above the other, in a window that frames are run in with input.
    struct Window {
        ctx: egui::Context,
        /// Boxed, so the pointers the host knows them by stay where they are.
        params: Box<[FloatParam; 2]>,
        host: Arc<Host>,
        context: GuiContext,
        /// The rects of the sliders, from the last frame.
        rects: [Rect; 2],
        time: f64,
    }

    impl Window {
        fn new() -> Self {
            let params = Box::new([0, 1].map(|i| {
                FloatParam::new(
                    format!("p{i}"),
                    0.5,
                    FloatRange::Linear { min: 0.0, max: 1.0 },
                )
            }));
            let host = Arc::new(Host {
                params: params.iter().map(Param::as_ptr).collect(),
                calls: Mutex::default(),
            });
            let context = GuiContext::new(host.clone());
            let mut window = Self {
                ctx: egui::Context::default(),
                params,
                host,
                context,
                rects: [Rect::NOTHING; 2],
                time: 0.0,
            };
            window.frame(vec![]);
            window.host.take();
            window
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.05;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                time: Some(self.time),
                events,
                ..RawInput::default()
            };
            let setter = self.context.param_setter();
            let mut rects = [Rect::NOTHING; 2];
            let mut output = self.ctx.run_ui(input, |ui| {
                for (param, rect) in self.params.iter().zip(&mut rects) {
                    *rect = ui
                        .add(ParamSlider::for_param(param, &setter).without_value())
                        .rect;
                }
            });
            // No painter here takes the textures.
            output.textures_delta.clear();
            self.rects = rects;
        }

        /// Where to press on a slider, a quarter of its width from the left.
        fn at(&self, slider: usize) -> Pos2 {
            let rect = self.rects[slider];
            Pos2::new(rect.left() + rect.width() * 0.25, rect.center().y)
        }

        fn button(pos: Pos2, pressed: bool) -> Event {
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }
        }

        fn click(&mut self, slider: usize) {
            let pos = self.at(slider);
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![Self::button(pos, true)]);
            self.frame(vec![Self::button(pos, false)]);
            self.frame(vec![]);
        }

        fn drag(&mut self, slider: usize) {
            let pos = self.at(slider);
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![Self::button(pos, true)]);
            for step in 1..=3 {
                self.frame(vec![Event::PointerMoved(
                    pos + vec2(15.0 * step as f32, 0.0),
                )]);
            }
            let end = pos + vec2(45.0, 0.0);
            self.frame(vec![Self::button(end, false)]);
            self.frame(vec![]);
        }

        /// The gestures the calls form: each begin must be followed by its end before the next
        /// begin, with only values of the same parameter in between.
        fn assert_paired(&self) -> Vec<String> {
            let calls = self.host.take();
            let mut open: Option<char> = None;
            for call in &calls {
                let (kind, index) = call.split_at(1);
                let index = index.chars().next().unwrap();
                match (kind, open) {
                    ("+", None) => open = Some(index),
                    ("=", Some(o)) | ("-", Some(o)) if o == index => {
                        if kind == "-" {
                            open = None;
                        }
                    }
                    _ => panic!("unpaired gesture in {calls:?}"),
                }
            }
            assert_eq!(open, None, "gesture left open in {calls:?}");
            calls
        }
    }

    #[test]
    fn a_click_is_one_gesture() {
        let mut window = Window::new();
        window.click(0);
        let calls = window.assert_paired();
        assert_eq!(calls.first().map(String::as_str), Some("+0"));
        assert_eq!(calls.last().map(String::as_str), Some("-0"));
    }

    #[test]
    fn a_drag_is_one_gesture() {
        let mut window = Window::new();
        window.drag(1);
        let calls = window.assert_paired();
        assert_eq!(calls.iter().filter(|c| *c == "+1").count(), 1);
        assert_eq!(calls.iter().filter(|c| *c == "-1").count(), 1);
    }

    #[test]
    fn gestures_of_two_sliders_stay_apart() {
        let mut window = Window::new();
        window.click(0);
        window.drag(1);
        window.click(1);
        window.drag(0);
        let calls = window.assert_paired();
        assert_eq!(calls.iter().filter(|c| c.starts_with('+')).count(), 4);
    }

    #[test]
    fn a_double_click_resets_within_a_gesture() {
        let mut window = Window::new();
        let pos = window.at(0);
        window.frame(vec![Event::PointerMoved(pos)]);
        window.frame(vec![Window::button(pos, true)]);
        window.frame(vec![Window::button(pos, false)]);
        window.frame(vec![Window::button(pos, true)]);
        window.frame(vec![Window::button(pos, false)]);
        window.frame(vec![]);
        let calls = window.assert_paired();
        assert_eq!(calls.iter().filter(|c| *c == "+0").count(), 2);
    }
}
