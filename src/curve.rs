//! Krzywa wentylatora karty graficznej: przy ilu stopniach jaki procent obrotów. Na razie tylko ją pamiętamy,
//! nic jeszcze nie steruje wentylatorem.

use crate::{config::Store, Reply};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::ops::RangeInclusive;
use tauri::{AppHandle, Manager};

const HEAT: RangeInclusive<u8> = 20..=100;
const POINTS: RangeInclusive<usize> = 2..=8;
/// Tyle stopni dzieli sąsiednie punkty, tak samo jak w ui/heat.js.
const GAP: u8 = 3;

/// Punkty (°C, % obrotów) od najchłodniejszego.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Curve(Vec<(u8, u8)>);

impl Default for Curve {
    fn default() -> Self {
        Self(vec![(30, 22), (45, 30), (58, 46), (70, 68), (80, 92), (90, 100)])
    }
}

impl Curve {
    /// Im cieplej, tym obroty nie mogą być niższe, a punkty nie mogą stać jeden na drugim.
    fn is_sound(&self) -> bool {
        let points = &self.0;
        POINTS.contains(&points.len())
            && points.iter().all(|(heat, speed)| HEAT.contains(heat) && *speed <= 100)
            && points.windows(2).all(|pair| pair[0].0 + GAP <= pair[1].0 && pair[0].1 <= pair[1].1)
    }
}

/// Krzywa popsuta ręcznie w pliku wraca do zwykłej, zamiast pociągnąć za sobą wszystkie ustawienia.
pub fn from_file<'de, D: Deserializer<'de>>(file: D) -> Result<Curve, D::Error> {
    let curve = serde_json::from_value(Value::deserialize(file)?).ok();
    Ok(curve.filter(Curve::is_sound).unwrap_or_default())
}

#[tauri::command]
pub async fn curve(app: AppHandle) -> Curve {
    app.state::<Store>().peek(|config| config.curve.clone())
}

/// Zapisuje krzywą; bez punktów wraca zwykła.
#[tauri::command]
pub async fn curve_set(app: AppHandle, points: Option<Curve>) -> Reply<Curve> {
    let curve = points.unwrap_or_default();
    if !curve.is_sound() {
        return Err("Ta krzywa ma punkty w złej kolejności.".into());
    }
    app.state::<Store>().update(|config| config.curve = curve).map(|config| config.curve)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn only_rising_curves_are_kept() {
        assert!(Curve::default().is_sound());
        assert!(Curve(vec![(20, 0), (100, 100)]).is_sound());
        assert!(Curve(vec![(30, 40), (60, 40)]).is_sound());
        for broken in [vec![], vec![(50, 50)], vec![(60, 40), (50, 60)], vec![(50, 40), (52, 60)], vec![(50, 60), (60, 40)], vec![(10, 0), (50, 50)], vec![(50, 50), (60, 101)], vec![(30, 1); 9]] {
            assert!(!Curve(broken.clone()).is_sound(), "{broken:?}");
        }
    }

    #[test]
    fn a_broken_curve_does_not_take_other_settings_with_it() {
        let read = |curve: &str| serde_json::from_str::<Config>(&format!(r#"{{ "always_visible": true{curve} }}"#)).unwrap();
        for broken in ["", r#", "curve": null"#, r#", "curve": [[30, 300], [50, 60]]"#, r#", "curve": [[45.5, 30]]"#, r#", "curve": "x""#, r#", "curve": [[60, 50], [30, 20]]"#] {
            let config = read(broken);
            assert!(config.always_visible);
            assert_eq!(config.curve, Curve::default(), "{broken}");
        }
        assert_eq!(read(r#", "curve": [[30, 20], [60, 50]]"#).curve, Curve(vec![(30, 20), (60, 50)]));
    }
}
