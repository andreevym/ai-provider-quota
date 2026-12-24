import Adw from 'gi://Adw';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Gtk from 'gi://Gtk';
import Soup from 'gi://Soup?version=3.0';
import {ExtensionPreferences} from 'resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js';

let zai;
let Secret;
try {
    Secret = (await import('gi://Secret')).default;
    zai = await import('./zai.js');
} catch {
    // The rest of the preferences work without the optional helper.
}

const PROVIDERS = [
    ['codex', 'Codex'],
    ['grok', 'Grok'],
    ['antigravity', 'Antigravity'],
    ['glm', 'GLM'],
    ['claude', 'Claude'],
    ['cursor', 'Cursor'],
    ['muse', 'Muse'],
    ['pi', 'Pi'],
];

const BAR_STYLES = [
    ['quota', 'Quota on the top bar'],
    ['agents', 'Agents and running count'],
    ['both', 'Agents and quota'],
    ['icon', 'Icon only'],
];

const HARNESSES = [
    ['codex', 'Codex'],
    ['grok', 'Grok'],
    ['antigravity', 'Antigravity'],
    ['zcode', 'ZCode'],
    ['claude', 'Claude Code'],
    ['cursor', 'Cursor Agent'],
    ['opencode', 'OpenCode'],
    ['muse', 'Muse'],
    ['pi', 'Pi'],
    ['cline', 'Cline'],
    ['continue', 'Continue'],
    ['dsh', 'DeepSeek'],
];

export default class AgentsPreferences extends ExtensionPreferences {
    fillPreferencesWindow(window) {
        const settings = this.getSettings();
        this._settings = settings;
        this._session = new Soup.Session({timeout: 35});
        this._window = window;
        const page = new Adw.PreferencesPage({title: 'Agents', icon_name: 'utilities-terminal-symbolic'});

        const sources = new Adw.PreferencesGroup({
            title: 'Sources',
            description: 'The first source is required. More sources can be added after Agentboard answers.',
        });
        this._host = new Adw.EntryRow({title: 'First source IP'});
        this._host.set_text(settings.get_string('backend-host'));
        this._port = new Adw.EntryRow({title: 'First source port'});
        this._port.set_text(String(settings.get_int('backend-port')));
        const saveFirst = new Adw.ButtonRow({title: 'Check and save first source'});
        saveFirst.connect('activated', () => this._saveFirstSource());
        sources.add(this._host);
        sources.add(this._port);
        sources.add(saveFirst);
        this._sourceRows = [];
        this._sourcesGroup = sources;
        page.add(sources);

        const add = new Adw.PreferencesGroup({
            title: 'Add source',
            description: 'Enter a name, IP, and port. Save stays unavailable until the check succeeds.',
        });
        this._name = new Adw.EntryRow({title: 'Name'});
        this._addHost = new Adw.EntryRow({title: 'IP'});
        this._addHost.set_text('127.0.0.1');
        this._addPort = new Adw.EntryRow({title: 'Port'});
        this._editingId = null;
        this._addStatus = new Adw.ActionRow({title: 'Not checked yet'});
        const check = new Adw.ButtonRow({title: 'Check'});
        check.connect('activated', () => this._checkNewSource());
        this._saveNew = new Adw.ButtonRow({title: 'Save'});
        this._saveNew.set_sensitive(false);
        this._saveNew.connect('activated', () => this._saveNewSource());
        add.add(this._name);
        add.add(this._addHost);
        add.add(this._addPort);
        add.add(this._addStatus);
        add.add(check);
        add.add(this._saveNew);
        page.add(add);

        const providers = new Adw.PreferencesGroup({
            title: 'Quota',
            description: 'Show or hide remaining quota. This does not connect an account.',
        });
        for (const [key, title] of PROVIDERS) {
            const row = new Adw.SwitchRow({title});
            settings.bind('show-' + key, row, 'active', Gio.SettingsBindFlags.DEFAULT);
            providers.add(row);
        }
        page.add(providers);
        if (zai)
            page.add(this._zaiGroup());

        const harnesses = new Adw.PreferencesGroup({
            title: 'Local tools',
            description: 'Show or hide agent and subagent counts.',
        });
        for (const [key, title] of HARNESSES) {
            const row = new Adw.SwitchRow({title});
            settings.bind('show-harness-' + key, row, 'active', Gio.SettingsBindFlags.DEFAULT);
            harnesses.add(row);
        }
        page.add(harnesses);

        const panel = new Adw.PreferencesGroup({
            title: 'Panel',
            description: 'The optional Z.ai key is used only for quota checks.',
        });
        const styleModel = new Gtk.StringList();
        for (const [, title] of BAR_STYLES)
            styleModel.append(title);
        const style = new Adw.ComboRow({
            title: 'Top bar style',
            subtitle: 'Quota shows only providers that returned a remaining value.',
            model: styleModel,
        });
        const currentStyle = settings.settings_schema.has_key('bar-style')
            ? settings.get_string('bar-style')
            : 'quota';
        style.selected = Math.max(0, BAR_STYLES.findIndex(([id]) => id === currentStyle));
        style.connect('notify::selected', () => {
            const chosen = BAR_STYLES[style.selected];
            if (chosen && settings.settings_schema.has_key('bar-style'))
                settings.set_string('bar-style', chosen[0]);
        });
        const refresh = new Adw.SpinRow({
            title: 'Refresh interval',
            subtitle: 'Seconds',
            adjustment: new Gtk.Adjustment({lower: 60, upper: 3600, step_increment: 60, page_increment: 300}),
        });
        settings.bind('refresh-interval', refresh, 'value', Gio.SettingsBindFlags.DEFAULT);
        panel.add(style);
        panel.add(refresh);
        page.add(panel);
        window.add(page);
        this._loadSources();
    }

