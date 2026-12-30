import type { PromptTemplates } from './en.ts';

export const ru = {
  // Navigation & shell
  'nav.ariaLabel': 'Основная навигация',
  'nav.proxies': 'Прокси',
  'nav.slots': 'Слоты и проекты',
  'nav.health': 'Здоровье',
  'nav.integration': 'Интеграция',
  'nav.providers': 'Провайдеры и базы',
  'nav.settings': 'Настройки',
  'nav.poolTags': 'Теги пулов',
  'nav.copyDataPlaneTitle': 'Скопировать адрес Data Plane',
  'nav.copiedAddress': 'Скопировано: {addr}',
  'nav.metricLive': 'Актив',
  'nav.metricTunnels': 'Туннели',
  'nav.metricFailovers': 'Резерв',
  'nav.metricTraffic': 'Трафик',
  'nav.serverUnreachable': 'Нет связи с сервером: {message}',
  'nav.alertToast': 'Алерт: {message}',

  // Common UI
  'common.cancel': 'Отмена',
  'common.close': 'Закрыть',
  'common.closeDialog': 'Закрыть окно',
  'common.save': 'Сохранить',
  'common.saved': 'Сохранено',
  'common.delete': 'Удалить',
  'common.apply': 'Применить',
  'common.create': 'Создать',
  'common.reset': 'Сбросить',
  'common.copied': 'Скопировано',
  'common.clipboardFailed': 'Буфер обмена недоступен',
  'common.copyUrl': 'Скопировать URL',
  'common.error': 'Ошибка: {message}',
  'common.any': 'любые',
  'common.defaultShort': 'По умолч.',
  'common.unchecked': 'не проверен',
  'common.free': 'Свободен',
  'common.on': 'Вкл',
  'common.off': 'Выкл',
  'common.yes': 'да',
  'common.no': 'нет',
  'common.gotIt': 'Понятно',
  'common.na': 'н/д',

  // Enums: Proxy Status
  'status.active': 'Активен',
  'status.degraded': 'Деградация',
  'status.draining': 'Дренаж',
  'status.disabled': 'Отключён',
  'status.expired': 'Истёк',
  'status.payment_required': 'Требует оплаты',

  // Enums: Proxy Kind
  'kind.static_dc': 'Статический DC (IPv4)',
  'kind.static_isp': 'Статический ISP (IPv4)',
  'kind.residential': 'Резидентский',
  'kind.mobile': 'Мобильный',

  // Enums: IP Type
  'ipType.isp': 'ISP',
  'ipType.hosting': 'Датацентр',
  'ipType.datacenter': 'Датацентр',
  'ipType.mobile': 'Мобильный',
  'ipType.unknown': 'Неизвестно',

  // Enums: Domain Health State
  'domainState.healthy': 'Работает',
  'domainState.degraded': 'Ошибки',
  'domainState.half_open': 'Проверка',
  'domainState.banned': 'Пауза',

  // Enums: Alert Severity
  'severity.critical': 'Критично',
  'severity.warning': 'Внимание',
  'severity.info': 'Инфо',

  // Enums: Alert Kind
  'alertKind.domain_banned': 'Пауза на домене',
  'alertKind.payment_required': 'Оплата (HTTP 402)',
  'alertKind.expired': 'Истёк срок',
  'alertKind.expiring_soon': 'Скоро истекает',
  'alertKind.low_balance': 'Баланс провайдера',
  'alertKind.domain_collision': 'Коллизия домена',

  // Proxies View
  'proxies.title': 'Прокси',
  'proxies.clearTagTitle': 'Сбросить фильтр тега',
  'proxies.clearCountryTitle': 'Сбросить фильтр страны',
  'proxies.clearAsnTitle': 'Сбросить фильтр ASN',
  'proxies.statusFilterAria': 'Фильтр статуса',
  'proxies.filterAll': 'Все {count}',
  'proxies.filterActive': 'Актив',
  'proxies.filterDegraded': 'Деград',
  'proxies.filterDead': '402',
  'proxies.filterBanned': 'Баны',
  'proxies.searchPlaceholder': 'Поиск IP, ASN, гео...',
  'proxies.searchTitle': 'Поиск (Ctrl+F или /)',
  'proxies.viewMenuTitle': 'Вид: группировка, сортировка, колонки',
  'proxies.groupBy': 'Группировка',
  'proxies.sortBy': 'Сортировка',
  'proxies.columns': 'Колонки',
  'proxies.visibleColumns': 'Видимые колонки',
  'proxies.columnsTitle': 'Настроить колонки (или ПКМ по шапке таблицы)',
  'proxies.group.none': 'Нет',
  'proxies.group.country': 'Страна',
  'proxies.group.asn': 'ASN',
  'proxies.group.status': 'Статус',
  'proxies.group.tag': 'Тег',
  'proxies.sort.default': 'По умолчанию',
  'proxies.sort.latency': 'Пинг (быстрые)',
  'proxies.sort.purity': 'Чистота (чистые)',
  'proxies.sort.geo': 'Страна / ASN',
  'proxies.sort.slots': 'Слоты',
  'proxies.sort.expires': 'Срок',
  'proxies.sort.proxy': 'IP / адрес',
  'proxies.sortShort.proxy': 'IP {arrow}',
  'proxies.sortShort.geo': 'Гео {arrow}',
  'proxies.sortShort.latency': 'Пинг {arrow}',
  'proxies.sortShort.purity': 'Чистота {arrow}',
  'proxies.sortShort.slots': 'Слоты {arrow}',
  'proxies.sortShort.expires': 'Срок {arrow}',
  'proxies.col.proxy': 'Прокси',
  'proxies.col.geo': 'Гео / ASN',
  'proxies.col.latency': 'Пинг',
  'proxies.col.purity': 'Чистота',
  'proxies.col.slots': 'Слоты',
  'proxies.col.slotsFull': 'Слоты (1..N)',
  'proxies.col.tags': 'Теги',
  'proxies.col.domains': 'Домены',
  'proxies.col.expires': 'Срок',
  'proxies.importBtn': 'Импорт',
  'proxies.importEmptyBtn': 'Импортировать прокси',
  'proxies.checkProgressTitle': 'Проверка: {completed} / {total}',
  'proxies.tableAria': 'Таблица прокси',
  'proxies.emptyTitle': 'Список прокси пуст',
  'proxies.emptyDesc':
    'Нажмите «Импорт» и вставьте список прокси в любом формате — редактор подсветит токены, дубли и ошибки на лету.',
  'proxies.emptyShardXBefore': 'Нет прокси?',
  'proxies.emptyShardXLink': 'Купить на ShardX (автосинхронизация по API)',
  'proxies.emptyFilteredTitle': 'По текущему фильтру ничего не найдено',
  'proxies.emptyFilteredDesc': 'Попробуйте сбросить фильтр по стране, ASN, тегу или статусу.',
  'proxies.selectAllAria': 'Выбрать все',
  'proxies.selectGroupAria': 'Выбрать группу {title}',
  'proxies.selectProxyAria': 'Выбрать {label}',
  'proxies.noGeo': 'Без гео',
  'proxies.noAsn': 'Без ASN',
  'proxies.noTag': 'Без тега',
  'proxies.avgPing': 'ср. {ms} мс',
  'proxies.delNpTitle': 'ShardX: помечен не продлевать (del-np)',
  'proxies.p0fTitle': 'TCP / p0f отпечаток ОС: {sig}',
  'proxies.filterByCountryTitle': 'Фильтр по стране {country}',
  'proxies.filterByAsnTitle': 'Фильтр по {asn}',
  'proxies.exitDiffersTitle': 'Внешний Exit IP отличается от адреса шлюза',
  'proxies.purityUnverifiedTitle':
    'Офлайн-базы чистоты ещё не скачаны. Клик — загрузить ipsum + X4BNet',
  'proxies.purityMatchesTitle': 'Совпадения: {hits}',
  'proxies.purityCleanTitle': 'Чисто по локальным базам',
  'proxies.addTagTitle': 'Добавить тег',
  'proxies.addTagBtn': '+ тег',
  'proxies.tagPlaceholder': 'тег...',
  'proxies.domainsOk': '{count} ок',
  'proxies.autoRenewTitle': 'Автопродление включено',
  'proxies.autoShort': 'авто',
  'proxies.checkingTitle': 'Проверяется...',
  'proxies.checkTitle': 'Проверить',
  'proxies.hotSwapTitle': 'Hot-Swap слотов в 1 клик',
  'proxies.footerShown': 'Показано {shown} из {total}',
  'proxies.footerCountries': {
    one: '{count} страна',
    few: '{count} страны',
    many: '{count} стран',
  },
  'proxies.footerAsns': '{count} ASN',
  'proxies.footerDownloadingFeeds': 'Загрузка баз...',
  'proxies.footerDownloadFeeds': 'Скачать офлайн-базы чистоты',
  'proxies.footerShortcuts': 'Клавиши (?)',
  'proxies.footerShortcutsTitle': 'Показать все горячие клавиши (?)',
  'proxies.pingTooltipConnect': 'L4 Connect: {ms} мс',
  'proxies.pingTooltipHttps': 'HTTPS-пинг: {ms} мс',
  'proxies.pingTooltipChecked': 'Проверено: {time}',
  'proxies.pingTooltipClick': 'Клик — быстрый пинг (Tier 0)',
  'proxies.domainTooltipBanned':
    '{domain} — пауза (бан){until}. Остальные домены работают ({stats})',
  'proxies.domainTooltipBannedUntil': ' до {time}',
  'proxies.domainTooltipHalfOpen':
    '{domain} — временная пауза истекла, ждёт первого успешного 200 OK ({stats})',
  'proxies.domainTooltipDegraded':
    '{domain} — были ошибки ({stats}), но ещё не на паузе. Сбросится после первого 200 OK',
  'proxies.domainTooltipHealthy': '{domain} — работает ({stats})',

  // Bulk Action Dock
  'proxies.bulkToolbarAria': 'Массовые действия',
  'proxies.bulkSelected': 'Выбрано: {count}',
  'proxies.bulkCheckBtn': 'Чек ({tier})',
  'proxies.bulkChooseTierTitle': 'Выбрать режим проверки',
  'proxies.bulkCheckModeHeader': 'Режим проверки ({count})',
  'proxies.tier0Title': 'T0 · Быстрый пинг',
  'proxies.tier0Desc': 'Только L4 CONNECT (~150 мс)',
  'proxies.tier1Title': 'T1 · Полный анализ',
  'proxies.tier1Desc': 'Exit IP, гео, ASN и офлайн-чистота',
  'proxies.tier2Title': 'T2 · Пассивный фрод',
  'proxies.tier2Desc': 'Глубокий скор ipapi.is без прожига IP',
  'proxies.tier3Title': 'T3 · Проверка доменов',
  'proxies.tier3Placeholder': 'api.example.com, ...',
  'proxies.runBtn': 'Пуск',
  'proxies.bulkTagsBtn': 'Теги',
  'proxies.bulkSlotLimitBtn': 'Лимит слотов',
  'proxies.bulkExportBtn': 'Экспорт',
  'proxies.bulkDeleteBtn': 'Удалить',
  'proxies.clearSelectionTitle': 'Снять выделение (Esc)',

  // Context Menu
  'proxies.ctxQuickPing': 'Быстрый пинг (T0)',
  'proxies.ctxFullCheck': 'Полный анализ (T1)',
  'proxies.ctxPassiveFraud': 'Пассивный фрод (T2)',
  'proxies.ctxCopyHostPort': 'Копировать host:port',
  'proxies.ctxAddTag': 'Добавить тег',
  'proxies.ctxHotSwap': 'Hot-Swap слотов',
  'proxies.ctxRotateMobile': 'Сменить IP (мобильный)',
  'proxies.ctxRevealSecret': 'Показать секрет',
  'proxies.ctxDeleteProxy': 'Удалить прокси',

  // Modals (Proxies)
  'proxies.importModalTitle': 'Импорт прокси пачкой',
  'proxies.importSubmitCount': 'Импортировать {count}',
  'proxies.importSubmit': 'Импортировать',
  'proxies.defaultProtocol': 'Протокол по умолчанию',
  'proxies.proxyType': 'Тип прокси',
  'proxies.tagsField': 'Теги',
  'proxies.slotLimitField': 'Лимит слотов (1..N)',
  'proxies.autoCheckAfterImport':
    'Сразу прочекать после импорта (Tier 1: Exit IP + Гео/ASN + Чистота)',
  'proxies.bulkTagTitle': {
    one: 'Добавить теги к {count} прокси',
    few: 'Добавить теги к {count} прокси',
    many: 'Добавить теги к {count} прокси',
  },
  'proxies.bulkTagLabel': 'Теги через запятую или пробел',
  'proxies.bulkMetaTitle': {
    one: 'Лимит слотов для {count} прокси',
    few: 'Лимит слотов для {count} прокси',
    many: 'Лимит слотов для {count} прокси',
  },
  'proxies.bulkMetaLabel': 'Максимум слотов на один прокси (1..N)',
  'proxies.bulkMetaPlaceholder': 'например, 4',
  'proxies.clearExpiryBtn': 'Сбросить срок',
  'proxies.swapAllTitle': 'Hot-Swap всех слотов с {label}',
  'proxies.swapAllConfirm': 'Выполнить Hot-Swap',
  'proxies.swapAllEmpty': 'На этом прокси сейчас нет активных слотов.',
  'proxies.swapColProject': 'Проект',
  'proxies.swapColSlot': 'Слот',
  'proxies.swapColTarget': 'Назначение',
  'proxies.revealTitle': 'Секрет прокси (зафиксировано в аудите)',
  'proxies.revealWarning': 'Ботам отдавайте Slot URL, а не сырой пароль прокси',
  'proxies.rotationUrlLabel': 'URL ротации',
  'proxies.deleteConfirmTitle': {
    one: 'Удалить {count} прокси?',
    few: 'Удалить {count} прокси?',
    many: 'Удалить {count} прокси?',
  },
  'proxies.deleteConfirmBody':
    'Активные туннели на выбранных прокси будут закрыты, а записи удалены из локальной базы.',
  'proxies.deleteConfirmBtn': 'Удалить ({count})',
  'proxies.shortcutsModalTitle': 'Горячие клавиши и выделение',
  'proxies.scSearch': 'Поиск по таблице',
  'proxies.scSelectAll': 'Выделить все прокси',
  'proxies.scDragSelect': 'Протянуть выделение',
  'proxies.scDragHold': 'Зажать □',
  'proxies.scOr': 'или',
  'proxies.scCopy': 'Копировать host:port',
  'proxies.scNavigate': 'Навигация по строкам',
  'proxies.scToggleRow': 'Выбрать активную строку',
  'proxies.scCheckSelected': 'Прочекать выбранные',
  'proxies.scAddTag': 'Добавить тег',
  'proxies.scImport': 'Импорт прокси',
  'proxies.scDeleteSelected': 'Удалить выбранные',
  'proxies.scSwitchTabs': 'Переключение вкладок',
  'proxies.scDismiss': 'Закрыть / снять выбор',

  // Inspector Drawer
  'inspector.ariaLabel': 'Инспектор прокси',
  'inspector.closeEscTitle': 'Закрыть (Esc)',
  'inspector.btnCheck': 'Чек',
  'inspector.btnChecking': 'Чек...',
  'inspector.btnHotSwap': 'Hot-Swap',
  'inspector.btnRotateIp': 'Сменить IP',
  'inspector.btnSecret': 'Секрет',
  'inspector.secNetwork': 'Сеть и чистота IP',
  'inspector.lblExitIp': 'Exit IP',
  'inspector.lblGeo': 'Гео',
  'inspector.lblAsnType': 'ASN / Тип',
  'inspector.lblConnectPing': 'Коннект / Пинг',
  'inspector.lblFraudScore': 'Фрод-скор',
  'inspector.lblTraffic': 'Трафик (Вх / Исх)',
  'inspector.secShardX': 'ShardX Cloud',
  'inspector.lblProduct': 'Продукт',
  'inspector.lblAutoRenewal': 'Автопродление',
  'inspector.lblPaidUntil': 'Оплачено до',
  'inspector.lblP0fOs': 'TCP / p0f ОС',
  'inspector.p0fDefault': 'по умолч.',
  'inspector.p0fAria': 'TCP p0f отпечаток ОС',
  'inspector.p0fApplyBtn': 'Задать p0f',
  'inspector.p0fApplyTitle': 'Требует активного аддона p0f_slots в заказе ShardX',
  'inspector.delNpBadge': 'Не продлевать',
  'inspector.delNpCancelBtn': 'Отменить del-np (продлевать снова)',
  'inspector.delNpMarkBtn': 'Не продлевать этот IP (del-np)',
  'inspector.secSlots': 'Слоты на этом прокси',
  'inspector.slotsEmpty': 'Свободен — слоты не привязаны.',
  'inspector.btnUrl': 'URL',
  'inspector.secDomainHealth': 'Здоровье по доменам',
  'inspector.banDomainPlaceholder': 'Забанить домен (api.example.com)',
  'inspector.banTtlTitle': 'TTL (минут)',
  'inspector.unbanBtn': 'Разбанить',
  'inspector.secParams': 'Параметры',
  'inspector.lblName': 'Название',
  'inspector.lblStatus': 'Статус',
  'inspector.lblMaxSlots': 'Макс. слотов',
  'inspector.lblTagsComma': 'Теги (через запятую)',
  'inspector.lblExpiresApi': 'Истекает (синхронизируется по API)',
  'inspector.lblExpiresOpt': 'Истекает (опционально)',
  'inspector.clearExpiryTitle': 'Сбросить срок',
  'inspector.lblRotationUrl': 'Ссылка смены IP (если мобильный)',
  'inspector.rotUrlSetPlaceholder': '•••••••• (задана)',

  // Proxies Toasts
  'proxies.toastCheckInProgress': 'Проверка уже идёт',
  'proxies.toastCheckStartedSkipped': 'Проверка запущена ({total}, уже в работе: {skipped})',
  'proxies.toastCheckStarted': 'Проверка запущена ({total} · {tier})',
  'proxies.toastFeedsLoading': 'Загрузка офлайн-баз ipsum + X4BNet...',
  'proxies.toastFeedsLoaded': 'Базы загружены: ipsum={ipsum}, DC={dc}, VPN={vpn}',
  'proxies.toastFeedsError': 'Ошибка загрузки баз: {message}',
  'proxies.toastTagAdded': 'Тег добавлен к {label}',
  'proxies.toastDeletedCount': {
    one: 'Удалён {count} прокси',
    few: 'Удалено {count} прокси',
    many: 'Удалено {count} прокси',
  },
  'proxies.toastTagsAddedCount': {
    one: 'Теги добавлены к {count} прокси',
    few: 'Теги добавлены к {count} прокси',
    many: 'Теги добавлены к {count} прокси',
  },
  'proxies.toastSlotLimitUpdated': 'Лимит слотов обновлён ({count})',
  'proxies.toastExpiryCleared': {
    one: 'Срок сброшен у {count} прокси',
    few: 'Срок сброшен у {count} прокси',
    many: 'Срок сброшен у {count} прокси',
  },
  'proxies.toastExportedCount': {
    one: 'Скопирован {count} адрес (без секретов)',
    few: 'Скопировано {count} адреса (без секретов)',
    many: 'Скопировано {count} адресов (без секретов)',
  },
  'proxies.toastImported': 'Импортировано: {imported}, обновлено: {updated}, дублей: {duplicates}',
  'proxies.toastImportError': 'Ошибка импорта: {message}',
  'proxies.toastSwapAllDone': 'Hot-Swap выполнен: перенесено {slots}, закрыто {tunnels}',
  'proxies.tunnelsCount': {
    one: '{count} туннель',
    few: '{count} туннеля',
    many: '{count} туннелей',
  },
  'proxies.toastRotateSent': 'Отправлен запрос смены IP для {label}...',
  'proxies.toastRotatedOk': 'IP сменён: {before} → {after} ({polls})',
  'proxies.pollsCount': {
    one: '{count} опрос',
    few: '{count} опроса',
    many: '{count} опросов',
  },
  'proxies.toastRotatedUnchanged': 'Вебхук OK, но IP не изменился ({after})',
  'proxies.toastRotateError': 'Ошибка ротации: {message}',
  'proxies.toastSelectedCount': {
    one: 'Выбран {count} прокси',
    few: 'Выбрано {count} прокси',
    many: 'Выбрано {count} прокси',
  },
  'proxies.toastCopiedAddr': 'Скопировано {addr}',
  'proxies.toastCopiedAddrCount': {
    one: 'Скопирован {count} адрес',
    few: 'Скопировано {count} адреса',
    many: 'Скопировано {count} адресов',
  },
  'proxies.toastDeletedOne': 'Удалён {label}',
  'proxies.toastExpiryClearedOne': 'Срок сброшен',
  'proxies.toastShardXDelNpOn': 'ShardX: IP {host} не будет продлеваться (del-np)',
  'proxies.toastShardXDelNpOff': 'ShardX: снята пометка del-np для {host}',
  'proxies.toastShardXSignature': 'ShardX: p0f отпечаток {sig} применён к {host}',
  'proxies.toastShardXError': 'Ошибка ShardX: {message}',
  'proxies.toastDomainBanned': 'Домен {domain} поставлен на паузу на {label}',
  'proxies.toastDomainUnbanned': 'Разбанен {domain}',
  'proxies.toastCopiedSlotUrl': 'Скопирован HTTP Slot URL',

  // Bulk Editor & Parser
  'bulkEditor.ariaLabel': 'Список прокси',
  'bulkEditor.validCount': '{count} готово',
  'bulkEditor.duplicateCount': {
    one: '{count} дубль',
    few: '{count} дубля',
    many: '{count} дублей',
  },
  'bulkEditor.errorCount': {
    one: '{count} ошибка',
    few: '{count} ошибки',
    many: '{count} ошибок',
  },
  'bulkEditor.cleanBtn': 'Убрать дубли и ошибки',
  'bulkEditor.noteDuplicateBatch': 'дубль (стр. {line})',
  'bulkEditor.noteDuplicateDb': 'уже в базе',
  'bulkEditor.noteInvalidProtocol': "неизвестный протокол '{scheme}'",
  'bulkEditor.noteInvalidHostPort': 'неверный host:port',
  'bulkEditor.noteMissingPort': 'нет :port',
  'bulkEditor.noteInvalidPortFormat': 'неверный порт / формат',

  // Slots & Projects View
  'slots.title': 'Слоты и проекты',
  'slots.summaryProjects': {
    one: '{count} проект',
    few: '{count} проекта',
    many: '{count} проектов',
  },
  'slots.summarySlots': {
    one: '{count} слот',
    few: '{count} слота',
    many: '{count} слотов',
  },
  'slots.newProjectBtn': 'Новый проект',
  'slots.createSlotBtn': 'Создать слот',
  'slots.projectsTitle': 'Проекты и правила анти-коллизии',
  'slots.colSlug': 'Идентификатор',
  'slots.colName': 'Название',
  'slots.colDeclaredDomains': 'Целевые домены',
  'slots.colExclusiveDomains': 'Эксклюзивные домены',
  'slots.colLimit': 'Лимит (1..N)',
  'slots.colSlots': 'Слотов',
  'slots.slotsTitle': 'Матрица слотов аккаунтов',
  'slots.emptyTitle': 'Слотов пока нет',
  'slots.emptyDescPrefix': 'Создайте слот для ',
  'slots.emptyDescOr': ' или ',
  'slots.emptyDescSuffix':
    ' — сервис сам подберёт прокси без коллизий и выдаст локальный Slot URL.',
  'slots.colProject': 'Проект',
  'slots.colIdentity': 'Идентичность',
  'slots.colPrimaryProxy': 'Основной прокси',
  'slots.colOverrides': 'Переопределения',
  'slots.colDomainsTags': 'Домены / Теги',
  'slots.colConnect': 'Подключение',
  'slots.noProxy': 'Нет прокси',
  'slots.copyHttpToast': 'Скопирован HTTP CONNECT URL (curl_cffi / httpx / reqwest)',
  'slots.copySocksToast': 'Скопирован SOCKS5 URL (kurigram / MTProto)',
  'slots.hotSwapTitle': 'Hot-Swap на лучший резерв',
  'slots.deleteSlotTitle': 'Удалить слот',
  'slots.slotSwappedToast': 'Слот переключён на {target}',
  'slots.slotDeletedToast': 'Слот удалён',
  'slots.projectCreatedToast': 'Проект {slug} создан',
  'slots.slotCreatedToast': 'Слот {id} создан',
  'slots.createProjectTitle': 'Создать проект',
  'slots.slugLabel': 'Slug (латиница)',
  'slots.nameLabel': 'Название',
  'slots.limitLabel': 'Лимит аккаунтов (1..N)',
  'slots.declaredDomainsLabel': 'Целевые домены проекта',
  'slots.exclusiveDomainsLabel': 'Эксклюзивные домены (запрет коллизий между проектами)',
  'slots.createSlotTitle': 'Создать слот аккаунта',
  'slots.allocateSlotBtn': 'Выделить слот',
  'slots.projectLabel': 'Проект',
  'slots.extIdLabel': 'Внешний ID аккаунта',
  'slots.slotLabelField': 'Метка (для UI)',
  'slots.slotLabelPlaceholder': 'Воркер #1',
  'slots.limitOverrideLabel': 'Лимит (переопределение)',
  'slots.limitOverridePlaceholder': 'из проекта',
  'slots.isolationLabel': 'Режим изоляции',
  'slots.isolationShared': 'Общий по доменам',
  'slots.isolationExclusive': 'Выделенный прокси',
  'slots.isolationSharedReadonly': 'Общий read-only (сканеры)',
  'slots.failoverLabel': 'Переключение при бане',
  'slots.failoverPerDomain': 'По домену',
  'slots.failoverWholeSlot': 'Весь слот',
  'slots.requiredTagsLabel': 'Требуемые теги',
  'slots.targetDomainsLabel': 'Целевые домены (пусто = из проекта)',

  // Health & Alerts View
  'health.title': 'Здоровье и алерты',
  'health.activeAlertsCount': {
    one: '{count} активный',
    few: '{count} активных',
    many: '{count} активных',
  },
  'health.domainRecordsCount': {
    one: '{count} доменная запись',
    few: '{count} доменные записи',
    many: '{count} доменных записей',
  },
  'health.alertsTitle': 'Уведомления',
  'health.showDismissed': 'Показать скрытые ({count})',
  'health.dismissAllBtn': 'Скрыть все',
  'health.emptyNoIssues': 'Проблем не зафиксировано — все прокси работают штатно.',
  'health.emptyAllDismissed':
    'Активных уведомлений нет. Включите «Показать скрытые», чтобы посмотреть историю.',
  'health.colSeverity': 'Уровень',
  'health.colIssue': 'Что случилось',
  'health.colDetails': 'Прокси / детали',
  'health.colTime': 'Время',
  'health.pauseExpiredBadge': 'пауза прошла',
  'health.pauseExpiredTitle':
    'Временная пауза уже истекла, прокси снова доступен для этого домена',
  'health.unbanBtn': 'Разбанить',
  'health.dismissBtn': 'Скрыть',
  'health.toastDismissedAll': {
    one: 'Скрыто {count} уведомление',
    few: 'Скрыто {count} уведомления',
    many: 'Скрыто {count} уведомлений',
  },
  'health.toastUnbanned': 'Пауза снята для {domain}',
  'health.toastDismissed': 'Уведомление скрыто',
  'health.domainHealthTitle': 'Здоровье по доменам',
  'health.domainHealthHint':
    'Изоляция по доменам: пауза на одном сайте не мешает работе на остальных',
  'health.domainHealthEmpty':
    'Пока нет доменной статистики. Запустите Tier 3 проверку или подключите L7-телеметрию клиентов.',
  'health.colProxy': 'Прокси',
  'health.colDomain': 'Домен',
  'health.colStatus': 'Статус',
  'health.colCountersTitle': 'Ошибки L4 / HTTP 403 / HTTP 429 / успешные 200',
  'health.colPingEwma': 'Пинг (EWMA)',
  'health.colLastCode': 'Последний код',
  'health.tooltipHealthy': 'Домен работает без проблем ({stats})',
  'health.tooltipDegraded':
    'Были ошибки ({stats}), но прокси ещё не на паузе. Станет зелёным после первого 200 OK',
  'health.tooltipHalfOpen':
    'Временная пауза истекла — домен ждёт первого успешного запроса (200 OK), чтобы снова стать зелёным ({stats})',
  'health.tooltipBanned': 'Прокси временно отключён только для этого домена{until} ({stats})',
  'health.tooltipBannedUntil': ' до {time}',
  'health.activityTitle': 'Журнал событий',
  'health.colEvent': 'Событие',
  'health.colDetail': 'Детали',

  // Integration View
  'integration.title': 'Интеграция',
  'integration.subtitle':
    'Скопируйте промпт и вставьте в чат проекта — агент сам разберёт код и подключит proxy-manager',
  'integration.promptCardTitle': 'Промпт для ИИ-агента',
  'integration.charsCount': '{count} симв.',
  'integration.copyPromptBtn': 'Копировать промпт',
  'integration.copiedBtn': 'Скопировано',
  'integration.copiedToast': 'Промпт скопирован — вставьте его в чат проекта',
  'integration.optTelemetry': 'Фоновая L7-телеметрия (403/429 → пауза по доменам и авто-failover)',
  'integration.optMigration': 'Миграция со старых сырых прокси (убрать хранение паролей)',

  // Providers & Feeds View
  'providers.title': 'Провайдеры и офлайн-базы',
  'providers.shardxTitle': 'ShardX Cloud API',
  'providers.shardxSiteTitle': 'Открыть сайт ShardX',
  'providers.statusConnected': 'подключён',
  'providers.statusNotConfigured': 'не настроен',
  'providers.syncTime': 'синк: {time}',
  'providers.btnHide': 'Скрыть',
  'providers.btnConfigure': 'Настроить',
  'providers.btnSync': 'Синхронизировать',
  'providers.disconnectTitle': 'Отключить ShardX API (существующие прокси останутся в таблице)',
  'providers.guideTitle': 'Где взять API-ключ ShardX',
  'providers.createAccountBtn': 'Создать аккаунт ShardX',
  'providers.openDashboardBtn': 'Открыть кабинет (API)',
  'providers.docsLink': 'Документация',
  'providers.step1Before': 'Перейдите по кнопке выше (или в кабинете ShardX нажмите ',
  'providers.step1Mid1': ' рядом с профилем внизу слева → ',
  'providers.step1Mid2': ' → вкладка ',
  'providers.step1After': ').',
  'providers.step2Before': 'Нажмите ',
  'providers.step2Mid': ' и вставьте ключ ниже — он сохранится локально в зашифрованном виде (',
  'providers.step2After': ').',
  'providers.step3Before':
    'После подключения автоматически подтянутся баланс, активные заказы, реальные сроки, автопродление, ',
  'providers.step3After': ' и TCP/p0f отпечатки.',
  'providers.apiKeyLabel': 'API-ключ ShardX',
  'providers.apiKeyKeepHint': '(оставьте пустым, чтобы не менять)',
  'providers.apiKeySetPlaceholder': '•••••••••••••••• (задан)',
  'providers.apiKeyPlaceholder': 'Bearer-токен из кабинета ShardX',
  'providers.syncProtocolLabel': 'Протокол синка',
  'providers.btnChecking': 'Проверка...',
  'providers.btnSaveAndSync': 'Сохранить и синк',
  'providers.btnConnectAndSync': 'Подключить и синхронизировать',
  'providers.hourlySyncLabel': 'Фоновая синхронизация каждый час',
  'providers.walletBalance': 'Баланс кошелька',
  'providers.upcomingRenewals': 'Автопродлений на сумму',
  'providers.lowBalanceTitle': 'Баланса кошелька не хватит на ближайшие автопродления',
  'providers.upcomingRenewalsTitle': 'Сумма ближайших автопродлений активных заказов',
  'providers.activeOrders': 'Активных заказов',
  'providers.proxiesInTable': 'Прокси в таблице',
  'providers.residentialTraffic': 'Резидентский трафик',
  'providers.resType.standard': 'Стандарт',
  'providers.resType.premium': 'Премиум',
  'providers.resType.unlimited': 'Безлимит',
  'providers.ordersTitle': 'Заказы ShardX ({count})',
  'providers.colOrder': 'Заказ',
  'providers.colProduct': 'Продукт',
  'providers.colQty': 'Кол-во',
  'providers.colExpires': 'Истекает',
  'providers.colRenewal': 'Продление',
  'providers.colAutoRenewal': 'Автопродление',
  'providers.statusOnHold': 'На паузе',
  'providers.btnRenew': 'Продлить',
  'providers.autoOn': 'Авто: Вкл',
  'providers.autoOff': 'Авто: Выкл',
  'providers.cycle.monthly': 'Ежемесячно',
  'providers.cycle.quarterly': 'Ежеквартально',
  'providers.cycle.weekly': 'Еженедельно',
  'providers.cycle.daily': 'Ежедневно',
  'providers.cycle.yearly': 'Ежегодно',
  'providers.feedsTitle': 'Офлайн IP-интеллект (базы чистоты, < 1 мкс)',
  'providers.btnDownloading': 'Загрузка...',
  'providers.btnRefreshFeeds': 'Обновить базы',
  'providers.feedsDescBefore': 'Локальные чёрные списки IP (',
  'providers.feedsDescMid1': ') и подсети датацентров/VPN (',
  'providers.feedsDescMid2': ') — мгновенно считают скор в колонке «Чистота» и определяют тип ',
  'providers.feedsDescAfter': ' без запросов к платным API.',
  'providers.lblIpsum': 'stamparm/ipsum (IP)',
  'providers.lblVpn': 'X4BNet VPN CIDR',
  'providers.lblDc': 'X4BNet Datacenter CIDR',
  'providers.lblMmdb': 'MaxMind MMDB (City / ASN)',
  'providers.mmdbDescBefore': 'Опциональные файлы ',
  'providers.mmdbDescMid1': ' и ',
  'providers.mmdbDescMid2': ' можно положить в ',
  'providers.mmdbDescAfter': ' — движок подгрузит их через mmap автоматически.',
  'providers.toastFeedsUpdated': 'Офлайн-базы обновлены: ipsum={ipsum}, VPN={vpn}, DC={dc}',
  'providers.toastKeyRequired': 'Вставьте API-ключ ShardX',
  'providers.toastSynced': 'ShardX синхронизирован: +{imported} новых, {updated} обновлено',
  'providers.toastConnected': 'ShardX подключён',
  'providers.toastShardXError': 'Ошибка ShardX: {message}',
  'providers.toastSyncReport': 'ShardX: +{imported} новых, {updated} обновлено',
  'providers.toastSyncReportExpired':
    'ShardX: +{imported} новых, {updated} обновлено, истекло: {expired}',
  'providers.toastSyncError': 'Ошибка синхронизации ShardX: {message}',
  'providers.toastDisconnected': 'ShardX отключён (существующие прокси сохранены в базе)',
  'providers.toastAutoRenewalOn': 'Заказ #{id}: автопродление включено',
  'providers.toastAutoRenewalOff': 'Заказ #{id}: автопродление выключено',
  'providers.toastOrderRenewed': 'Заказ #{id} успешно продлён',
  'providers.toastRenewError': 'Ошибка продления: {message}',

  // Settings View (dedicated Appearance & Language settings)
  'settings.title': 'Настройки',
  'settings.subtitle': 'Язык интерфейса и параметры отображения',
  'settings.languageTitle': 'Язык и регион',
  'settings.languageDesc': 'Мгновенное переключение языка без перезагрузки страницы и потери состояния.',
  'settings.languageLabel': 'Язык интерфейса',
  'settings.langEn': 'Английский',
  'settings.langRu': 'Русский',
  'settings.traySyncNote':
    'Выбранный язык сохраняется между запусками и синхронизируется с меню системного трея Windows.',
  'settings.languageChangedToast': 'Язык переключён на русский',
  'settings.viewTitle': 'Отображение и таблица',
  'settings.themeLabel': 'Цветовая тема',
  'settings.themeDesc': 'Автоматически следует за светлой или тёмной темой операционной системы.',
  'settings.themeSystemBadge': 'Системная (Авто)',
  'settings.resetTableLabel': 'Раскладка таблицы прокси',
  'settings.resetTableDesc': 'Сбросить видимые колонки, сортировку и группировку к значениям по умолчанию.',
  'settings.resetTableBtn': 'Сбросить вид таблицы',
  'settings.resetTableToast': 'Вид таблицы сброшен по умолчанию',
  'settings.aboutTitle': 'Версия и обновления',
  'settings.aboutVersionLabel': 'Текущая сборка',
  'settings.aboutVersionMeta': 'Коммит {sha} · собрано {date}',
  'settings.checkUpdatesBtn': 'Проверить обновления',
  'settings.checkingUpdatesBtn': 'Проверяем...',
  'settings.upToDateBtn': 'У вас последняя версия',
  'settings.updateCheckOfflineToast': 'Не удалось связаться с сервером обновлений',
  'nav.versionCopyTitle': 'v{version} · коммит {sha} · нажмите, чтобы скопировать версию',
  'nav.versionCopied': 'Скопировано',
  'nav.spaUpdateReady': 'Доступна версия {version} · Обновить',

  // Update Dialog (UPD-04)
  'update.title': 'Доступно обновление {version}',
  'update.subtitle': 'Текущая: {current}',
  'update.subtitleWithSize': 'Текущая: {current} · {size}',
  'update.criticalNotice':
    'Это обязательное обновление для совместимости API и сохранности данных.',
  'update.whatsNew': 'Что нового',
  'update.technicalDetails': 'Технические детали',
  'update.shaLabel': 'Контрольная сумма SHA-256',
  'update.btnUpdate': 'Обновить',
  'update.btnUpdateNow': 'Обновить сейчас',
  'update.btnRemindLater': 'Напомнить позже',
  'update.btnSkipVersion': 'Пропустить версию',
  'update.btnDownloading': 'Запускаем обновление...',
  'update.skippedToast': 'Версия {version} пропущена',
  'update.snoozedToast': 'Напомним при следующем запуске',

  // Backend Alert Messages (structured codes + legacy fallback)
  'alertMsg.domain_banned_manual_ttl':
    '{proxy} поставлен на паузу на {minutes} мин для {domain} ({reason}) — остальные сайты работают',
  'alertMsg.domain_banned_manual':
    '{proxy} поставлен на паузу для {domain} ({reason}) — остальные сайты работают',
  'alertMsg.domain_banned_auto':
    '{proxy} получил {streak}× {code} от {domain} — пауза на {minutes} мин только для этого домена (остальные сайты работают)',
  'alertMsg.domain_banned_legacy':
    'Получено {streak}× {code} подряд от {domain} — домен временно поставлен на паузу',
  'alertMsg.payment_required_telemetry':
    '{proxy} вернул HTTP 402 (закончилась оплата или лимит у провайдера)',
  'alertMsg.payment_required_connect':
    'Апстрим {proxy} отклонил CONNECT с кодом HTTP 402 Payment Required',
  'alertMsg.payment_required_check': "Проверка выявила HTTP 402 на прокси «{label}»",
  'alertMsg.proxy_expired': 'Срок действия прокси {proxy} истёк',
  'alertMsg.proxy_expiring_soon': 'Прокси {proxy} истекает через ~{hours} ч',
  'alertMsg.provider_proxy_inactive':
    'Прокси провайдера «{label}» ({proxy}) больше не активен у провайдера — переключите привязанные слоты',
  'alertMsg.low_balance_shardx':
    'ShardX ({email}): баланс ${balance} меньше ближайших списаний за 72 ч (${required})',
  'alertMsg.domain_collision':
    'Коллизия домена: слот {slot_id} обратился к эксклюзивному домену «{domain}» на общем прокси {proxy}',

  'alertHint.domain_banned':
    'Запросы к этому домену переведены на резерв; остальные сайты не затронуты. Пауза снимается автоматически.',
  'alertHint.payment_required':
    'Проверьте баланс или статус заказа у провайдера — трафик этого прокси перенаправлен на резерв.',
  'alertHint.low_balance':
    'Пополните кошелёк провайдера, чтобы плановые автопродления прошли без сбоев.',

  // Backend Event Types
  'eventType.proxies_imported': 'Импорт прокси',
  'eventType.secret_revealed': 'Раскрытие секрета',
  'eventType.provider_synced': 'Синк провайдера',
  'eventType.slot_created': 'Создание слота',
  'eventType.slot_swapped': 'Hot-Swap слота',
  'eventType.slot_evacuated': 'Эвакуация слота',
  'eventType.domain_banned': 'Пауза домена',
  'eventType.domain_unbanned': 'Разбан домена',
  'eventType.domain_override_applied': 'Резерв домена',
  'eventType.proxy_rotated': 'Смена IP',
  'eventType.shardx_del_np': 'ShardX del-np',
  'eventType.shardx_p0f_signature': 'ShardX p0f ОС',

  // Backend Event Details
  'eventDetail.proxies_imported': {
    one: 'Импортирован {count} прокси (обновлено: {updated}, дублей: {duplicates})',
    few: 'Импортировано {count} прокси (обновлено: {updated}, дублей: {duplicates})',
    many: 'Импортировано {count} прокси (обновлено: {updated}, дублей: {duplicates})',
  },
  'eventDetail.secret_revealed': 'Оператор явно запросил секрет прокси через UI/API',
  'eventDetail.provider_synced':
    'Синхронизирован провайдер {provider}: новых {imported}, обновлено {updated}, истекло {expired}',
  'eventDetail.slot_created': 'Назначен слот «{label}» ({identity}) → {proxy}',
  'eventDetail.slot_swapped': 'Hot-Swap слота «{label}»: {old} → {next} ({reason})',
  'eventDetail.slot_evacuated': 'Эвакуация в 1 клик: {old} → {next}',
  'eventDetail.domain_unbanned': 'Разбанен вручную',
  'eventDetail.domain_banned_manual': 'Поставлен на паузу вручную',
  'eventDetail.domain_override_applied':
    'Домен {domain} для слота «{label}» переведён на {backup} (основной {primary} сохранён для остальных сайтов)',
  'eventDetail.proxy_rotated':
    'Смена мобильного IP: {before} → {after} (изменился: {changed}, опросов: {polls})',
  'eventDetail.shardx_del_np': 'Заказ ShardX #{order}, IP {host}: del-np={value}',
  'eventDetail.shardx_p0f_signature': 'Заказ ShardX #{order}, IP {host}: p0f={sig}',

  // Backend Reasons
  'reason.manual_ban': 'ручная пауза',
  'reason.manual_hot_swap': 'ручной Hot-Swap',
  'reason.bot_requested_swap': 'запрос бота',

  // Backend API Errors
  'err.proxy_not_found': 'Прокси не найден',
  'err.slot_not_found': 'Слот не найден',
  'err.provider_not_found': 'Провайдер не найден',
  'err.project_slug_exists': 'Проект с таким slug уже существует',
  'err.direct_lease_disabled':
    'Прямая выдача паролей отключена для этого проекта (защита Vault)',
  'err.slot_no_proxy': 'К слоту не привязан прокси',
  'err.telemetry_shutting_down': 'Обработчик телеметрии останавливается',
  'err.shardx_verify_failed': 'Не удалось проверить API-ключ ShardX: {detail}',
  'err.shardx_key_required': 'Укажите API-ключ ShardX',
  'err.proxy_not_shardx': 'Этот прокси не привязан к провайдеру ShardX',
  'err.shardx_order_id_missing': 'У прокси отсутствует order_id ShardX',
  'err.shardx_key_not_found': 'API-ключ ShardX не найден',
  'err.invalid_locale': 'Неподдерживаемый язык интерфейса',
  'err.project_not_found': 'Проект «{slug}» не найден',
  'err.slot_project_not_found': 'Проект для слота не найден',
  'err.preferred_proxy_unavailable': 'Предпочтительный прокси «{proxy}» не найден или не активен',
  'err.target_proxy_not_found': 'Целевой прокси «{proxy}» не найден',
  'err.provider_not_shardx': 'Провайдер «{name}» не является провайдером ShardX',
  'err.no_eligible_replacement': 'Нет подходящего резервного прокси для слота {slot}',
  'err.swap_no_eligible_backup': 'Нет подходящего резервного прокси под теги и лимиты',
  'err.invalid_project_slug':
    'Slug проекта должен быть непустым и содержать только латиницу, цифры, «-» или «_»',
  'err.empty_provider_name': 'Название провайдера не может быть пустым',
  'err.rotation_cooldown': 'Кулдаун смены IP ещё активен (осталось {seconds} с)',
  'err.no_rotation_url': 'Для прокси не задан URL ротации',
  'err.rotation_invalid_scheme': 'Схема URL ротации «{scheme}» не поддерживается (только http/https)',
  'err.rotation_missing_host': 'В URL ротации отсутствует хост',
  'err.rotation_host_unresolved': 'Не удалось разрешить хост URL ротации «{host}»',
  'err.rotation_webhook_http': 'Вебхук ротации вернул HTTP {status}',
  'err.ssrf_blocked': 'Заблокировано SSRF: URL ротации ведёт на запрещённый адрес ({ip})',
  'err.shardx_api_http': 'Ошибка ShardX API HTTP {status}: {detail}',

  // Relative expiry
  'time.expired': 'истёк',
  'time.hoursShort': '{count}ч',
  'time.daysShort': '{count}д',
  'unit.ms': 'мс',
  'unit.bytes': 'Б',
  'unit.kb': 'КБ',
  'unit.mb': 'МБ',
  'unit.gb': 'ГБ',
  'unit.mbFull': 'МБ',
  'unit.gbFull': 'ГБ',
} as const;

