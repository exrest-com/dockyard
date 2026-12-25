//! Stan baterii.

use serde::Serialize;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

const NO_BATTERY: u8 = 128;

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Battery {
    pub level: u8,
    pub charging: bool,
    /// Ile minut pracy zostało, o ile Windows już to policzył.
    pub minutes: Option<u32>,
}

pub fn read() -> Option<Battery> {
    let mut power = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut power) }.ok()?;
    describe(&power)
}

fn describe(power: &SYSTEM_POWER_STATUS) -> Option<Battery> {
    // 255 w obu polach oznacza stan nieznany.
    let present = power.BatteryFlag & NO_BATTERY == 0 && power.BatteryLifePercent <= 100;
    let charging = power.ACLineStatus == 1;
    let known = !charging && power.BatteryLifeTime != u32::MAX;
    present.then(|| Battery {
        level: power.BatteryLifePercent,
        charging,
        minutes: known.then_some(power.BatteryLifeTime / 60),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn power(ac: u8, flag: u8, level: u8, seconds: u32) -> SYSTEM_POWER_STATUS {
        SYSTEM_POWER_STATUS {
            ACLineStatus: ac,
            BatteryFlag: flag,
            BatteryLifePercent: level,
            BatteryLifeTime: seconds,
            ..Default::default()
        }
    }

    #[test]
    fn describes_battery() {
        let on_battery = describe(&power(0, 1, 80, 5400)).unwrap();
        assert_eq!(on_battery, Battery { level: 80, charging: false, minutes: Some(90) });
        let plugged = describe(&power(1, 8, 40, u32::MAX)).unwrap();
        assert_eq!(plugged, Battery { level: 40, charging: true, minutes: None });
    }

    #[test]
    fn hides_missing_battery() {
        assert_eq!(describe(&power(1, 128, 255, u32::MAX)), None);
        assert_eq!(describe(&power(1, 255, 255, u32::MAX)), None);
    }
}
