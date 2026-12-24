import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Secret from 'gi://Secret';
import Soup from 'gi://Soup?version=3.0';

export const schema = new Secret.Schema('local.agentboard.Zai', Secret.SchemaFlags.NONE,
    {purpose: Secret.SchemaAttributeType.STRING});
export const attrs = {purpose: 'coding-plan-quota'};
export const cache = Gio.File.new_for_path(GLib.get_home_dir() + '/.zcode/agentboard-zai.json');
const endpoint = 'https://api.z.ai/api/monitor/usage/quota/limit';

function failed(body) {
    return body?.success === false || (Number.isInteger(body?.code) && body.code >= 400 && body.code <= 599);
}

export function normalize(body, now) {
    const result = {fetchedAt: now};
    const limits = body?.data?.limits;
    if (failed(body) || !Array.isArray(limits))
        return result;
    for (const limit of limits) {
        if (!['TOKENS_LIMIT', 'CREDIT_LIMIT'].includes(limit?.type))
            continue;
        const {unit, number, percentage, nextResetTime} = limit;
        if (![unit, number, percentage].every(v => typeof v === 'number' ||
            (typeof v === 'string' && /^\d+(\.\d+)?$/.test(v))))
            continue;
        const field = +unit === 3 && +number === 5 ? 'fiveHours' :
            (+unit === 6 && +number === 1 || +unit === 1 && +number === 7) ? 'weekly' : null;
        const used = Number(percentage);
        let reset = nextResetTime;
        if (typeof reset === 'string')
            reset = /^\d+$/.test(reset) ? Number(reset) : Date.parse(reset);
        if (!Number.isSafeInteger(reset))
            continue;
        if (reset > 1e12)
            reset = Math.floor(reset / 1000);
        const duration = field === 'fiveHours' ? 5 * 3600 : 7 * 86400;
        if (field && used >= 0 && used <= 100 && reset > now && reset - now <= duration)
            result[field] = {used, reset};
    }
    return result;
}

function request(key, url, bearer = false) {
    if (!key || !/^[!-~]{1,1024}$/.test(key))
        throw new Error('Invalid key format');
    const request = Soup.Message.new('GET', url);
    request.add_flags(Soup.MessageFlags.NO_REDIRECT);
    request.request_headers.replace('Authorization', bearer ? 'Bearer ' + key : key);
    request.request_headers.replace('Accept', 'application/json');
    return request;
}

export const marker = Gio.File.new_for_path(GLib.get_home_dir() + '/.config/agentboard/zai-enabled');

export function quotaMode() {
    if (!marker.query_exists(null))
        return 'off';
    const mode = new TextDecoder().decode(marker.load_contents(null)[1]).trim();
    if (mode === 'enabled')
        return 'manual';
    return ['manual', 'opencode'].includes(mode) ? mode : 'off';
}

export function activeZaiKey(accounts) {
    if (!Array.isArray(accounts))
        return null;
    const matches = accounts.filter(account => account?.integrationID === 'zai-coding-plan' &&
        account.active === true);
    const key = matches.length === 1 ? matches[0].value?.key : null;
    return typeof key === 'string' && /^[!-~]{1,1024}$/.test(key) ? key : null;
}

function validId(id) {
    return typeof id === 'string' && /^[a-zA-Z0-9_-]{1,128}$/.test(id);
}

export function teamSeat(info) {
    const orgs = info?.data?.organizations;
    if (!Array.isArray(orgs) || orgs.length > 64 || failed(info))
        return null;
    let seat = null;
    for (const org of orgs) {
        if (!Array.isArray(org?.projects))
            continue;
        if (org.projects.length > 64)
            return null;
        for (const project of org.projects) {
            if (project?.projectType !== 2 ||
                (project.status !== undefined && String(project.status).toLowerCase() !== 'active'))
                continue;
            const organization = project.organizationId ?? org.organizationId;
            const id = project.projectId;
            if (!validId(organization) || !validId(id) ||
                (org.organizationId != null && organization !== org.organizationId))
                return null;
            if (seat && (seat.organization !== organization || seat.id !== id))
                return null;
            seat = {organization, id};
        }
    }
    return seat;
}

export function quotaRequest(key) {
    return request(key, endpoint, true);
}

function membershipRequest(key) {
    return request(key, 'https://api.z.ai/api/biz/customer/getCustomerInfo');
}

function teamRequest(key, seat) {
    const msg = request(key, endpoint + '?type=2');
    msg.request_headers.replace('bigmodel-organization', seat.organization);
    msg.request_headers.replace('bigmodel-project', seat.id);
    return msg;
}

// Keep organization and project identifiers in memory only.
export function readQuota(key, get, preferTeam = false) {
    const read = (msg, plan) => {
        const body = get(msg);
        const data = normalize(body, Math.floor(Date.now() / 1000));
        if (data.fiveHours || data.weekly)
            data.plan = plan;
        else if (Number.isInteger(body?.code) && body.code >= 400 && body.code <= 599)
            data.code = body.code;
        return data;
    };
    const team = () => {
        const seat = teamSeat(get(membershipRequest(key)));
        return seat ? read(teamRequest(key, seat), 'team') : null;
    };
    if (preferTeam) {
        const result = team();
        if (result?.plan)
            return result;
    }
    const personal = read(quotaRequest(key), 'personal');
    if (personal.plan || preferTeam || personal.code !== 500)
        return personal;
    return team() ?? personal;
}