export const ruPrompt: PromptTemplates = {
  header: `# Задача: интегрировать внешний сервис \`proxy-manager\` в этот проект

Подключи этот проект к нашему централизованному прокси-сервису **\`proxy-manager\`**.
Все детали конкретного проекта (его \`slug\`, целевые домены, способ запуска — локально или Docker, используемые HTTP/WS/MTProto-клиенты) **определи сам по кодовой базе**.

## 1. Как устроен \`proxy-manager\`
- **Data Plane (порт \`__PROXY_PORT__\`):** единый порт, одновременно принимающий \`HTTP CONNECT\` и \`SOCKS5\` (RFC 1928/1929). Чистый L4 TCP passthrough **без терминации TLS** (~33 µs оверхед — не ломает Cloudflare-отпечаток \`curl_cffi\` и MTProto).
- **Control Plane REST API (порт \`__API_PORT__\`, префикс \`/api/v1\`):** проекты, липкие слоты (\`1..N\` аккаунтов на прокси), паузы по доменам и телеметрия.
- **Липкий слот (Slot):**
  - Каждый аккаунт/воркер идентифицируется строкой \`external_identity_id\` (например \`tg:<id>\`, \`acc:<id>\`, \`worker:1\`).
  - Проект **никогда не получает сырые пароли апстрим-прокси** — вместо этого вызывает идемпотентный \`POST /api/v1/slots/ensure\` и получает постоянные креды слота \`<slot_id>:<slot_token>\`.
  - **Горячая замена без рестарта:** при сбое или ручном Hot-Swap в UI \`proxy-manager\` переключает слот на резервный прокси и рвёт старый TCP-туннель. Следующий коннект с тем же \`slot_id:slot_token\` уже пойдёт через новый прокси — **без рестарта бота и без перечитывания конфига**.
  - **Pre-flight Failover:** если апстрим не отвечает или вернул \`402/407\` до \`200 Connection Established\`, Data Plane прозрачно переключается на резерв ещё до ответа клиенту.
  - **Межпроектное переиспользование:** один прокси безопасно делится между разными проектами с непересекающимися доменами; \`exclusive_domains\` защищены от коллизий.

## 2. Конфигурация и Docker-нюанс
Вынеси настройки в env-переменные (определи дефолты по тому, как запускается этот проект — локально или в Docker):
- \`PROXY_MANAGER_ENABLED\` — \`true\` / \`false\` (включает режим \`proxy-manager\`, если задан \`PROXY_MANAGER_API_URL\`).
- \`PROXY_MANAGER_API_URL\` — Control Plane (локально: \`__LOCAL_UI_URL__\`, в общей Docker-сети: \`http://proxy-manager:__API_PORT__\`, к хосту из Docker: \`http://host.docker.internal:__API_PORT__\`).
- \`PROXY_MANAGER_PROXY_ADDR\` — Data Plane \`host:port\` (локально: \`__LOCAL_PROXY_BIND__\`, в Docker: \`proxy-manager:__PROXY_PORT__\` или \`host.docker.internal:__PROXY_PORT__\`).
- \`PROXY_MANAGER_PROJECT\` — \`slug\` этого проекта (латиница/цифры/\`-\`/\`_\`, выбери по имени репозитория).
- \`PROXY_MANAGER_API_KEY\` — опционально на будущее: если не пуст, передавать заголовок \`Authorization: Bearer \${PROXY_MANAGER_API_KEY}\` во всех запросах к Control Plane.
- **ВАЖНО про Docker и URL слота:** ручка \`/api/v1/slots/ensure\` возвращает \`http_proxy_url\` и \`socks5_proxy_url\` с хостом, на котором слушает сам \`proxy-manager\` (обычно \`127.0.0.1:__PROXY_PORT__\`). Поэтому **всегда извлекай \`username\` (\`slot_id\`) и \`password\` (\`slot_token\`) из ответа и подставляй \`PROXY_MANAGER_PROXY_ADDR\`** при сборке итогового прокси-URL.
- **ВАЖНО:** HTTP-клиент для запросов к самому \`PROXY_MANAGER_API_URL\` создавай **строго без прокси** (\`trust_env=False\` / \`.no_proxy()\`), чтобы не зациклиться.
- Healthcheck при старте: \`GET {PROXY_MANAGER_API_URL}/healthz\` → \`{"status": "ok", ...}\`.

## 3. Точный контракт REST API \`proxy-manager\`

### 3.1. Регистрация проекта (один раз при старте, если проекта ещё нет)
Проверь \`GET /api/v1/projects\`. Если \`slug\` отсутствует — создай:
\`POST /api/v1/projects\`
\`\`\`json
{
  "slug": "<project_slug>",
  "name": "<Человекочитаемое имя проекта>",
  "declared_domains": ["<все основные домены, куда ходят клиенты этого проекта>"],
  "exclusive_domains": ["<домены, где 2 аккаунта на одном IP недопустимы>"],
  "default_max_accounts_per_proxy": 1,
  "allow_direct_credentials": false
}
\`\`\`
- При одновременном старте нескольких воркеров \`409 Conflict\` трактуй как «проект уже создан, всё ок».

### 3.2. Получение/создание липкого слота (идемпотентно по \`(project, external_identity_id)\`)
\`POST /api/v1/slots/ensure\`
\`\`\`json
{
  "project": "<project_slug>",
  "external_identity_id": "<уникальный id аккаунта/воркера>",
  "label": "<читаемое имя для UI>",
  "required_tags": [],
  "target_domains": [],
  "isolation_mode": "shared_by_domain",
  "failover_mode": "per_domain",
  "max_accounts_per_proxy_override": null,
  "pinned": false
}
\`\`\`
Ответ \`200 OK\`:
\`\`\`json
{
  "slot": {
    "id": "s_...",
    "project_slug": "<project_slug>",
    "external_identity_id": "acc:1",
    "primary_proxy_id": "prx_...",
    "primary_exit_ip": "1.2.3.4",
    "http_proxy_url": "http://s_...:<token>@127.0.0.1:__PROXY_PORT__",
    "socks5_proxy_url": "socks5://s_...:<token>@127.0.0.1:__PROXY_PORT__",
    "domain_overrides": []
  }
}
\`\`\`
- **Важно про \`slot_token\`:** повторный вызов \`POST /api/v1/slots/ensure\` с теми же \`(project, external_identity_id)\` **всегда возвращает тот же самый действующий \`slot_token\`** (он зашифрован на стороне \`proxy-manager\`). Поэтому проекту **не нужно** сохранять \`slot_token\` в своей БД — достаточно вызывать \`ensure_slot\` на старте и держать в памяти.
- \`required_tags\`: оставь \`[]\` (брать из всех доступных прокси) или передавай опционально через env \`PROXY_MANAGER_TAGS\` (список тегов в сервисе: \`GET /api/v1/tags\`).
- \`isolation_mode\`: \`"shared_by_domain"\` (по умолчанию), \`"exclusive_proxy"\` или \`"shared_readonly"\` (для read-only сканеров/инструментов: подселяется на не-эксклюзивные общие прокси без расхода квоты аккаунтов и никогда не трогает \`exclusive_proxy\`).
- \`failover_mode\`: \`"per_domain"\` (при бане домена A переключается только домен A, остальные домены и MTProto остаются на старом IP) или \`"whole_slot"\`.
- Если \`primary_proxy_id == null\` — свободных прокси под лимиты нет; обработай это явной ошибкой.

### 3.3. Программный Hot-Swap слота (если нужно форсированно сменить IP из кода)
\`POST /api/v1/slots/{slot_id}/swap\`
\`\`\`json
{ "target_proxy_id": null, "reason": "bot_requested_swap", "cancel_active_tunnels": true }
\`\`\`

### 3.4. Удаление слота (при удалении аккаунта)
\`DELETE /api/v1/slots/{slot_id}\`

## 4. Правила подключения клиентов (примени то, что реально есть в проекте)
- **HTTP / HTTPS / снайперы (\`curl_cffi\`, \`httpx\`, \`aiohttp\`, \`reqwest\`):** используй \`http://<slot_id>:<slot_token>@{PROXY_MANAGER_PROXY_ADDR}\` (HTTP CONNECT — 1 локальный RTT вместо 2 у SOCKS5, TLS-отпечаток не меняется).
- **Keep-alive и Hot-Swap:** когда \`proxy-manager\` рвёт активный туннель при Hot-Swap, первый запрос по уже открытому \`keep-alive\` сокету может получить \`ProxyError\` / \`ConnectionResetError\`. Допускается **1 автоматический retry строго для идемпотентных \`GET\`/\`HEAD\` запросов** (новый коннект сразу пойдёт через новый прокси); **мутирующие запросы (\`POST\`/\`PUT\`/\`DELETE\`, покупки, переводы и т.п.) никогда не ретраить вслепую**.
- **Telegram MTProto (\`kurigram\`, \`pyrogram\`, \`telethon\`):** используй \`socks5\` на тот же \`PROXY_MANAGER_PROXY_ADDR\` с \`username = slot_id\`, \`password = slot_token\`.
- **WebSocket (WSS):** работает поверх того же \`HTTP CONNECT\` / \`SOCKS5\`; при разрыве туннеля во время Hot-Swap штатный reconnect сам подключится через новый прокси.
- **Безопасность логов:** никогда не логируй \`slot_token\` целиком — в логах пиши только \`slot_id\`.`,

  telemetry: `
## 5. Фоновая L7-телеметрия (для пауз по доменам и авто-failover)
\`proxy-manager\` работает на L4 без расшифровки TLS: он сам ловит TCP-ошибки, таймауты и \`402\`, но **не видит HTTP 403/429 от целевого сайта**.
Реализуй лёгкий фоновый буфер (очередь в памяти + flush раз в 1–2 сек или каждые 20 событий), который **строго ВНЕ горячего пути запросов** (fire-and-forget, не блокируя снайпер/бота и **не пробрасывая исключения** в горячий путь, но логируя rate-limited \`WARNING\` не чаще 1 раза в 60 сек + счётчик дропнутых событий) отправляет батчи в \`POST {PROXY_MANAGER_API_URL}/api/v1/telemetry/events\`:
\`\`\`json
{
  "events": [
    {
      "slot_id": "s_...",
      "domain": "api.target.example",
      "status_code": 403,
      "latency_ms": 145.2,
      "error_code": "cf_403"
    }
  ]
}
\`\`\`
- Шли только по **HTTP-запросам с реальным HTTP-кодом** (\`status_code\`: целое число \`200..599\`; транспортные таймауты без HTTP-ответа не шли — их ловит L4-мониторинг \`proxy-manager\`, а элементы с \`status_code: null\` сервер безопасно пропускает без отклонения батча). Статусы: \`200..399\` (сбрасывает \`fail_streak\` и обновляет EWMA latency), \`402\`, \`403\` (3 подряд → пауза по домену на 15 мин + автоматический \`slot_domain_override\` на резервный прокси ТОЛЬКО для этого домена), \`429\` (5 подряд → бан на 10 мин).
- История бизнес-запросов остаётся в БД самого проекта как раньше (можно логировать \`slot_id\` вместо сырого IP/прокси).`,

  migration: `
## 6. Миграция со старых сырых прокси (Vault-граница)
1. Найди в проекте все места хранения/чтения сырых прокси (\`host:port:user:pass\`), старые пулы, чекеры и ретраи.
2. Переведи аккаунты/воркеры на работу через \`slot_id\` (получая слот на старте через \`POST /api/v1/slots/ensure\`), чтобы реальные пароли апстрим-прокси больше не хранились в этом проекте.
3. Не сноси старые таблицы БД разрушительно без бэкапа — сначала переключи код на \`proxy-manager\`, а мёртвый код старых чекеров/ротаторов аккуратно вычисти.`,

  dualMode: `
## 6. Dual-mode (ОБЯЗАТЕЛЬНО сохранить штатный режим прокси)
- **Не ломай и не удаляй** существующий в проекте механизм работы с прокси.
- Если \`PROXY_MANAGER_API_URL\` не задан или \`PROXY_MANAGER_ENABLED=false\`, проект обязан на 100% работать через свой штатный механизм прокси без каких-либо изменений.`,

  plan: `
## План твоих действий
1. **Проаудируй проект:** найди все клиенты, целевые домены, аккаунты и конфиги деплоя (локально / Docker). Кратко покажи план (выбранный \`slug\`, \`declared_domains\`, \`exclusive_domains\`, формат \`external_identity_id\`, список файлов).
2. **Реализуй \`ProxyManagerClient\`** (без прокси на самом клиенте, с \`ensure_project\`, \`ensure_slot\`, \`swap_slot\`, \`delete_slot\`, подстановкой \`PROXY_MANAGER_PROXY_ADDR\`__TELEMETRY_CLAUSE__).
3. **Подключи клиенты проекта** через слоты \`proxy-manager\`, гарантируй отсутствие утечек токенов в логи и корректный reconnect при Hot-Swap.
4. **Проверь работу:** прогони тесты и, если \`proxy-manager\` запущен локально (\`__LOCAL_UI_URL__/healthz\`), проверь создание проекта/слота и тестовый запрос через слот.`,

  planTelemetryClause: ' и фоновым батчером L7-телеметрии',
};

