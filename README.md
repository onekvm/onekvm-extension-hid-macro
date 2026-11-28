# OneKVM HID Macros

An independent API v2 extension with the `hid-macro/scripts` toolbox window
and an Advanced Settings page. Both support importing, editing, exporting and
replaying the same device-owned scripts. The settings page links back to the
console for recording, which requires live console input.
Import original Flipper Zero BadUSB `.txt` files, then Run, Stop or Continue at
`WAIT_FOR_BUTTON_PRESS`. The list keeps original filenames; its actions download
the exact uploaded bytes or delete the file. Same-name replacement requires an
explicit choice. A running content snapshot is unaffected by replacement.

The toolbox also creates and edits `.txt` scripts directly. Recording observes
keyboard and mouse HID reports that this browser actually sends to the controlled
device while the operator uses the console. Text sent with **Send text** is also
recorded. Stop opens the captured script in the
editor for review and saving. It records delays and absolute or relative mouse
reports; closing the toolbox stops capture. Script text can contain credentials
typed during recording. The browser keeps the draft locally until Save.
The recording banner shows the number of actions captured in the script.
Recording can omit idle mouse movement: absolute clicks replay at their final
position, while relative clicks retain the displacement needed to reach them.
Dragging and wheel actions remain recorded. New-script and recording setup use
the shared owned-window API; the editor fills its available height. These modal
windows prevent the script list from taking focus. Clicking the parent focuses
and flashes the child; closing the parent closes its children first.
During capture the tool hides on desktop and mobile. The global playback-style
banner shows recording counts and Stop; stopping restores the tool and opens
the captured script for editing. Recording requires this browser tab to remain
running; device-owned playback does not.

Recording uses Flipper BadUSB `HOLD`/`RELEASE`, `DELAY`, `MOUSE_MOVE` and
`MOUSE_SCROLL` commands for supported keyboard and relative mouse input. Character
keys use Core's current keyboard layout. Right-side modifiers, unmapped usages,
extra mouse buttons or more than five simultaneous holds retain the recording's
raw keyboard and relative mouse states for lossless playback.
Absolute mouse coordinates use a OneKVM extension because Flipper's baseline
only supports relative movement. Raw recordings remain supported through:
`HID_KEYBOARD modifiers [usage ...]`, `HID_MOUSE buttons x y wheel`, and
`MOUSE_MOVE_ABSOLUTE buttons x y`. These reproduce raw HID states without assuming a
keyboard layout; all report values are decimal. `MOUSE_MOVE_ABSOLUTE` requires a Core
build with the `absolute_mouse`
macro capability. Other BadUSB commands remain compatible with the Flipper
baseline described below.

## MCP

With MCP enabled, its `extend.mcp` extension point exposes nine tools under the
`hid-macro__` prefix: `list-scripts`, `import-script`, `download-script`,
`delete-script`, `validate-script`, `run-script`, `run-status`, `stop-run` and
`continue-run`. MCP's plugin access policy controls their availability.
This requires MCP with tool contributions and Core with MCP macro delegation.
Tool titles and descriptions on the MCP settings page support English,
Simplified Chinese and Traditional Chinese. MCP clients receive the canonical
English descriptions and stable tool names.

List or import a script, then pass its `id` and current `hash` to `run-script`.
Import accepts standard base64 of the UTF-8 `.txt` bytes; download returns the
same encoding. Replacement must be explicit; `expected_hash` protects edits
against concurrent changes. Scripts may contain recorded credentials.
Validation sends no HID input. Running executes on the controlled computer with
exclusive HID ownership and continues after the MCP connection closes. Poll
`run-status` for progress and errors; pass the returned `run_id` to `stop-run`
or `continue-run` (for `WAIT_FOR_BUTTON_PRESS`). A stale run ID is rejected.

Core issues the one-use execution grant internally from the authenticated MCP
service's `hid` and contribution authority. Clients never provide an operator
ticket. Removing that authority ends playback through the existing watchdog;
browser-initiated runs retain their logged-in operator checks.

## Runtime

The UI and `onekvm-extension invoke` call a short-lived Controller. It queues a
script snapshot and the extension host starts a managed runner only for that
run. The runner exits when execution ends; no HID macro worker stays idle.
Closing the window or putting the browser in the background does not change
timing. The console provides a global Stop control while HID is leased.

The extension has no fixed activation memory budget because it has no idle
worker. Short-lived controllers and active runners retain the 24 MiB memory
limit while executing.
The host's auxiliary supervisor can remain running while the extension is
enabled; it is separate from the macro worker.

