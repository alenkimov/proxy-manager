# Changelog

Все релизы используют CalVer `YYYY.M.N` (без ведущего нуля в месяце, единый источник правды — корневой файл `VERSION`).

## [2026.12.1] — 2026-12-26

### Для пользователя (RU)
- Перешли на единую схему версионирования `2026.12.1` и добавили окно обновлений с кнопками «Обновить», «Напомнить позже» и «Пропустить версию»
- Добавили тихую проверку свежести интерфейса в браузере и ручную проверку обновлений в Настройках
- Убрали всплывающие уведомления из правого нижнего угла в компактную верхнюю статус-плашку, не перекрывающую таблицу
- Привели API здоровья, версии и ошибок к единому формату (`/api/health`, `/api/version`, `/api/releases/latest`) и перенесли dev-порт UI на `5174`

### What's New (EN)
- Adopted CalVer `2026.12.1` with a single root `VERSION` file and an update dialog supporting Update, Remind later, and Skip version
- Added silent SPA version checks and manual update checks in Settings
- Moved desktop notifications from the bottom-right corner to a centered top status pill that never covers table actions
- Added standard `/api/health`, `/api/version`, and `/api/releases/latest` endpoints with structured RFC-9457 error fields and moved Vite dev server to port `5174`

### Технически
- `Cargo.toml` + `ui/package.json` синхронизируются скриптом `scripts/bump-version.{ps1,sh}`
- Добавлен `scripts/verify.{ps1,sh}` с проверкой синхронности версий, статического UI-аудита `check:ui`, автотестов и secret scan
