#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TrayLocale {
    En = 0,
    Ru = 1,
}

impl TrayLocale {
    pub fn from_code(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "en" => Some(Self::En),
            "ru" => Some(Self::Ru),
            _ => None,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Ru,
            _ => Self::En,
        }
    }

    pub fn as_code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ru => "ru",
        }
    }
}

pub struct TrayStrings {
    pub open_ui: &'static str,
    pub check_all: &'static str,
    pub autostart: &'static str,
    pub quit: &'static str,
    pub proxy_prefix: &'static str,
    pub active_label: &'static str,
    pub degraded_label: &'static str,
    pub tunnels_label: &'static str,
}

pub fn strings(locale: TrayLocale) -> TrayStrings {
    match locale {
        TrayLocale::En => TrayStrings {
            open_ui: "Open Web UI",
            check_all: "Check All Proxies",
            autostart: "Start with Windows",
            quit: "Quit proxy-manager",
            proxy_prefix: "Proxy",
            active_label: "Active",
            degraded_label: "Degraded",
            tunnels_label: "Tunnels",
        },
        TrayLocale::Ru => TrayStrings {
            open_ui: "Открыть Web UI",
            check_all: "Проверить все прокси",
            autostart: "Запускать с Windows",
            quit: "Выйти из proxy-manager",
            proxy_prefix: "Прокси",
            active_label: "Активно",
            degraded_label: "Деградация",
            tunnels_label: "Туннели",
        },
    }
}

pub fn format_status_line(locale: TrayLocale, active: i64, degraded: i64, tunnels: usize) -> String {
    let s = strings(locale);
    format!(
        "{}: {} | {}: {} | {}: {}",
        s.active_label, active, s.degraded_label, degraded, s.tunnels_label, tunnels
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_locale_parsing_and_formatting() {
        assert_eq!(TrayLocale::from_code("en"), Some(TrayLocale::En));
        assert_eq!(TrayLocale::from_code("RU"), Some(TrayLocale::Ru));
        assert_eq!(TrayLocale::from_code("de"), None);
        assert_eq!(TrayLocale::from_u8(0), TrayLocale::En);
        assert_eq!(TrayLocale::from_u8(1), TrayLocale::Ru);
        assert_eq!(TrayLocale::from_u8(99), TrayLocale::En);

        let en = strings(TrayLocale::En);
        assert!(!en.open_ui.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)));
        assert_eq!(
            format_status_line(TrayLocale::En, 5, 1, 3),
            "Active: 5 | Degraded: 1 | Tunnels: 3"
        );

        let ru = strings(TrayLocale::Ru);
        assert!(ru.open_ui.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)));
        assert!(format_status_line(TrayLocale::Ru, 5, 1, 3).contains("5"));
    }
}