Scripts use `$ONEKVM_EXTENSION_DATA` and survive reboot. Listing, downloading
and validating scripts work with userdata mounted read-only. Imports,
replacements and deletions use the host's short userdata write transaction.
The active-run socket, queued job, run status and lock use
`$ONEKVM_EXTENSION_SOCKET`. Run status resets on reboot. Up to 128 files can
be saved, each up to 256 KiB of UTF-8 text with a safe `.txt` filename. Original
bytes are stored with SHA-256 metadata and atomic replacement.

Core snapshots the existing `keyboard.layout`, character reports and capabilities
for every execution. Unmapped characters or missing capabilities fail before
reports are sent. Core owns the physical HID lease and excludes all other HID
producers. Keyboard, mouse, Consumer Control and Globe reports use its protected
Unix control API. A 250ms heartbeat refreshes a 2s lease; Core's watchdog handles
worker loss, permissions loss, extension disable and USB disconnect. Restarted
workers mark unfinished runs failed and never replay them.

`ID` applies a temporary USB identity through Core, waits for enumeration and
restores it on exit. Core journals the original identity before changing configfs
and restores it on startup after a crash. HID links share the composite gadget
with virtual media and audio. Only the HID report descriptors are upgraded;
Consumer Control shares the relative mouse endpoint with report IDs.

## Compatibility

Baseline: official Flipper firmware commit
`7f0b6e1c14431708cfde75ae1ba13df59e868041`, its
[format document](https://github.com/flipperdevices/flipperzero-firmware/blob/7f0b6e1c14431708cfde75ae1ba13df59e868041/documentation/file_formats/BadUsbScriptFormat.md)
and `applications/main/bad_usb/helpers/ducky_script*.c`.

Supports REM; DELAY; DEFAULT_DELAY/DEFAULTDELAY; STRING/STRINGLN;
STRING_DELAY/STRINGDELAY; DEFAULT_STRING_DELAY/DEFAULTSTRINGDELAY; REPEAT;
all official named keys and aliases including F1–F24; CTRL/CONTROL, SHIFT, ALT,
GUI/WINDOWS chains; HOLD/RELEASE; ALTCHAR, ALTSTRING/ALTCODE; SYSRQ; MEDIA;
GLOBE; WAIT_FOR_BUTTON_PRESS; ID; all official mouse click aliases,
MOUSEMOVE/MOUSE_MOVE and MOUSESCROLL/MOUSE_SCROLL.

LF/CRLF, indentation, blank lines and missing final newline preserve original
source line numbers. STRING parameters keep significant spaces and case.
REPEAT targets the preceding physical source line, including comments/blanks;
consecutive REPEAT follows the official repeat counter behavior and can repeat
until Stop. Default delay applies after commands; delayed STRING applies it
before text and delays after every character, including the last. One-shot
string delay resets after text. WAIT has no extra default delay. Five combined
keyboard/mouse holds are supported. Mouse int32 arguments narrow to int8 as in
the baseline. ALT text skips bytes outside printable ASCII, enables NumLock if
off, and leaves it enabled; unknown LEDs fail clearly.

Character chords preserve Core's layout modifiers as required by OneKVM's
layout contract, including SYSRQ and GLOBE. Unicode availability depends on the
existing Core layout mapping. Third-party firmware language additions are not
part of this compatibility target.

## Build and install

Use `oe-recipes` as a kas layer with the distro's component source mapping.
Build with `ONEKVM_DEBUG_WORKTREES=onekvm-extension-hid-macro make build extension hid-macro`
from `onekvm-distro`. Install the application IPK through the extension
host. This version requires host `>= 0.1.0-r32`, Core `>= 0.1.0-r115` and UI
`>= 0.1.0-r67` with the shared owned-window and recording-banner API for recording,
dynamic window sizing, and absolute-mouse replay. Those Core/UI
package revisions must be published before installing this version.
Artifacts belong in distro `.oe/`. No firmware or kernel deployment is needed.

## Automated checks

`CARGO_TARGET_DIR=/path/to/onekvm-distro/.oe/native-tests/hid-macro cargo test --locked`
runs parser/storage boundaries and the executor against a temporary Unix socket.
It checks repeat and string timing, cancellation, waiting/continue, preflight
rejection, and release on report/transport failure. Device HID reports are
validated separately on the test fixture.

`node tests/recording.test.mjs` checks browser report conversion, timing and
save payloads for keyboard, relative mouse and absolute mouse input.
