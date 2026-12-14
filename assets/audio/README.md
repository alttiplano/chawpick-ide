# Audio

Sounds bundled with the app. Every file is OGG Vorbis at 48 kHz.

| Folder | What it holds | Channels | Bitrate |
|---|---|---|---|
| `ambient/` | Onboarding background music, played in a loop | Stereo | ~128 kbps |
| `previews/` | Voice samples of 2 to 5 s | Mono | ~64 kbps |
| `notifications/` | IDE sounds | Mono or stereo | ~96 kbps |
| `phrases/<language>/` | Recorded spoken lines, one folder per language (`en`, `es`, `zh-CN`) | Mono | ~64 kbps |

## Preparing a file

- Leave out silence and fades at the start and end: the app fades in by itself.
  A looping track must end exactly where it starts.
- Keep peaks below −1 dBTP.
- Use stable lowercase kebab-case names. The code refers to them.
  A phrase keeps the same name in every language folder.
- Convert from a lossless source:
  `ffmpeg -i source.wav -ar 48000 -ac 2 -c:a libvorbis -q:a 4 ambient/onboarding.ogg`
  (`-ac 1 -q:a 0` for mono voice).

## Licenses

Only original work, CC0 or CC-BY. Add a row before committing a file.

| File | Author or source | License |
|---|---|---|