    _zaiGroup() {
        const {schema, attrs, cache, marker, quotaMode} = zai;
        const group = new Adw.PreferencesGroup({
            title: 'GLM · Z.ai Coding Plan',
            description: 'Use the active OpenCode account or save a separate key in GNOME Keyring. Quota is refreshed every two minutes. Anyone who can reach this computer’s Agentboard API can see quota figures and reset times without signing in.',
        });
        const entry = new Adw.PasswordEntryRow({title: 'Z.ai API key'});
        const save = new Adw.ButtonRow({title: 'Save key and connect GLM'});
        const auto = new Adw.ButtonRow({title: 'Use Z.AI Coding Plan from OpenCode'});
        const remove = new Adw.ButtonRow({title: 'Disconnect GLM and delete manual key'});
        const titles = {off: 'Disconnected', manual: 'Source · GNOME Keyring', opencode: 'Source · OpenCode'};
        const status = new Adw.ActionRow({title: titles[quotaMode()]});
        try {
            const info = JSON.parse(new TextDecoder().decode(cache.load_contents(null)[1]));
            if (quotaMode() !== 'off' && Math.abs(Date.now() / 1000 - info.fetchedAt) < 300) {
                if (info.issue === 'key')
                    status.subtitle = 'No active key found';
                else if (info.issue === 'windows')
                    status.subtitle = 'Z.ai returned no Coding Plan limits' +
                        (Number.isInteger(info.code) ? ' (' + info.code + ')' : '');
                else if (info.fiveHours || info.weekly)
                    status.subtitle = info.plan === 'team' ? 'Z.ai Team · quota received' : 'Quota received';
            }
        } catch {
            // No recent snapshot yet.
        }
        const finish = (text, details = '') => {
            status.subtitle = details;
            status.title = text;
            group.sensitive = true;
        };
        const setConnected = enabled => new Promise(resolve => {
            const action = enabled ? 'connect' : 'disconnect';
            const msg = Soup.Message.new('POST', 'http://127.0.0.1:38741/api/providers/glm/' + action);
            msg.add_flags(Soup.MessageFlags.NO_REDIRECT);
            msg.request_headers.append('X-Agentboard', '1');
            this._session.send_and_read_async(msg, GLib.PRIORITY_DEFAULT, null, (session, result) => {
                try {
                    session.send_and_read_finish(result);
                    resolve(msg.get_status() === 200);
                } catch {
                    resolve(false);
                }
            });
        }).catch(() => false);
        const apply = mode => {
            if (cache.query_exists(null))
                cache.delete(null);
            GLib.mkdir_with_parents(marker.get_parent().get_path(), 0o700);
            marker.replace_contents(mode, null, false, Gio.FileCreateFlags.PRIVATE, null);
            this._settings.set_boolean('show-glm', true);
            setConnected(true).then(connected => {
                if (!connected)
                    return finish('Source saved · connect GLM in local Agents');
                Gio.DBus.session.call('org.freedesktop.systemd1', '/org/freedesktop/systemd1',
                    'org.freedesktop.systemd1.Manager', 'StartUnit',
                    new GLib.Variant('(ss)', ['agentboard-zai.service', 'replace']),
                    null, Gio.DBusCallFlags.NONE, 5000, null, null);
                finish(titles[mode]);
            }).catch(() => finish('Source saved · could not start quota updates'));
        };
        auto.connect('activated', () => {
            entry.text = '';
            group.sensitive = false;
            try {
                apply('opencode');
            } catch {
                finish('Could not enable OpenCode quota');
            }
        });
        save.connect('activated', () => {
            const key = entry.text.trim();
            entry.text = '';
            if (!/^[!-~]{1,1024}$/.test(key))
                return finish('Enter a valid Z.ai key');
            group.sensitive = false;
            Secret.password_store(schema, attrs, Secret.COLLECTION_DEFAULT, 'Agents · Z.ai quota', key, null,
                (_source, result) => {
                    try {
                        if (!Secret.password_store_finish(result))
                            throw new Error();
                        apply('manual');
                    } catch {
                        finish('Setup failed · check GNOME Keyring and ZCode');
                    }
                });
        });
        remove.connect('activated', async () => {
            entry.text = '';
            group.sensitive = false;
            const issues = [];
            // Attempt every cleanup step even if one fails or the keyring is locked.
            for (const [file, warning] of [[marker, 'Quota updates may continue.'], [cache, 'Cached quota may remain.']]) {
                try {
                    file.delete(null);
                } catch (error) {
                    if (!error.matches?.(Gio.IOErrorEnum, Gio.IOErrorEnum.NOT_FOUND))
                        issues.push(warning);
                }
            }
            const [disconnected, cleared] = await Promise.all([
                setConnected(false),
                new Promise(resolve => {
                    Secret.password_clear(schema, attrs, null, (_source, result) => {
                        try {
                            resolve(Secret.password_clear_finish(result));
                        } catch {
                            resolve(null);
                        }
                    });
                }).catch(() => null),
            ]);
            if (!disconnected)
                issues.push('Could not confirm GLM disconnection in local Agents.');
            if (cleared === null)
                issues.push('Check GNOME Keyring to remove the manual key.');
            finish(issues.length ? 'GLM cleanup incomplete' : titles.off,
                issues.join(' ') || (cleared ? 'Manual key deleted' : 'No manual key removed'));
        });
        for (const row of [status, auto, entry, save, remove])
            group.add(row);
        return group;
    }

