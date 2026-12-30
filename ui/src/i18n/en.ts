export const en = {
  // Navigation & shell
  'nav.ariaLabel': 'Main navigation',
  'nav.proxies': 'Proxies',
  'nav.slots': 'Slots & Projects',
  'nav.health': 'Health',
  'nav.integration': 'Integration',
  'nav.providers': 'Providers & Feeds',
  'nav.settings': 'Settings',
  'nav.poolTags': 'Pool tags',
  'nav.copyDataPlaneTitle': 'Copy Data Plane address',
  'nav.copiedAddress': 'Copied: {addr}',
  'nav.metricLive': 'Live',
  'nav.metricTunnels': 'Tunnels',
  'nav.metricFailovers': 'Failovers',
  'nav.metricTraffic': 'Traffic',
  'nav.serverUnreachable': 'Server unreachable: {message}',
  'nav.alertToast': 'Alert: {message}',

  // Common UI
  'common.cancel': 'Cancel',
  'common.close': 'Close',
  'common.closeDialog': 'Close dialog',
  'common.save': 'Save',
  'common.saved': 'Saved',
  'common.delete': 'Delete',
  'common.apply': 'Apply',
  'common.create': 'Create',
  'common.reset': 'Reset',
  'common.copied': 'Copied',
  'common.clipboardFailed': 'Clipboard unavailable',
  'common.copyUrl': 'Copy URL',
  'common.error': 'Error: {message}',
  'common.any': 'any',
  'common.defaultShort': 'Default',
  'common.unchecked': 'unchecked',
  'common.free': 'Free',
  'common.on': 'On',
  'common.off': 'Off',
  'common.yes': 'yes',
  'common.no': 'no',
  'common.gotIt': 'Got it',
  'common.na': 'n/a',

  // Enums: Proxy Status
  'status.active': 'Active',
  'status.degraded': 'Degraded',
  'status.draining': 'Draining',
  'status.disabled': 'Disabled',
  'status.expired': 'Expired',
  'status.payment_required': 'Payment Required',

  // Enums: Proxy Kind
  'kind.static_dc': 'Static DC (IPv4)',
  'kind.static_isp': 'Static ISP (IPv4)',
  'kind.residential': 'Residential',
  'kind.mobile': 'Mobile',

  // Enums: IP Type
  'ipType.isp': 'ISP',
  'ipType.hosting': 'Datacenter',
  'ipType.datacenter': 'Datacenter',
  'ipType.mobile': 'Mobile',
  'ipType.unknown': 'Unknown',

  // Enums: Domain Health State
  'domainState.healthy': 'Healthy',
  'domainState.degraded': 'Errors',
  'domainState.half_open': 'Probing',
  'domainState.banned': 'Paused',

  // Enums: Alert Severity
  'severity.critical': 'Critical',
  'severity.warning': 'Warning',
  'severity.info': 'Info',

  // Enums: Alert Kind
  'alertKind.domain_banned': 'Domain pause',
  'alertKind.payment_required': 'Payment (HTTP 402)',
  'alertKind.expired': 'Expired',
  'alertKind.expiring_soon': 'Expiring soon',
  'alertKind.low_balance': 'Provider balance',
  'alertKind.domain_collision': 'Domain collision',

  // Proxies View
  'proxies.title': 'Proxies',
  'proxies.clearTagTitle': 'Clear tag filter',
  'proxies.clearCountryTitle': 'Clear country filter',
  'proxies.clearAsnTitle': 'Clear ASN filter',
  'proxies.statusFilterAria': 'Status filter',
  'proxies.filterAll': 'All {count}',
  'proxies.filterActive': 'Active',
  'proxies.filterDegraded': 'Degraded',
  'proxies.filterDead': '402',
  'proxies.filterBanned': 'Paused',
  'proxies.searchPlaceholder': 'Search IP, ASN, geo...',
  'proxies.searchTitle': 'Search (Ctrl+F or /)',
  'proxies.viewMenuTitle': 'View: group, sort, columns',
  'proxies.groupBy': 'Group by',
  'proxies.sortBy': 'Sort by',
  'proxies.columns': 'Columns',
  'proxies.visibleColumns': 'Visible columns',
  'proxies.columnsTitle': 'Configure columns (or right-click table header)',
  'proxies.group.none': 'None',
  'proxies.group.country': 'Country',
  'proxies.group.asn': 'ASN',
  'proxies.group.status': 'Status',
  'proxies.group.tag': 'Tag',
  'proxies.sort.default': 'Default',
  'proxies.sort.latency': 'Ping (fastest)',
  'proxies.sort.purity': 'Purity (cleanest)',
  'proxies.sort.geo': 'Country / ASN',
  'proxies.sort.slots': 'Slots',
  'proxies.sort.expires': 'Expiry',
  'proxies.sort.proxy': 'IP / Host',
  'proxies.sortShort.proxy': 'IP {arrow}',
  'proxies.sortShort.geo': 'Geo {arrow}',
  'proxies.sortShort.latency': 'Ping {arrow}',
  'proxies.sortShort.purity': 'Purity {arrow}',
  'proxies.sortShort.slots': 'Slots {arrow}',
  'proxies.sortShort.expires': 'Expiry {arrow}',
  'proxies.col.proxy': 'Proxy',
  'proxies.col.geo': 'Geo / ASN',
  'proxies.col.latency': 'Ping',
  'proxies.col.purity': 'Purity',
  'proxies.col.slots': 'Slots',
  'proxies.col.slotsFull': 'Slots (1..N)',
  'proxies.col.tags': 'Tags',
  'proxies.col.domains': 'Domains',
  'proxies.col.expires': 'Expiry',
  'proxies.importBtn': 'Import',
  'proxies.importEmptyBtn': 'Import proxies',
  'proxies.checkProgressTitle': 'Check: {completed} / {total}',
  'proxies.tableAria': 'Proxies table',
  'proxies.emptyTitle': 'No proxies yet',
  'proxies.emptyDesc':
    'Click "Import" and paste proxies in any format — the editor highlights tokens, duplicates, and errors live.',
  'proxies.emptyShardXBefore': 'Need proxies?',
  'proxies.emptyShardXLink': 'Get ShardX with built-in API sync',
  'proxies.emptyFilteredTitle': 'No proxies match current filters',
  'proxies.emptyFilteredDesc': 'Try clearing country, ASN, tag, or status filters.',
  'proxies.selectAllAria': 'Select all',
  'proxies.selectGroupAria': 'Select group {title}',
  'proxies.selectProxyAria': 'Select {label}',
  'proxies.noGeo': 'No geo',
  'proxies.noAsn': 'No ASN',
  'proxies.noTag': 'Untagged',
  'proxies.avgPing': 'avg {ms} ms',
  'proxies.delNpTitle': 'ShardX: marked not to renew (del-np)',
  'proxies.p0fTitle': 'TCP / p0f OS fingerprint: {sig}',
  'proxies.filterByCountryTitle': 'Filter by country {country}',
  'proxies.filterByAsnTitle': 'Filter by {asn}',
  'proxies.exitDiffersTitle': 'External exit IP differs from gateway host',
  'proxies.purityUnverifiedTitle':
    'Offline purity feeds not downloaded yet. Click to fetch ipsum + X4BNet',
  'proxies.purityMatchesTitle': 'Matches: {hits}',
  'proxies.purityCleanTitle': 'Clean in local feeds',
  'proxies.addTagTitle': 'Add tag',
  'proxies.addTagBtn': '+ tag',
  'proxies.tagPlaceholder': 'tag...',
  'proxies.domainsOk': '{count} ok',
  'proxies.autoRenewTitle': 'Auto-renewal enabled',
  'proxies.autoShort': 'auto',
  'proxies.checkingTitle': 'Checking...',
  'proxies.checkTitle': 'Check',
  'proxies.hotSwapTitle': '1-click Hot-Swap slots',
  'proxies.footerShown': 'Showing {shown} of {total}',
  'proxies.footerCountries': {
    one: '{count} country',
    few: '{count} countries',
    many: '{count} countries',
  },
  'proxies.footerAsns': '{count} ASN',
  'proxies.footerDownloadingFeeds': 'Downloading feeds...',
  'proxies.footerDownloadFeeds': 'Download offline purity feeds',
  'proxies.footerShortcuts': 'Shortcuts (?)',
  'proxies.footerShortcutsTitle': 'Show all keyboard shortcuts (?)',
  'proxies.pingTooltipConnect': 'L4 Connect: {ms} ms',
  'proxies.pingTooltipHttps': 'HTTPS Ping: {ms} ms',
  'proxies.pingTooltipChecked': 'Checked: {time}',
  'proxies.pingTooltipClick': 'Click for quick ping (Tier 0)',
  'proxies.domainTooltipBanned':
    '{domain} — paused (banned){until}. Other domains unaffected ({stats})',
  'proxies.domainTooltipBannedUntil': ' until {time}',
  'proxies.domainTooltipHalfOpen':
    '{domain} — temporary pause expired, waiting for first 200 OK ({stats})',
  'proxies.domainTooltipDegraded':
    '{domain} — errors seen ({stats}), not paused yet. Clears after first 200 OK',
  'proxies.domainTooltipHealthy': '{domain} — healthy ({stats})',

  // Bulk Action Dock
  'proxies.bulkToolbarAria': 'Bulk actions',
  'proxies.bulkSelected': 'Selected: {count}',
  'proxies.bulkCheckBtn': 'Check ({tier})',
  'proxies.bulkChooseTierTitle': 'Choose check tier',
  'proxies.bulkCheckModeHeader': 'Check mode ({count})',
  'proxies.tier0Title': 'T0 · Quick Ping',
  'proxies.tier0Desc': 'L4 CONNECT only (~150 ms)',
  'proxies.tier1Title': 'T1 · Full Intel',
  'proxies.tier1Desc': 'Exit IP, geo, ASN & offline purity',
  'proxies.tier2Title': 'T2 · Passive Fraud',
  'proxies.tier2Desc': 'Deep ipapi.is score without burning IP',
  'proxies.tier3Title': 'T3 · Domain Probe',
  'proxies.tier3Placeholder': 'api.example.com, ...',
  'proxies.runBtn': 'Run',
  'proxies.bulkTagsBtn': 'Tags',
  'proxies.bulkSlotLimitBtn': 'Slot limit',
  'proxies.bulkExportBtn': 'Export',
  'proxies.bulkDeleteBtn': 'Delete',
  'proxies.clearSelectionTitle': 'Clear selection (Esc)',

  // Context Menu
  'proxies.ctxQuickPing': 'Quick Ping (T0)',
  'proxies.ctxFullCheck': 'Full Intel Check (T1)',
  'proxies.ctxPassiveFraud': 'Passive Fraud (T2)',
  'proxies.ctxCopyHostPort': 'Copy host:port',
  'proxies.ctxAddTag': 'Add tag',
  'proxies.ctxHotSwap': 'Hot-Swap slots',
  'proxies.ctxRotateMobile': 'Rotate IP (Mobile)',
  'proxies.ctxRevealSecret': 'Reveal secret',
  'proxies.ctxDeleteProxy': 'Delete proxy',

  // Modals (Proxies)
  'proxies.importModalTitle': 'Bulk import proxies',
  'proxies.importSubmitCount': 'Import {count}',
  'proxies.importSubmit': 'Import',
  'proxies.defaultProtocol': 'Default protocol',
  'proxies.proxyType': 'Proxy type',
  'proxies.tagsField': 'Tags',
  'proxies.slotLimitField': 'Slot limit (1..N)',
  'proxies.autoCheckAfterImport': 'Run Tier 1 check immediately after import (Exit IP + Geo/ASN + Purity)',
  'proxies.bulkTagTitle': {
    one: 'Add tags to {count} proxy',
    few: 'Add tags to {count} proxies',
    many: 'Add tags to {count} proxies',
  },
  'proxies.bulkTagLabel': 'Tags separated by comma or space',
  'proxies.bulkMetaTitle': {
    one: 'Slot limit for {count} proxy',
    few: 'Slot limit for {count} proxies',
    many: 'Slot limit for {count} proxies',
  },
  'proxies.bulkMetaLabel': 'Max slots per proxy (1..N)',
  'proxies.bulkMetaPlaceholder': 'e.g. 4',
  'proxies.clearExpiryBtn': 'Clear expiry',
  'proxies.swapAllTitle': 'Hot-Swap all slots on {label}',
  'proxies.swapAllConfirm': 'Execute Hot-Swap',
  'proxies.swapAllEmpty': 'No active slots are currently bound to this proxy.',
  'proxies.swapColProject': 'Project',
  'proxies.swapColSlot': 'Slot',
  'proxies.swapColTarget': 'Target',
  'proxies.revealTitle': 'Proxy secret (recorded in audit log)',
  'proxies.revealWarning': 'Give bots the Slot URL, never raw upstream proxy passwords',
  'proxies.rotationUrlLabel': 'Rotation URL',
  'proxies.deleteConfirmTitle': {
    one: 'Delete {count} proxy?',
    few: 'Delete {count} proxies?',
    many: 'Delete {count} proxies?',
  },
  'proxies.deleteConfirmBody':
    'Active tunnels on the selected proxies will be terminated and entries removed from the local database.',
  'proxies.deleteConfirmBtn': 'Delete ({count})',
  'proxies.shortcutsModalTitle': 'Keyboard shortcuts & selection',
  'proxies.scSearch': 'Search table',
  'proxies.scSelectAll': 'Select all visible proxies',
  'proxies.scDragSelect': 'Drag to select range',
  'proxies.scDragHold': 'Drag □',
  'proxies.scOr': 'or',
  'proxies.scCopy': 'Copy host:port',
  'proxies.scNavigate': 'Navigate rows',
  'proxies.scToggleRow': 'Toggle active row selection',
  'proxies.scCheckSelected': 'Check selected proxies',
  'proxies.scAddTag': 'Add tag',
  'proxies.scImport': 'Import proxies',
  'proxies.scDeleteSelected': 'Delete selected',
  'proxies.scSwitchTabs': 'Switch tabs',
  'proxies.scDismiss': 'Close / clear selection',

  // Inspector Drawer
  'inspector.ariaLabel': 'Proxy inspector',
  'inspector.closeEscTitle': 'Close (Esc)',
  'inspector.btnCheck': 'Check',
  'inspector.btnChecking': 'Checking...',
  'inspector.btnHotSwap': 'Hot-Swap',
  'inspector.btnRotateIp': 'Rotate IP',
  'inspector.btnSecret': 'Secret',
  'inspector.secNetwork': 'Network & IP purity',
  'inspector.lblExitIp': 'Exit IP',
  'inspector.lblGeo': 'Geo',
  'inspector.lblAsnType': 'ASN / Type',
  'inspector.lblConnectPing': 'Connect / Ping',
  'inspector.lblFraudScore': 'Fraud Score',
  'inspector.lblTraffic': 'Traffic (In / Out)',
  'inspector.secShardX': 'ShardX Cloud',
  'inspector.lblProduct': 'Product',
  'inspector.lblAutoRenewal': 'Auto-renewal',
  'inspector.lblPaidUntil': 'Paid until',
  'inspector.lblP0fOs': 'TCP / p0f OS',
  'inspector.p0fDefault': 'default',
  'inspector.p0fAria': 'TCP p0f OS signature',
  'inspector.p0fApplyBtn': 'Set p0f',
  'inspector.p0fApplyTitle': 'Requires active p0f_slots addon on ShardX order',
  'inspector.delNpBadge': 'Do not renew',
  'inspector.delNpCancelBtn': 'Cancel del-np (resume renewal)',
  'inspector.delNpMarkBtn': 'Do not renew this IP (del-np)',
  'inspector.secSlots': 'Bound slots',
  'inspector.slotsEmpty': 'Free — no slots assigned.',
  'inspector.btnUrl': 'URL',
  'inspector.secDomainHealth': 'Per-domain health',
  'inspector.banDomainPlaceholder': 'Pause domain (api.example.com)',
  'inspector.banTtlTitle': 'TTL (minutes)',
  'inspector.unbanBtn': 'Unban',
  'inspector.secParams': 'Parameters',
  'inspector.lblName': 'Label',
  'inspector.lblStatus': 'Status',
  'inspector.lblMaxSlots': 'Max slots',
  'inspector.lblTagsComma': 'Tags (comma-separated)',
  'inspector.lblExpiresApi': 'Expires (synced via API)',
  'inspector.lblExpiresOpt': 'Expires (optional)',
  'inspector.clearExpiryTitle': 'Clear expiry',
  'inspector.lblRotationUrl': 'Rotation webhook URL (mobile)',
  'inspector.rotUrlSetPlaceholder': '•••••••• (set)',

  // Proxies Toasts
  'proxies.toastCheckInProgress': 'Check already in progress',
  'proxies.toastCheckStartedSkipped': 'Check started ({total}, already running: {skipped})',
  'proxies.toastCheckStarted': 'Check started ({total} · {tier})',
  'proxies.toastFeedsLoading': 'Downloading offline feeds ipsum + X4BNet...',
  'proxies.toastFeedsLoaded': 'Feeds updated: ipsum={ipsum}, DC={dc}, VPN={vpn}',
  'proxies.toastFeedsError': 'Failed to update feeds: {message}',
  'proxies.toastTagAdded': 'Tag added to {label}',
  'proxies.toastDeletedCount': {
    one: 'Deleted {count} proxy',
    few: 'Deleted {count} proxies',
    many: 'Deleted {count} proxies',
  },
  'proxies.toastTagsAddedCount': {
    one: 'Tags added to {count} proxy',
    few: 'Tags added to {count} proxies',
    many: 'Tags added to {count} proxies',
  },
  'proxies.toastSlotLimitUpdated': 'Slot limit updated ({count})',
  'proxies.toastExpiryCleared': {
    one: 'Expiry cleared on {count} proxy',
    few: 'Expiry cleared on {count} proxies',
    many: 'Expiry cleared on {count} proxies',
  },
  'proxies.toastExportedCount': {
    one: 'Copied {count} address (secrets omitted)',
    few: 'Copied {count} addresses (secrets omitted)',
    many: 'Copied {count} addresses (secrets omitted)',
  },
  'proxies.toastImported': 'Imported: {imported}, updated: {updated}, duplicates: {duplicates}',
  'proxies.toastImportError': 'Import failed: {message}',
  'proxies.toastSwapAllDone': 'Hot-Swap complete: {slots} moved, {tunnels} closed',
  'proxies.tunnelsCount': {
    one: '{count} tunnel',
    few: '{count} tunnels',
    many: '{count} tunnels',
  },
  'proxies.toastRotateSent': 'Requested IP rotation for {label}...',
  'proxies.toastRotatedOk': 'IP rotated: {before} → {after} ({polls})',
  'proxies.pollsCount': {
    one: '{count} poll',
    few: '{count} polls',
    many: '{count} polls',
  },
  'proxies.toastRotatedUnchanged': 'Webhook OK, but IP did not change ({after})',
  'proxies.toastRotateError': 'Rotation failed: {message}',
  'proxies.toastSelectedCount': {
    one: 'Selected {count} proxy',
    few: 'Selected {count} proxies',
    many: 'Selected {count} proxies',
  },
  'proxies.toastCopiedAddr': 'Copied {addr}',
  'proxies.toastCopiedAddrCount': {
    one: 'Copied {count} address',
    few: 'Copied {count} addresses',
    many: 'Copied {count} addresses',
  },
  'proxies.toastDeletedOne': 'Deleted {label}',
  'proxies.toastExpiryClearedOne': 'Expiry cleared',
  'proxies.toastShardXDelNpOn': 'ShardX: IP {host} marked not to renew (del-np)',
  'proxies.toastShardXDelNpOff': 'ShardX: cleared del-np mark on {host}',
  'proxies.toastShardXSignature': 'ShardX: p0f fingerprint {sig} applied to {host}',
  'proxies.toastShardXError': 'ShardX error: {message}',
  'proxies.toastDomainBanned': 'Paused {domain} on {label}',
  'proxies.toastDomainUnbanned': 'Unbanned {domain}',
  'proxies.toastCopiedSlotUrl': 'Copied HTTP Slot URL',

  // Bulk Editor & Parser
  'bulkEditor.ariaLabel': 'Proxy list',
  'bulkEditor.validCount': '{count} valid',
  'bulkEditor.duplicateCount': {
    one: '{count} dup',
    few: '{count} dups',
    many: '{count} dups',
  },
  'bulkEditor.errorCount': {
    one: '{count} error',
    few: '{count} errors',
    many: '{count} errors',
  },
  'bulkEditor.cleanBtn': 'Remove duplicates & errors',
  'bulkEditor.noteDuplicateBatch': 'duplicate (line {line})',
  'bulkEditor.noteDuplicateDb': 'already in pool',
  'bulkEditor.noteInvalidProtocol': "unknown protocol '{scheme}'",
  'bulkEditor.noteInvalidHostPort': 'invalid host:port',
  'bulkEditor.noteMissingPort': 'missing :port',
  'bulkEditor.noteInvalidPortFormat': 'invalid port / format',

  // Slots & Projects View
  'slots.title': 'Slots & Projects',
  'slots.summaryProjects': {
    one: '{count} project',
    few: '{count} projects',
    many: '{count} projects',
  },
  'slots.summarySlots': {
    one: '{count} slot',
    few: '{count} slots',
    many: '{count} slots',
  },
  'slots.newProjectBtn': 'New project',
  'slots.createSlotBtn': 'Create slot',
  'slots.projectsTitle': 'Projects & anti-collision rules',
  'slots.colSlug': 'Slug',
  'slots.colName': 'Name',
  'slots.colDeclaredDomains': 'Target domains',
  'slots.colExclusiveDomains': 'Exclusive domains',
  'slots.colLimit': 'Limit (1..N)',
  'slots.colSlots': 'Slots',
  'slots.slotsTitle': 'Account slot matrix',
  'slots.emptyTitle': 'No slots yet',
  'slots.emptyDescPrefix': 'Create a slot for ',
  'slots.emptyDescOr': ' or ',
  'slots.emptyDescSuffix': ' — the router assigns a collision-free proxy and issues a local Slot URL.',
  'slots.colProject': 'Project',
  'slots.colIdentity': 'Identity',
  'slots.colPrimaryProxy': 'Primary proxy',
  'slots.colOverrides': 'Overrides',
  'slots.colDomainsTags': 'Domains / Tags',
  'slots.colConnect': 'Connect',
  'slots.noProxy': 'No proxy',
  'slots.copyHttpToast': 'Copied HTTP CONNECT URL (curl_cffi / httpx / reqwest)',
  'slots.copySocksToast': 'Copied SOCKS5 URL (kurigram / MTProto)',
  'slots.hotSwapTitle': 'Hot-Swap to best backup',
  'slots.deleteSlotTitle': 'Delete slot',
  'slots.slotSwappedToast': 'Slot switched to {target}',
  'slots.slotDeletedToast': 'Slot deleted',
  'slots.projectCreatedToast': 'Project {slug} created',
  'slots.slotCreatedToast': 'Slot {id} created',
  'slots.createProjectTitle': 'Create project',
  'slots.slugLabel': 'Slug (ASCII)',
  'slots.nameLabel': 'Name',
  'slots.limitLabel': 'Account limit per proxy (1..N)',
  'slots.declaredDomainsLabel': 'Target domains',
  'slots.exclusiveDomainsLabel': 'Exclusive domains (no cross-project collisions)',
  'slots.createSlotTitle': 'Create account slot',
  'slots.allocateSlotBtn': 'Allocate slot',
  'slots.projectLabel': 'Project',
  'slots.extIdLabel': 'External Identity ID',
  'slots.slotLabelField': 'Label (UI display)',
  'slots.slotLabelPlaceholder': 'Worker #1',
  'slots.limitOverrideLabel': 'Limit (override)',
  'slots.limitOverridePlaceholder': 'inherit from project',
  'slots.isolationLabel': 'Isolation mode',
  'slots.isolationShared': 'Shared by domain',
  'slots.isolationExclusive': 'Exclusive proxy',
  'slots.isolationSharedReadonly': 'Shared read-only (scanners)',
  'slots.failoverLabel': 'Failover on ban',
  'slots.failoverPerDomain': 'Per domain',
  'slots.failoverWholeSlot': 'Whole slot',
  'slots.requiredTagsLabel': 'Required tags',
  'slots.targetDomainsLabel': 'Target domains (empty = inherit from project)',

  // Health & Alerts View
  'health.title': 'Health & Alerts',
  'health.activeAlertsCount': {
    one: '{count} active',
    few: '{count} active',
    many: '{count} active',
  },
  'health.domainRecordsCount': {
    one: '{count} domain record',
    few: '{count} domain records',
    many: '{count} domain records',
  },
  'health.alertsTitle': 'Alerts',
  'health.showDismissed': 'Show dismissed ({count})',
  'health.dismissAllBtn': 'Dismiss all',
  'health.emptyNoIssues': 'No issues recorded — all proxies are operating normally.',
  'health.emptyAllDismissed': 'No active alerts. Enable "Show dismissed" to view history.',
  'health.colSeverity': 'Severity',
  'health.colIssue': 'Event',
  'health.colDetails': 'Proxy / details',
  'health.colTime': 'Time',
  'health.pauseExpiredBadge': 'pause expired',
  'health.pauseExpiredTitle':
    'Temporary pause has expired; the proxy is available for this domain again',
  'health.unbanBtn': 'Unban',
  'health.dismissBtn': 'Dismiss',
  'health.toastDismissedAll': {
    one: 'Dismissed {count} alert',
    few: 'Dismissed {count} alerts',
    many: 'Dismissed {count} alerts',
  },
  'health.toastUnbanned': 'Pause lifted for {domain}',
  'health.toastDismissed': 'Alert dismissed',
  'health.domainHealthTitle': 'Per-domain health',
  'health.domainHealthHint': 'Per-domain isolation: a pause on one site does not affect other domains',
  'health.domainHealthEmpty':
    'No domain health data yet. Run a Tier 3 probe or connect client L7 telemetry.',
  'health.colProxy': 'Proxy',
  'health.colDomain': 'Domain',
  'health.colStatus': 'Status',
  'health.colCountersTitle': 'L4 errors / HTTP 403 / HTTP 429 / HTTP 200',
  'health.colPingEwma': 'Ping (EWMA)',
  'health.colLastCode': 'Last code',
  'health.tooltipHealthy': 'Domain is healthy ({stats})',
  'health.tooltipDegraded':
    'Errors observed ({stats}), proxy not paused yet. Turns green after the first 200 OK',
  'health.tooltipHalfOpen':
    'Temporary pause expired — waiting for the first successful 200 OK to turn green ({stats})',
  'health.tooltipBanned': 'Proxy is temporarily paused for this domain only{until} ({stats})',
  'health.tooltipBannedUntil': ' until {time}',
  'health.activityTitle': 'Event log',
  'health.colEvent': 'Event',
  'health.colDetail': 'Details',

  // Integration View
  'integration.title': 'Integration',
  'integration.subtitle':
    'Copy this prompt into your project chat — your AI agent will inspect the codebase and wire up proxy-manager',
  'integration.promptCardTitle': 'AI Agent Integration Prompt',
  'integration.charsCount': '{count} chars',
  'integration.copyPromptBtn': 'Copy prompt',
  'integration.copiedBtn': 'Copied',
  'integration.copiedToast': 'Prompt copied — paste it into your project chat',
  'integration.optTelemetry': 'Background L7 telemetry (403/429 → per-domain pause & auto-failover)',
  'integration.optMigration': 'Migrate from raw proxies (remove stored upstream passwords)',

  // Providers & Feeds View
  'providers.title': 'Providers & Feeds',
  'providers.shardxTitle': 'ShardX Cloud API',
  'providers.shardxSiteTitle': 'Open ShardX website',
  'providers.statusConnected': 'connected',
  'providers.statusNotConfigured': 'not configured',
  'providers.syncTime': 'sync: {time}',
  'providers.btnHide': 'Hide',
  'providers.btnConfigure': 'Configure',
  'providers.btnSync': 'Sync now',
  'providers.disconnectTitle': 'Disconnect ShardX API (existing proxies remain in database)',
  'providers.guideTitle': 'Where to find your ShardX API key',
  'providers.createAccountBtn': 'Create ShardX account',
  'providers.openDashboardBtn': 'Open dashboard (API)',
  'providers.docsLink': 'Docs',
  'providers.step1Before': 'Open the link above (or in ShardX click ',
  'providers.step1Mid1': ' next to your profile at bottom-left → ',
  'providers.step1Mid2': ' → ',
  'providers.step1After': ' tab).',
  'providers.step2Before': 'Click ',
  'providers.step2Mid': ' and paste the key below — it is stored locally encrypted with ',
  'providers.step2After': '.',
  'providers.step3Before':
    'Once connected, wallet balance, active orders, exact expiry dates, auto-renewal, ',
  'providers.step3After': ', and TCP/p0f fingerprints sync automatically.',
  'providers.apiKeyLabel': 'ShardX API key',
  'providers.apiKeyKeepHint': '(leave blank to keep current)',
  'providers.apiKeySetPlaceholder': '•••••••••••••••• (configured)',
  'providers.apiKeyPlaceholder': 'Bearer token from ShardX dashboard',
  'providers.syncProtocolLabel': 'Sync protocol',
  'providers.btnChecking': 'Verifying...',
  'providers.btnSaveAndSync': 'Save & sync',
  'providers.btnConnectAndSync': 'Connect & sync',
  'providers.hourlySyncLabel': 'Background sync every hour',
  'providers.walletBalance': 'Wallet balance',
  'providers.upcomingRenewals': 'Upcoming auto-renewals',
  'providers.lowBalanceTitle': 'Wallet balance is insufficient to cover upcoming auto-renewals',
  'providers.upcomingRenewalsTitle': 'Total of upcoming auto-renewals for active orders',
  'providers.activeOrders': 'Active orders',
  'providers.proxiesInTable': 'Synced proxies',
  'providers.residentialTraffic': 'Residential traffic',
  'providers.resType.standard': 'Standard',
  'providers.resType.premium': 'Premium',
  'providers.resType.unlimited': 'Unlimited',
  'providers.ordersTitle': 'ShardX orders ({count})',
  'providers.colOrder': 'Order',
  'providers.colProduct': 'Product',
  'providers.colQty': 'Qty',
  'providers.colExpires': 'Expires',
  'providers.colRenewal': 'Renewal',
  'providers.colAutoRenewal': 'Auto-renewal',
  'providers.statusOnHold': 'On hold',
  'providers.btnRenew': 'Renew',
  'providers.autoOn': 'Auto: On',
  'providers.autoOff': 'Auto: Off',
  'providers.cycle.monthly': 'Monthly',
  'providers.cycle.quarterly': 'Quarterly',
  'providers.cycle.weekly': 'Weekly',
  'providers.cycle.daily': 'Daily',
  'providers.cycle.yearly': 'Yearly',
  'providers.feedsTitle': 'Offline IP Intelligence (purity feeds, < 1 µs)',
  'providers.btnDownloading': 'Downloading...',
  'providers.btnRefreshFeeds': 'Update feeds',
  'providers.feedsDescBefore': 'Local IP blocklists (',
  'providers.feedsDescMid1': ') and datacenter/VPN CIDRs (',
  'providers.feedsDescMid2':
    ') — compute the Purity score and detect ',
  'providers.feedsDescAfter': ' classification instantly without paid API calls.',
  'providers.lblIpsum': 'stamparm/ipsum (IPs)',
  'providers.lblVpn': 'X4BNet VPN CIDRs',
  'providers.lblDc': 'X4BNet Datacenter CIDRs',
  'providers.lblMmdb': 'MaxMind MMDB (City / ASN)',
  'providers.mmdbDescBefore': 'Optional ',
  'providers.mmdbDescMid1': ' and ',
  'providers.mmdbDescMid2': ' files can be placed in ',
  'providers.mmdbDescAfter': ' — loaded automatically via mmap.',
  'providers.toastFeedsUpdated': 'Offline feeds updated: ipsum={ipsum}, VPN={vpn}, DC={dc}',
  'providers.toastKeyRequired': 'Paste your ShardX API key',
  'providers.toastSynced': 'ShardX synced: +{imported} new, {updated} updated',
  'providers.toastConnected': 'ShardX connected',
  'providers.toastShardXError': 'ShardX error: {message}',
  'providers.toastSyncReport': 'ShardX: +{imported} new, {updated} updated',
  'providers.toastSyncReportExpired': 'ShardX: +{imported} new, {updated} updated, expired: {expired}',
  'providers.toastSyncError': 'ShardX sync failed: {message}',
  'providers.toastDisconnected': 'ShardX disconnected (existing proxies kept in database)',
  'providers.toastAutoRenewalOn': 'Order #{id}: auto-renewal enabled',
  'providers.toastAutoRenewalOff': 'Order #{id}: auto-renewal disabled',
  'providers.toastOrderRenewed': 'Order #{id} renewed successfully',
  'providers.toastRenewError': 'Renewal failed: {message}',

  // Settings View (dedicated Appearance & Language settings)
  'settings.title': 'Settings',
  'settings.subtitle': 'Interface language and display preferences',
  'settings.languageTitle': 'Language & Region',
  'settings.languageDesc': 'Switch UI language instantly without reloading or losing state.',
  'settings.languageLabel': 'Interface language',
  'settings.langEn': 'English',
  'settings.langRu': 'Russian',
  'settings.traySyncNote': 'Language preference persists across launches and syncs live with the Windows system tray menu.',
  'settings.languageChangedToast': 'Language switched to English',
  'settings.viewTitle': 'Display & Table Defaults',
  'settings.themeLabel': 'Color theme',
  'settings.themeDesc': 'Automatically follows your operating system dark/light appearance.',
  'settings.themeSystemBadge': 'System (Auto)',
  'settings.resetTableLabel': 'Proxy table layout',
  'settings.resetTableDesc': 'Restore default visible columns, sorting, and grouping.',
  'settings.resetTableBtn': 'Reset table layout',
  'settings.resetTableToast': 'Table layout reset to defaults',
  'settings.aboutTitle': 'Version & Updates',
  'settings.aboutVersionLabel': 'Current build',
  'settings.aboutVersionMeta': 'Commit {sha} · built {date}',
  'settings.checkUpdatesBtn': 'Check for updates',
  'settings.checkingUpdatesBtn': 'Checking...',
  'settings.upToDateBtn': 'Up to date',
  'settings.updateCheckOfflineToast': 'Update server is unreachable right now',
  'nav.versionCopyTitle': 'v{version} · commit {sha} · click to copy version info',
  'nav.versionCopied': 'Copied',
  'nav.spaUpdateReady': 'Version {version} ready · Reload',

  // Update Dialog (UPD-04)
  'update.title': 'Update {version} available',
  'update.subtitle': 'Current: {current}',
  'update.subtitleWithSize': 'Current: {current} · {size}',
  'update.criticalNotice':
    'This update is required to keep your configuration and API contract compatible.',
  'update.whatsNew': "What's new",
  'update.technicalDetails': 'Technical details',
  'update.shaLabel': 'SHA-256 checksum',
  'update.btnUpdate': 'Update',
  'update.btnUpdateNow': 'Update now',
  'update.btnRemindLater': 'Remind me later',
  'update.btnSkipVersion': 'Skip version',
  'update.btnDownloading': 'Opening update...',
  'update.skippedToast': 'Skipped version {version}',
  'update.snoozedToast': 'Will remind you on next launch',

  // Backend Alert Messages (structured codes + legacy fallback)
  'alertMsg.domain_banned_manual_ttl':
    '{proxy} paused for {minutes} min on {domain} ({reason}) — other sites unaffected',
  'alertMsg.domain_banned_manual':
    '{proxy} paused on {domain} ({reason}) — other sites unaffected',
  'alertMsg.domain_banned_auto':
    '{proxy} received {streak}× {code} from {domain} — paused for {minutes} min on this domain (other sites unaffected)',
  'alertMsg.domain_banned_legacy':
    'Received {streak}× {code} in a row from {domain} — domain temporarily paused',
  'alertMsg.payment_required_telemetry':
    '{proxy} returned HTTP 402 (provider balance or quota exhausted)',
  'alertMsg.payment_required_connect':
    'Upstream {proxy} rejected CONNECT with HTTP 402 Payment Required',
  'alertMsg.payment_required_check':
    "Check detected HTTP 402 on proxy '{label}'",
  'alertMsg.proxy_expired': 'Proxy {proxy} has expired',
  'alertMsg.proxy_expiring_soon': 'Proxy {proxy} expires in ~{hours}h',
  'alertMsg.provider_proxy_inactive':
    "Provider proxy '{label}' ({proxy}) is no longer active at provider — swap bound slots",
  'alertMsg.low_balance_shardx':
    'ShardX ({email}): balance ${balance} is below upcoming 72h renewals (${required})',
  'alertMsg.domain_collision':
    "Runtime domain collision: slot {slot_id} accessed exclusive domain '{domain}' on shared proxy {proxy}",

  'alertHint.domain_banned':
    'Requests to this domain are routed to a backup proxy; other sites are unaffected. The pause lifts automatically.',
  'alertHint.payment_required':
    'Check your balance or order status with the provider — traffic for this proxy is being failed over to backup.',
  'alertHint.low_balance':
    'Top up your provider wallet so scheduled auto-renewals succeed without interruption.',

  // Backend Event Types
  'eventType.proxies_imported': 'Proxies imported',
  'eventType.secret_revealed': 'Secret revealed',
  'eventType.provider_synced': 'Provider synced',
  'eventType.slot_created': 'Slot created',
  'eventType.slot_swapped': 'Slot hot-swapped',
  'eventType.slot_evacuated': 'Slot evacuated',
  'eventType.domain_banned': 'Domain paused',
  'eventType.domain_unbanned': 'Domain unbanned',
  'eventType.domain_override_applied': 'Domain failover',
  'eventType.proxy_rotated': 'Mobile IP rotated',
  'eventType.shardx_del_np': 'ShardX del-np',
  'eventType.shardx_p0f_signature': 'ShardX p0f OS',

  // Backend Event Details
  'eventDetail.proxies_imported': {
    one: 'Imported {count} proxy ({updated} updated, {duplicates} duplicates)',
    few: 'Imported {count} proxies ({updated} updated, {duplicates} duplicates)',
    many: 'Imported {count} proxies ({updated} updated, {duplicates} duplicates)',
  },
  'eventDetail.secret_revealed': 'Operator explicitly revealed proxy credentials in UI/API',
  'eventDetail.provider_synced':
    'Synced provider {provider}: {imported} imported, {updated} updated, {expired} expired',
  'eventDetail.slot_created': "Assigned slot '{label}' ({identity}) → {proxy}",
  'eventDetail.slot_swapped': "Hot-swapped slot '{label}' from {old} → {next} ({reason})",
  'eventDetail.slot_evacuated': '1-click evacuated from {old} → {next}',
  'eventDetail.domain_unbanned': 'Manually unbanned',
  'eventDetail.domain_banned_manual': 'Manually paused',
  'eventDetail.domain_override_applied':
    "Routed {domain} for slot '{label}' to {backup} (keeping primary {primary} for other domains)",
  'eventDetail.proxy_rotated': 'Mobile IP rotated: {before} → {after} (changed: {changed}, polls: {polls})',
  'eventDetail.shardx_del_np': 'ShardX order #{order} IP {host}: del-np={value}',
  'eventDetail.shardx_p0f_signature': 'ShardX order #{order} IP {host}: p0f={sig}',

  // Backend Reasons
  'reason.manual_ban': 'manual pause',
  'reason.manual_hot_swap': 'manual Hot-Swap',
  'reason.bot_requested_swap': 'bot requested',

  // Backend API Errors
  'err.proxy_not_found': 'Proxy not found',
  'err.slot_not_found': 'Slot not found',
  'err.provider_not_found': 'Provider not found',
  'err.project_slug_exists': 'A project with this slug already exists',
  'err.direct_lease_disabled':
    'Direct credential lease is disabled for this project (Vault boundary enforced)',
  'err.slot_no_proxy': 'Slot has no assigned proxy',
  'err.telemetry_shutting_down': 'Telemetry worker is shutting down',
  'err.shardx_verify_failed': 'Failed to verify ShardX API key: {detail}',
  'err.shardx_key_required': 'ShardX API key is required',
  'err.proxy_not_shardx': 'This proxy is not linked to a ShardX provider',
  'err.shardx_order_id_missing': 'Proxy is missing a ShardX order_id',
  'err.shardx_key_not_found': 'ShardX API key not found',
  'err.invalid_locale': 'Unsupported language setting',
  'err.project_not_found': "Project '{slug}' not found",
  'err.slot_project_not_found': 'Project not found for slot',
  'err.preferred_proxy_unavailable': "Preferred proxy '{proxy}' not found or not active",
  'err.target_proxy_not_found': "Target proxy '{proxy}' not found",
  'err.provider_not_shardx': "Provider '{name}' is not a ShardX provider",
  'err.no_eligible_replacement': 'No eligible replacement proxy available for slot {slot}',
  'err.swap_no_eligible_backup': 'No eligible backup proxy matches tags/limits',
  'err.invalid_project_slug': "Project slug must be non-empty alphanumeric with '-' or '_'",
  'err.empty_provider_name': 'Provider name must not be empty',
  'err.rotation_cooldown': 'Rotation cooldown active ({seconds}s remaining)',
  'err.no_rotation_url': 'Proxy has no rotation URL configured',
  'err.rotation_invalid_scheme': "Rotation URL scheme '{scheme}' is not allowed (only http/https)",
  'err.rotation_missing_host': 'Rotation URL is missing a host',
  'err.rotation_host_unresolved': "Rotation URL host '{host}' did not resolve",
  'err.rotation_webhook_http': 'Rotation webhook returned HTTP {status}',
  'err.ssrf_blocked': 'SSRF blocked: rotation URL resolves to a forbidden address ({ip})',
  'err.shardx_api_http': 'ShardX API HTTP {status}: {detail}',

  // Relative expiry
  'time.expired': 'expired',
  'time.hoursShort': '{count}h',
  'time.daysShort': '{count}d',
  'unit.ms': 'ms',
  'unit.bytes': 'B',
  'unit.kb': 'K',
  'unit.mb': 'M',
  'unit.gb': 'G',
  'unit.mbFull': 'MB',
  'unit.gbFull': 'GB',
} as const;