// Legacy Russian SQLite alert & API error regex matchers live here so all Cyrillic in ui/src/ stays isolated to ru.ts.
export const LEGACY_RU_ALERT_PATTERNS = {
  domainBannedAuto:
    /^(\S+)\s+получил\s+(\d+)[×x]\s+(\S+)\s+от\s+(\S+)\s+—\s+пауза на\s+(\d+)\s+мин/i,
  domainBannedManual:
    /^(\S+)\s+поставлен на паузу(?:\s+на\s+(\d+)\s+мин)?\s+для\s+(\S+)\s+\(([^)]+)\)/i,
  paymentRequiredTelemetry: /^(\S+)\s+вернул HTTP 402/i,
  proxyExpired: /^Срок действия прокси\s+(\S+)\s+истёк/i,
  proxyExpiringSoon: /^Прокси\s+(\S+)\s+истекает через\s+~?(\d+)\s*ч/i,
  lowBalanceShardx:
    /^ShardX\s+\(([^)]+)\):\s+баланс\s+\$([0-9.]+)\s+меньше ближайших списаний за 72\s*ч\s+\(\$([0-9.]+)\)/i,
} as const;

export const LEGACY_RU_ERROR_PATTERNS = {
  shardxVerifyFailed: /^Не удалось проверить API-ключ ShardX:\s*(.+)$/i,
  shardxKeyRequired: /^Укажите API-ключ ShardX$/i,
  proxyNotShardx: /^Этот прокси не привязан к провайдеру ShardX$/i,
  shardxOrderIdMissing: /^У прокси отсутствует order_id ShardX$/i,
  shardxKeyNotFound: /^API-ключ ShardX не найден$/i,
} as const;
