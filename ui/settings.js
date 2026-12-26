/** Strony Ustawień Windows: nazwa, adres i dodatkowe słowa, po których też mają się znaleźć. Nazwy są takie, jakie Windows pokazuje w danym języku; słowa po obu językach działają zawsze. */
import { t } from "./words.js";

// bez tłumaczenia od tego miejsca: słowa do szukania, po polsku i po angielsku
export const settings = [
  [t("Aktualizacje Windows", "Windows Update"), "windowsupdate", "update updates"],
  [t("Aplikacje domyślne", "Default apps"), "defaultapps", "przeglądarka browser default"],
  [t("Autostart aplikacji", "Startup apps"), "startupapps", "uruchamianie startup autostart"],
  [t("Bluetooth i urządzenia", "Bluetooth & devices"), "bluetooth", "parowanie słuchawki pairing headphones"],
  [t("Data i godzina", "Date & time"), "dateandtime", "zegar czas strefa clock time timezone"],
  [t("Drukarki i skanery", "Printers & scanners"), "printers", "drukowanie print printer scanner"],
  [t("Dźwięk", "Sound"), "sound", "głośność głośniki mikrofon audio volume speakers microphone"],
  [t("Ekran", "Display"), "display", "monitor rozdzielczość jasność skala monitor resolution brightness scale"],
  [t("Ekran blokady", "Lock screen"), "lockscreen", "lock screen"],
  [t("Informacje o komputerze", "About"), "about", "system wersja procesor pamięć system version processor memory"],
  [t("Instalowane aplikacje", "Installed apps"), "appsfeatures", "odinstaluj programy usuń uninstall programs remove"],
  [t("Język i region", "Language & region"), "regionlanguage", "klawiatura language region keyboard"],
  [t("Kolory", "Colors"), "colors", "motyw ciemny jasny theme dark light"],
  [t("Kopia zapasowa", "Backup"), "backup", "backup kopia"],
  [t("Mysz", "Mouse"), "mousetouchpad", "kursor mouse cursor touchpad"],
  [t("Odzyskiwanie", "Recovery"), "recovery", "reset naprawa reset recovery"],
  [t("Opcje logowania", "Sign-in options"), "signinoptions", "hasło pin hello password sign-in"],
  [t("Pamięć i miejsce na dysku", "Storage"), "storagesense", "dysk czyszczenie storage disk cleanup"],
  [t("Powiadomienia", "Notifications"), "notifications", "nie przeszkadzać notifications do not disturb"],
  [t("Prywatność: kamera", "Camera privacy"), "privacy-webcam", "camera kamera"],
  [t("Prywatność: mikrofon", "Microphone privacy"), "privacy-microphone", "microphone mikrofon"],
  [t("Pulpit zdalny", "Remote Desktop"), "remotedesktop", "remote desktop"],
  [t("Rozwiązywanie problemów", "Troubleshoot"), "troubleshoot", "naprawa troubleshoot fix"],
  [t("Schowek", "Clipboard"), "clipboard", "kopiowanie clipboard copy"],
  [t("Serwer proxy", "Proxy"), "network-proxy", "proxy serwer"],
  [t("Sieć i internet", "Network & internet"), "network-status", "ethernet network internet"],
  [t("Tapeta", "Background"), "personalization-background", "tło pulpitu wallpaper background"],
  [t("Ułatwienia dostępu", "Accessibility"), "easeofaccess", "accessibility"],
  ["VPN", "network-vpn", "vpn"],
  ["Wi-Fi", "network-wifi", "wifi sieć bezprzewodowa wireless network"],
  [t("Wielozadaniowość", "Multitasking"), "multitasking", "okna pulpity windows desktops"],
  [t("Zasilanie i bateria", "Power & battery"), "powersleep", "uśpienie energia sleep power battery"],
// bez tłumaczenia do tego miejsca
].map(([name, page, words]) => ({ name, words, target: `ms-settings:${page}` }));
