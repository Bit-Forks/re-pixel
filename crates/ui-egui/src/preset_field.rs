//! The box that shows the preset in use and opens the menu of presets: a field as the framework's selects draw it, with
//! room at its end for a word about the preset.

use craft::behavior::{Metrics, Sense};
use craft::egui::{Response, Vec2};
use craft::ui::contract::{Access, Common, Component, Cx, MeasureCx, PaintUi, PopupKind, Props as _, Role, Styled as _};
use craft::ui::controls::disclosure::DisclosureGlyph;
use craft::ui::primitives::TextRun;
use craft::ui::runtime::env::Label;
use craft::ui::style::{ComponentStyle, FocusLook, Ink, Stateful, States, StyleCx, SurfaceLook, TextLook, TypeRole};
use craft::ui::text::{Adornment, FieldStyle, place, reserve};

/// The field's box and text, the word at its end and its focus edge.
#[derive(Clone, Debug, PartialEq, ComponentStyle)]
pub(crate) struct PresetFieldStyle {
    #[style(surface)]
    surface: SurfaceLook,
    #[style(metrics)]
    metrics: Metrics,
    #[style(focus)]
    focus: FocusLook,
    #[style(text)]
    text: TextLook,
    #[style(text)]
    note: TextLook,
    field: FieldStyle,
}

/// A button that looks like a select: `shown`, cut with an ellipsis where it is too long, then `note` and a chevron. A
/// screen reader hears the label as its name and `shown` with `note` as its value. The menu is the caller's.
#[derive(craft::ui::contract::Component, craft::ui::contract::Props)]
pub(crate) struct PresetField {
    #[common]
    common: Common,
    shown: String,
    /// What is to be said about the preset, never cut.
    note: Option<String>,
    /// Whether its menu is open.
    open: bool,
    /// The word and the chevron, in reading order, as `measure` measured them.
    trailing: Vec<Adornment>,
}

impl PresetField {
    pub(crate) fn new(label: impl Into<Label>, shown: String, note: Option<String>, open: bool) -> Self {
        PresetField { common: Common::new(), shown, note, open, trailing: Vec::new() }.label(label)
    }
}

impl Component for PresetField {
    const ROLE: Role = Role::BUTTON;
    const PARTS: bool = false;
    const OVERLAYS: bool = false;
    type Style = PresetFieldStyle;
    type Output = Response;

    fn style(cx: &StyleCx<'_>, _: PresetFieldStyleKey) -> PresetFieldStyle {
        let field = FieldStyle::at(cx).shortest();
        let off = cx.color(cx.tokens.color.text.disabled);
        let ink = |color| Stateful::new(color).off(States::new(color, color, color, off));
        PresetFieldStyle {
            surface: cx.dropdown(),
            metrics: field.metrics(),
            focus: cx.focus_look(),
            text: TextLook::new(TypeRole::Body, ink(cx.ink(Ink::OnPanel))),
            note: TextLook::new(TypeRole::Caption, ink(cx.color(cx.tokens.color.status.warn.fg))),
            field,
        }
    }

    fn sense(&self) -> Sense {
        Sense::CLICK | Sense::FOCUS | Sense::HOVER
    }

    fn measure(&mut self, cx: &MeasureCx<'_, Self>) -> Vec2 {
        let note = self.note.iter().map(|note| Adornment::text(note.clone(), cx.style.note.role).apart().measured(cx));
        self.trailing = note.chain([Adornment::glyph(DisclosureGlyph::dropdown())]).collect();
        // A name of any length asks for the same room, or a long one would push what is beside the box out of the column.
        let line = cx.layout(&TextRun::new(&self.shown).role(cx.style.text.role)).size().y;
        Vec2::new(reserve(&cx.style.field, &[], &self.trailing), line)
    }

    fn access(&self, access: &mut Access, _: &Cx<'_, Self>) {
        let value = match &self.note {
            Some(note) => format!("{}, {note}", self.shown),
            None => self.shown.clone(),
        };
        access.value(value).has_popup(PopupKind::Menu).expanded(self.open);
    }

    fn paint(&mut self, ui: &mut PaintUi<'_>, cx: &Cx<'_, Self>) {
        let (text, note) = (&cx.style.text, &cx.style.note);
        let placed = place(cx.content_rect, &cx.style.field, &[], &self.trailing, cx.flow.is_rtl());
        ui.draw().text(placed.text, &TextRun::new(&self.shown).role(text.role).elide().color(cx.resolve(&text.color)));
        // The chevron is the last; a word before it has its own color.
        for (item, (rect, look)) in self.trailing.iter().rev().zip(placed.trailing.iter().rev().zip([text, note])) {
            item.paint(ui, *rect, cx.resolve(&look.color), text.role);
        }
    }

    fn finish(self, cx: Cx<'_, Self>) -> Response {
        cx.response.clone()
    }
}
