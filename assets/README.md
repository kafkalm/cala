# Cala 图片资源

| 目录 | 用途 |
| --- | --- |
| [shared](shared/) | 两端共用的品牌、Cala Bot、Agent、连接器、设备插画、国旗和地图 |
| [desktop](desktop/) | Electron 图标、Setup 背景、桌面主题与监控图标 |
| [ios](ios/) | iOS 引导页插画 |

iOS 原生 App 图标由 [Assets.xcassets](../ios/Resources/Assets.xcassets/) 管理。设计稿与验收截图保留在 [docs/design](../docs/design/)，需要引用产品图片时直接链接到这里。

## 前端引用

在 `desktop/src` 中使用 `@assets/` 引用原文件。构建时只打包当前平台使用的图片。

```tsx
import puffin from '@assets/shared/bot/puffin.svg';
import OpenAIIcon from '@assets/shared/agents/openai.inline.svg';

<img src={puffin} width={32} height={32} alt="Cala Bot" />
<OpenAIIcon width={20} height={20} aria-hidden />
```

普通 SVG、PNG、WebP 由构建器转换为可离线使用的 URL。需要继承文字颜色、参与 CSS 动画或直接控制内部元素时，使用 `.inline.svg`。这类文件会编译成 React 组件，保持简单的 SVG 元素和属性，根节点使用 `<svg>`。动态进度、二维码和路由连线仍由组件绘制。

## 来源

- OpenAI、Claude 和 OpenCode 标志改编自 [Orca](https://github.com/stablyai/orca) 的 provider-icons.tsx，见 [MIT 许可](shared/agents/orca-LICENSE)。
- [Antigravity](https://antigravity.google/favicon.svg) 标志沿用原项目调整后的可视区域。
- 飞书和 Lark 共用 [Lark 官方透明图标](https://p16-hera-overseas.larksuitecdn.com/tos-mya-i-lojyj5t9n9/9b87226605154fb7b8141a9c94de22e9.png~tplv-lojyj5t9n9-origin.image)。
- 国旗来自 [flag-icons](https://github.com/lipis/flag-icons)，见 [MIT 许可](shared/flags/LICENSE)。
- 地图轮廓使用 [Natural Earth](https://www.naturalearthdata.com/about/terms-of-use/) 的公有领域数据，投影方式见[语言地图设计](../docs/design/proposals/language-map/README.md)。
