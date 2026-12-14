// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Greg Breland

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import Mtk from 'gi://Mtk';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {
    LAUNCH_HEIGHT, chosenWidth, layoutFile, loadPlacement, loadStoredWidth, readBytes,
    savePlacement, widthFromData,
} from './layout.js';
import {ASSISTANT} from './names.js';
import {assistantWindows} from './windows.js';

const DockConstraint = GObject.registerClass({
    Implements: [Meta.ExternalConstraint],
}, class DockConstraint extends GObject.Object {
    constructor() {
        super();
        this.slot = null;
        this.hits = 0;
        this.error = '';
    }

    vfunc_constrain(_window, info) {
        const slot = this.slot;
        if (!slot)
            return false;
        try {
            info.set_rect(new Mtk.Rectangle({
                x: slot.x,
                y: slot.y,
                width: slot.width,
                height: slot.height,
            }));
            this.hits += 1;
            this.error = '';
            return true;
        } catch (error) {
            this.error = String(error);
            return false;
        }
    }
});

export class Dock {
    constructor() {
        this._mode = 'left';
        this._above = true;
        this._savedWidth = 0;
        this._layoutReady = false;
        this._fileCancel = null;
        this._freeOrigin = null;
        this._strutIdle = 0;
        this._resizing = false;
        this._placeIdle = 0;
        this._placeTries = 0;
        this._holding = false;
        this._placing = false;
        this._signals = new GObject.Object();
    }

    get holding() {
        return this._holding;
    }

    get placing() {
        return this._placing;
    }

    load(cancel) {
        this._fileCancel = cancel;
        let pending = 2;
        const ready = () => {
            if (this._fileCancel !== cancel)
                return;
            pending -= 1;
            if (pending > 0)
                return;
            this._layoutReady = true;
            this.schedule();
        };
        loadPlacement(cancel, saved => {
            if (this._fileCancel !== cancel)
                return;
            this._mode = saved.mode;
            this._above = saved.above;
            ready();
        });
        loadStoredWidth(cancel, width => {
            if (this._fileCancel !== cancel)
                return;
            this._savedWidth = width;
            ready();
        });
    }

    stop() {
        this._layoutReady = false;
        this._fileCancel = null;
        if (this._placeIdle) {
            GLib.source_remove(this._placeIdle);
            this._placeIdle = 0;
        }
        if (this._holdIdle) {
            GLib.source_remove(this._holdIdle);
            this._holdIdle = 0;
        }
        if (this._watched) {
            this._watched.disconnectObject(this._signals);
            this._watched = null;
        }
        try {
            for (const win of assistantWindows())
                win.show_in_window_list();
        } catch {
            /* The window list is already gone. */
        }
        this._clearStrut();
    }

    _rememberDockWidth(width) {
        const cancel = this._fileCancel;
        const file = layoutFile();
        const store = data => {
            if (this._fileCancel !== cancel)
                return;
            const next = data || {};
            next.width = Math.max(210, Math.round(width));
            this._savedWidth = widthFromData(next);
            try {
                file.replace_contents(
                    new TextEncoder().encode(JSON.stringify(next)),
                    null,
                    false,
                    Gio.FileCreateFlags.PRIVATE,
                    null);
            } catch (error) {
                console.error(`Context Tap could not store the width: ${error}`);
            }
        };
        readBytes(file, cancel, bytes => {
            if (this._fileCancel !== cancel)
                return;
            if (!bytes) {
                store({});
                return;
            }
            try {
                store(JSON.parse(new TextDecoder().decode(bytes)));
            } catch {
                store({});
            }
        });
    }

    _syncTaskbar(win) {
        const panel = this._mode === 'left' || this._mode === 'right';
        try {
            if (panel)
                win.hide_from_window_list();
            else
                win.show_in_window_list();
        } catch (error) {
            console.error(`Context Tap could not update the task bar: ${error}`);
        }
        if (!panel)
            return;
        try {
            const settings = new Gio.Settings({schema: 'org.gnome.shell'});
            const id = `${ASSISTANT}.desktop`;
            const favorites = settings.get_strv('favorite-apps');
            if (favorites.includes(id))
                settings.set_strv('favorite-apps', favorites.filter(item => item !== id));
        } catch (error) {
            console.error(`Context Tap could not leave the dash: ${error}`);
        }
    }

