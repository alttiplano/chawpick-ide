# Audio

Every audio file uses Ogg Vorbis at 48 kHz.

| File or folder | Use | Channels | Duration |
|---|---|---|---|
| `ambient/melody.ogg` | Onboarding music loop | Stereo | 120 s |
| `notifications/language.ogg` | Sound on language change | Mono | 0.18 s |
| `previews/<language>/` | Four voice samples each for `en`, `es` and `zh-CN` | Mono | 2.52–4.31 s each |

## Voice preview sources

Original greetings, each spoken by the voice it introduces. The models run offline and their
license is Apache-2.0. The files are listed in the order of the voice screen.

| File | Greeting | Model | Speaker |
|---|---|---|---|
| `previews/es/caspio.ogg` | Hola, soy Caspio. ¿Convertimos tu idea en código? | Kitten TTS 2 Nano | `pablo` |
| `previews/es/coral.ogg` | ¡Hágale pues! Soy Coral. ¿Qué construimos hoy? | Kitten TTS 2 Mini | `serena` |
| `previews/es/nereo.ogg` | Soy Nereo. Cuéntame qué tienes en mente y nos sumergimos en ello. | Kitten TTS 2 Mini | `otis` |
| `previews/es/marina.ogg` | ¡Buenas! Soy Marina. ¿Escribimos juntos la primera línea? | Kitten TTS 2 Nano | `sofia` |
| `previews/en/marlon.ogg` | Marlon here. Show me the code, and let's dive right in. | Kitten TTS 2 Nano | `otis` |
| `previews/en/perla.ogg` | Nice to meet you, I'm Perla. What are we building today? | Kitten TTS 2 Nano | `serena` |
| `previews/en/kai.ogg` | Hey, I'm Kai. Ready to turn your idea into code? | Kitten TTS 2 Nano | `danny` |
| `previews/en/shelly.ogg` | Hi, I'm Shelly! Got an idea? Let's make some waves. | Kitten TTS 2 Nano | `iris` |
| `previews/zh-CN/haiyue.ogg` | 你好，我是海月。今天想做点什么？ | tiny-voca-chinese | `female` |
| `previews/zh-CN/canghai.ogg` | 准备好了吗？我是沧海，一起写下第一行代码吧。 | Kokoro 82M v1.1-zh | `zm_055` |
| `previews/zh-CN/tinglan.ogg` | 我是听澜。别着急，我们一步一步来。 | Kokoro 82M v1.1-zh | `zf_099` |
| `previews/zh-CN/chaosheng.ogg` | 有新点子吗？我是潮生，咱们一起试试吧。 | Kokoro 82M v1.1-zh | `zm_053` |

Spanish uses the Latin American pronunciation of espeak-ng (`es-419`). In 第一行代码 the 行 has to
be read háng, which Kokoro's dictionary gets wrong.

| Model | Credit |
|---|---|
| [Kitten TTS 2 Nano](https://huggingface.co/KittenML/kitten-tts-2-nano) and [Mini](https://huggingface.co/KittenML/kitten-tts-2-mini) | KittenML |
| [Kokoro 82M v1.1-zh](https://huggingface.co/hexgrad/Kokoro-82M-v1.1-zh) | hexgrad, with Chinese voice data granted by LongMaoData and an ONNX conversion by k2-fsa |
| [tiny-voca-chinese](https://huggingface.co/AllenReder/tiny-voca-chinese) | Allen Reder |

## Preparing a file

- Trim silence and fades at both ends. The app handles the fade-in.
  A looping track must end exactly where it starts.
- Keep peaks below −1 dBTP.
- Use stable lowercase kebab-case filenames. The [voice catalog](../../crates/voice/src/catalog.rs)
  embeds each preview by path.
- Convert from a lossless source with
  `ffmpeg -i source.wav -ar 48000 -ac 2 -c:a libvorbis -q:a 4 output.ogg`
  (`-ac 1 -q:a 0` for mono voice).

## Licenses

Only original work, CC0 or CC-BY. Add a row before committing a file.

| File | Author or source | License |
|---|---|---|
| `ambient/melody.ogg` | Unconfirmed | Unconfirmed |
| `notifications/language.ogg` | Unconfirmed | Unconfirmed |
| `previews/` | Greetings written for Chawpick IDE and generated with the models above | Original work |
