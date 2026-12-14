// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Greg Breland

import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import GdkPixbuf from 'gi://GdkPixbuf';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Shell from 'gi://Shell';

import {ASSISTANT, DESKTOP_ID, IFACE, OBJECT_PATH} from './names.js';
import {
    contextInfo, describe, hasRealApp, isAssistant, isDesktopWindow, windows,
} from './windows.js';

export class Shots {
    constructor(dock) {
        this._dock = dock;
        this._bus = null;
        this._signals = new GObject.Object();
    }

    start() {
        this._shots = new Map();
        this._shotBusy = false;
        this._current = global.display.focus_window;
        this._framed = new Set();
        this._frameIds = new Set();
        this._framePending = new Set();
        this._laterIds = new Set();
        this._appCloses = new Set();
        for (const actor of global.get_window_actors()) {
            this._framed.add(actor);
            this._watchAppClose(actor.meta_window);
        }
        this._armDesktopCapture();
    }

    stop() {
        this._clearLater();
        this._cancelRaiseCapture();
        if (this._frameIds) {
            for (const actor of this._frameIds)
                actor.disconnectObject(this._signals);
            this._frameIds.clear();
        }
        if (this._appCloses) {
            for (const win of this._appCloses)
                win.disconnectObject(this._signals);
            this._appCloses.clear();
        }
        if (this._desktopShotTimer) {
            GLib.source_remove(this._desktopShotTimer);
            this._desktopShotTimer = 0;
        }
        if (this._desktopReadyId) {
            GLib.source_remove(this._desktopReadyId);
            this._desktopReadyId = 0;
        }
        this._shots = null;
    }

    onFocus() {
        this._onFocus();
    }

    watchAppClose(win) {
        this._watchAppClose(win);
    }

    armFirstFrame(win) {
        this._armFirstFrame(win);
    }

    onOverviewHidden() {
        if (hasRealApp())
            return;
        this._desktopReady = true;
        this._shots.delete(DESKTOP_ID);
        this._desktopShotBusy = false;
        this._desktopShotAt = 0;
        this._refreshDesktopShot(() => this._emitDesktop());
    }

    captureVariant(appId, refresh) {
        return this._captureVariant(appId, refresh);
    }

