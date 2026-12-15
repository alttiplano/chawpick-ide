# Audio

Every audio file uses Ogg Vorbis at 48 kHz.

| Folder | What it holds | Channels | Bitrate |
|---|---|---|---|
| `ambient/` | Onboarding background music, played in a loop | Stereo | ~128 kbps |
| `previews/<language>/` | Onboarding voice samples for local evaluation (2.86–5.17 s) | Mono | ~64 kbps |
| `notifications/` | IDE sounds | Mono or stereo | ~96 kbps |
| `phrases/<language>/` | Recorded spoken lines, one folder per language (`en`, `es`, `zh-CN`) | Mono | ~64 kbps |

## Voice preview sources

These recordings were generated with Microsoft Edge TTS from original greetings.
Redistribution rights are unverified. Keep the previews out of releases until cleared.
The source voices are listed in the approved listening order.

| Folder | Edge voice IDs |
|---|---|
| `previews/es/` | `es-ES-AlvaroNeural`, `es-CO-SalomeNeural`, `es-MX-JorgeNeural`, `es-PE-CamilaNeural` |
| `previews/en/` | `en-US-GuyNeural`, `en-US-JennyNeural`, `en-GB-OliverNeural`, `en-IE-EmilyNeural` |
| `previews/zh-CN/` | `zh-CN-XiaoxiaoNeural`, `zh-CN-YunxiNeural`, `zh-CN-shaanxi-XiaoniNeural`, `zh-CN-YunjianNeural` |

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
