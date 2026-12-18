# 语音模型 · 设计稿

![桌面语音模型列表](model-list-desktop.png)

[Mac 实测](speech-mac.png) · [Web 实测](speech-web.png)

参考 Orca 的紧凑列表和[语言选择](https://github.com/stablyai/orca/blob/a3cfcdb6c2821eab2052ec716641aa6cba9ba280/src/renderer/src/components/settings/voice/VoiceDictationLanguageSetting.tsx#L69-L106)。桌面端每行展示模型、特点、体积及操作。安装进度、取消、重试都在原行完成。首次安装成功自动启用，已有选择时保留原模型。麦克风和测试在列表下方。iOS 保留单模型页面。

## 实现范围

- Mac App 在 macOS 26 及以上检测 Apple Speech 的本地语言。已有 Whisper Base 用户保留原选择。新用户有系统语言时默认使用 Apple Speech，无需额外下载。切换语言只列出系统已安装的资源。
- 桌面端和 Web 提供 Whisper Tiny、Base、Small 和 Large v3 Turbo。默认自动检测，可手动指定语言。自动模式在各音频分段的首个预测步骤比较语言标记，随后使用该模型的原文转写标记。所有推理都在本机进行。
- 文件体积为 q8 编码器、合并解码器及配置文件的近似合计，共享运行时另计。每个模型独立记录缓存清单，Base 复用旧缓存。下载成功后才能启用。
- 其余候选未上架。Medium 与已有档位重叠，其他模型需要独立运行时适配和语言验证。

## 选型参考

| 候选 | 适用范围 | 资源依据 |
| --- | --- | --- |
| Apple Speech | Mac App 优先使用已安装的本机语言，浏览器没有原生桥时隐藏 | [设备和语言检测](https://developer.apple.com/documentation/speech/speechtranscriber) |
| SenseVoice Small | 普通话、粤语、英语、日语和韩语，需独立识别适配 | [模型说明](https://github.com/FunAudioLLM/SenseVoice) · [int8 文件](https://huggingface.co/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/tree/main) |
| Whisper | 多语言，按设备性能和下载量选择 | [Tiny](https://huggingface.co/onnx-community/whisper-tiny) · [Base](https://huggingface.co/onnx-community/whisper-base) · [Small](https://huggingface.co/onnx-community/whisper-small) · [Medium](https://huggingface.co/Xenova/whisper-medium) · [Large v3 Turbo](https://huggingface.co/onnx-community/whisper-large-v3-turbo) |
| Nemotron 3.5、Parakeet TDT v3、Unified EN、TDT v2 | 需要单独验证运行时和语言匹配 | [Nemotron](https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b) · [Parakeet](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) |
