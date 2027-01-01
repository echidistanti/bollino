#!/usr/bin/env bash
# Opens Bollino on a virtual screen with some made-up music, uses it with mouse and keyboard and takes pictures.
# look.sh <program> <folder for the pictures>
set -uo pipefail
bin="$1"; out="$2"; mkdir -p "$out"
export BOLLINO_HOME=/tmp/bollino-home XDG_CURRENT_DESKTOP=XFCE
W=1280; H=800
# The window has 20 pixels of shadow around it.
off=20
Xvfb :99 -screen 0 1700x1000x24 -nolisten tcp &
export DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1
sleep 2
dbus-launch xfwm4 --compositor=on --vblank=off > "$out/wm.txt" 2>&1 &
sleep 3

music() {
  rm -rf /tmp/Musica; mkdir -p /tmp/Musica/Vivaldi /tmp/Musica/Satie
  local n=0 t
  ffmpeg -v error -y -f lavfi -i color=0x2F5D50:s=600x600 -frames:v 1 /tmp/cover.png
  while IFS='|' read -r t s; do
    n=$((n + 1))
    ffmpeg -v error -y -f lavfi -i anullsrc=r=8000:cl=mono -i /tmp/cover.png -t "$s" -map 0 -map 1 -c:a flac -c:v copy \
      -disposition:v attached_pic -metadata title="$t" -metadata artist="Antonio Vivaldi" \
      -metadata album="Le quattro stagioni" -metadata album_artist="Antonio Vivaldi" -metadata date=1725 \
      -metadata track="$n/6" -metadata disc=1 -metadata genre=Classica -metadata composer="Antonio Vivaldi" \
      "/tmp/Musica/Vivaldi/$(printf %02d $n) brano.flac" < /dev/null
  done <<< $'Primavera: Allegro|211\nPrimavera: Largo|158\nPrimavera: Allegro|247\nEstate: Allegro non molto|329\nEstate: Adagio|134\nEstate: Presto|171'
  for n in 1 2 3; do
    ffmpeg -v error -y -f lavfi -i anullsrc=r=8000:cl=mono -t 5 -b:a 8k -metadata title="gymnopédie n. $n" \
      -metadata artist="Erik Satie" "/tmp/Musica/Satie/gymnopedie_$n.mp3"
  done
  ffmpeg -v error -y -f lavfi -i anullsrc=r=8000:cl=mono -t 3 -b:a 8k -map_metadata -1 "/tmp/Musica/Satie/traccia sconosciuta.mp3"
  # (root reads it as writable, the runner does not)
  chmod a-w /tmp/Musica/Satie/gymnopedie_3.mp3
  echo no > /tmp/Musica/Satie/rotto.mp3
}

win=
pos() { xdotool mousemove $(($1 + off)) $(($2 + off)); }
shot() { sleep 0.7; import -window root -crop "${W}x${H}+$off+$off" +repage "$out/$1.png"; }
calm() { pos 800 700; }
click() { pos "$1" "$2"; sleep 0.3; xdotool click "${3:-1}"; sleep 0.5; }
key() { xdotool key --delay 80 "$@"; sleep 0.6; }
typing() { xdotool type --delay 30 "$1"; sleep 0.4; }
start() {
  export BOLLINO_APPEARANCE="$1" LANG="$2"; shift 2
  RUST_LOG=warn "$bin" "$@" >> "$out/log.txt" 2>&1 &
  sleep 8
  pgrep -x bollino > /dev/null || { echo "Bollino did not start" >&2; tail -40 "$out/log.txt"; exit 1; }
  win=$(xdotool search --name '^Bollino$' | tail -1)
  xdotool windowmove "$win" 0 0; xdotool windowfocus "$win"; sleep 1
}
stop() { key ctrl+q; sleep 1; pgrep -x bollino && { echo "still running after Quit" >> "$out/log.txt"; pkill -x bollino; }; sleep 0.5; }

