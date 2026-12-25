//! Inne programy, które sterują wentylatorami płyty. Gdy któryś działa, ręczne gniazda są jego i ich nie bierzemy.
//! Nieznany program też rozpoznamy, ale dopiero po tym, że zmienia obroty.

/// Program, małymi literami, i nazwa dla człowieka.
const RIVALS: [(&str, &str); 3] = [("fancontrol.exe", "FanControl"), ("argusmonitor.exe", "Argus Monitor"), ("speedfan.exe", "SpeedFan")];

pub fn among(running: &[String]) -> Option<&'static str> {
    RIVALS.iter().find(|(file, _)| running.iter().any(|name| name.eq_ignore_ascii_case(file))).map(|(_, name)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_who_else_drives_the_fans() {
        assert_eq!(among(&["explorer.exe".into(), "FanControl.exe".into()]), Some("FanControl"));
        assert_eq!(among(&["fancontrol.exe.txt".into(), "msiserver.exe".into()]), None);
        assert!(RIVALS.iter().all(|(file, _)| *file == file.to_lowercase()));
    }
}
