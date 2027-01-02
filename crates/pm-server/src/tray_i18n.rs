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

pub fn format_status_line(
    locale: TrayLocale,
    active: i64,
    degraded: i64,
    tunnels: usize,
) -> String {
    let s = strings(locale);
    format!(
        "{}: {} | {}: {} | {}: {}",
        s.active_label, active, s.degraded_label, degraded, s.tunnels_label, tunnels
    )
}

pub fn api_error_ru(code: Option<&str>, status: u16) -> (&'static str, Option<&'static str>) {
    match code {
        Some("err.proxy_not_found") => (
            "Прокси не найден в базе данных.",
            Some("Обновите список прокси — возможно, запись уже удалена."),
        ),
        Some("err.slot_not_found") => (
            "Слот не найден.",
            Some("Проверьте идентификатор слота или создайте его через /api/v1/slots/ensure."),
        ),
        Some("err.project_not_found") => (
            "Проект не найден.",
            Some("Создайте проект на вкладке «Слоты» или через POST /api/v1/projects."),
        ),
        Some("err.project_slug_exists") => (
            "Проект с таким идентификатором уже существует.",
            Some("Используйте существующий проект или выберите другой slug."),
        ),
        Some("err.provider_not_found") => (
            "Провайдер не найден.",
            Some("Подключите провайдера заново на вкладке «Провайдеры»."),
        ),
        Some("err.shardx_verify_failed") => (
            "Не удалось проверить API-ключ ShardX.",
            Some("Проверьте токен в кабинете ShardX и повторите подключение."),
        ),
        Some("err.shardx_key_required") => (
            "Не указан API-ключ ShardX.",
            Some("Вставьте Bearer-токен из кабинета ShardX."),
        ),
        Some("err.direct_credentials_disabled") => (
            "Прямая выдача паролей прокси отключена для этого проекта.",
            Some(
                "Используйте локальный Slot URL или включите allow_direct_credentials в настройках проекта.",
            ),
        ),
        Some("err.no_healthy_replacement") => (
            "Нет свободного здорового прокси для замены.",
            Some("Добавьте новые прокси или снимите бан/ограничения по тегам."),
        ),
        Some("err.invalid_locale") => (
            "Неподдерживаемый язык интерфейса.",
            Some("Допустимые значения: en или ru."),
        ),
        Some("err.rebalance_too_large") => (
            "Слишком много слотов для одного расчёта ребалансировки.",
            Some("Ограничьте выборку по project или slot_ids (не более 128 слотов)."),
        ),
        _ => match status {
            400 => (
                "Некорректные параметры запроса.",
                Some("Проверьте заполненные поля и попробуйте снова."),
            ),
            401 | 403 => (
                "Доступ запрещён политикой безопасности.",
                Some("Проверьте права доступа или настройки проекта."),
            ),
            404 => (
                "Запрошенный ресурс не найден.",
                Some("Обновите страницу или проверьте идентификатор объекта."),
            ),
            409 => (
                "Конфликт состояния: объект уже существует или занят.",
                Some("Обновите данные и выберите другое значение."),
            ),
            422 => (
                "Не удалось разобрать входные данные запроса.",
                Some("Проверьте формат JSON и обязательные поля."),
            ),
            429 => (
                "Слишком много запросов к внешнему сервису.",
                Some("Подождите несколько секунд и повторите действие."),
            ),
            502..=504 => (
                "Внешний сервис временно недоступен.",
                Some("Повторите попытку через несколько секунд."),
            ),
            _ => (
                "Не удалось выполнить операцию.",
                Some("Повторите попытку или проверьте журнал сервиса."),
            ),
        },
    }
}

pub fn release_title_ru(version: &str) -> String {
    format!("Обновление {version}")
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
        assert!(
            !en.open_ui
                .chars()
                .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
        );
        assert_eq!(
            format_status_line(TrayLocale::En, 5, 1, 3),
            "Active: 5 | Degraded: 1 | Tunnels: 3"
        );

        let ru = strings(TrayLocale::Ru);
        assert!(
            ru.open_ui
                .chars()
                .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
        );
        assert!(format_status_line(TrayLocale::Ru, 5, 1, 3).contains("5"));
    }
}