export interface PromptTemplates {
  readonly header: string;
  readonly telemetry: string;
  readonly migration: string;
  readonly dualMode: string;
  readonly plan: string;
  readonly planTelemetryClause: string;
}

export const enPrompt: PromptTemplates = {
  header: `# Task: Integrate external \`proxy-manager\` service into this project

Connect this project to our centralized **\`proxy-manager\`** proxy router.
Determine all project-specific details (\`slug\`, target domains, deployment mode — local or Docker, and HTTP/WS/MTProto clients in use) **directly from this codebase**.

## 1. How \`proxy-manager\` works
- **Data Plane (port \`__PROXY_PORT__\`):** single listener accepting both \`HTTP CONNECT\` and \`SOCKS5\` (RFC 1928/1929). Pure L4 TCP passthrough **with no TLS termination** (~33 µs overhead — preserves \`curl_cffi\` Cloudflare TLS fingerprints and MTProto).
- **Control Plane REST API (port \`__API_PORT__\`, prefix \`/api/v1\`):** projects, sticky account slots (\`1..N\` accounts per proxy), per-domain bans, and L7 telemetry.
- **Sticky Slot:**
  - Each account or worker is identified by \`external_identity_id\` (e.g. \`tg:<id>\`, \`acc:<id>\`, \`worker:1\`).
  - This project **never receives raw upstream proxy passwords** — instead, it calls idempotent \`POST /api/v1/slots/ensure\` and receives stable slot credentials \`<slot_id>:<slot_token>\`.
  - **Zero-restart Hot-Swap:** on failure or manual Hot-Swap in the UI, \`proxy-manager\` moves the slot to a backup proxy and closes the old TCP tunnel. The next connection using the same \`slot_id:slot_token\` routes through the new proxy automatically — **no bot restart or config reload needed**.
  - **Pre-flight Failover:** if an upstream fails or returns \`402/407\` before \`200 Connection Established\`, the Data Plane transparently fails over to a backup before replying to the client.
  - **Cross-project reuse:** a single proxy is safely shared across projects with disjoint domains; \`exclusive_domains\` are protected against collisions.

## 2. Configuration & Docker networking
Expose configuration via environment variables (pick defaults matching whether this project runs locally or in Docker):
- \`PROXY_MANAGER_ENABLED\` — \`true\` / \`false\` (enables \`proxy-manager\` mode when \`PROXY_MANAGER_API_URL\` is set).
- \`PROXY_MANAGER_API_URL\` — Control Plane (local: \`__LOCAL_UI_URL__\`, shared Docker network: \`http://proxy-manager:__API_PORT__\`, Docker-to-host: \`http://host.docker.internal:__API_PORT__\`).
- \`PROXY_MANAGER_PROXY_ADDR\` — Data Plane \`host:port\` (local: \`__LOCAL_PROXY_BIND__\`, Docker: \`proxy-manager:__PROXY_PORT__\` or \`host.docker.internal:__PROXY_PORT__\`).
- \`PROXY_MANAGER_PROJECT\` — project \`slug\` (ASCII letters/digits/\`-\`/\`_\`, derived from repo name).
- \`PROXY_MANAGER_API_KEY\` — optional future-proofing: if non-empty, send \`Authorization: Bearer \${PROXY_MANAGER_API_KEY}\` on all Control Plane requests.
- **IMPORTANT for Docker & Slot URLs:** \`/api/v1/slots/ensure\` returns \`http_proxy_url\` and \`socks5_proxy_url\` using the bind host of \`proxy-manager\` (typically \`127.0.0.1:__PROXY_PORT__\`). **Always extract \`username\` (\`slot_id\`) and \`password\` (\`slot_token\`) from the response and substitute \`PROXY_MANAGER_PROXY_ADDR\`** when constructing the final proxy URL.
- **IMPORTANT:** construct the HTTP client talking to \`PROXY_MANAGER_API_URL\` **strictly without a proxy** (\`trust_env=False\` / \`.no_proxy()\`) to prevent proxy loops.
- Startup healthcheck: \`GET {PROXY_MANAGER_API_URL}/healthz\` → \`{"status": "ok", ...}\`.

## 3. Exact \`proxy-manager\` REST API contract

### 3.1. Register project (once on startup if not yet present)
Check \`GET /api/v1/projects\`. If \`slug\` is missing, create it:
\`POST /api/v1/projects\`
\`\`\`json
{
  "slug": "<project_slug>",
  "name": "<Human-readable project name>",
  "declared_domains": ["<all primary domains this project connects to>"],
  "exclusive_domains": ["<domains where 2 accounts on the same IP are forbidden>"],
  "default_max_accounts_per_proxy": 1,
  "allow_direct_credentials": false
}
\`\`\`
- Treat \`409 Conflict\` during concurrent worker startup as "project already exists, continue".

### 3.2. Ensure sticky slot (idempotent on \`(project, external_identity_id)\`)
\`POST /api/v1/slots/ensure\`
\`\`\`json
{
  "project": "<project_slug>",
  "external_identity_id": "<unique account/worker id>",
  "label": "<readable UI label>",
  "required_tags": [],
  "target_domains": [],
  "isolation_mode": "shared_by_domain",
  "failover_mode": "per_domain",
  "max_accounts_per_proxy_override": null,
  "pinned": false
}
\`\`\`
Response \`200 OK\`:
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
- **Note on \`slot_token\`:** repeated \`POST /api/v1/slots/ensure\` calls for the same \`(project, external_identity_id)\` **always return the exact same active \`slot_token\`** (encrypted inside \`proxy-manager\`). This project does **not** need to persist \`slot_token\` in its own DB — just call \`ensure_slot\` on startup and keep it in memory.
- \`required_tags\`: leave \`[]\` (draw from all eligible proxies) or configure optionally via env \`PROXY_MANAGER_TAGS\` (available tags: \`GET /api/v1/tags\`).
- \`isolation_mode\`: \`"shared_by_domain"\` (default), \`"exclusive_proxy"\`, or \`"shared_readonly"\` (for read-only scanners/tools: piggybacks on non-exclusive shared proxies without consuming account quota and never touches \`exclusive_proxy\` slots).
- \`failover_mode\`: \`"per_domain"\` (ban on domain A only fails over domain A, keeping other domains and MTProto on the original IP) or \`"whole_slot"\`.
- If \`primary_proxy_id == null\`, no eligible proxy is available under current limits — handle with an explicit error.

### 3.3. Programmatic Slot Hot-Swap (when code needs to force an IP change)
\`POST /api/v1/slots/{slot_id}/swap\`
\`\`\`json
{ "target_proxy_id": null, "reason": "bot_requested_swap", "cancel_active_tunnels": true }
\`\`\`

### 3.4. Delete slot (when an account is removed)
\`DELETE /api/v1/slots/{slot_id}\`

## 4. Client wiring rules (apply to whichever clients exist in this repo)
- **HTTP / HTTPS / snipers (\`curl_cffi\`, \`httpx\`, \`aiohttp\`, \`reqwest\`):** use \`http://<slot_id>:<slot_token>@{PROXY_MANAGER_PROXY_ADDR}\` (HTTP CONNECT is 1 local RTT vs 2 for SOCKS5, and leaves TLS fingerprints untouched).
- **Keep-alive & Hot-Swap:** when \`proxy-manager\` drops an active tunnel during Hot-Swap, the first request over a stale \`keep-alive\` socket may fail with \`ProxyError\` / \`ConnectionResetError\`. Allow **1 automatic retry strictly for idempotent \`GET\`/\`HEAD\` requests** (the fresh connection routes through the new proxy); **never blindly retry mutating requests (\`POST\`/\`PUT\`/\`DELETE\`, purchases, transfers, etc.)**.
- **Telegram MTProto (\`kurigram\`, \`pyrogram\`, \`telethon\`):** use \`socks5\` against the same \`PROXY_MANAGER_PROXY_ADDR\` with \`username = slot_id\`, \`password = slot_token\`.
- **WebSocket (WSS):** works over the same \`HTTP CONNECT\` / \`SOCKS5\` endpoint; standard reconnect automatically picks up the new proxy after Hot-Swap.
- **Log hygiene:** never log full \`slot_token\` values — log only \`slot_id\`.`,

  telemetry: `
## 5. Background L7 telemetry (for per-domain bans & auto-failover)
\`proxy-manager\` operates at L4 without TLS decryption: it detects TCP errors, timeouts, and \`402\` itself, but **cannot observe HTTP 403/429 responses from target sites**.
Implement a lightweight background buffer (in-memory queue flushed every 1–2s or every 20 events) strictly **OFF the request hot path** (fire-and-forget, never blocking bots/snipers and **never throwing into the hot path**, logging a rate-limited \`WARNING\` at most once per 60s plus a dropped-event counter) that posts batches to \`POST {PROXY_MANAGER_API_URL}/api/v1/telemetry/events\`:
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
- Emit only for **HTTP requests with an actual HTTP status code** (\`status_code\`: integer \`200..599\`; skip transport timeouts without an HTTP response — L4 monitoring catches those, and the server safely skips items with \`status_code: null\` without rejecting the batch). Status rules: \`200..399\` (resets \`fail_streak\` and updates EWMA latency), \`402\`, \`403\` (3 consecutive → 15 min per-domain pause + automatic \`slot_domain_override\` to a backup proxy ONLY for that domain), \`429\` (5 consecutive → 10 min pause).
- Keep business request history in the project's own DB as before (you may log \`slot_id\` instead of raw proxy IPs).`,

  migration: `
## 6. Migration from legacy raw proxies (Vault boundary)
1. Locate all places storing or reading raw proxies (\`host:port:user:pass\`), legacy pools, checkers, and retry loops.
2. Migrate accounts/workers to \`slot_id\` (calling \`POST /api/v1/slots/ensure\` on startup) so raw upstream proxy passwords are no longer stored in this project.
3. Do not destructively drop legacy DB tables without a backup — switch application code to \`proxy-manager\` first, then cleanly remove dead checker/rotator code.`,

  dualMode: `
## 6. Dual-mode (MUST preserve existing proxy mode)
- **Do not break or remove** the project's existing proxy mechanism.
- When \`PROXY_MANAGER_API_URL\` is unset or \`PROXY_MANAGER_ENABLED=false\`, the project must continue working 100% through its native proxy handling unchanged.`,

  plan: `
## Action plan
1. **Audit the codebase:** locate all network clients, target domains, accounts, and deployment configs (local / Docker). Present a brief plan (chosen \`slug\`, \`declared_domains\`, \`exclusive_domains\`, \`external_identity_id\` format, file list).
2. **Implement \`ProxyManagerClient\`** (with no proxy on the client itself, supporting \`ensure_project\`, \`ensure_slot\`, \`swap_slot\`, \`delete_slot\`, \`PROXY_MANAGER_PROXY_ADDR\` substitution__TELEMETRY_CLAUSE__).
3. **Wire project clients** through \`proxy-manager\` slots, ensuring zero token leaks in logs and clean Hot-Swap reconnect behavior.
4. **Verify:** run tests and, if \`proxy-manager\` is running locally (\`__LOCAL_UI_URL__/healthz\`), test project/slot creation and a live request through the slot.`,

  planTelemetryClause: ' and the background L7 telemetry batcher',
};
