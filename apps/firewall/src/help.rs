use tundra_sdk::{help::Help, msg};

pub fn help() -> Help {
    Help::management(msg!("app-firewall-help-title"))
}
