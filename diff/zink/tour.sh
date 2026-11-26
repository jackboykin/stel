#!/bin/sh
out=$STEL_NEST_OUT
here=$(dirname "$(realpath "$0")")
(cd "$out/plasma" && GFXRECON_CAPTURE_FILE="$out/plasma.gfxr" \
  exec plasmashell > "$out/plasma.log" 2>&1) &
sleep 20
mkdir -p "$out/clients" && cd "$out/clients"
qdbus org.kde.KWin /Effects org.kde.kwin.Effects.loadedEffects > "$out/effects.txt" 2>&1
konsole > /dev/null 2>&1 &
kwrite > /dev/null 2>&1 &
dolphin > /dev/null 2>&1 &
sleep 8
sc() { qdbus org.kde.kglobalaccel /component/kwin invokeShortcut "$1" > /dev/null 2>&1; sleep "${2:-3}"; }
sc Overview 4; sc Overview
sc "Grid View" 4; sc "Grid View"
sc Expose 4; sc Expose
sc ExposeAll 4; sc ExposeAll
sc "Walk Through Windows" 2
sc view_zoom_in; sc view_zoom_in; sc view_actual_size
sc ToggleMouseClick 1; sc ToggleMouseClick 1
sc Invert; sc Invert
sc InvertWindow; sc InvertWindow
sc TrackMouse; sc TrackMouse
sc "Switch to Desktop 2" 2; sc "Switch to Desktop 1" 2
id=$(qdbus org.kde.KWin /Scripting org.kde.kwin.Scripting.loadScript "$here/tour.js" stel-tour)
qdbus org.kde.KWin /Scripting/Script"$id" org.kde.kwin.Script.run > /dev/null 2>&1
sleep 15
sc Overview 4; sc Overview
qdbus org.kde.KWin /KWin org.kde.KWin.showDebugConsole > /dev/null 2>&1
sleep 3
kill %1 2>/dev/null
pkill -P $$ 2>/dev/null
sleep 2