    _backendUrl(path) {
        const host = this._settings.get_string('backend-host') || '127.0.0.1';
        const port = this._settings.get_int('backend-port') || 38741;
        const shown = host.includes(':') ? `[${host}]` : host;
        return `http://${shown}:${port}${path}`;
    }

    _request(method, path, body, done) {
        const message = Soup.Message.new(method, this._backendUrl(path));
        if (method === 'POST') {
            message.request_headers.append('X-Agentboard', '1');
            const payload = JSON.stringify(body ?? {});
            message.set_request_body_from_bytes('application/json', new GLib.Bytes(new TextEncoder().encode(payload)));
        }
        this._session.send_and_read_async(message, GLib.PRIORITY_DEFAULT, null, (session, result) => {
            try {
                const bytes = session.send_and_read_finish(result);
                const output = new TextDecoder().decode(bytes.get_data());
                done(message.get_status(), output ? JSON.parse(output) : {});
            } catch (_error) {
                done(0, {error: 'Backend unavailable'});
            }
        });
    }

    _saveFirstSource() {
        const host = this._host.get_text().trim();
        const port = Number.parseInt(this._port.get_text().trim(), 10);
        if (!host || !Number.isInteger(port) || port < 1 || port > 65535)
            return;
        const previousHost = this._settings.get_string('backend-host');
        const previousPort = this._settings.get_int('backend-port');
        this._settings.set_string('backend-host', host);
        this._settings.set_int('backend-port', port);
        this._request('GET', '/api/board', null, (status, data) => {
            if (status === Soup.Status.OK && Array.isArray(data.sources)) {
                this._loadSources();
                return;
            }
            this._settings.set_string('backend-host', previousHost);
            this._settings.set_int('backend-port', previousPort);
            this._host.set_text(previousHost);
            this._port.set_text(String(previousPort));
        });
    }