    _later(fn, ms, idle = false) {
        const id = idle
            ? GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => this._ranLater(id, fn))
            : GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => this._ranLater(id, fn));
        this._laterIds.add(id);
        return id;
    }

    _ranLater(id, fn) {
        const again = fn();
        if (again === GLib.SOURCE_CONTINUE)
            return GLib.SOURCE_CONTINUE;
        this._laterIds.delete(id);
        return GLib.SOURCE_REMOVE;
    }

    _clearLater() {
        const ids = this._laterIds;
        this._laterIds = new Set();
        if (!ids)
            return;
        for (const id of ids)
            GLib.source_remove(id);
    }

    _watchAppClose(win) {
        if (!win || this._appCloses.has(win))
            return;
        win.connectObject('unmanaged', () => {
            this._appCloses.delete(win);
            if (hasRealApp())
                return;
            this._scheduleDesktopShot();
            this._emitDesktop();
        }, this._signals);
        this._appCloses.add(win);
    }

    _armDesktopCapture() {
        this._desktopReady = false;
        if (this._desktopReadyId)
            GLib.source_remove(this._desktopReadyId);
        this._desktopReadyId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1500, () => {
            this._desktopReadyId = 0;
            this._desktopReady = true;
            if (!hasRealApp())
                this._refreshDesktopShot(() => this._emitDesktop());
            return GLib.SOURCE_REMOVE;
        });
    }

    _noteDesktopShot() {
        this._desktopShotBusy = false;
        this._desktopShotAt = GLib.get_monotonic_time();
    }

    _ensureDesktopShot() {
        if (this._shots.get(DESKTOP_ID)?.png?.length || this._desktopShotBusy)
            return;
        this._desktopShotBusy = true;
        this._captureDesktop(() => this._noteDesktopShot());
    }

    _refreshDesktopShot(done) {
        if (this._desktopShotBusy) {
            done();
            return;
        }
        this._desktopShotBusy = true;
        this._captureDesktop(() => {
            this._noteDesktopShot();
            done();
        });
    }

    _scheduleDesktopShot() {
        if (this._desktopShotTimer)
            return;
        this._desktopShotTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1500, () => {
            this._desktopShotTimer = 0;
            if (hasRealApp())
                return GLib.SOURCE_REMOVE;
            this._desktopShotAt = 0;
            this._refreshDesktopShot(() => this._emitDesktop());
            return GLib.SOURCE_REMOVE;
        });
    }

    _emitDesktop() {
        if (!this._bus.connection)
            return;
        const prevInfo = contextInfo(this._current);
        this._bus.connection.emit_signal(
            null,
            OBJECT_PATH,
            IFACE,
            'FocusChanged',
            new GLib.Variant('(sss)', [
                DESKTOP_ID,
                'Desktop',
                prevInfo.appId === DESKTOP_ID ? '' : prevInfo.appId,
            ]));
    }

    _onFocus() {
        const next = global.display.focus_window;
        const prev = this._current;
        this._current = next;
        if (!hasRealApp()) {
            if (isAssistant(next)) {
                if (this._desktopShotTimer) {
                    GLib.source_remove(this._desktopShotTimer);
                    this._desktopShotTimer = 0;
                }
                this._emitDesktop();
                return;
            }
            if (!this._desktopShotBusy)
                this._scheduleDesktopShot();
            this._emitDesktop();
            return;
        }
        const nextId = describe(next).appId;
        if (nextId === ASSISTANT) {
            this._emitFocus(next, prev);
            return;
        }
        const finish = () => this._emitFocus(next, prev);
        if (!next || isDesktopWindow(next)) {
            this._captureDesktop(finish);
            return;
        }
        this._captureAfterRaise(next, finish);
    }

    _overlaps(a, b) {
        return a.x < b.x + b.width
            && a.x + a.width > b.x
            && a.y < b.y + b.height
            && a.y + a.height > b.y;
    }

    _isOnTop(metaWindow) {
        const target = metaWindow.get_frame_rect();
        if (target.width < 1 || target.height < 1)
            return false;
        const actors = global.get_window_actors();
        for (let i = actors.length - 1; i >= 0; i--) {
            const actor = actors[i];
            const win = actor.meta_window;
            if (!win || win.minimized)
                continue;
            if (!win.showing_on_its_workspace())
                continue;
            if (describe(win).appId === ASSISTANT)
                continue;
            if (actor.visible === false)
                continue;
            const rect = win.get_frame_rect();
            if (!this._overlaps(target, rect))
                continue;
            return win === metaWindow;
        }
        return false;
    }

    _armFirstFrame(metaWindow) {
        const actor = metaWindow.get_compositor_private();
        if (!actor) {
            if (this._framePending.has(metaWindow))
                return;
            this._framePending.add(metaWindow);
            this._later(() => {
                this._framePending.delete(metaWindow);
                this._armFirstFrame(metaWindow);
                return GLib.SOURCE_REMOVE;
            }, 0, true);
            return;
        }
        if (this._framed.has(actor) || this._frameIds.has(actor))
            return;
        actor.connectObject('first-frame', () => {
            this._frameIds.delete(actor);
            actor.disconnectObject(this._signals);
            this._framed.add(actor);
            if (isAssistant(metaWindow))
                this._dock.schedule();
            if (this._raiseCapture?.window === metaWindow)
                this._raiseCapture.consider();
        }, this._signals);
        this._frameIds.add(actor);
    }

    _hasFrame(metaWindow) {
        const actor = metaWindow.get_compositor_private();
        return Boolean(actor && this._framed.has(actor));
    }

    _cancelRaiseCapture() {
        this._raiseCapture?.cleanup();
        this._raiseCapture = null;
    }

    _captureAfterRaise(metaWindow, done) {
        this._shotEpoch = (this._shotEpoch || 0) + 1;
        this._cancelRaiseCapture();
        let finished = false;
        let waitingPaint = false;
        let timerId = 0;
        let idleId = 0;
        const signals = new GObject.Object();
        const cleanup = () => {
            global.display.disconnectObject(signals);
            global.stage.disconnectObject(signals);
            if (timerId) {
                GLib.source_remove(timerId);
                timerId = 0;
            }
            if (idleId) {
                GLib.source_remove(idleId);
                idleId = 0;
            }
            if (this._raiseCapture?.cleanup === cleanup)
                this._raiseCapture = null;
        };
        const shoot = () => {
            if (finished)
                return;
            finished = true;
            cleanup();
            const png = this._png(metaWindow);
            if (png?.length) {
                this._keep(metaWindow, png);
                done();
                return;
            }
            this._pngAsync(metaWindow, done);
        };
        const paintThenShoot = () => {
            if (finished || waitingPaint)
                return;
            waitingPaint = true;
            global.stage.connectObject('after-paint', () => {
                waitingPaint = false;
                global.stage.disconnectObject(signals);
                shoot();
            }, signals);
        };
        const consider = () => {
            this._armFirstFrame(metaWindow);
            if (finished || !this._hasFrame(metaWindow))
                return;
            if (this._isOnTop(metaWindow))
                paintThenShoot();
        };
        this._armFirstFrame(metaWindow);
        global.display.connectObject('restacked', consider, signals);
        idleId = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            idleId = 0;
            consider();
            return GLib.SOURCE_REMOVE;
        });
        const limit = this._hasFrame(metaWindow) ? 250 : 2000;
        timerId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, limit, () => {
            timerId = 0;
            shoot();
            return GLib.SOURCE_REMOVE;
        });
        this._raiseCapture = {cleanup, consider, window: metaWindow};
    }

    _emitFocus(next, prev) {
        const nextInfo = contextInfo(next);
        const prevInfo = contextInfo(prev);
        if (!this._bus.connection)
            return;
        this._bus.connection.emit_signal(
            null,
            OBJECT_PATH,
            IFACE,
            'FocusChanged',
            new GLib.Variant('(sss)', [nextInfo.appId, nextInfo.title, prevInfo.appId]));
    }

    _keep(metaWindow, png) {
        const info = describe(metaWindow);
        if (!info.appId || !png?.length)
            return;
        this._shots.set(info.appId, {
            png,
            title: info.title,
            timestamp: Date.now() * 1000,
        });
        if (!this._loggedShot) {
            this._loggedShot = true;
            console.error(`Context Tap stored a screenshot, ${png.length} bytes`);
        }
    }

    _captureVariant(appId, refresh) {
        if (appId === DESKTOP_ID) {
            if (refresh)
                this._ensureDesktopShot();
        } else if (refresh) {
            const win = windows().find(item => describe(item).appId === appId);
            if (win) {
                const png = this._png(win);
                if (png?.length)
                    this._keep(win, png);
            }
        }
        const shot = this._shots.get(appId);
        if (!shot)
            return new GLib.Variant('(aysx)', [new Uint8Array(), '', 0]);
        return new GLib.Variant('(aysx)', [shot.png, shot.title, shot.timestamp]);
    }

    _pngBytes(pixels, width, height, stride) {
        if (!pixels || width < 1 || height < 1 || stride < width * 4)
            return null;
        const pixbuf = GdkPixbuf.Pixbuf.new_from_bytes(
            GLib.Bytes.new(pixels),
            GdkPixbuf.Colorspace.RGB,
            true,
            8,
            width,
            height,
            stride);
        if (!pixbuf)
            return null;
        const [, contents] = pixbuf.save_to_bufferv('png', [], []);
        return contents ?? null;
    }

    _pngWindow(metaWindow) {
        const actor = metaWindow.get_compositor_private();
        if (!actor)
            return null;
        const content = actor.paint_to_content(null);
        if (!(content instanceof Clutter.TextureContent))
            return null;
        const texture = content.get_texture();
        if (!texture)
            return null;
        const width = texture.get_width();
        const height = texture.get_height();
        if (width < 1 || height < 1)
            return null;
        const stride = width * 4;
        const pixels = new Uint8Array(stride * height);
        const written = texture.get_data(Cogl.PixelFormat.RGBA_8888, stride, pixels);
        if (!written || !hasInk(pixels))
            return null;
        return this._pngBytes(pixels, width, height, stride);
    }

    _captureSize(rect) {
        let width = Math.max(1, Math.round(rect.width));
        let height = Math.max(1, Math.round(rect.height));
        let scale = 1;
        try {
            const sized = global.stage.get_capture_final_size(rect);
            if (Array.isArray(sized)) {
                if (sized.length >= 4 && sized[1] > 0 && sized[2] > 0) {
                    width = sized[1];
                    height = sized[2];
                    scale = sized[3] > 0 ? sized[3] : 1;
                } else if (sized.length >= 3 && sized[0] > 0 && sized[1] > 0) {
                    width = sized[0];
                    height = sized[1];
                    scale = sized[2] > 0 ? sized[2] : 1;
                }
            }
        } catch {
            /* Use the window size. */
        }
        return {width, height, scale};
    }

    _toRgba(pixels, premultiplied) {
        for (let i = 0; i < pixels.length; i += 4) {
            const blue = pixels[i];
            const green = pixels[i + 1];
            const red = pixels[i + 2];
            const alpha = pixels[i + 3];
            if (!premultiplied || alpha === 0 || alpha === 255) {
                pixels[i] = red;
                pixels[i + 1] = green;
                pixels[i + 2] = blue;
                continue;
            }
            pixels[i] = Math.min(255, Math.round(red * 255 / alpha));
            pixels[i + 1] = Math.min(255, Math.round(green * 255 / alpha));
            pixels[i + 2] = Math.min(255, Math.round(blue * 255 / alpha));
        }
    }

    _desktopRect() {
        const monitor = global.display.get_current_monitor();
        const workspace = global.workspace_manager.get_active_workspace();
        const area = workspace?.get_work_area_for_monitor(monitor);
        if (area && area.width > 1 && area.height > 1)
            return area;
        return global.display.get_monitor_geometry(monitor);
    }

    _keepDesktop(png) {
        if (!png?.length)
            return;
        this._shots.set(DESKTOP_ID, {
            png,
            title: 'Desktop',
            timestamp: Date.now() * 1000,
        });
    }

    _captureDesktop(done, attempt = 0) {
        this._shotEpoch = (this._shotEpoch || 0) + 1;
        const epoch = this._shotEpoch;
        this._cancelRaiseCapture();
        const finish = () => done();
        if ((this._dock.holding || this._dock.placing) && attempt < 10) {
            this._later(() => {
                if (epoch === this._shotEpoch)
                    this._captureDesktop(done, attempt + 1);
                return GLib.SOURCE_REMOVE;
            }, 200);
            return;
        }
        const rect = this._desktopRect();
        if (!rect || rect.width < 1 || rect.height < 1) {
            finish();
            return;
        }
        // paint_to_buffer omits the wallpaper. The desktop logo still has pixels,
        // so that buffer looks used and hides the real screen shot.
        const stream = Gio.MemoryOutputStream.new_resizable();
        const shot = new Shell.Screenshot();
        try {
            shot.screenshot_area(
                rect.x, rect.y, rect.width, rect.height, stream, (obj, result) => {
                    try {
                        obj.screenshot_area_finish(result);
                        if (epoch === this._shotEpoch) {
                            stream.close(null);
                            const png = stream.steal_as_bytes()?.toArray() ?? null;
                            if (png?.length)
                                this._keepDesktop(png);
                        }
                    } catch (error) {
                        console.error(`Context Tap desktop capture failed: ${error}`);
                    }
                    finish();
                });
        } catch (error) {
            console.error(`Context Tap desktop capture failed: ${error}`);
            finish();
        }
    }

    _pngStage(metaWindow) {
        const rect = metaWindow.get_frame_rect();
        return this._pngRect(rect);
    }

    _pngRect(rect) {
        if (!rect || rect.width < 1 || rect.height < 1)
            return null;
        const {width, height, scale} = this._captureSize(rect);
        const stride = width * 4;
        const formats = [
            [Cogl.PixelFormat.BGRA_8888, false],
            [Cogl.PixelFormat.BGRA_8888_PRE, true],
            [Cogl.PixelFormat.RGBA_8888, null],
        ];
        for (const [format, premultiplied] of formats) {
            const pixels = new Uint8Array(stride * height);
            let painted = false;
            try {
                painted = global.stage.paint_to_buffer(
                    rect,
                    scale,
                    pixels,
                    stride,
                    format,
                    null,
                    Clutter.PaintFlag.NO_CURSORS);
            } catch {
                continue;
            }
            if (!painted || !hasInk(pixels))
                continue;
            if (premultiplied !== null)
                this._toRgba(pixels, premultiplied);
            const png = this._pngBytes(pixels, width, height, stride);
            if (png?.length)
                return png;
        }
        return null;
    }

    _pngContent(content, rect) {
        if (!(content instanceof Clutter.TextureContent))
            return null;
        const texture = content.get_texture();
        if (!texture)
            return null;
        const texW = texture.get_width();
        const texH = texture.get_height();
        if (texW < 1 || texH < 1)
            return null;
        const stride = texW * 4;
        const pixels = new Uint8Array(stride * texH);
        if (!texture.get_data(Cogl.PixelFormat.RGBA_8888, stride, pixels))
            return null;
        const [stageW, stageH] = global.stage.get_size();
        const scaleX = stageW > 0 ? texW / stageW : 1;
        const scaleY = stageH > 0 ? texH / stageH : 1;
        const x = Math.max(0, Math.min(texW - 1, Math.round(rect.x * scaleX)));
        const y = Math.max(0, Math.min(texH - 1, Math.round(rect.y * scaleY)));
        const width = Math.max(1, Math.min(texW - x, Math.round(rect.width * scaleX)));
        const height = Math.max(1, Math.min(texH - y, Math.round(rect.height * scaleY)));
        const outStride = width * 4;
        const out = new Uint8Array(outStride * height);
        for (let row = 0; row < height; row++) {
            const src = (y + row) * stride + x * 4;
            out.set(pixels.subarray(src, src + outStride), row * outStride);
        }
        if (!hasInk(out))
            return null;
        return this._pngBytes(out, width, height, outStride);
    }

    _pngAsync(metaWindow, done, epoch = this._shotEpoch, attempt = 0) {
        if (epoch !== this._shotEpoch)
            return;
        const rect = metaWindow.get_frame_rect();
        if ((this._dock.holding || this._dock.placing) && attempt < 10) {
            this._later(() => {
                this._pngAsync(metaWindow, done, epoch, attempt + 1);
                return GLib.SOURCE_REMOVE;
            }, 200);
            return;
        }
        if (rect.width < 1 || rect.height < 1) {
            done();
            return;
        }
        const stream = Gio.MemoryOutputStream.new_resizable();
        const shot = new Shell.Screenshot();
        try {
            shot.screenshot_area(
                rect.x, rect.y, rect.width, rect.height, stream, (obj, result) => {
                    try {
                        obj.screenshot_area_finish(result);
                        if (epoch === this._shotEpoch) {
                            stream.close(null);
                            const png = stream.steal_as_bytes()?.toArray() ?? null;
                            if (png?.length)
                                this._keep(metaWindow, png);
                        }
                    } catch (error) {
                        console.error(`Context Tap area capture failed: ${error}`);
                    }
                    done();
                });
        } catch (error) {
            console.error(`Context Tap area capture failed: ${error}`);
            done();
        }
    }

    _png(metaWindow) {
        try {
            const png = this._pngWindow(metaWindow);
            if (png?.length)
                return png;
        } catch (error) {
            console.error(`Context Tap window capture failed: ${error}`);
        }
        return null;
    }
}

function hasInk(pixels) {
    for (let i = 0; i < pixels.length; i += 67)
        if (pixels[i])
            return true;
    return false;
}
