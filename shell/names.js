// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Greg Breland

export const ASSISTANT = 'org.contexttap.ContextTap';
export const DESKTOP_ID = 'org.gnome.Desktop';
export const BUS_NAME = 'org.contexttap.ContextTap.Shell';
export const OBJECT_PATH = '/org/contexttap/ContextTap/Shell';
export const IFACE = 'org.contexttap.ContextTap.Shell1';

export const XML = `
<node>
  <interface name="${IFACE}">
    <method name="ListWindows">
      <arg type="a(sssbu)" name="windows" direction="out"/>
    </method>
    <method name="GetCapture">
      <arg type="s" name="app_id" direction="in"/>
      <arg type="ay" name="png" direction="out"/>
      <arg type="s" name="title" direction="out"/>
      <arg type="x" name="timestamp_us" direction="out"/>
    </method>
    <method name="CaptureNow">
      <arg type="s" name="app_id" direction="in"/>
      <arg type="ay" name="png" direction="out"/>
      <arg type="s" name="title" direction="out"/>
      <arg type="x" name="timestamp_us" direction="out"/>
    </method>
    <method name="SetPlacement">
      <arg type="s" name="mode" direction="in"/>
      <arg type="b" name="above" direction="in"/>
    </method>
    <method name="GetPlacement">
      <arg type="s" name="mode" direction="out"/>
      <arg type="b" name="above" direction="out"/>
    </method>
    <method name="FocusApp">
      <arg type="s" name="app_id" direction="in"/>
    </method>
    <method name="SetWidth">
      <arg type="i" name="width" direction="in"/>
    </method>
    <method name="BeginResize"/>
    <method name="FinishResize"/>
    <method name="FocusSelf"/>
    <signal name="FocusChanged">
      <arg type="s" name="app_id"/>
      <arg type="s" name="title"/>
      <arg type="s" name="previous_app_id"/>
    </signal>
    <signal name="ClipboardChanged">
      <arg type="s" name="clipboard"/>
      <arg type="s" name="primary"/>
    </signal>
  </interface>
</node>`;
