use tundra_sdk::{
    msg,
    settings::{Animation, Field, Item, Kind},
};

pub(super) const PHASES: [Field; 9] = [
    Field::PageAcceleration,
    Field::PageCruise,
    Field::PageDeceleration,
    Field::DialogAcceleration,
    Field::DialogCruise,
    Field::DialogDeceleration,
    Field::MenuAcceleration,
    Field::MenuCruise,
    Field::MenuDeceleration,
];

pub(super) fn animation(enabled: bool, milliseconds: [[u16; 3]; 3]) -> Animation {
    let kinds = [
        msg!("app-settings-animation-page"),
        msg!("app-settings-animation-dialog"),
        msg!("app-settings-animation-menu"),
    ];
    let phases = [
        msg!("app-settings-animation-acceleration"),
        msg!("app-settings-animation-cruise"),
        msg!("app-settings-animation-deceleration"),
    ];
    Animation {
        title: msg!("app-settings-animation-advanced").render_current(),
        reset_label: msg!("app-settings-restore-speed").render_current(),
        phases: std::array::from_fn(|index| {
            let row = index / 3;
            let column = index % 3;
            Item::new(
                PHASES[index],
                msg!(
                    "app-settings-animation-phase-label",
                    kind = kinds[row].render_current(),
                    phase = phases[column].render_current(),
                )
                .render_current(),
                milliseconds[row][column].to_string(),
                msg!("app-settings-animation-phase-help").render_current(),
                Kind::Stepper,
            )
            .enabled(enabled)
        }),
    }
}
