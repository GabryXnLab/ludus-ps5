use kosmos::prelude::*;
use kosmos_shell::{Expanding, IconEvent};
use ludus_panel::place::Form;
use ludus_panel::state::Alert;

use super::tone;
use crate::shell::Shell;

/// Il colore dice come va; il simbolo separa i due rossi, un errore e ludusd che manca.
pub fn look(shell: &Shell) -> (IconName, Tone) {
    match shell.panel.alert() {
        Alert::Offline => (IconName::Unplug, Tone::Err),
        Alert::Failed => (IconName::TriangleAlert, Tone::Err),
        Alert::Mood(mood) => (IconName::Gamepad2, tone(mood)),
    }
}

pub fn view(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    let (glyph, mood) = look(shell);
    let color = mood.color(Kosmos::get(cx).palette());
    let entity = cx.entity();
    let grip = Expanding::icon_grip(
        &entity,
        |shell: &mut Shell| shell.shape.as_mut(),
        |shell, event, window, cx| match event {
            IconEvent::Clicked => shell.set_form(Form::Compact, window, cx),
            IconEvent::Moved => shell.save_place(cx),
        },
    );
    Row::new().fill().items(Items::Center).justify(Justify::Center).child(icon(glyph).color(color)).child(grip).into_any_element()
}
