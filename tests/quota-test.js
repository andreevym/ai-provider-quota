import {
    HARNESS_PROVIDER,
    agentsBarLabel,
    barProviders,
    barStyle,
    panelLabel,
    providerBarItems,
    providerBarText,
    percentText,
    quotaStatusText,
    remainingValue,
    runtimeLabel,
    sourceAddress,
    sourceStatusLabel,
    validBoardPayload,
    validStatusPayload,
} from '../quota.js';

function assert(condition, message) {
    if (!condition)
        throw new Error(message);
}

assert(percentText(13.8) === '13%', 'percentText floors remaining quota');
assert(remainingValue({remaining: 13, resetsAt: 10}, 11) === null, 'expired windows are hidden');
assert(runtimeLabel({agents: 1, subagents: 2}) === '1 agent · 2 subagents', 'runtime label uses local counts');
assert(HARNESS_PROVIDER.zcode === 'glm', 'ZCode counts belong to the GLM card');
assert(quotaStatusText({status: 'offline'}) === 'Quota not connected', 'offline quota uses a short status');
assert(quotaStatusText({status: 'empty'}) === 'No quota data', 'empty quota uses a short status');
assert(quotaStatusText({status: 'stale', stale: true, fetchedAt: 100}, 100 + 25 * 3600) === 'Last known quota · Updated 25h ago', 'stale quota shows one age line');
assert(quotaStatusText({status: 'ok'}) === '', 'a current quota needs no extra status line');
assert(agentsBarLabel(2) === 'Agents · 2', 'top bar names Agents and the running count');
assert(agentsBarLabel(0) === 'Agents', 'top bar stays Agents when nothing is running');
assert(barStyle('quota') === 'quota' && barStyle('other') === 'quota', 'unknown bar style falls back to quota');
assert(providerBarItems([
    {id: 'codex', name: 'Codex', stale: true, windows: [{label: 'Weekly', remaining: 9, resetsAt: 200}]},
    {id: 'grok', name: 'Grok', windows: [{label: 'Weekly', remaining: 56, resetsAt: 200}]},
    {id: 'claude', name: 'Claude', windows: []},
], 100).map(item => `${item.name} ${providerBarText(item)}`).join(' ') === 'Codex ~9% Grok 56%', 'top bar keeps only providers with remaining quota');
assert(barProviders({
    sources: [
        {status: 'online', providers: [{id: 'codex'}]},
        {status: 'offline', providers: [{id: 'grok'}]},
        {status: 'online', providers: [{id: 'codex'}, {id: 'grok'}]},
    ],
}).map(provider => provider.id).join(',') === 'codex,grok', 'bar providers skip offline sources and duplicates');
assert(sourceAddress({local: true}, '127.0.0.1', 38741) === '127.0.0.1:38741', 'local source shows the first address');
assert(sourceStatusLabel({status: 'offline'}) === 'No reply', 'offline source stays unanswered');
assert(sourceStatusLabel({status: 'invalid'}) === 'Wrong format', 'foreign reply is marked wrong format');
assert(validBoardPayload({
    privacy: {readsTokens: false, usesUserToken: false},
    providers: [],
    harnesses: [],
    sources: [{id: 'local', providers: [], harnesses: []}],
}), 'board payload requires sources');
assert(panelLabel({name: 'Codex', windows: [{label: 'Weekly', remaining: 13, resetsAt: 200}]}, true, 100) === 'Codex · 13%', 'panel label uses Codex weekly quota');
assert(validStatusPayload({
    privacy: {readsTokens: false, usesUserToken: false},
    harnesses: [{id: 'codex'}],
    providers: [
        {id: 'codex', windows: []},
        {id: 'muse', windows: []},
    ],
}), 'installed providers from the backend are accepted');
assert(!validStatusPayload({providers: [{id: 'codex'}]}), 'windows array is required');
assert(!validStatusPayload({
    privacy: {readsTokens: true, usesUserToken: false},
    providers: [{id: 'codex', windows: []}],
}), 'payload must state that tokens are not read');

print('quota tests ok');
