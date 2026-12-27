# Third-party notices

Windfall uses the following work by others.

| What | Made by | Licence | Where |
| :--- | :--- | :--- | :--- |
| Parakeet TDT 0.6B v3, the speech model. Converted to ONNX and to 8-bit numbers by the sherpa-onnx project; not changed by Windfall. Fetched at the first start, not part of this repository | NVIDIA | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | [Original](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3), [converted](https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8) |
| Parakeet TDT 110M, the smaller speech model for English. Converted to ONNX and to 8-bit numbers by the sherpa-onnx project; not changed by Windfall. Fetched at the first start, not part of this repository | NVIDIA | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | [Original](https://huggingface.co/nvidia/parakeet-tdt_ctc-110m), [converted](https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models) |
| KB-Whisper small, the speech model for Swedish. Converted to ONNX and to 8-bit numbers; not changed by Windfall. Fetched when it is needed, not part of this repository | KBLab at the National Library of Sweden, on Whisper by OpenAI | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) | [Original](https://huggingface.co/KBLab/kb-whisper-small), [converted](https://huggingface.co/elbehiry/sherpa-onnx-kb-whisper) |
| Supertonic 3, the voice that answers are read aloud in. Converted to 8-bit numbers by the sherpa-onnx project; not changed by Windfall. Fetched when somebody switches that on, not part of this repository. Its licence names uses that are not allowed, such as pretending to be somebody else | Supertone | [OpenRAIL-M](https://huggingface.co/Supertone/supertonic-3/blob/main/LICENSE) | [Original](https://huggingface.co/Supertone/supertonic-3), [converted](https://huggingface.co/csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11) |
| Silero VAD, which tells speech from other sound | Silero Team | MIT | [snakers4/silero-vad](https://github.com/snakers4/silero-vad) |
| sherpa-onnx, which runs them | Xiaomi and the k2-fsa authors | Apache 2.0 | [k2-fsa/sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) |
| ONNX Runtime | Microsoft | MIT | [microsoft/onnxruntime](https://github.com/microsoft/onnxruntime) |
| .NET and its Windows parts, which the installer brings along | Microsoft and contributors | MIT | [dotnet/runtime](https://github.com/dotnet/runtime), [dotnet/wpf](https://github.com/dotnet/wpf), [dotnet/winforms](https://github.com/dotnet/winforms) |
| Velopack, which installs and updates | Caelan Sayler and contributors | MIT | [velopack/velopack](https://github.com/velopack/velopack) |
| NAudio, which reads the microphone and plays the voice | Mark Heath and contributors | MIT | [naudio/NAudio](https://github.com/naudio/NAudio) |