    _loadSources() {
        this._request('GET', '/api/sources', null, (status, data) => {
            for (const row of this._sourceRows)
                this._sourcesGroup.remove(row);
            this._sourceRows = [];
            if (status !== Soup.Status.OK || !Array.isArray(data.sources))
                return;
            for (const source of data.sources) {
                const row = new Adw.ActionRow({
                    title: source.name,
                    subtitle: `${source.host}:${source.port}`,
                });
                const edit = new Gtk.Button({label: 'Edit', valign: Gtk.Align.CENTER});
                edit.connect('clicked', () => {
                    this._editingId = source.id;
                    this._name.set_text(source.name);
                    this._addHost.set_text(source.host);
                    this._addPort.set_text(String(source.port));
                    this._checked = null;
                    this._saveNew.set_sensitive(false);
                    this._addStatus.title = 'Check the new address before saving.';
                });
                const remove = new Gtk.Button({label: 'Remove', valign: Gtk.Align.CENTER});
                remove.connect('clicked', () => {
                    this._request('POST', `/api/sources/${source.id}/remove`, {}, () => this._loadSources());
                });
                row.add_suffix(edit);
                row.add_suffix(remove);
                this._sourcesGroup.add(row);
                this._sourceRows.push(row);
            }
        });
    }

    _newSourceBody() {
        return {
            name: this._name.get_text().trim(),
            host: this._addHost.get_text().trim(),
            port: Number.parseInt(this._addPort.get_text().trim(), 10),
        };
    }

    _checkNewSource() {
        const body = this._newSourceBody();
        this._saveNew.set_sensitive(false);
        this._checked = null;
        this._request('POST', '/api/sources/check', body, (status, data) => {
            if (status === Soup.Status.OK && data.ok) {
                this._checked = body;
                this._addStatus.title = 'Agentboard answered. This source can be saved.';
                this._saveNew.set_sensitive(true);
                return;
            }
            this._addStatus.title = data.error || 'The address did not answer in Agentboard format.';
        });
    }

    _saveNewSource() {
        if (!this._checked)
            return;
        const path = this._editingId ? `/api/sources/${this._editingId}/update` : '/api/sources';
        this._request('POST', path, this._checked, (status, data) => {
            if (status !== Soup.Status.OK) {
                this._addStatus.title = data.error || 'The source was not saved.';
                this._saveNew.set_sensitive(false);
                return;
            }
            this._checked = null;
            this._editingId = null;
            this._saveNew.set_sensitive(false);
            this._addStatus.title = 'Source saved.';
            this._loadSources();
        });
    }
}
