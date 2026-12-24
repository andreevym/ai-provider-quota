/* Pure formatting shared by the Shell UI and its GJS tests. */
export function remainingValue(window, now = Date.now() / 1000) {
    const value = window?.remaining;
    if (typeof value !== 'number' || !Number.isFinite(value) || value < 0 || value > 100)
        return null;
    if (typeof window.resetsAt === 'number' && window.resetsAt <= now)
        return null;
    return value;
}

export function percentText(value) {
    return typeof value === 'number' && Number.isFinite(value)
        ? `${Math.floor(Math.max(0, Math.min(100, value)))}%` : '—';
}

export function primaryQuota(provider, now = Date.now() / 1000) {
    const all = Array.isArray(provider?.windows) ? provider.windows : [];
    const general = all.filter(window => ['Session', 'Weekly', '5h'].includes(window.label));
    if (general.some(window => remainingValue(window, now) === null))
        return null;
    const windows = (general.length ? general : all)
        .map(window => ({...window, remaining: remainingValue(window, now)}))
        .filter(window => window.remaining !== null);
    return windows.sort((a, b) => a.remaining - b.remaining)[0] ?? null;
}

export function runtimeLabel(provider) {
    const agents = Number.isInteger(provider?.agents) ? provider.agents : 0;
    const subagents = Number.isInteger(provider?.subagents) ? provider.subagents : 0;
    const agentWord = agents === 1 ? 'agent' : 'agents';
    const subWord = subagents === 1 ? 'subagent' : 'subagents';
    return `${agents} ${agentWord} · ${subagents} ${subWord}`;
}

export const HARNESS_PROVIDER = {
    codex: 'codex',
    grok: 'grok',
    antigravity: 'antigravity',
    zcode: 'glm',
    claude: 'claude',
    cursor: 'cursor',
    muse: 'muse',
    pi: 'pi',
};

export function quotaStatusText(provider, now = Date.now() / 1000) {
    if (!provider)
        return 'Quota unavailable';
    if (provider.status === 'loading')
        return 'Reading quota…';
    if (provider.stale)
        return `Last known quota · ${ageLabel(provider.fetchedAt, now)}`;
    if (provider.status === 'ok')
        return '';
    if (provider.status === 'offline')
        return 'Quota not connected';
    if (provider.status === 'empty')
        return 'No quota data';
    return 'Quota unavailable';
}

export function agentsBarLabel(running = null) {
    if (typeof running === 'number' && Number.isFinite(running) && running > 0)
        return `Agents · ${running}`;
    return 'Agents';
}

export const BAR_STYLES = ['quota', 'agents', 'both', 'icon'];

export function barStyle(value) {
    return BAR_STYLES.includes(value) ? value : 'quota';
}

export function barProviders(data) {
    const seen = new Set();
    const providers = [];
    const sources = Array.isArray(data?.sources) ? data.sources : [];
    const lists = sources.length
        ? sources.filter(source => source?.status === 'online').map(source => source.providers)
        : [data?.providers];
    for (const list of lists) {
        for (const provider of Array.isArray(list) ? list : []) {
            if (!provider?.id || seen.has(provider.id))
                continue;
            seen.add(provider.id);
            providers.push(provider);
        }
    }
    return providers;
}

export function providerBarItems(providers, now = Date.now() / 1000) {
    return (Array.isArray(providers) ? providers : []).flatMap(provider => {
        const quota = primaryQuota(provider, now);
        if (!quota || typeof quota.remaining !== 'number')
            return [];
        return [{
            id: provider.id,
            name: provider.name || provider.id,
            remaining: quota.remaining,
            stale: Boolean(provider.stale),
        }];
    });
}

export function providerBarText(item) {
    return `${item?.stale ? '~' : ''}${percentText(item?.remaining)}`;
}

export function panelLabel(provider, show = true, now = Date.now() / 1000, agents = null) {
    if (!show)
        return '';
    const name = provider?.name || 'Agents';
    const quota = primaryQuota(provider, now);
    const stale = quota && (provider?.stale || !['ok', undefined].includes(provider?.status));
    const quotaText = `${name} · ${stale ? '~' : ''}${percentText(quota?.remaining)}`;
    if (typeof agents === 'number' && Number.isFinite(agents) && agents > 0)
        return `${quotaText} · ${agents}`;
    return quotaText;
}

export function validStatusPayload(data) {
    return Boolean(data) && Array.isArray(data.providers) && data.providers.every(provider =>
        typeof provider?.id === 'string' && provider.id.length > 0 && Array.isArray(provider.windows))
        && (!data.harnesses || Array.isArray(data.harnesses))
        && data.privacy?.readsTokens === false
        && data.privacy?.usesUserToken === false;
}

export function validBoardPayload(data) {
    return validStatusPayload(data) && Array.isArray(data.sources) && data.sources.every(source =>
        typeof source?.id === 'string' && source.id.length > 0
        && Array.isArray(source.providers) && Array.isArray(source.harnesses));
}

export function sourceAddress(source, fallbackHost = '127.0.0.1', fallbackPort = 38741) {
    if (source?.local)
        return `${fallbackHost}:${fallbackPort}`;
    if (typeof source?.host === 'string' && Number.isInteger(source?.port))
        return `${source.host}:${source.port}`;
    return '';
}

export function sourceStatusLabel(source) {
    if (source?.status === 'online') {
        const running = source.agents?.running;
        return Number.isInteger(running) ? `${running} agents` : 'Online';
    }
    if (source?.status === 'invalid')
        return 'Wrong format';
    return 'No reply';
}

export function resetLabel(timestamp, now = Date.now() / 1000) {
    if (typeof timestamp !== 'number' || !Number.isFinite(timestamp))
        return 'Reset time unavailable';
    const seconds = timestamp - now;
    if (seconds <= 0)
        return 'Awaiting update';
    const minutes = Math.floor(seconds / 60);
    if (minutes < 1)
        return 'Resets in <1m';
    if (minutes >= 1440)
        return `Resets in ${Math.floor(minutes / 1440)}d ${Math.floor(minutes % 1440 / 60)}h`;
    if (minutes >= 60)
        return `Resets in ${Math.floor(minutes / 60)}h ${minutes % 60}m`;
    return `Resets in ${minutes}m`;
}

export function ageLabel(timestamp, now = Date.now() / 1000) {
    if (typeof timestamp !== 'number')
        return 'Not yet updated';
    const minutes = Math.max(0, Math.floor((now - timestamp) / 60));
    if (!minutes)
        return 'Updated just now';
    return minutes < 60 ? `Updated ${minutes}m ago` : `Updated ${Math.floor(minutes / 60)}h ago`;
}

export function markStale(data, message) {
    return {...data, providers: (data.providers ?? []).map(provider => ({
        ...provider, stale: Boolean(provider.windows?.length), status: 'stale', message,
    }))};
}