    schedule() {
        if (!this._layoutReady)
            return;
        if (this._applyPlacement())
            return;
        if (this._placeIdle)
            return;
        this._placeTries = 0;
        this._placeIdle = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 50, () => {
            this._placeTries += 1;
            if (this._applyPlacement() || this._placeTries >= 40) {
                this._placeIdle = 0;
                return GLib.SOURCE_REMOVE;
            }
            return GLib.SOURCE_CONTINUE;
        });
    }

    _frameOf(win) {
        const rect = win.get_frame_rect();
        return {x: rect.x, y: rect.y, width: rect.width, height: rect.height};
    }

    _applyPlacement(restoreSize = false) {
        this._placing = true;
        let found = false;
        for (const win of assistantWindows()) {
            found = true;
            this._syncTaskbar(win);
            this._watch(win);
            if (this._above)
                win.make_above();
            else
                win.unmake_above();
            const docking = this._mode === 'left' || this._mode === 'right';
            if (!docking) {
                this._dockedRect = null;
                this._clearStrut();
            }
            if (docking) {
                if (!this._freeOrigin)
                    this._freeOrigin = this._frameOf(win);
                this._placeDock(win);
                continue;
            }
            if (!restoreSize)
                continue;
            const area = win.get_work_area_current_monitor();
            const width = chosenWidth(win, area, this._savedWidth);
            let x = this._freeOrigin
                ? this._freeOrigin.x
                : area.x + Math.round((area.width - width) / 2);
            let y = this._freeOrigin
                ? this._freeOrigin.y
                : area.y + Math.round((area.height - LAUNCH_HEIGHT) / 2);
            const height = Math.min(LAUNCH_HEIGHT, area.height);
            if (x + width > area.x + area.width)
                x = area.x + area.width - width;
            if (y + height > area.y + area.height)
                y = area.y + area.height - height;
            if (x < area.x)
                x = area.x;
            if (y < area.y)
                y = area.y;
            this._freeOrigin = null;
            this._holdPlacement();
            win.move_resize_frame(true, x, y, width, height);
        }
        if (!found) {
            this._dockedRect = null;
            this._clearStrut();
        }
        this._placing = false;
        return found;
    }

    _dockSlot(win, wanted = null) {
        const monitor = global.display.get_monitor_geometry(win.get_monitor());
        if (!monitor || monitor.height < 1 || monitor.width < 1)
            return null;
        const top = this._panelInset(monitor);
        const width = wanted
            ? Math.min(Math.max(wanted, 210), Math.max(210, monitor.width))
            : chosenWidth(win, monitor, this._savedWidth);
        const edge = this._mode === 'left' ? monitor.x : monitor.x + monitor.width;
        const x = this._mode === 'left' ? edge : edge - width;
        return {
            x,
            y: monitor.y + top,
            width,
            height: Math.max(1, monitor.height - top),
            side: this._mode,
            edge,
        };
    }

    _panelInset(monitor) {
        const panel = Main.panel;
        const [px, py] = panel.get_transformed_position();
        const [pw, ph] = panel.get_transformed_size();
        if (py <= monitor.y + 1 && px < monitor.x + monitor.width && px + pw > monitor.x)
            return Math.max(0, Math.round(ph));
        return 0;
    }

    _sameFrame(frame, slot) {
        return Boolean(frame && slot
            && frame.x === slot.x && frame.y === slot.y
            && frame.width === slot.width && frame.height === slot.height);
    }

    _moveFrame(win, slot) {
        try {
            if (!win || !slot || win.get_monitor() < 0)
                return;
            win.move_resize_frame(true, slot.x, slot.y, slot.width, slot.height);
        } catch (error) {
            console.error(`Context Tap could not place the window: ${error}`);
        }
    }

    _useSlot(slot) {
        this._dockedRect = slot;
        if (this._dockConstraint)
            this._dockConstraint.slot = slot;
    }

    _ensureConstraint(win) {
        if (this._constraintWindow === win && this._dockConstraint)
            return;
        this._dropConstraint();
        try {
            this._dockConstraint = new DockConstraint();
            win.add_external_constraint(this._dockConstraint);
            this._constraintWindow = win;
        } catch (error) {
            this._dockConstraint = null;
            this._constraintWindow = null;
            console.error(`Context Tap could not hold the dock: ${error}`);
        }
    }

    _dropConstraint() {
        if (this._constraintWindow && this._dockConstraint) {
            try {
                this._constraintWindow.remove_external_constraint(this._dockConstraint);
            } catch {
                /* The window is already gone. */
            }
        }
        this._dockConstraint = null;
        this._constraintWindow = null;
    }

    _placeDock(win, width = null) {
        const slot = this._dockSlot(win, width);
        if (!slot)
            return;
        const frame = win.get_frame_rect();
        const wantsStrut = Boolean(this._above);
        const strutOk = wantsStrut ? Boolean(this._strut) : !this._strut;
        const held = wantsStrut ? Boolean(this._dockConstraint) : !this._dockConstraint;
        if (strutOk && held && this._sameFrame(frame, slot))
            return;
        this._useSlot(slot);
        this._holdPlacement();
        this._forceNormal(win);
        if (wantsStrut)
            this._ensureConstraint(win);
        else
            this._dropConstraint();
        this._useSlot(slot);
        this._removeStrut();
        this._settleTries = 0;
        this._pinTries = 0;
        this._moveFrame(win, slot);
        this._queueSettle(win);
    }

    _queueSettle(win) {
        if (this._pinIdle)
            GLib.source_remove(this._pinIdle);
        this._pinIdle = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 60, () => {
            this._pinIdle = 0;
            this._settle(win);
            return GLib.SOURCE_REMOVE;
        });
    }

    _settle(win) {
        const slot = this._dockedRect;
        if (this._resizing || !win || !slot || (this._mode !== 'left' && this._mode !== 'right'))
            return;
        this._useSlot(slot);
        const placed = this._sameFrame(win.get_frame_rect(), slot);
        if (!placed && this._settleTries < 8) {
            this._settleTries += 1;
            this._holdPlacement();
            this._moveFrame(win, slot);
            this._queueSettle(win);
            return;
        }
        if (!this._above)
            return;
        this._syncStrut(win);
        this._holdPlacement();
        this._pinTries = 0;
        this._queuePin(win);
    }

    _queuePin(win) {
        if (this._pinIdle)
            GLib.source_remove(this._pinIdle);
        this._pinIdle = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 80, () => {
            this._pinIdle = 0;
            this._pinBack(win);
            return GLib.SOURCE_REMOVE;
        });
    }

    _pinBack(win) {
        const slot = this._dockedRect;
        if (!win || !slot || !this._above || (this._mode !== 'left' && this._mode !== 'right'))
            return;
        if (this._sameFrame(win.get_frame_rect(), slot))
            return;
        if (this._pinTries >= 4)
            return;
        this._pinTries += 1;
        this._holdPlacement();
        this._moveFrame(win, slot);
        this._queuePin(win);
    }

    _syncStrut(win) {
        const docked = this._mode === 'left' || this._mode === 'right';
        const rect = this._dockedRect;
        if (!this._above || !docked || !win || !rect) {
            this._clearStrut();
            return;
        }
        const monitor = global.display.get_monitor_geometry(win.get_monitor());
        if (!monitor)
            return;
        const x = this._mode === 'left' ? monitor.x : monitor.x + monitor.width - rect.width;
        if (!this._strut) {
            this._strut = new Clutter.Actor({
                reactive: false,
                opacity: 0,
                width: rect.width,
                height: monitor.height,
            });
            Main.layoutManager.addChrome(this._strut, {affectsStruts: true});
        }
        this._strut.set_position(x, monitor.y);
        this._strut.set_size(rect.width, monitor.height);
    }

    _forceNormal(win) {
        try {
            if (win.get_window_type() === Meta.WindowType.DOCK)
                win.set_type(Meta.WindowType.NORMAL);
        } catch (error) {
            console.error(`Context Tap could not restore the window type: ${error}`);
        }
    }

    _setDockType(win) {
        try {
            if (win.get_window_type() !== Meta.WindowType.DOCK)
                win.set_type(Meta.WindowType.DOCK);
        } catch (error) {
            console.error(`Context Tap could not set the dock type: ${error}`);
        }
    }

    _focusSelf() {
        const time = global.display.get_current_time_roundtrip();
        for (const win of assistantWindows()) {
            if (!win.has_focus())
                win.focus(time);
        }
    }

    _pinDock(win) {
        const rect = this._dockedRect;
        if (!win || !rect || (this._mode !== 'left' && this._mode !== 'right'))
            return;
        const frame = win.get_frame_rect();
        if (!frame)
            return;
        if (frame.x === rect.x && frame.y === rect.y
            && frame.width === rect.width && frame.height === rect.height)
            return;
        this._placeDock(win, rect.width);
    }

    _removeStrut() {
        if (!this._strut)
            return;
        Main.layoutManager.removeChrome(this._strut);
        this._strut.destroy();
        this._strut = null;
    }

    _clearStrut() {
        if (this._pinIdle) {
            GLib.source_remove(this._pinIdle);
            this._pinIdle = 0;
        }
        if (this._strutIdle) {
            GLib.source_remove(this._strutIdle);
            this._strutIdle = 0;
        }
        this._removeStrut();
        this._dropConstraint();
        for (const win of assistantWindows())
            this._forceNormal(win);
    }

    _beginResize() {
        this._resizing = true;
        if (this._pinIdle) {
            GLib.source_remove(this._pinIdle);
            this._pinIdle = 0;
        }
        if (this._strutIdle) {
            GLib.source_remove(this._strutIdle);
            this._strutIdle = 0;
        }
        this._holdPlacement();
        this._removeStrut();
    }

    _finishResize() {
        this._resizing = false;
        const slot = this._dockedRect;
        if (slot)
            this._rememberDockWidth(slot.width);
        if (!this._above || (this._mode !== 'left' && this._mode !== 'right'))
            return;
        for (const win of assistantWindows()) {
            this._holdPlacement();
            if (slot)
                this._moveFrame(win, slot);
            this._syncStrut(win);
            if (slot)
                this._moveFrame(win, slot);
        }
    }

    _resizeDock(win, width) {
        const slot = this._dockSlot(win, width);
        if (!slot)
            return;
        this._useSlot(slot);
        this._holdPlacement();
        this._moveFrame(win, slot);
    }

    _setWidth(width) {
        const requested = Math.max(210, Math.round(Number(width)));
        for (const win of assistantWindows()) {
            const frame = win.get_frame_rect();
            const area = win.get_work_area_current_monitor();
            if (!frame || !area)
                continue;
            const monitor = global.display.get_monitor_geometry(win.get_monitor()) || area;
            const next = Math.min(requested, Math.max(210, monitor.width));
            if (this._mode === 'left' || this._mode === 'right') {
                this._resizeDock(win, next);
                continue;
            }
            let x = frame.x;
            if (x + next > area.x + area.width)
                x = area.x + area.width - next;
            if (x < area.x)
                x = area.x;
            this._holdPlacement();
            this._clearStrut();
            win.move_resize_frame(true, x, frame.y, next, frame.height);
        }
    }

    _watch(win) {
        if (this._watched === win)
            return;
        if (this._watched)
            this._watched.disconnectObject(this._signals);
        this._watched = win;
        win.connectObject('position-changed', () => this._releaseIfMoved(win), this._signals);
    }

    _holdPlacement() {
        this._holding = true;
        if (this._holdIdle)
            GLib.source_remove(this._holdIdle);
        this._holdIdle = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 300, () => {
            this._holdIdle = 0;
            this._holding = false;
            return GLib.SOURCE_REMOVE;
        });
    }

    _releaseIfMoved(win, fromUser = false) {
        if (this._resizing)
            return;
        if (this._mode !== 'left' && this._mode !== 'right')
            return;
        if (!fromUser && (this._holding || this._pinIdle))
            return;
        const frame = win.get_frame_rect();
        const monitor = global.display.get_monitor_geometry(win.get_monitor());
        if (!frame || !monitor)
            return;
        const slack = 48;
        const nearEdge = this._mode === 'left'
            ? frame.x <= monitor.x + slack
            : frame.x + frame.width >= monitor.x + monitor.width - slack;
        if (fromUser && !nearEdge) {
            this._mode = 'off';
            this._freeOrigin = this._frameOf(win);
            savePlacement(this._mode, this._above);
            this._clearStrut();
            return;
        }
        if (fromUser && nearEdge && this._dockedRect) {
            const top = this._panelInset(monitor);
            const edge = this._mode === 'left' ? monitor.x : monitor.x + monitor.width;
            this._useSlot({
                x: this._mode === 'left' ? edge : edge - frame.width,
                y: monitor.y + top,
                width: frame.width,
                height: Math.max(1, monitor.height - top),
                side: this._mode,
                edge,
            });
            if (this._above)
                this._syncStrut(win);
        }
        this._pinDock(win);
    }
}
