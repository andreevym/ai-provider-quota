import Gio from 'gi://Gio';
import Secret from 'gi://Secret';
import Soup from 'gi://Soup?version=3.0';
import {activeZaiKey, attrs, cache, quotaMode, readQuota, schema} from './zai.js';

function get(session, message) {
    const bytes = session.send_and_read(message, null);
    if (message.get_status() !== 200)
        printerr('Quota HTTP status ' + message.get_status());
    if (message.get_status() !== 200 || bytes.get_size() > 131072)
        throw new Error('Quota unavailable');
    return JSON.parse(new TextDecoder().decode(bytes.get_data()));
}

function openCodeKey() {
    // Always scope the export. An omitted target would export every integration.
    const child = Gio.Subprocess.new(['opencode', 'auth', 'export', 'Z.AI Coding Plan'],
        Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE);
    const [, output] = child.communicate_utf8(null, null);
    return child.get_successful() ? activeZaiKey(JSON.parse(output)) : null;
}

function save(data) {
    cache.replace_contents(JSON.stringify(data), null, false,
        Gio.FileCreateFlags.PRIVATE | Gio.FileCreateFlags.REPLACE_DESTINATION, null);
}

let stage = 'settings';
function syncQuota() {
    const mode = quotaMode();
    if (mode === 'off')
        return;
    stage = 'local status';
    const session = new Soup.Session({timeout: 12});
    const local = Soup.Message.new('GET', 'http://127.0.0.1:38741/api/providers');
    local.add_flags(Soup.MessageFlags.NO_REDIRECT);
    if (!get(session, local).providers?.glm)
        return;
    stage = 'key source';
    const key = mode === 'opencode' ? openCodeKey() : Secret.password_lookup_sync(schema, attrs, null);
    if (!key) {
        save({fetchedAt: Math.floor(Date.now() / 1000), issue: 'key'});
        throw new Error('No active account');
    }
    let preferTeam = false;
    try {
        const last = JSON.parse(new TextDecoder().decode(cache.load_contents(null)[1]));
        preferTeam = last.plan === 'team' && Math.abs(Date.now() / 1000 - last.fetchedAt) < 300;
    } catch {
        // First refresh or unreadable cache.
    }
    stage = 'quota lookup';
    const data = readQuota(key, msg => get(session, msg), preferTeam);
    if (quotaMode() !== mode || (mode === 'manual' && key !== Secret.password_lookup_sync(schema, attrs, null)))
        return;
    stage = 'cache';
    if (!data.fiveHours && !data.weekly) {
        data.issue = 'windows';
    }
    save(data);
}

try {
    syncQuota();
} catch {
    // Never log provider responses, headers, or keyring errors.
    printerr('Z.ai quota unavailable at ' + stage);
    imports.system.exit(1);
}
