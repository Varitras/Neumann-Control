# Neumann Control

![Neumann Control](crates/app/assets/brand/logo.png)

A portable app for Windows and Linux to find, read and control Neumann KH DSP speakers over the
network, using
the Sennheiser Sound Control protocol (SSC). It shows your speakers side by side like channel
strips on a desk, with level faders, meters, groups and a master.

> This is an independent project. It is not affiliated with or endorsed by Neumann or
> Sennheiser.

![The desk: two KH 120 II and two KH 750 with their meters](docs/images/desk.png)

*The desk with four speakers (two KH 120 II, two KH 750).*

## Contents

- [Highlights](#highlights)
- [Status](#status)
- [Requirements](#requirements)
- [Installation](#installation)
- [Getting started](#getting-started)
- [Using the app](#using-the-app)
- [How writes stay safe](#how-writes-stay-safe)
- [Supported models](#supported-models)
- [Files and privacy](#files-and-privacy)
- [Known limits](#known-limits)
- [Building from source](#building-from-source)
- [Licence](#licence)

## Highlights

- **Find speakers** on the local network (mDNS) and choose which to add, or add one by its IPv6
  address. Added speakers are remembered.
- **A desk of channel strips**: status LEDs, the input and the standby countdown, a level fader,
  input meters (on the KH 750 also its output meters), mute and identify; what a strip shows can
  be changed per model or per speaker.
- **A device panel** per speaker with every setting the catalog knows for its model, and what
  happened in the last two hours: warnings, standby and times the speaker could not be reached.
- **Clips counted**: a meter shows how often it clipped since you last reset the count, and one
  list shows every clip of all speakers with its time.
- **The signal path** as a picture, in place of the columns if you like: which input reaches which
  output, and a click on a part opens its settings, its EQ or (on the KH 750) its crossover.
- **Groups and a master**: move or mute several speakers at once, and link settings within a
  group.
- **EQ** in a window of its own: a computed response graph and a table of the bands.
- **History and undo**: the writes of the session, each one revertible, Ctrl+Z for the newest.
- **Keyboard shortcuts** for the master, mute all and dim, also from other programs if you like.
- **Presets** of chosen settings and of EQs, and a comparison of EQ curves between speakers.
- **Windows volume** of a playback device as a strip on the desk (Windows only).
- **Compact mode** (Ctrl+K): one row per speaker or group in a small window.
- **Two designs**, classic and plain, for the desk and the compact mode.
- **German and English** interface, light and dark theme, colours of your choice.
- **Portable**: one executable, settings and log next to it, no installer.

The interface follows the system's display language: German on a German Windows, English on any
other (on Linux: German when the locale is German, from `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` or
`LANG`, whichever is set first). **Settings** → **Appearance** → **Language** (in German: **Einstellungen** → **Darstellung** →
**Sprache**) can fix one of
them. This README uses the English names.

## Status

**?** > **About Neumann Control** shows the version. The protocol layer, the polling and the
interface are covered by automated tests against a built-in speaker simulator for the KH 120 II
and the KH 750. On real KH 120 II and KH 750 speakers the app was checked for scanning, reading,
metering and writing level, mute, identify and standby time, and for groups, the compact mode and
the English interface. The Linux version was checked for scanning and reading real speakers, for
the update check and on a KDE Plasma desktop under Wayland (Debian 13, in a virtual machine
without graphics passthrough). With simulated speakers it was also operated under X11 and under
KDE's window manager, on a virtual screen; not yet under GNOME or with a graphics card of its
own.

## Requirements

- Windows 10 or 11. A graphics card is not needed: where Windows offers only its software
  driver (a server used over Remote Desktop, many virtual machines), the app draws on the
  processor itself. The environment variable `NEUMANN_CONTROL_RENDERER` set to `cpu` or `gpu`
  forces one way. Or
- Linux on x86_64 with glibc 2.39 or newer (Ubuntu 24.04, Debian 13 or later), a Wayland or X11
  desktop and Vulkan or OpenGL graphics drivers. Under X11 the library `libxkbcommon-x11` must
  be installed. The file dialog of the EQ import and export needs the desktop's XDG portal (or
  `zenity`), **Check for updates** needs `curl`, and the manual and links open with `xdg-open`.
- The computer and the speakers on the same layer 2 network segment (same switch or VLAN). The
  speakers are reached over IPv6 link-local addresses, which are not routed.
- IPv6 enabled on the network adapter in use.
- To scan, the firewall must allow mDNS (UDP 5353) for the app. Adding a speaker by address needs
  only the speaker's TCP port 45.

## Installation

The app needs no installer. A release is a ZIP for Windows and a `.tar.gz` for Linux; each holds
one folder with:

| File | Content |
|------|---------|
| `neumann-control.exe` (Windows), `neumann-control` (Linux) | The app |
| `neumann-control-manual.html` | This README as one HTML page, opened by **?** → **Manual** in the app |
| `LICENSE` | The app's licence (MIT) |
| `THIRD-PARTY-LICENSES.html` | The licences of the libraries and fonts built into it |
| `SHA256SUMS` | Checksums of the files above |

Put the folder anywhere you can write to, for example in your documents, and start
`neumann-control.exe`. On Linux, unpack it with `tar -xzf neumann-control-<version>-linux-x86_64.tar.gz`
and start `./neumann-control` in the folder. The app keeps its settings and log in that folder (see
[Files and privacy](#files-and-privacy)). To update, replace the five files above with those of
the new release; settings and log stay. To remove the app, delete the folder.

`SHA256SUMS` on the release page lists the checksums of both downloads; on Linux
`sha256sum -c --ignore-missing SHA256SUMS` checks the one next to it.

One app runs per folder: starting it again while it runs brings the running app's window to the
front. It is found by its title, so with copies from other folders running too, one of theirs
may come forward instead. On Linux the second start just ends, as Wayland lets no program bring
another's window forward.

## Getting started

1. Start the app (`neumann-control.exe`, on Linux `./neumann-control`) and press **Find
   speakers** (or **Scan** in the toolbar). The
   scan takes 4 seconds. The dialog "Speakers found" lists every speaker found with its name,
   model and masked address. Check the ones you want and press **Add**; each gets a strip.
   Speakers that already have one are marked "already added". **Scan again** looks once more, for
   a speaker that was still starting up; the list and your checks stay, new speakers are added
   below. **Cancel** adds nothing.
2. If the scan finds nothing, the dialog names the usual causes: the firewall must allow mDNS
   (UDP port 5353) for the app, and the computer and the speakers must be on the same network
   (see [Requirements](#requirements)). Its **Manual** button opens this manual. Without a scan,
   press **+ Address** and enter the speaker's IPv6 address. A link-local address
   (`fe80::...`) needs the index of the network adapter after a `%`, for example `fe80::1%7`.
   Find the index in PowerShell:

   ```powershell
   Get-NetAdapter | Select-Object Name, ifIndex
   ```

   or with `netsh interface ipv6 show interfaces` (column `Idx`). On Linux, `ip link` shows the
   index before each adapter's name.

Added speakers are remembered and reconnected at every start. When a link-local address cannot
be reached through its stored adapter index (Windows numbers its adapters anew after a driver or
adapter change), the app tries the same address through the computer's other adapters and keeps
the index the speaker answers on; this needs no scan. When a scan finds a remembered
speaker at a different address (link-local addresses and interface indexes can change), the
stored address is updated. The app scans for that by itself, without a dialog: once at the start,
and when a remembered speaker stays unreachable for 30 seconds, then at most every 5 minutes
while one is missing. Speakers are matched by their serial; one added by address that never
connected has none yet and no scan can follow it. IPv4 addresses are not accepted: the speakers are
reachable only over IPv6.

## Using the app

### The desk

Each speaker has a channel strip:

- its name (click it to open the device panel) and a grip to drag the strip elsewhere,
- four LEDs: connection, clip, device warning, and LOCAL (the rear CONTROL switch locks writing),
- by default the **Input interface** (a choice), the **Current input** and the standby countdown
  (**Standby in**); set-up values such as the delay, the standby time and the logo brightness are
  in the device panel,
- the output level fader (0–120 dB SPL in 0.5 dB steps) with its value below,
- input meters for channels A and B with clip lamps; the KH 750 also shows its output meters A, B
  and Sub, captioned "Out". A thin line marks each meter's peak of the last 1.5 seconds, and the
  number under the channel shows it in whole dB ("–" below the meter range). Once a channel has
  clipped, its lamp turns into the number of clips since the last reset (from 100 on "99+");
  pointing at it shows the time of the last one, a click opens the clip list,
- the response time, and by default the mutes as one bar (red while muted; on the KH 750
  **Mute** and, for its outputs A and B, **A** and **B**), below it **Ident.** (identify) and
  **EQ** as small round buttons; **EQ** opens the speaker's EQ window once the speaker has
  reported its model. On the KH 120 II and on the read-only models also **Auto standby** (greyed
  out where it cannot be changed), on the KH 750 its **Temperature**. The faders of all strips,
  the group and master strips included, start on one line, unless a fader was moved up,
- **Details** at the foot, which opens the device panel.

What a strip shows besides its name, LEDs, fader, meters and message is set per model, for every
speaker of that model at once. With **Same layout for every speaker of a model** off in
**Settings** → **Desk**, each speaker keeps its own strip and compact buttons instead: they start as its
model's, and **Default** takes the speaker back to its model's layout. Switched on again, every
speaker shows its model's layout; the own ones are kept for the next time.

- Right-click a knob or button on a strip to **Hide** it, **Swap for…** another setting, or move it
  up or down (past the fader too). Right-click a row in the device panel to put it on the strip
  (**Add to strip**) or take it off.
- The fader and its meters move as one unit: right-click them to move them up or down past one
  element, or drag them while you customize the strips. A fader moved up stands where you put it,
  no longer level with the other faders.
- The pen in the toolbar (**Customize strips**) switches every strip into edit mode: six dots before
  each element show what can be dragged, **+ Add** adds an element, dragging one with the left
  button moves it (also across the fader; while you drag, the strip already shows it where it would
  land, faded, and the others make room; it goes to strips of the same model only, with own layouts
  to its own strip only; the note under the strip says which), right-click hides it, and **Default**
  brings back the model's default strip. The controls write nothing while you edit; the pen again
  (**Done**) ends it.
- Any number, switch, choice or read-only value of the device panel can go on a strip; the
  device name and lists such as the input mix stay in the panel.

On the KH 120 II the input meters are captioned with the rear input switch (Analog, AES3 L,
AES3 R, Mono), and a dot marks the channels the speaker plays. That channel A is the left AES3
channel is assumed, not measured.

At the first start, and whenever no window size is saved for the mode (desk or compact), the
window is made as large as the desk or the compact rows need and grows with them (a speaker
added, a strip that widens once its model is known) until you size it yourself; from then on the
app keeps the size you chose. A window you only moved reopens where you left it and goes on
growing with the desk.

The toolbar shows, after a small symbol, the average response time of the connected speakers. So
that it fits, the desk's window is at least 660 pixels wide at 100 % scaling; the compact window
can be narrower.

After the first clip the toolbar also shows a warning sign with the number of clips of all speakers
(for example **3 Clips**), in the desk and in the compact mode. It opens the **clip list**, a
window of its own: every clip since the app started or since **Reset all**, newest first, with its
time, the speaker and the channel ("Input A", "Output Sub"). The list keeps the newest 500 clips of
each speaker; the counts go on beyond them. The app reads the clip lamps up to ten times a second,
so a very short clip between two readings can be missed. **Settings** → **Desk** → **Count clips**
switches counting off; switched on again, it starts from zero.

### The plain design

**Settings** → **Appearance** → **Design** switches the desk and the compact mode from **Classic**
to **Plain**: quieter colours and less room for the same controls. Speakers, groups, strip layouts
and your own colours stay as they are, and the window is fitted to its content again. In the plain
design:

- one dot beside the name stands for the four LEDs; it shows the most pressing state, and pointing
  at it names them all. A device warning and LOCAL also stand in words at the foot of the strip,
- the values that are only shown (the current input, the standby countdown, the temperature) and
  the response time stand in one line under the name; the symbol at the end of the name's line
  opens the device panel,
- the **EQ** button shows the speaker's EQ as a small curve, on the KH 750 that of its own woofer
  without the crossovers,
- a group has no strip of its own but a head over its members, with its name (which opens the
  groups window), fader, value and mute. What the group links is set in the groups window. A group
  with one speaker on the desk has no fader there,
- the compact mode shows a group's row and below it a row for each of its speakers,
- the master, if it is shown, has a **Dim** button (as Ctrl+D).

![The desk in the plain design: two KH 120 II and two KH 750, a group's head over each pair, and the master with Dim](docs/images/desk-plain.png)

![The compact mode in the plain design: each group's row with its speakers below, and the master](docs/images/compact-plain.png)

*The plain design with simulated speakers.*

### Faders and knobs

- **Fader**: grab it anywhere and drag; it moves with the pointer and never jumps to it. Shift
  makes it ten times finer, and the mouse wheel moves 0.5 dB per notch. A double-click on the value
  below it lets you type one. While you drag, the value stands beside the fader.
- **Knobs**: turn them by moving the pointer around the knob (clockwise is more; one and a half
  turns cover the whole range), with Shift for fine steps, or with the mouse wheel. A double-click
  lets you type a value (the delay in ms, or in meters, see below). While a knob moves, its value
  stands beside it.
- Values are written once: when you let go (only if the value changed), when the wheel stops, or
  when you press Enter. Escape cancels a drag or a typed value.

### Device panel

Click a speaker's name or **Details** under its strip. The panel opens in a window of its own,
one per speaker, where the last panel was left (the first time over the middle of the main
window, above the taskbar; a further open panel a little offset),
which you can move anywhere, also beside the main window or onto another screen;
opening it again brings it to the front. Its header shows name, model, firmware and the masked
serial number; below it, tabs sort every setting the catalog knows for that model:

- **Overview**: strip colour, the device name to change, **EQ** and presets, and apart below
  them **Remove**,
- **Group**: which group the speaker is in and **Manage groups…**; while it is in one, also that
  group's settings (as in the groups window, without deleting) and **Apply to group** for each
  linked setting,
- **Outputs**: one column per output, side by side (on the KH 750 its own woofer, then A and B),
- **Inputs**: the input settings and what the rear panel reports,
- **Standby**: standby time, level and the countdown,
- **Device**: the name (changed on **Overview**), identify, the device's own facts, **All
  values…** and **Full scan**, the history of the last two hours and the number of clips with
  **Reset** for this speaker.

A tab without anything for that model is left out. The panel opens on **Overview**; another tab
stays while it is open. In each topic what can be set comes before what is only shown.
Settings the model may write get a control; the rest are shown greyed. Escape or the window's
close button closes it. It stays open while the speaker cannot be reached, with the values it
last read; nothing can be written then.

![The device panel of a KH 750 on the Outputs tab: the woofer's output and outputs A and B side by side](docs/images/panel-outputs.png)

![The device panel of a KH 750 on the Inputs tab: the input interface and the rear panel switches](docs/images/panel-inputs.png)

Each output also has **Input mix**, one field per input (Input A, Input B, −100 to 0 dB): how
much of each input that output plays. By default the KH 750 plays input A on output A, input B
on output B and both on its own woofer. **Mute persist** is the speaker's own setting of that
name; what it does has not been measured.

The **Outputs** tab has a switch **View: Columns | Signal path**. The choice is kept for the
next start and holds for every speaker; **Columns** is the tab as described above.

![The Outputs tab of a KH 750 as a signal path: inputs A and B on the left, lines to the three outputs, and the stages in front of each](docs/images/panel-signal-path.png)

**Signal path** shows:

- inputs A and B on the left with their source and level, the outputs on the right with their
  level setting in dB SPL (or **muted**), below it **Phase inverted** while the phase is inverted,
  and, where the speaker reports one, their meter: on the KH 750 outputs A, B and **Subwoofer**
  (its own woofer), on other models one **Output**,
- a line for every input an output plays; one turned down carries its dB, one that is off has no
  line; while the speaker has not reported an output's mix, its Σ shows **?**,
- in front of each output a Σ where its inputs meet, and then its stages:
  - on the KH 750 in the order of Neumann's block diagram: on A and B **EQ**, **Phase**, **FIR**,
    **Delay**, **Level**; on the woofer **EQ**, **Phase**, **Low cut**, **Delay**, **Level**,
    **Phase inversion**, **Limiter**. The level of A and B is greyed: the block diagram does not show
    where it sits.
  - on other models what the speaker has (**EQ**, **Delay**, **Level**, **Phase inversion**), all
    greyed: no block diagram is known for them, so their order is not documented.

  **Phase inversion** is filled in the accent colour while the phase is inverted.

Pointing at a mark or a line shows its value and what it is. Clicking:

- an output box, **Delay**, **Level** or (on monitors) **Phase inversion** opens that output's settings
  next to it: level, each input on or off and its share, delay, mute and, on monitors, phase
  inversion; an input box opens where that input goes,
- **EQ** opens the EQ window on that output's EQ 2,
- a line opens, on the KH 750, the crossover of that input on that output, on other models the
  output's settings,
- **Limiter** (KH 750) switches to the **Device** tab with the temperature.

While the EQ window has an EQ preset or an imported filter file open, it stays on that EQ; a click
in the picture only brings the window to the front.

On the KH 750, **Phase**, **Low cut** and **Phase inversion** are controls on the back of the speaker
and cannot be set over the network; **FIR** has no setting the app knows. Changes made in the
picture are the same writes as in the columns: they are checked the same way, can be undone, and
the level and mute of the speaker's own output follow a group's linked settings. On models the
app only reads, the settings are shown greyed.

**All values…** opens a window of its own (Escape closes it) that lists every value the speaker
reports in its own schema, with a path
filter and copy buttons, including paths the catalog does not know yet. **Full scan** reads the
same and writes it next to the executable as `scan-<model>-<firmware>-<date>-<time>.json` and
`.txt`, with what the app knows about each path; serial number, MAC address, the speaker's name
and any network address are left out. It is meant for collecting what other models report.

**Save as preset…** keeps chosen settings of the speaker under a name (all writable settings are
offered, the name unchecked). **Load preset…** compares each setting the preset would change, as
it is **Now** and as it would be written, and writes it as one history entry; settings this model
may not write are listed as skipped. Both dialogs open in a window of their own in front of the
panel. A preset belongs to its model: saving under a name this model already has replaces that
preset, and the dialog says so (**Replace**). **Delete** in the load dialog asks before the preset
goes.

**Trend (2 h)** on the **Device** tab shows what happened in this session, at most the last two
hours. On models with a temperature (KH 750) a line shows it, with its highest and lowest value
at the left and the current one at its end in °C. For every model the **State** band shows in
green the times the speaker was reachable, in red the times it reported a warning, in the faded
accent colour the times it was probably in standby, and in grey the times it could not be
reached; where the band is empty, nothing was recorded yet. Pointing at the band shows the time and,
during a warning, the speaker's own text for it. Below, **Events** lists them, newest first, with their
time and how long they lasted. A speaker in standby does not answer, so the app takes a gap for
standby only when the speaker's standby countdown counted down to its last minute just before;
any other gap counts as unreachable.

To remove a speaker, press **Remove** in its panel and confirm. The speaker is no
longer remembered, and it also leaves its group and its place in the order; its strip colour
and its own layouts are forgotten.

### Groups and master

- **Groups** in the toolbar opens the groups window: the groups on the left, **+ Group** below
  them, and the chosen group's settings on the right: name, strip colour, **Show group strip**,
  what it links (**Linked**), the speakers it has, and **Delete group**, which asks first. A
  change counts at once; an emptied name keeps the one the group had. A speaker also joins a
  group on the **Group** tab of its device panel. A speaker is in one group at most: checking
  one of another group moves it. Members are framed in the group's colour and followed by a
  group strip.
- The group fader moves every member by the same amount, each within its own range. With the
  loudest member at its maximum, the others still follow. **Mute** on the group strip mutes them
  all.
- **Linked** (on the group strip, in the groups window or on the panel's **Group** tab) links
  level, mute, auto standby or input interface: a change on one member goes to the others whose
  model may write it. Members that are not
  connected are left out. **Apply to group** in the panel copies a linked
  value to the other members.
- The group's name or **Details** at the foot of the group strip open the groups window on that
  group; right-click the group strip for **Delete group…**, which asks there first.
- **Show group strip** (on by default): switched off, the group strip leaves the desk; the
  members stay grouped and linked, and in the compact mode each gets its own row instead of the
  group's. Right-click a member's name for **Edit group "…"…**, which opens the groups window on
  its group, also while the group strip is off.
- **Strip colour** in the group's settings keeps the group's colour (**Default**), takes it off
  (**None**) or sets one of your own (**Own**), chosen on a colour wheel as in the settings. In a
  speaker's panel it follows the group
  (**As the group**), takes it off or sets the speaker's own; a strip without colour has no
  coloured frame.
- The master strip at the end (shown with **Show master strip** in **Settings** → **Desk**) moves and mutes
  all connected speakers the same way.

Drag a strip by the dots before its name to reorder: the other strips of its group (or the
ungrouped ones) make room where it would land, and the order is remembered when you let go. Escape
cancels.

### Compact mode

**Compact** in the toolbar (or Ctrl+K) switches to a compact window and back. It has one row per
ungrouped speaker and per group, each with LEDs (a group: its colour), the name, a lying level
fader with its value and the loudest input as a small meter, and a master row at the bottom (with
**Show master strip**). A speaker's row is framed in its own strip colour, if it has one, and has,
by default, **Mute**, **EQ** and **Details** (the device panel); a group or the master row has
**Mute**. A group row moves its members like the group strip; right-click it for **Delete
group…**. A **!** stands
for a speaker's message (on a group or the master row, a member's), which shows on hover.

Right-click a button of a speaker's row to hide it, move it left or right, add another (a switch
such as **Ident.**, **Mute A**/**Mute B** or auto standby, or EQ and Details again) or go back to
**Default**; right-click elsewhere in the row to add one when none is left. The buttons are chosen
per model (or per speaker), like the strips.

The compact window keeps its own size and position and scrolls sideways when it is narrower than
its rows. Scanning and adding speakers or groups stay on the desk.

### EQ

**EQ** on a speaker's strip, its compact row or in its device panel opens its EQ in a window of
its own (one per speaker; it can be moved to another screen). On the KH 750 choose the output
first (Subwoofer for its own woofer, Output A and Output B for its two output sockets); then each
EQ of that output has a tab: "EQ 2", "EQ 3", and on the KH 750 the crossovers of input A and
input B ("Crossover A", "Crossover B").

![The EQ window of a KH 750: the curves of EQ 2, EQ 3 and the crossovers with their sum, and the band table](docs/images/eq.png)

- The graph shows every EQ of the output as its own curve and their sum as a thicker line, from
  10 Hz to 24 kHz, and at least ±12 dB, more where the bands need it. The KH 750's crossovers lie
  one per input, so it shows a sum per input (input B dashed). The curves are computed from the
  settings, not measured, as the speakers' digital filters at 48 kHz (checked against measurements
  of every filter type). Each band has two levels: **Level** lifts or lowers every frequency while
  the band is on, **Boost** is the height of its filter (the peak or shelf); at the band's frequency
  both add up. For a shelving filter the speakers' **Q** is its slope (1 is the steepest without
  overshoot), as measured.
- Each band of the chosen EQ that is on is a point in its band's colour with its number inside;
  bands that are off have none and are switched on in the table. Drag a point to change
  frequency and boost, turn the mouse wheel over it to change Q. Level is changed in the table
  only, so a drag never moves the whole spectrum.
- A point stands at its band's own height; the curves add every band up, so a point can lie
  above or below them. Each band's own curve is drawn thin in its colour, the chosen band's
  stronger with its area to 0 dB.
- The table below lists every band with on/off, type, frequency, Q, level and boost; bands that do
  not fit below each other continue in a column to the right while the window is wide enough,
  else the table scrolls. Numbers take a comma or a point, and a value outside the allowed range
  is refused with the reason.
- A change is written when the gesture ends, and only for that one band, so the other bands
  stay as they are. Every change appears in the history and can be undone.
- **Make flat** sets level and boost of every band of the chosen EQ to 0 dB, after a question;
  frequency, Q, type and on/off stay. It is one history entry. On the crossovers it is offered
  only with **Protect crossovers** off (see below): flattening them removes the subwoofer's low
  pass.
- **Reset** switches every band of the chosen EQ off and sets it back to PARAMETRIC, 100 Hz,
  Q 0.7, level and boost 0 dB, after a question. The bands are switched off first; it is one
  history entry.
- **Undo** in the window takes back the speaker's newest EQ change, also with Ctrl+Z while the
  window is in front; the line beside it says which change that is. When the values changed
  since, the window asks first.
- **Compare with** lists the other speakers with the same output; a checked one shows the sum of
  its EQs there as a dashed line.
- **Save as EQ preset…** keeps all bands of the chosen EQ under a name; **Load EQ preset…** offers
  the presets with the same number of bands, compares each band's value that changes, now and as
  written, and writes them as one history entry. Writing several settings of a band one after
  another can pass a short level jump. A name already used by a preset of the same band count is replaced after the dialog says
  so; deleting asks first.
- **Import…** reads the filter lines of an Equalizer APO `config.txt` or of a filter file Room EQ
  Wizard exported for its "Generic" equaliser (`Filter 1: ON PK Fc 100 Hz Gain -3.0 dB Q 1.41`).
  A filter with a number goes to that band, one without to the next band; bands the file does not
  name are switched off; empty slots (`None`) are passed over. The file's `Gain` becomes the band's
  boost. Taken over: peaking (`PK`, `PEQ`, `Modal`), low and high pass with Q (`LP`/`LPQ`/`LP Q`,
  `HP`/`HPQ`/`HP Q`), first-order low and high pass (`LP1`, `HP1`), notch (`NO`), all pass (`AP`,
  REW's `All pass`) and shelving filters (`LS`, `LSC`, `LS Q`, and the same with `HS`); `BW Oct`
  instead of Q is converted. A shelf's Q in these files is the usual (cookbook) Q, the speakers'
  shelf Q is its slope, so it is converted; a plain `LS`/`HS` is taken as REW defines it (slope 1),
  and so is a plain `LP` or `HP` without Q (Q 0.707, both read from what REW stores). Refused:
  shelves by slope in dB or by corner frequency (`LSC 10.8 dB`, `LS 6dB`), band pass (`BP`: the
  speakers' band pass peaks at its Q, APO's at 0 dB), other types, any
  other missing Q, a Q or bandwidth that gives no Q above 0, filters for more than one channel,
  output device or processing stage or under a condition (`Channel:`, `Device:` or `Stage:` twice
  or after filters, `If:`), more filters than the EQ has bands and values the speaker would
  refuse: then nothing is written. `Preamp` and other APO
  commands are not taken over; the preview names them. The preview shows which bands change
  before **Write** sends them as one history entry.
- **Export…** saves the chosen EQ as Equalizer APO filter lines, numbered by band; shelves as
  `LSC`/`HSC` with their Q converted back. Bands that are off, a band's flat level, the 6 dB
  filters, band passes, inversion and shelves too steep for their height have no APO line; they
  are written as comments and listed after saving.
  Room EQ Wizard cannot load text filter files.
- With **Protect crossovers** on in **Settings** → **Desk** (off by default), the crossovers get no **Make
  flat**, no **Reset**, no EQ presets and no **Import…**. Without it they do, with a warning that
  the output then plays unfiltered.

### Keyboard shortcuts

In the main window:

| Keys | What they do |
|------|--------------|
| Ctrl+↑ / Ctrl+↓ | Every speaker 1 dB louder / quieter, as the master fader moves them |
| Ctrl+M | Mute every speaker; again: unmute them (all were muted) |
| Ctrl+D | Dim: every speaker 20 dB quieter; again (or **Dim** in the toolbar): each back to its level before, a speaker not reached then once it is back |
| Ctrl+K | Compact mode on and off |
| Ctrl+Z | Take back the newest write |

While a text or number field is being edited, it keeps its keys. On Windows, with **Shortcuts
from other programs too** in **Settings** → **System** (off by default), Ctrl+Shift+Alt with the same keys (↑, ↓, M, D)
works while another program is in front; a key another program already holds is left out (the
log says which). Shift is part of it because Windows takes AltGr for Ctrl+Alt: AltGr+M (µ) would
otherwise mute every speaker. Linux has no shortcuts from other programs: Wayland gives no program
the keys pressed in another one.

For screen readers each strip and each compact row is a group named after its speaker or group
("Strip: KH750 Links"), so its controls are told from the same ones on the other strips; the
field a knob opens and the type choice of each EQ band carry names too.

### History and undo

**History** in the toolbar lists the settings the app wrote in this session (the newest 500),
newest first, with the time, the speaker, the setting and the value before and after. A group or
master move is one entry. **Undo** writes the values before again; Ctrl+Z does the same for the
newest entry (not while you type in a value field; in an EQ window, for that speaker's newest EQ
change). An undo is itself an entry, so it can be undone too.

When a value changed since it was written (in another app or on the speaker), the app lists the
changes and asks before writing the old value back. A speaker that is not connected is left out,
and its change can be undone later. The history starts empty at every start; identify is not
recorded.

### Settings

**Settings** opens a window of its own (Escape or the window's close button close
it). Its settings stand in tabs:

**Appearance**

- the design: classic or plain (see [The plain design](#the-plain-design)),
- the theme: like Windows (on Linux: like the system), light or dark,
- the language: like Windows (on Linux: like the system), German or English. It changes at once. German shows a decimal
  comma; typed values take a comma or a point.
- the button labels of the strips, the compact rows and the toolbar: text, text and symbols (the
  default), or symbols only (pointing at a button then shows its word). Where the window is too
  narrow for the words, the toolbar's left buttons show their symbols only, and if that is not
  enough, the right ones too.

**Colours** — each colour is a swatch; a click opens a colour wheel with a brightness slider and
a field for a hex code such as `#a3a0d8` below it. Every section has a button that brings its
built-in colours back.

- the accent colour of faders, knobs, selected entries and active controls, for both themes. The
  text on it turns dark or light so it stays readable; **Default colour** brings the blue back,
- the status colours (connected, connecting, unreachable, error), for both themes,
- the base colours (background, cards, borders, buttons and fields, inputs and tracks, under the
  pointer, text, dimmed text), each for the light and the dark theme,
- the six group colours that new groups get in turn; a group with one of them changes with it, a
  group with a colour of its own does not.

**Desk**

- the lowest level the meters show: −120 to −30 dB in 10 dB steps,
- whether delays are shown and typed in milliseconds or in meters, as the distance sound travels
  in that time (343 m/s, at 20 °C); the speakers still get samples,
- whether response times are shown,
- whether clips are counted (on by default; see [The desk](#the-desk)),
- whether the master strip (and its row in the compact mode) is shown (off by default),
- whether every speaker of a model has the same strip and compact layout (on by default; see
  [The desk](#the-desk)),
- whether the EQ crossovers are protected (off by default).

**EQ display**

- own curves of all bands, or only of the chosen band and the one under the pointer,
- the colour of each band number and of each EQ curve (**Default colours** resets them).

**System** (shown when it has something to set)

- on Windows, whether the desk shows a strip with the Windows volume, and of which playback device (Windows'
  default device or a chosen one): a fader in percent, mute and a peak meter per channel, named
  after its speaker position (L, R, C, LFE, BL, BR, SL, SR …) as the device's format gives it. It
  sets Windows' own volume, like the volume slider in the taskbar. The strip also shows before
  any speaker is added.
- on Windows, whether the keyboard shortcuts work from other programs too, with Ctrl+Shift+Alt
  (off by default; see [Keyboard shortcuts](#keyboard-shortcuts)),
- whether the log is detailed (**Detailed log**, off by default): `neumann-control.log` then also
  holds every write with its path and value (texts such as names left out), every failed request,
  where windows open and every ten seconds how many frames the window drew, how long they took,
  how much CPU the app used and what asked for the frames most, for troubleshooting,
- on Linux, an entry in the application menu (**Add to the application menu**). Under Wayland the
  window shows the app's icon only with this entry. It is written to your home folder (see
  [Files and privacy](#files-and-privacy)) and starts the app from where it is now; after moving
  the app's folder, **Update the entry**. **Remove from the application menu** deletes it again.
  The icon shows from the next start.

### Help and updates

**?** in the toolbar opens the **Manual** (the file next to the executable, in your browser), the
[**Wiki**](https://github.com/Varitras/Neumann-Control/wiki) with the SSC protocol reference and
the speakers' measured behaviour, and **About Neumann Control**: version, licence and a link to
the project page. **Check for updates** there asks GitHub once for the newest release,
pre-releases included, and, if it is newer, links to its page; the app does not download or
install anything itself.

### Control mode

The app shows the control mode (NETWORK or LOCAL), which the CONTROL switch on the back of the
speaker sets; it cannot be changed over the network. In LOCAL the speaker refuses every write, and
the strip says so.

A speaker that stops answering is shown as unreachable and tried again 10 seconds after each
attempt; an attempt can take a few seconds more for each network adapter of the computer.

## How writes stay safe

When the app writes to a speaker:

- A value is written at the end of a gesture, never while you drag.
- A click on a fader without moving it writes nothing.
- A typed value outside the allowed range is refused with the reason; it is never cut to the
  range's end.
- The mouse wheel belongs to the control under the pointer where you started turning it. Turning
  it over a gap scrolls the panel; a knob that scrolls under the pointer is not changed.
- A wheel step on a control that has meanwhile disappeared (panel closed, mode switched) is
  dropped.
- A value the speaker reports outside its range is shown as it is and never written back.
- Models whose behaviour is unknown are read-only (see [Supported models](#supported-models)).

## Supported models

| Model | Read | Write |
|-------|------|-------|
| KH 120 II | yes | yes |
| KH 750 | yes | yes, except auto standby (see [Known limits](#known-limits)) |
| Other models in the catalog (for example KH 80, KH 150) | yes | no |

The catalog is [`crates/core/src/paths.toml`](crates/core/src/paths.toml). A product that is not
listed there for a path is read-only, so models whose behaviour is unknown never receive a write.
Settings that only exist on some models (subwoofer outputs, logo brightness) appear only for those
models.

To bring another model to writing, its reported values are needed: on the **Device** tab of its
device panel press **Full scan** and attach both files to a
[new-model issue](https://github.com/Varitras/Neumann-Control/issues/new?template=new-model.yml).
They hold no serial number, MAC address, name or network address.

## Files and privacy

The app talks to the speakers on the local network. It goes to the internet only when you click
**Check for updates**: then it asks `api.github.com` for the list of this project's releases,
with the app's name and version as its user agent.

The app is portable and writes only next to the executable, apart from an EQ **Export…** to the
place you choose and, on Linux, the application menu entry when you add it in **Settings** →
**System**: `io.github.varitras.NeumannControl.desktop` in `~/.local/share/applications` and the
icon of the same name (`.png`) in `~/.local/share/icons/hicolor/512x512/apps` (below
`$XDG_DATA_HOME` instead of `~/.local/share` if that is set). The app never changes an entry of
that name it did not write.

| File | Content |
|------|---------|
| `settings.json` | Remembered speakers (address, port, serial, and the name and model each last reported, shown while it is off), groups and the strip order, the window position, size and whether it was maximized for the desk and the compact mode and for the device panel, the EQ window, **All values**, **Settings**, the groups window and the preset dialogs (one place per kind of window, for every speaker), the choices from **Settings**, each model's strip layout and compact buttons (and each speaker's own, with own layouts), the strip colours, and the presets |
| `scan-*.json`, `scan-*.txt` | Written by **Full scan**, without serial number, MAC address, name or network addresses |
| `neumann-control.log` | Log of the current run, replaced at each start; more detailed with **Detailed log** in **Settings** → **System** |
| `neumann-control.lock` | Empty; marks the folder as in use while the app runs. If it cannot be made (a read-only folder, or a folder of that name in the way), the app still shows the speakers but writes neither log nor settings |

Speaker addresses and serial numbers are masked in the log and in the interface. An unreadable or
malformed `settings.json` is renamed to `settings.json.bad` (`.bad.1`, `.bad.2` … when that name is
taken) and replaced by defaults. If only some values in it are not understood, or it holds values of
a newer version (for example after going back to an older one), those values fall back to their
defaults, the rest is kept, and a copy of the file is kept as `settings.json.bad`. In both cases
**Protect crossovers** is switched on if its setting could not be read. A settings file
that can be neither read nor moved aside (held open by another program) is not written over: the app
says so and saves nothing in that run. The toolbar tells you whenever one of these happened at the
start.

## Known limits

- SSC has no authentication. Anyone on the network segment can read and change the settings of
  every speaker; use the app only on a network you trust.
- A speaker in standby does not answer on the network, so it looks the same as a speaker that is
  switched off ("unreachable (off or standby)"). The history in the device panel tells standby
  from unreachable only by the standby countdown, so it says "probably".
- The times in the device panel's history and in the clip list are worked out from the clock as
  it is now. Near a change to or from daylight saving time they can be an hour off, and on Linux
  times from before the computer slept move by as long as it slept.
- A speaker accepts only a few TCP connections at a time (about four). With more clients connected
  (vendor app, home automation), it can look unreachable as well.
- On the KH 750, auto standby is shown but not written: it follows the AUTO STANDBY switch on the
  back, and the speaker refuses writes to it.
- What **Mute persist** does is not known yet; the app only shows and writes the speaker's own
  setting.
- Models other than the KH 120 II and the KH 750 are read-only. If you have one, please
  [open an issue](https://github.com/Varitras/Neumann-Control/issues/new?template=new-model.yml)
  with its **Full scan** (see [Supported models](#supported-models)).
- Only IPv6 is supported; IPv4 is not. Link-local addresses are preferred; a global address is
  used only when a speaker announces no link-local one.
- On Linux there is no strip with the system volume and no shortcuts from other programs, and
  only x86_64 is built. Under Wayland the app learns no window positions: it keeps the windows'
  sizes, and the desktop decides where they open. macOS is not supported.

## Building from source

Needs Rust 1.95 or newer, on Windows also the Windows SDK (its resource compiler embeds the app
icon).

```powershell
cargo build --release --locked -p neumann-control-app
```

The executable is `target\release\neumann-control.exe` (on Linux `target/release/neumann-control`).

`check.ps1` runs the quality gates: guards against format widths taken at run time and stray
carriage returns, a test of `release-notes.ps1`, format, licence check, `cargo audit`, clippy and
the tests, those of the changed library copy in `vendor` too.
It needs `cargo-audit` and `cargo-about`. `build-release.ps1` runs them on a clean working tree,
raises the patch version in the file `VERSION` and commits that alone (`-KeepVersion` builds the
version as it is), and writes `release\neumann-control-<version>\` (on Linux
`release/neumann-control-<version>-linux-x86_64/`; or `-OutputRoot <folder>`) with the executable, the manual, `LICENSE`, `THIRD-PARTY-LICENSES.html` and `SHA256SUMS`. On Windows
it stops when the executable needs a DLL that is not part of Windows (`check-imports.ps1`), on Linux
when it needs a glibc newer than 2.39, as one built on a newer system does.
The manual is this README as one HTML file with its pictures embedded, made by `crates/manual`:

```powershell
cargo run -p neumann-control-manual -- README.md neumann-control-manual.html
```

A release is a tag `v<version>` on `main` whose version matches the file `VERSION` and has its own
section in `CHANGELOG.md`. Pushing the tag starts `.github/workflows/release.yml`: on clean
Windows and Linux runners it runs `build-release.ps1 -KeepVersion` (the scripts run in PowerShell 7
on Linux too) and drafts a GitHub release with the Windows folder as a ZIP, the Linux folder as a
`.tar.gz`, a `SHA256SUMS` of both and that CHANGELOG section as its text, marked as a prerelease
below 1.0; the draft is published by hand, a test version from 1.0 on with that mark set by hand
too. CI runs `check.ps1` and builds
the executable on Windows and on Linux, on Windows with the same DLL check.

Mutation testing uses `cargo-mutants` and `cargo-nextest` with the settings in
`.cargo/mutants.toml` (simulator, drawing code, the manual's command line and the calls into
Windows' browser and network left out) and the `mutants` profile in
`.config/nextest.toml`, which ends a run at the first failing test:

```powershell
$env:NEXTEST_PROFILE = 'mutants'
cargo mutants --workspace -j 4                    # everything, about four hours
cargo mutants --workspace -j 4 --in-diff <patch>  # the lines a change touched
```

More than four jobs did not make it faster, even on a machine with many more cores.

The workspace has four crates: `crates/core` (the SSC client, discovery, the path catalog,
settings and a speaker simulator for the tests), `crates/app` (the window), `crates/software-render`
(drawing on the processor where Windows has no graphics card) and `crates/manual` (the manual
generator, not part of the app).
`vendor/egui-wgpu` is a copy of that library with a change of ours, see
[`vendor/README.md`](vendor/README.md).

## Licence

MIT, see [`LICENSE`](LICENSE). The licences of the bundled dependencies are in
`THIRD-PARTY-LICENSES.html`; the Inter font is under the SIL Open Font License, the button
symbols come from Tabler Icons (MIT).
