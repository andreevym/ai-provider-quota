import {activeZaiKey, normalize, quotaRequest, readQuota, teamSeat} from '../zai.js';
import Soup from 'gi://Soup?version=3.0';
const now = Math.floor(Date.now() / 1000);
const row = {type:'TOKENS_LIMIT', unit:3, number:5, percentage:100, nextResetTime:(now+60)*1000};
const result = normalize({data:{limits:[row, {...row, unit:6, number:1, percentage:'23.5'},
    {...row, type:'TIME_LIMIT', percentage:4}, {...row, percentage:null}, {...row, percentage:101},
    {...row, percentage:12, nextResetTime:now}]}}, now);
if (result.fiveHours.used !== 100 || result.weekly.used !== 23.5 || result.fiveHours.reset !== now+60)
    throw Error('bad limits');
for (const [field, limit, duration] of [
    ['fiveHours', row, 5 * 3600],
    ['weekly', {...row, unit:1, number:7}, 7 * 86400],
]) {
    const reset = now + duration;
    const check = nextResetTime => normalize({data:{limits:[{...limit, nextResetTime}]}}, now)[field];
    if (check(String(reset))?.reset !== reset || check(new Date(reset * 1000).toISOString())?.reset !== reset ||
        check(reset + 1) || check([reset]) || check({toString:null}))
        throw Error('Bad reset for ' + field);
}
if (normalize({code:403, data:{limits:[row]}}, now).fiveHours)
    throw Error('Quota from failed response');
const msg = quotaRequest('synthetic');
if (!(msg.get_flags() & Soup.MessageFlags.NO_REDIRECT) || msg.get_uri().get_host() !== 'api.z.ai' ||
    msg.method !== 'GET' || msg.request_headers.get_one('Authorization') !== 'Bearer synthetic')
    throw Error('bad request');
print('Z.ai tests OK');
const account = {integrationID:'zai-coding-plan', active:true, value:{key:'synthetic'}};
if (activeZaiKey([account]) !== 'synthetic' || activeZaiKey([account, account]) ||
    activeZaiKey([{...account, active:false}]) || activeZaiKey([{...account, integrationID:'other'}]) ||
    activeZaiKey([{...account, value:{key:'bad\nheader'}}]) || activeZaiKey(null))
    throw Error('OpenCode account isolation');
print('OpenCode source OK');
const team = {projectType: 2, projectId: 'p', status: 'ACTIVE'};
const find = projects => teamSeat({data:{organizations:[{organizationId:'org', projects}]}});
const seat = find([team, {...team, projectType:1}, {...team, status:'inactive'}]);
if (seat?.id !== 'p' || find([team, {...team, projectId:'q'}]) ||
    find([{...team, organizationId:'other'}]) || find([{...team, organizationId:''}]) ||
    teamSeat({code:403, data:{organizations:[{organizationId:'org', projects:[team]}]}}) ||
    find([{...team, projectId:'p\nx'}]) || find(Array(65).fill(team)))
    throw Error('Team selection failed');
const calls = [];
const reply = msg => {
    const uri = msg.get_uri();
    if (uri.get_host() !== 'api.z.ai' || uri.get_scheme() !== 'https' || msg.method !== 'GET' ||
        !(msg.get_flags() & Soup.MessageFlags.NO_REDIRECT))
        throw Error('Bad request destination');
    calls.push(uri.get_path());
    if (uri.get_path().endsWith('/getCustomerInfo'))
        return {data:{organizations:[{organizationId:'org', projects:[team]}]}};
    if (!uri.get_query())
        return {code:500};
    if (uri.get_query() !== 'type=2' || msg.request_headers.get_one('bigmodel-project') !== 'p' ||
        msg.request_headers.get_one('bigmodel-organization') !== 'org')
        throw Error('Bad team request');
    return {data:{limits:[{...row, type:'CREDIT_LIMIT', percentage:11},
        {...row, type:'CREDIT_LIMIT', unit:6, number:1, percentage:76}]}};
};
const data = readQuota('synthetic', reply);
if (data.plan !== 'team' || data.fiveHours.used !== 11 || data.weekly.used !== 76 ||
    calls.length !== 3 || JSON.stringify(data).includes('org'))
    throw Error('Team fallback');
calls.length = 0;
readQuota('synthetic', reply, true);
if (calls.length !== 2)
    throw Error('Team refresh');
if (readQuota('synthetic', () => ({data:{limits:[row]}})).plan !== 'personal')
    throw Error('Personal plan');
print('Team tests OK');
