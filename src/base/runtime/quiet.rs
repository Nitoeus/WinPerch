//! Is game mode on? If so, polling services slow down and Windows runs the process on efficient cores at low
//! speed.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;
use windows::Win32::System::Threading::*;

static ON: AtomicBool = AtomicBool::new(false);

pub fn on() -> bool {
    ON.load(Relaxed)
}

pub fn set(on: bool) {
    ON.store(on, Relaxed);
    eco(on);
}

/// Time between two looks of a service.
pub fn pace(usual: Duration) -> Duration {
    if on() { usual * 5 } else { usual }
}

/// Speed only: turned off while a menu is open over the game.
pub fn eco(on: bool) {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
    };
    unsafe {
        let _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &state as *const _ as _, size_of_val(&state) as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slows_down_only_in_a_game() {
        let s = Duration::from_secs(3);
        assert_eq!(pace(s), s);
        set(true);
        assert!(on() && pace(s) > s);
        set(false);
        assert_eq!(pace(s), s);
    }
}