rm -rf "$BOLLINO_HOME"; music
ffmpeg -v error -y -f lavfi -i testsrc=s=500x500 -frames:v 1 /tmp/front.png
python3 "$(dirname "$0")/fake_musicbrainz.py" 8765 /tmp/front.png &
fake=$!
export BOLLINO_MUSICBRAINZ=http://127.0.0.1:8765 BOLLINO_COVERS=http://127.0.0.1:8765 BOLLINO_DEEZER=http://127.0.0.1:8765
start light it_IT.UTF-8
calm; shot 01-empty
stop
start light it_IT.UTF-8 /tmp/Musica
calm; shot 02-list
# Sorting: a click on the name of the column, on the empty part of its header, and at its very edge.
click 572 132; calm; shot 02-sort-name; click 660 132; calm; shot 02-sort-empty; click 555 118; calm; shot 02-sort-back
click 600 438; xdotool keydown shift; click 600 506; xdotool keyup shift; calm; shot 03-picked
click 122 17; shot 04-menu; key Escape
click 242 17; shot 05-menu-view; key Escape
click 600 472 3; shot 06-context; key Escape
click 600 336; sleep 1; click 150 184; key ctrl+a; typing "Titolo nuovo"; key Return; sleep 1.5; calm; shot 07-saved
ffprobe -v error -show_entries format_tags /tmp/Musica/Vivaldi/01* > "$out/tags.txt" 2>&1
click 800 700; key ctrl+z; sleep 1.5; calm; shot 08-undone
ffprobe -v error -show_entries format_tags /tmp/Musica/Vivaldi/01* >> "$out/tags.txt" 2>&1
key Escape; key alt+1; sleep 0.5; shot 09-rename; typing "/%nope%"; shot 10-rename-error; key Escape
key alt+2; shot 11-from-name; key Escape
key alt+3; typing "a"; shot 12-replace; key Escape
key alt+4; shot 13-case; key Escape
key alt+5; shot 14-number; key Escape
click 600 336; key alt+t; sleep 1; shot 15-extended; key Escape
key ctrl+comma; shot 16-settings; key Escape
key F1; shot 17-shortcuts; key Escape
click 600 268; key ctrl+a; shot 18-all
key alt+1; sleep 0.5; key Return; sleep 2; calm; shot 19-renamed
find /tmp/Musica -type f > "$out/files.txt"
key ctrl+z; sleep 2; shot 20-rename-undone
find /tmp/Musica -type f >> "$out/files.txt"
click 600 336; xdotool keydown shift; click 600 506; xdotool keyup shift; key ctrl+m; sleep 4; calm; shot 21-online
click 1115 703; sleep 2; calm; shot 22-online-written
key Escape
# The panel in a tall window: the fields keep their size and the cover is as wide as they are.
H=950; xdotool windowsize "$win" $((W + 2 * off)) $((H + 2 * off)); sleep 1; calm; shot 23-tall
click 600 166; calm; shot 24-tall-no-cover
# A picture from the clipboard goes on the picked song, and from its cover to another song.
xclip -selection clipboard -t image/png -i /tmp/front.png; key ctrl+v; sleep 1.5; calm; shot 25-pasted
click 140 700; key ctrl+c; click 600 200; key ctrl+v; sleep 1.5; calm; shot 26-copied
for n in 1 2 3; do echo "$n $(ffprobe -v error -show_entries stream=codec_name,width -of csv=p=0 /tmp/Musica/Satie/gymnopedie_$n.mp3 | tr '\n' ' ')"; done > "$out/covers.txt"
click 140 700; click 176 17; shot 27-menu-edit-cover; key Escape
click 140 700 3; shot 28-cover-menu; key Escape
click 600 336; key ctrl+a; sleep 1; calm; shot 29-covers-differ
key F11; sleep 2; import -window root "$out/29-full-screen.png"; key F11; sleep 1
H=800; stop
# From here on the albums come from MusicBrainz.
echo '{"source":"musicbrainz"}' > "$BOLLINO_HOME/config.json"
start dark en_US.UTF-8 /tmp/Musica
click 600 438; xdotool keydown shift; click 600 506; xdotool keyup shift; calm; shot 30-dark
key alt+1; sleep 0.5; shot 31-dark-rename; key Escape
key ctrl+m; sleep 4; shot 32-dark-online; key Escape
# A busy service is asked again: 2 seconds, then 4.
key ctrl+m; sleep 4; key ctrl+a; typing "occupato"; key Return; sleep 0.8; shot 36-busy; sleep 2; shot 36-busy-later; sleep 6; shot 37-busy-over; key Escape
key ctrl+comma; shot 38-dark-settings; key Escape
key ctrl+plus; key ctrl+plus; calm; shot 33-dark-zoom
key ctrl+plus; key ctrl+plus; key ctrl+plus; calm; shot 34-dark-more
for _ in 1 2 3 4 5; do key ctrl+plus; done; calm; shot 35-dark-double
stop

# The look chosen in the settings wins over the one of the system.
echo '{"mode":"light","accent":"green"}' > "$BOLLINO_HOME/config.json"
start dark it_IT.UTF-8 /tmp/Musica
click 600 438; key ctrl+comma; shot 39-light-green; key Escape
stop

# A big library: how long before it is all there, and how much memory it takes.
rm -rf /tmp/Grande; mkdir -p /tmp/Grande
for d in $(seq 1 200); do
  mkdir "/tmp/Grande/Album $d"
  for n in $(seq 1 100); do cp /tmp/Musica/Satie/gymnopedie_1.mp3 "/tmp/Grande/Album $d/$n.mp3"; done
done
BOLLINO_APPEARANCE=light "$bin" /tmp/Grande >> "$out/log.txt" 2>&1 &
for s in 1 2 3 4 5 6 7 8 9 10 11 12; do sleep 1; import -window root "$out/big-$s.png"; done
win=$(xdotool search --name '^Bollino$' | tail -1); xdotool windowmove "$win" 0 0; xdotool windowfocus "$win"; sleep 1
click 600 336; key ctrl+a; sleep 1; shot 40-big-all
grep -E 'VmRSS|VmHWM' "/proc/$(pgrep -x bollino)/status" > "$out/memory.txt"
key ctrl+f; typing "album 17 "; sleep 1; shot 41-big-filter
key ctrl+q; sleep 2; pkill -x bollino
kill "$fake"
exit 0
