# What others made

Back to the [README](../README.md).

No code of others was copied into this repo. The two hand models in `look/hand` are the only files by others, unchanged. The app uses these, with thanks:

| What | What for | Licence |
| --- | --- | --- |
| [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) with [ONNX Runtime](https://github.com/microsoft/onnxruntime) | the engine for hearing and speaking | Apache 2.0, MIT |
| [X-ASR](https://github.com/Gilgamesh-J/X-ASR), in the form sherpa-onnx gives out | turns your voice into text | Apache 2.0 |
| [KWS Zipformer](https://github.com/k2-fsa/sherpa-onnx/releases/tag/kws-models), trained on GigaSpeech, in the form sherpa-onnx gives out | hears "Hey Rachel" | Apache 2.0 |
| [Pocket TTS](https://github.com/kyutai-labs/pocket-tts) by Kyutai, made ready for ONNX by [KevinAHM](https://huggingface.co/KevinAHM/pocket-tts-onnx) | makes her voice | the model: [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| [Qwen3-TTS](https://github.com/QwenLM/Qwen3-TTS) | made up the ten seconds of sound her voice follows | Apache 2.0 |
| The [hand models of MediaPipe](https://github.com/google-ai-edge/mediapipe/blob/master/docs/solutions/models.md#hands) by Google, in the form the [OpenCV Zoo](https://github.com/opencv/opencv_zoo) gives out | find a raised hand | Apache 2.0 |
| [tiny-skia](https://github.com/linebender/tiny-skia), [windows-rs](https://github.com/microsoft/windows-rs), [serde](https://serde.rs) and what they need | drawing, calling Windows, reading JSON | see [third-party.txt](third-party.txt) |
| [Inno Setup](https://jrsoftware.org/isinfo.php) | the setup file | its own free licence |

The raised hand was tried on photos from the [HaGRID](https://github.com/hukenovs/hagrid) data set. None of them is in this repo. "Hey Rachel" was tried with the voices of [Kokoro](https://github.com/hexgrad/kokoro) and on [LibriSpeech](https://www.openslr.org/12). None of that is in here either.

The first four aren't in this repo and not in the setup file. The setup fetches them from the sherpa-onnx project and checks each one against a fixed fingerprint.
