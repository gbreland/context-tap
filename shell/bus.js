// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Greg Breland

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {ASSISTANT, BUS_NAME, IFACE, OBJECT_PATH, XML} from './names.js';
import {placementMode, savePlacement} from './layout.js';
import {focusApp, windowRows} from './windows.js';

export function launchAssistant() {
    try {
        const [owned] = Gio.DBus.session.call_sync(
            'org.freedesktop.DBus',
            '/org/freedesktop/DBus',
            'org.freedesktop.DBus',
            'NameHasOwner',
            new GLib.Variant('(s)', [ASSISTANT]),
            new GLib.VariantType('(b)'),
            Gio.DBusCallFlags.NONE,
            -1,
            null).deepUnpack();
        if (owned)
            return;
        Shell.AppSystem.get_default().lookup_app(`${ASSISTANT}.desktop`)?.activate();
    } catch (error) {
        console.error(`Context Tap could not start the app: ${error}`);
    }
}

export class ShellBus {
    constructor(dock, shots) {
        this._dock = dock;
        this._shots = shots;
        this.connection = null;
        this._registration = 0;
        this._nameId = 0;
        this._clipTimer = 0;
        this._clipOn = false;
        this._clipBusy = false;
        this._clipText = null;
        this._clipPrimary = null;
    }

    start() {
        this._nameId = Gio.bus_own_name(
            Gio.BusType.SESSION,
            BUS_NAME,
            Gio.BusNameOwnerFlags.NONE,
            connection => this._export(connection),
            null,
            null);
    }

    stop() {
        this._clipOn = false;
        if (this._clipTimer) {
            GLib.source_remove(this._clipTimer);
            this._clipTimer = 0;
        }
        if (this._registration && this.connection)
            this.connection.unregister_object(this._registration);
        this._registration = 0;
        if (this._nameId)
            Gio.bus_unown_name(this._nameId);
        this._nameId = 0;
        this.connection = null;
    }

    _export(connection) {
        this.connection = connection;
        const node = Gio.DBusNodeInfo.new_for_xml(XML);
        this._registration = connection.register_object(
            OBJECT_PATH,
            node.lookup_interface(IFACE),
            this._call.bind(this),
            null,
            null);
        this._watchClipboard();
    }

    _watchClipboard() {
        this._clipOn = true;
        this._readClipboard();
        this._clipTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 100, () => {
            this._readClipboard();
            return GLib.SOURCE_CONTINUE;
        });
    }

    _readClipboard() {
        if (!this._clipOn || this._clipBusy || !this.connection)
            return;
        this._clipBusy = true;
        const board = St.Clipboard.get_default();
        let pending = 2;
        let finished = false;
        const next = {clipboard: '', primary: ''};
        const done = () => {
            if (finished)
                return;
            pending -= 1;
            if (pending > 0)
                return;
            finished = true;
            this._clipBusy = false;
            if (!this._clipOn || !this.connection)
                return;
            if (next.clipboard === this._clipText && next.primary === this._clipPrimary)
                return;
            this._clipText = next.clipboard;
            this._clipPrimary = next.primary;
            this.connection.emit_signal(
                null,
                OBJECT_PATH,
                IFACE,
                'ClipboardChanged',
                new GLib.Variant('(ss)', [next.clipboard, next.primary]));
        };
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 400, () => {
            if (!finished) {
                finished = true;
                this._clipBusy = false;
            }
            return GLib.SOURCE_REMOVE;
        });
        try {
            board.get_text(St.ClipboardType.CLIPBOARD, (_board, text) => {
                next.clipboard = clipString(text);
                done();
            });
            board.get_text(St.ClipboardType.PRIMARY, (_board, text) => {
                next.primary = clipString(text);
                done();
            });
        } catch (error) {
            finished = true;
            this._clipBusy = false;
            console.error(`Context Tap could not read the clipboard: ${error}`);
        }
    }

    _callerAllowed(sender) {
        try {
            const owner = Gio.DBus.session.call_sync(
                'org.freedesktop.DBus',
                '/org/freedesktop/DBus',
                'org.freedesktop.DBus',
                'GetNameOwner',
                new GLib.Variant('(s)', [ASSISTANT]),
                new GLib.VariantType('(s)'),
                Gio.DBusCallFlags.NONE,
                -1,
                null).deepUnpack()[0];
            return owner === sender;
        } catch {
            return false;
        }
    }

    _call(connection, sender, path, iface, method, params, invocation) {
        if (!this._callerAllowed(sender)) {
            invocation.return_error_literal(
                'org.freedesktop.DBus.Error.AccessDenied',
                'Only Context Tap can call this interface.');
            return;
        }
        const dock = this._dock;
        try {
            if (method === 'ListWindows') {
                invocation.return_value(new GLib.Variant('(a(sssbu))', [windowRows()]));
            } else if (method === 'GetCapture') {
                invocation.return_value(this._shots.captureVariant(params.deepUnpack()[0], false));
            } else if (method === 'CaptureNow') {
                invocation.return_value(this._shots.captureVariant(params.deepUnpack()[0], true));
            } else if (method === 'SetPlacement') {
                const [mode, above] = params.deepUnpack();
                const nextMode = placementMode(mode);
                const wasDocked = dock._mode === 'left' || dock._mode === 'right';
                dock._mode = nextMode;
                dock._above = above === true;
                savePlacement(dock._mode, dock._above);
                dock._applyPlacement(wasDocked && nextMode === 'off');
                invocation.return_value(new GLib.Variant('()', []));
            } else if (method === 'GetPlacement') {
                invocation.return_value(new GLib.Variant('(sb)', [dock._mode, dock._above]));
            } else if (method === 'FocusApp') {
                focusApp(params.deepUnpack()[0]);
                invocation.return_value(new GLib.Variant('()', []));
            } else if (method === 'SetWidth') {
                dock._setWidth(params.deepUnpack()[0]);
                invocation.return_value(new GLib.Variant('()', []));
            } else if (method === 'BeginResize') {
                dock._beginResize();
                invocation.return_value(new GLib.Variant('()', []));
            } else if (method === 'FinishResize') {
                dock._finishResize();
                invocation.return_value(new GLib.Variant('()', []));
            } else if (method === 'FocusSelf') {
                dock._focusSelf();
                invocation.return_value(new GLib.Variant('()', []));
            } else {
                invocation.return_error_literal(
                    'org.freedesktop.DBus.Error.UnknownMethod', method);
            }
        } catch (error) {
            invocation.return_error_literal(
                'org.contexttap.ContextTap.Error',
                error?.message ?? String(error));
        }
    }
}

function clipString(text) {
    const value = typeof text === 'string' ? text : '';
    return value.length > 12000 ? value.slice(0, 12000) : value;
}
