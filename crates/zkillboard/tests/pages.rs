//! The addresses of zKillboard's own pages, which open in the browser.

use polarized_core::{KillmailId, SystemId};
use polarized_zkillboard::{kill_page, system_page};

#[test]
fn a_kill_and_a_system_have_a_page_each() {
    assert_eq!(
        kill_page(KillmailId(130_000_001)).as_str(),
        "https://zkillboard.com/kill/130000001/",
    );
    assert_eq!(
        system_page(SystemId(31_001_827)).as_str(),
        "https://zkillboard.com/system/31001827/",
    );
}
