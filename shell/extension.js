// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Greg Breland

import Gio from 'gi://Gio';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {ShellBus, launchAssistant} from './bus.js';
import {Dock} from './dock.js';
import {Shots} from './shots.js';
import {isAssistant} from './windows.js';

export default class GnomeAiAssistantExtension extends Extension {
    enable() {
        this._files = new Gio.Cancellable();
        this._dock = new Dock();
        this._shots = new Shots(this._dock);
        this._bus = new ShellBus(this._dock, this._shots);
        this._shots._bus = this._bus;
        this._bus.start();
        this._shots.start();
        global.display.connectObject(
            'notify::focus-window', () => this._shots.onFocus(),
            'window-created', (_display, win) => {
                this._shots.watchAppClose(win);
                if (isAssistant(win))
                    this._dock.schedule();
                this._shots.armFirstFrame(win);
            },
            'grab-op-end', (_display, win) => {
                if (isAssistant(win))
                    this._dock._releaseIfMoved(win, true);
            },
            this);
        Main.overview.connectObject('hidden', () => this._shots.onOverviewHidden(), this);
        if (!Main.layoutManager._startingUp)
            launchAssistant();
        this._dock.load(this._files);
    }

    disable() {
        if (this._files) {
            this._files.cancel();
            this._files = null;
        }
        global.display.disconnectObject(this);
        Main.overview.disconnectObject(this);
        if (this._shots)
            this._shots.stop();
        if (this._dock)
            this._dock.stop();
        if (this._bus)
            this._bus.stop();
        this._shots = null;
        this._dock = null;
        this._bus = null;
    }
}
