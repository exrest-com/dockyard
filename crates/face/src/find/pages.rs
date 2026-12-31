//! Strony Ustawień Windows: nazwa, adres i dodatkowe słowa, po których też mają się znaleźć. Nazwy są takie, jakie Windows pokazuje
//! w danym języku; słowa po obu językach działają zawsze.

use words::pick;

/// Skąd ikona każdej z tych stron.
pub const APP: &str = "shell:AppsFolder\\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel";

pub struct Page {
    pub name: &'static str,
    page: &'static str,
    pub words: &'static str,
}

impl Page {
    pub fn target(&self) -> String {
        format!("ms-settings:{}", self.page)
    }
}

/// Po polsku, po angielsku, adres i słowa.
// Oba języki obok siebie: bez tłumaczenia od tego miejsca
const PAGES: &[(&str, &str, &str, &str)] = &[
    ("Aktualizacje Windows", "Windows Update", "windowsupdate", "update updates"),
    ("Aplikacje domyślne", "Default apps", "defaultapps", "przeglądarka browser default"),
    ("Autostart aplikacji", "Startup apps", "startupapps", "uruchamianie startup autostart"),
    ("Bluetooth i urządzenia", "Bluetooth & devices", "bluetooth", "parowanie słuchawki pairing headphones"),
    ("Data i godzina", "Date & time", "dateandtime", "zegar czas strefa clock time timezone"),
    ("Drukarki i skanery", "Printers & scanners", "printers", "drukowanie print printer scanner"),
    ("Dźwięk", "Sound", "sound", "głośność głośniki mikrofon audio volume speakers microphone"),
    ("Ekran", "Display", "display", "monitor rozdzielczość jasność skala monitor resolution brightness scale"),
    ("Ekran blokady", "Lock screen", "lockscreen", "lock screen"),
    ("Informacje o komputerze", "About", "about", "system wersja procesor pamięć system version processor memory"),
    ("Instalowane aplikacje", "Installed apps", "appsfeatures", "odinstaluj programy usuń uninstall programs remove"),
    ("Język i region", "Language & region", "regionlanguage", "klawiatura language region keyboard"),
    ("Kolory", "Colors", "colors", "motyw ciemny jasny theme dark light"),
    ("Kopia zapasowa", "Backup", "backup", "backup kopia"),
    ("Mysz", "Mouse", "mousetouchpad", "kursor mouse cursor touchpad"),
    ("Odzyskiwanie", "Recovery", "recovery", "reset naprawa reset recovery"),
    ("Opcje logowania", "Sign-in options", "signinoptions", "hasło pin hello password sign-in"),
    ("Pamięć i miejsce na dysku", "Storage", "storagesense", "dysk czyszczenie storage disk cleanup"),
    ("Powiadomienia", "Notifications", "notifications", "nie przeszkadzać notifications do not disturb"),
    ("Prywatność: kamera", "Camera privacy", "privacy-webcam", "camera kamera"),
    ("Prywatność: mikrofon", "Microphone privacy", "privacy-microphone", "microphone mikrofon"),
    ("Pulpit zdalny", "Remote Desktop", "remotedesktop", "remote desktop"),
    ("Rozwiązywanie problemów", "Troubleshoot", "troubleshoot", "naprawa troubleshoot fix"),
    ("Schowek", "Clipboard", "clipboard", "kopiowanie clipboard copy"),
    ("Serwer proxy", "Proxy", "network-proxy", "proxy serwer"),
    ("Sieć i internet", "Network & internet", "network-status", "ethernet network internet"),
    ("Tapeta", "Background", "personalization-background", "tło pulpitu wallpaper background"),
    ("Ułatwienia dostępu", "Accessibility", "easeofaccess", "accessibility"),
    ("VPN", "VPN", "network-vpn", "vpn"),
    ("Wi-Fi", "Wi-Fi", "network-wifi", "wifi sieć bezprzewodowa wireless network"),
    ("Wielozadaniowość", "Multitasking", "multitasking", "okna pulpity windows desktops"),
    ("Zasilanie i bateria", "Power & battery", "powersleep", "uśpienie energia sleep power battery"),
];
// bez tłumaczenia do tego miejsca

pub fn pages() -> Vec<Page> {
    PAGES.iter().map(|&(polish, english, page, words)| Page { name: pick(polish, english), page, words }).collect()
}
