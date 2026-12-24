import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Pango from 'gi://Pango';
import Soup from 'gi://Soup';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {ageLabel, agentsBarLabel, barProviders, barStyle, markStale, percentText, primaryQuota, providerBarItems, providerBarText, quotaStatusText, remainingValue, resetLabel, runtimeLabel, sourceAddress, sourceStatusLabel, validBoardPayload} from './quota.js';

const COLORS = {
    codex: [0.54, 0.77, 0.76],
    grok: [0.62, 0.70, 0.90],
    antigravity: [0.70, 0.62, 0.88],
    glm: [0.55, 0.78, 0.62],
    claude: [0.86, 0.62, 0.48],
    cursor: [0.62, 0.74, 0.86],
    muse: [0.78, 0.66, 0.86],
    pi: [0.70, 0.78, 0.58],
    warning: [0.91, 0.71, 0.42],
    danger: [0.91, 0.47, 0.49],
};
const PROVIDER_NAMES = {codex: 'Codex', grok: 'Grok', antigravity: 'Antigravity', glm: 'GLM', claude: 'Claude', cursor: 'Cursor', muse: 'Muse', pi: 'Pi'};

function label(text, styleClass, expand = false) {
    return new St.Label({text, style_class: styleClass, x_expand: expand, y_align: Clutter.ActorAlign.CENTER});
}

function box(styleClass, vertical = false) {
    return new St.BoxLayout({vertical, style_class: styleClass, x_expand: true});
}

function roundedRect(cr, x, y, width, height) {
    const radius = Math.min(height / 2, width / 2);
    cr.newSubPath();
    cr.arc(x + width - radius, y + radius, radius, -Math.PI / 2, 0);
    cr.arc(x + width - radius, y + height - radius, radius, 0, Math.PI / 2);
    cr.arc(x + radius, y + height - radius, radius, Math.PI / 2, Math.PI);
    cr.arc(x + radius, y + radius, radius, Math.PI, Math.PI * 1.5);
    cr.closePath();
    cr.fill();
}

