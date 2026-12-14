// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Greg Breland

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

export const LAUNCH_HEIGHT = 760;

export function placementMode(mode) {
    return mode === 'left' || mode === 'right' ? mode : 'off';
}

export function layoutFile() {
    const path = GLib.build_filenamev([
        GLib.get_user_data_dir(), 'context-tap', 'layout.json']);
    return Gio.File.new_for_path(path);
}

export function readBytes(file, cancellable, done) {
    file.load_contents_async(cancellable, (obj, result) => {
        try {
            const [, bytes] = obj.load_contents_finish(result);
            done(bytes);
        } catch {
            done(null);
        }
    });
}

export function widthFromData(data) {
    if (!data)
        return 0;
    if (data.contextOpen === true) {
        const settingsWidth = Math.round(Number(data.contextWidth));
        if (settingsWidth >= 1)
            return settingsWidth;
    }
    const width = Math.round(Number(data.width));
    return width >= 1 ? width : 0;
}

export function widthFromLayout(bytes) {
    if (!bytes)
        return 0;
    try {
        return widthFromData(JSON.parse(new TextDecoder().decode(bytes)));
    } catch {
        return 0;
    }
}

export function loadStoredWidth(cancellable, done) {
    readBytes(layoutFile(), cancellable, bytes => done(widthFromLayout(bytes)));
}

export function chosenWidth(win, area, saved) {
    const current = win.get_frame_rect().width || 0;
    const width = saved || current || 210;
    return Math.min(Math.max(width, 210), Math.max(210, area.width));
}

export function placementFile() {
    const dir = GLib.build_filenamev([GLib.get_user_state_dir(), 'context-tap']);
    GLib.mkdir_with_parents(dir, 0o700);
    return Gio.File.new_for_path(GLib.build_filenamev([dir, 'placement.json']));
}

export function loadPlacement(cancellable, done) {
    const fallback = {mode: 'left', above: true};
    readBytes(placementFile(), cancellable, bytes => {
        if (!bytes) {
            done(fallback);
            return;
        }
        try {
            const data = JSON.parse(new TextDecoder().decode(bytes));
            done({mode: placementMode(data.mode), above: data.above === true});
        } catch {
            done(fallback);
        }
    });
}

export function savePlacement(mode, above) {
    try {
        placementFile().replace_contents(
            new TextEncoder().encode(JSON.stringify({
                mode: placementMode(mode),
                above: above === true,
            })),
            null,
            false,
            Gio.FileCreateFlags.PRIVATE,
            null);
    } catch (error) {
        console.error(`Context Tap could not store placement: ${error}`);
    }
}