export default class AgentsExtension extends Extension {
    enable() {
        this._active = true;
        this._settings = this.getSettings();
        this._interfaceSettings = new Gio.Settings({schema_id: 'org.gnome.desktop.interface'});
        this._rows = [];
        this._data = {providers: []};
        this._loaded = false;
        this._lastStarted = 0;
        this._readerError = '';
        this._request = null;
        this._session = new Soup.Session({timeout: 35});

        this._indicator = new PanelMenu.Button(0.0, 'Agents — remaining quota');
        this._bar = box('agents-bar');
        this._indicator.add_child(this._bar);
        this._indicator.menu.actor.add_style_class_name('agents-menu');
        this._buildPanel();
        this._themeChanged();
        Main.panel.addToStatusArea(this.uuid, this._indicator, 1, 'right');
        this._settingsId = this._settings.connect('changed', () => {
            this._scheduleRefresh();
            this._render();
        });
        this._themeId = this._interfaceSettings.connect('changed::color-scheme', () => this._themeChanged());
        this._indicator.menu.connect('open-state-changed', (_menu, open) => {
            if (open) {
                this._updateLabels();
                this._refresh(false);
            }
        });
        this._indicator.connect('button-press-event', (_actor, event) => {
            if (event.get_button() === 2) {
                this._refresh(true);
                return Clutter.EVENT_STOP;
            }
            return Clutter.EVENT_PROPAGATE;
        });
        this._indicator.menu.actor.connect('key-press-event', (_actor, event) => {
            if (event.get_key_symbol() === Clutter.KEY_r || event.get_key_symbol() === Clutter.KEY_R) {
                this._refresh(true);
                return Clutter.EVENT_STOP;
            }
            return Clutter.EVENT_PROPAGATE;
        });
        this._clockTimer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 30, () => {
            this._updateLabels();
            return GLib.SOURCE_CONTINUE;
        });
        this._scheduleRefresh();
        this._refresh(false);
    }

    _icon(filename) {
        return Gio.icon_new_for_string(`${this.path}/icons/${filename}`);
    }

    _button(iconName, accessibleName, callback) {
        const button = new St.Button({style_class: 'agents-icon-button', can_focus: true, accessible_name: accessibleName});
        button.set_child(new St.Icon({icon_name: iconName, icon_size: 16}));
        button.connect('clicked', callback);
        return button;
    }

    _buildPanel() {
        const item = new PopupMenu.PopupBaseMenuItem({reactive: false, can_focus: false, style_class: 'agents-container'});
        this._root = box('agents-content', true);
        item.add_child(this._root);
        this._indicator.menu.addMenuItem(item);

        const hero = box('agents-hero');
        hero.add_child(new St.Icon({gicon: this._icon('agents-symbolic.svg'), style_class: 'agents-hero-icon', icon_size: 34}));
        const titles = box('agents-titles', true);
        titles.add_child(label('Agents', 'agents-title'));
        titles.add_child(label('Quota and running agents', 'agents-eyebrow'));
        hero.add_child(titles);
        const controls = box('agents-controls');
        controls.x_expand = false;
        controls.y_align = Clutter.ActorAlign.CENTER;
        this._refreshButton = this._button('view-refresh-symbolic', 'Refresh quota (R)', () => this._refresh(true));
        controls.add_child(this._refreshButton);
        controls.add_child(this._button('preferences-system-symbolic', 'Agents preferences', () => {
            this._indicator.menu.close();
            this.openPreferences();
        }));
        hero.add_child(controls);
        this._root.add_child(hero);

        this._privacy = label('Tokens stay on the machine that runs each source.', 'agents-privacy');
        this._privacy.clutter_text.line_wrap = true;
        this._root.add_child(this._privacy);
        this._setup = box('agents-form', true);
        this._root.add_child(this._setup);
        this._sources = box('agents-providers', true);
        this._root.add_child(this._sources);
        this._addButton = new St.Button({label: 'Add source', style_class: 'agents-add', can_focus: true, x_expand: true});
        this._addButton.connect('clicked', () => this._showSourceForm('add'));
        this._root.add_child(this._addButton);
        this._form = box('agents-form', true);
        this._form.hide();
        this._root.add_child(this._form);
        this._providers = this._sources;
        this._harnesses = this._sources;
        this._root.add_child(new St.Widget({style_class: 'agents-separator', x_expand: true}));
        this._updated = label('Loading data from this computer…', 'agents-updated');
        this._updated.x_align = Clutter.ActorAlign.CENTER;
        this._root.add_child(this._updated);
        this._render();
    }

    _themeChanged() {
        this._light = this._interfaceSettings.get_string('color-scheme') === 'prefer-light';
        if (this._light)
            this._indicator.menu.actor.add_style_class_name('agents-light');
        else
            this._indicator.menu.actor.remove_style_class_name('agents-light');
        if (this._sources)
            this._render();
        else
            this._renderBar();
    }

    _barStyle() {
        if (this._settings.settings_schema.has_key('bar-style'))
            return barStyle(this._settings.get_string('bar-style'));
        return 'quota';
    }

    _visibleBarProviders() {
        return barProviders(this._data).filter(provider => {
            const key = 'show-' + provider.id;
            return !this._settings.settings_schema.has_key(key) || this._settings.get_boolean(key);
        });
    }

    _renderBar() {
        if (!this._bar)
            return;
        this._bar.destroy_all_children();
        const style = this._barStyle();
        const items = providerBarItems(this._visibleBarProviders());
        const showAgents = style === 'agents' || style === 'both' || style === 'icon' || !items.length;
        if (showAgents) {
            this._bar.add_child(new St.Icon({
                gicon: this._icon('agents-symbolic.svg'),
                style_class: 'system-status-icon',
                icon_size: 16,
            }));
        }
        if (style === 'agents' || style === 'both' || (style === 'quota' && !items.length)) {
            this._bar.add_child(label(agentsBarLabel(this._data?.agents?.running), 'agents-bar-label'));
        }
        if (style === 'quota' || style === 'both') {
            for (const item of items) {
                const chip = box('agents-bar-quota');
                if (item.id === 'codex') {
                    chip.add_child(new St.Icon({
                        gicon: this._icon(this._light ? 'codex-light.svg' : 'codex.svg'),
                        icon_size: 16,
                    }));
                } else {
                    chip.add_child(label(item.name, 'agents-bar-label'));
                }
                chip.add_child(label(providerBarText(item), 'agents-bar-label'));
                this._bar.add_child(chip);
            }
        }
    }

    _backendUrl(path) {
        const host = this._settings.get_string('backend-host') || '127.0.0.1';
        const port = this._settings.get_int('backend-port') || 38741;
        const shown = host.includes(':') ? `[${host}]` : host;
        return `http://${shown}:${port}${path}`;
    }

    _entry(hint, text) {
        const entry = new St.Entry({style_class: 'agents-entry', can_focus: true, hint_text: hint, x_expand: true});
        entry.set_text(text);
        return entry;
    }

    _showSetup() {
        this._setup.destroy_all_children();
        this._setup.add_child(label('Connect the first source', 'agents-provider-name'));
        const note = label('Enter the IP and port of Agentboard on this computer.', 'agents-status');
        note.clutter_text.line_wrap = true;
        this._setup.add_child(note);
        this._setupHost = this._entry('IP', this._settings.get_string('backend-host'));
        this._setupPort = this._entry('Port', String(this._settings.get_int('backend-port')));
        this._setup.add_child(this._setupHost);
        this._setup.add_child(this._setupPort);
        this._setupError = label(this._readerError || 'The default address did not answer in Agentboard format.', 'agents-status');
        this._setupError.clutter_text.line_wrap = true;
        this._setup.add_child(this._setupError);
        const save = new St.Button({label: 'Check and save', style_class: 'agents-add', can_focus: true, x_expand: true});
        save.connect('clicked', () => this._saveFirstSource());
        this._setup.add_child(save);
        this._setup.show();
        this._sources.hide();
        this._addButton.hide();
        this._form.hide();
    }

    _saveFirstSource() {
        const host = this._setupHost.get_text().trim();
        const port = Number.parseInt(this._setupPort.get_text().trim(), 10);
        if (!host || !Number.isInteger(port) || port < 1 || port > 65535) {
            this._setupError.text = 'Enter an IP and a port.';
            return;
        }
        this._settings.set_string('backend-host', host);
        this._settings.set_int('backend-port', port);
        this._refresh(true);
    }

    _showSourceForm(mode, source = null) {
        this._formMode = mode;
        this._formSource = source;
        this._form.destroy_all_children();
        this._form.add_child(label(mode === 'edit' ? 'Edit source' : 'Add source', 'agents-provider-name'));
        this._formName = this._entry('Name', source?.name ?? '');
        this._formHost = this._entry('IP', source?.host ?? '127.0.0.1');
        this._formPort = this._entry('Port', source?.port ? String(source.port) : '');
        this._form.add_child(this._formName);
        this._form.add_child(this._formHost);
        this._form.add_child(this._formPort);
        this._formError = label('', 'agents-status');
        this._formError.clutter_text.line_wrap = true;
        this._form.add_child(this._formError);
        const actions = box('agents-controls');
        const cancel = new St.Button({label: 'Cancel', style_class: 'agents-action', can_focus: true, x_expand: true});
        cancel.connect('clicked', () => this._form.hide());
        this._formCheck = new St.Button({label: 'Check', style_class: 'agents-add', can_focus: true, x_expand: true});
        this._formCheckHandler = this._formCheck.connect('clicked', () => this._checkSource());
        actions.add_child(cancel);
        actions.add_child(this._formCheck);
        this._form.add_child(actions);
        this._checkedSource = null;
        this._form.show();
    }

    _sourceBody() {
        return {
            name: this._formName.get_text().trim(),
            host: this._formHost.get_text().trim(),
            port: Number.parseInt(this._formPort.get_text().trim(), 10),
        };
    }

    _post(path, body, done) {
        const message = Soup.Message.new('POST', this._backendUrl(path));
        message.request_headers.append('X-Agentboard', '1');
        const payload = JSON.stringify(body ?? {});
        message.set_request_body_from_bytes('application/json', new GLib.Bytes(new TextEncoder().encode(payload)));
        this._session.send_and_read_async(message, GLib.PRIORITY_DEFAULT, null, (session, result) => {
            if (!this._active)
                return;
            try {
                const bytes = session.send_and_read_finish(result);
                const output = new TextDecoder().decode(bytes.get_data());
                const data = output ? JSON.parse(output) : {};
                done(message.get_status(), data);
            } catch (_error) {
                done(0, {error: 'Backend unavailable. Start Agentboard.'});
            }
        });
    }

    _checkSource() {
        const body = this._sourceBody();
        if (!body.name || !body.host || !Number.isInteger(body.port)) {
            this._formError.text = 'Enter a name, IP, and port.';
            return;
        }
        this._formError.text = 'Checking…';
        this._post('/api/sources/check', body, (status, data) => {
            if (status === Soup.Status.OK && data.ok) {
                this._checkedSource = body;
                this._formError.text = 'Agentboard answered. This source can be saved.';
                this._formCheck.label = 'Save';
                this._formCheck.disconnect(this._formCheckHandler);
                this._formCheckHandler = this._formCheck.connect('clicked', () => this._saveSource());
                return;
            }
            this._checkedSource = null;
            this._formError.text = data.error || 'The address did not answer in Agentboard format.';
            this._formCheck.label = 'Check again';
            if (this._formCheckHandler)
                this._formCheck.disconnect(this._formCheckHandler);
            this._formCheckHandler = this._formCheck.connect('clicked', () => this._checkSource());
        });
    }

    _saveSource() {
        const body = this._checkedSource;
        if (!body)
            return;
        const path = this._formMode === 'edit' && this._formSource?.id
            ? `/api/sources/${this._formSource.id}/update`
            : '/api/sources';
        this._post(path, body, (status, data) => {
            if (status !== Soup.Status.OK || !validBoardPayload(data)) {
                this._formError.text = data.error || 'The source was not saved.';
                return;
            }
            this._form.hide();
            this._loaded = true;
            this._data = data;
            this._readerError = '';
            this._render();
        });
    }

    _render() {
        this._rows = [];
        this._sources.destroy_all_children();
        if (!this._loaded && !this._readerError) {
            this._setup.hide();
            this._addButton.hide();
            this._form.hide();
            this._sources.show();
            this._sources.add_child(label('Loading data from this computer…', 'agents-status'));
            this._updateLabels();
            return;
        }
        if (!validBoardPayload(this._data)) {
            this._showSetup();
            this._updateLabels();
            return;
        }
        this._setup.hide();
        this._sources.show();
        this._addButton.show();
        const sources = this._data.sources;
        for (const source of sources) {
            const section = box('agents-source', true);
            const heading = box('agents-provider-heading');
            heading.add_child(label(source.name ?? source.id, 'agents-source-name', true));
            heading.add_child(label(sourceStatusLabel(source), 'agents-runtime'));
            section.add_child(heading);
            section.add_child(label(
                source.local
                    ? `${sourceAddress(source, this._settings.get_string('backend-host'), this._settings.get_int('backend-port'))} · first source`
                    : sourceAddress(source),
                'agents-address',
            ));
            if (source.status !== 'online') {
                const message = label(source.message || 'This source did not answer. Quota and agent counts stay empty.', 'agents-status');
                message.clutter_text.line_wrap = true;
                section.add_child(message);
                this._sources.add_child(section);
                continue;
            }
            section.add_child(label('Quota', 'agents-section'));
            this._renderProviders(section, source.providers);
            section.add_child(label('Local tools', 'agents-section'));
            this._renderHarnesses(section, source.harnesses);
            this._sources.add_child(section);
        }
        this._updateLabels();
    }

    _renderProviders(container, providers) {
        const list = Array.isArray(providers) ? providers : [];
        if (!list.length)
            container.add_child(label('No quota to show', 'agents-status'));
        for (const provider of list) {
            const id = provider.id;
            const key = 'show-' + id;
            if (this._settings.settings_schema.has_key(key) && !this._settings.get_boolean(key))
                continue;
            const section = box(`agents-provider agents-${id}`, true);
            const heading = box('agents-provider-heading');
            if (id === 'codex')
                heading.add_child(new St.Icon({gicon: this._icon(this._light ? 'codex-light.svg' : 'codex.svg'), icon_size: 22}));
            else
                heading.add_child(label((provider.name ?? PROVIDER_NAMES[id] ?? id).slice(0, 1), 'agents-mark'));
            heading.add_child(label(provider.name ?? PROVIDER_NAMES[id] ?? id, 'agents-provider-name', true));
            if (provider.plan)
                heading.add_child(label(provider.plan, 'agents-plan'));
            section.add_child(heading);

            if (Array.isArray(provider.windows) && provider.windows.length) {
                for (const window of provider.windows) {
                    const quota = box('agents-quota', true);
                    const line = box('agents-quota-heading');
                    line.add_child(label(window.label, 'agents-window-label', true));
                    const percent = label('—', 'agents-percent');
                    line.add_child(percent);
                    quota.add_child(line);
                    const meter = new St.DrawingArea({style_class: 'agents-meter', x_expand: true, height: 8});
                    const row = {provider, window, percent, meter, reset: label('', 'agents-reset')};
                    meter.connect('repaint', () => this._drawMeter(row));
                    quota.add_child(meter);
                    quota.add_child(row.reset);
                    section.add_child(quota);
                    this._rows.push(row);
                }
            }
            const statusText = quotaStatusText(provider);
            if (statusText) {
                const status = label(statusText, 'agents-status');
                status.clutter_text.line_wrap = true;
                status.clutter_text.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
                section.add_child(status);
            }
            container.add_child(section);
        }
    }

    _renderHarnesses(container, harnesses) {
        const list = Array.isArray(harnesses) ? harnesses : [];
        if (!list.length)
            container.add_child(label('No harness stats', 'agents-status'));
        for (const harness of list) {
            const key = 'show-harness-' + harness.id;
            if (this._settings.settings_schema.has_key(key) && !this._settings.get_boolean(key))
                continue;
            const line = box('agents-harness');
            line.add_child(label(harness.name ?? harness.id, 'agents-provider-name', true));
            line.add_child(label(runtimeLabel(harness), 'agents-runtime'));
            container.add_child(line);
        }
    }

    _drawMeter(row) {
        const [width, height] = row.meter.get_surface_size();
        if (width <= 0 || height <= 0)
            return;
        const cr = row.meter.get_context();
        cr.setSourceRGBA(this._light ? 0 : 1, this._light ? 0 : 1, this._light ? 0 : 1, 0.1);
        roundedRect(cr, 0, 0, width, height);
        const value = remainingValue(row.window);
        if (value !== null && value > 0) {
            const color = value <= 10 ? COLORS.danger : value <= 25 ? COLORS.warning : (COLORS[row.provider.id] ?? COLORS.codex);
            cr.setSourceRGBA(...color, row.provider.stale ? 0.55 : 1);
            roundedRect(cr, 0, 0, Math.max(2, width * value / 100), height);
        }
        cr.$dispose();
    }

    _updateLabels() {
        if (!this._active)
            return;
        const running = this._data.agents?.running;
        this._renderBar();
        const runtime = typeof running === 'number' ? `, ${running} running` : '';
        const quota = providerBarItems(this._visibleBarProviders())
            .map(item => `${item.name} ${providerBarText(item)}`)
            .join(', ');
        this._indicator.accessible_name = quota ? `Agents${runtime}, ${quota}` : `Agents${runtime}`;
        for (const row of this._rows) {
            const value = remainingValue(row.window);
            row.percent.text = `${value !== null && row.provider.stale ? '~' : ''}${percentText(value)}${value !== null ? ' left' : ''}`;
            row.percent.style_class = `agents-percent${value !== null && value <= 10 ? ' agents-danger' : ''}`;
            row.reset.text = resetLabel(row.window.resetsAt);
            row.meter.queue_repaint();
        }
        if (!this._request && !this._data.updatedAt)
            this._updated.text = this._readerError || 'No backend snapshot';
        else if (!this._request && this._data.updatedAt)
            this._updated.text = this._readerError || `${ageLabel(this._data.updatedAt)} · local backend`;
        else if (!this._request && this._readerError)
            this._updated.text = this._readerError;
    }

    _scheduleRefresh() {
        if (this._refreshTimer)
            GLib.source_remove(this._refreshTimer);
        this._refreshTimer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT,
            this._settings.get_int('refresh-interval'), () => {
                this._refresh(true);
                return GLib.SOURCE_CONTINUE;
            });
    }

    _refresh(force) {
        if (!this._active || this._request || (!force && Date.now() - this._lastStarted < 60000))
            return;
        this._lastStarted = Date.now();
        this._updated.text = this._loaded ? 'Updating data from this computer…' : 'Loading data from this computer…';
        this._refreshButton.reactive = false;
        const message = Soup.Message.new('GET', this._backendUrl('/api/board'));
        const cancellable = new Gio.Cancellable();
        this._request = cancellable;
        this._session.send_and_read_async(message, GLib.PRIORITY_DEFAULT, cancellable, (session, result) => {
            if (!this._active || this._request !== cancellable)
                return;
            this._request = null;
            this._refreshButton.reactive = true;
            try {
                const bytes = session.send_and_read_finish(result);
                if (message.get_status() !== Soup.Status.OK)
                    throw new Error('Backend did not succeed');
                const output = new TextDecoder().decode(bytes.get_data());
                if (output.length > 1048576)
                    throw new Error('Backend response too large');
                const data = JSON.parse(output);
                if (!validBoardPayload(data))
                    throw new Error('Invalid quota data');
                this._readerError = '';
                this._loaded = true;
                this._data = data;
                this._render();
            } catch (_error) {
                this._failReader('Backend unavailable. Start Agentboard.');
            }
        });
    }

    _failReader(message) {
        this._readerError = message;
        this._data = markStale(this._data, message);
        this._render();
    }

    disable() {
        this._active = false;
        for (const key of ['_refreshTimer', '_clockTimer']) {
            if (this[key]) {
                GLib.source_remove(this[key]);
                this[key] = 0;
            }
        }
        if (this._request) {
            this._request.cancel();
            this._request = null;
        }
        this._session = null;
        this._settings?.disconnect(this._settingsId);
        this._interfaceSettings?.disconnect(this._themeId);
        this._indicator?.destroy();
        this._indicator = null;
        this._settings = null;
        this._interfaceSettings = null;
        this._rows = [];
        this._data = null;
    }
}
