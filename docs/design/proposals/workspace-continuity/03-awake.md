# 03　保持电脑唤醒

[六项总览](README.md)　/　[设置实拍](current/desktop-light-settings.png)　/　[原图与设计对照](visuals.md)

**macOS 已实现。只用一个「保持电脑唤醒」开关，默认开启。** 在「设置 → 设备 → 高级」管理。用户无需为远程使用再选一种模式。

| 桌面实拍 · 默认 | 点 ⓘ 查看说明 · [深色关闭态](implementation/awake-dark.png) |
| --- | --- |
| <img src="implementation/awake-light.png" width="425" alt="保持电脑唤醒文字后有一个信息图标，开关在右侧"> | <img src="implementation/awake-info.png" width="425" alt="点击信息图标显示生效条件，开关保持原状"> |

> Agent 工作时，电脑不会自动休眠。<br>
> 开启外网访问并接通电源后，空闲时也会保持唤醒。<br>
> 屏幕仍可正常熄灭。

沿用设备页的[信息按钮](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/settings/PairingMode.tsx#L81-L101)和[浮层样式](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/settings/settings.css#L484-L492)。ⓘ 紧跟标题，16 px 图标、32 px 点击区，读屏名称为「关于保持电脑唤醒」。点击或按 Enter、空格查看，不触发开关。再次点击、点外部或按 Esc 关闭。Esc 后焦点回到 ⓘ。浮层不挤动列表，开关关闭时也可查看。

| 开关 | 电脑的状态 | Cala 的行为 |
| --- | --- | --- |
| 开 | 正在执行本机任务，插电或用电池都算 | 保持唤醒 |
| 开 | 任务已结束或还没开始，已开启外网访问且插着电 | 保持唤醒，手机随时可发第一条任务 |
| 开 | 空闲时拔掉电源，或没有开启外网访问 | 恢复系统休眠策略 |
| 关 | 任意状态 | 完全交给系统 |

**例如，把 Mac mini 留在家里。** 配好外网访问后，即使上一项任务已经跑完、手机锁屏，电脑也不会因闲置睡着。带 MacBook 出门时，拔电后正在跑的任务仍受保护，最后一项结束后就交给系统。

屏幕照常熄灭、锁屏。恢复系统策略不等于立即睡眠。Cala 不会叫醒已经睡着的电脑。合盖、手动睡眠、低电量、断网或 Core 退出仍可能中断远程使用。

## 对应现有实现

采用 ChatGPT 的[工作时防休眠](https://learn.chatgpt.com/docs/reference/settings)和[插电且开启远程访问时防休眠](https://learn.chatgpt.com/docs/remote-connections)两个条件。Cala 把它们合并为一个本机偏好。开启这个偏好不会自行开通外网访问。

```text
保持唤醒 = 开关已开 且（本机正在执行任务 或（已开启外网访问 且 接通电源））
```

- **外网访问**　沿用[设备页](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/settings/RemoteAccess.tsx#L32-L58)的[中文名称](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/i18n/locales/zh-CN.json#L807)和 [Core 的线路设置](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/api/remote_routes.rs#L46-L57)。本机配置了 HTTPS 或 Relay 任一线路就算开启。局域网配对本身不算。手机离线、Relay 暂时掉线不会改变开关含义，移除最后一条线路才结束远程待机。
- **工作状态**　复用[本机执行](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/runtime/session.rs#L495-L558)、[后台工作](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/runtime/idle.rs#L34-L54)和 [Bot](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/api/bot/agent.rs#L223) 的执行周期。只剩等待审批、等额度、排队或转发时视为空闲。仍有其他任务在跑就继续保护。
- **系统请求**　[Core 独立于窗口](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/core-start.cjs#L25-L40)，由它在启动、工作数量、外网配置、供电或偏好变化时重算。macOS 只保留一条 [防止闲置睡眠请求](https://developer.apple.com/documentation/iokit/kiopmassertiontypepreventuseridlesystemsleep)。两个条件交替满足时保持同一条请求，均不满足或关掉开关时立即释放。无需倒计时，不修改系统电源设置。
- **界面**　桌面和 Web 共用[设备页](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/settings/DevicesPage.tsx#L57-L72)，仅在有[管理权限](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/api/host.ts#L30-L37)且选中支持此功能的本机时，在[高级设置](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/settings/DeviceExecution.tsx#L43-L67)的雷达设置上方显示。复用[现有开关](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/materials.css#L270-L293)，保存失败恢复原值并就地重试。iOS 沿用执行机设置。

## 验收

- [Core](../../../../crates/cala-core/src/awake.rs) · [macOS](../../../../crates/cala-core/src/awake/macos.rs) · [回归脚本](../../../../scripts/smoke_awake.py)。在接通电源的 Mac 上，用临时 Core 与测试 Agent 执行，按进程核对 `pmset -g assertions`。20 个并发会话只持有一条防闲置休眠请求。最后一项停止、只剩审批或中途关闭开关时释放，继续执行时恢复。
- 旧库升级后保留已有线路和主机标识，开关选择可跨重启保留。已验证局域网空闲、外网待机、断线的 Relay、依次移除 HTTPS 与 Relay。插电且配置外网时退出 Electron，Core 持有同一条请求，退出 Core 后释放。电池与插电的条件组合由单元测试覆盖。
- 配对设备可派发工作，无权修改本机开关。iPhone 16 Pro 模拟器在 iOS 18.3 下通过 [原生配对测试](../../../../ios/Tests/MobileHostTests.swift)，覆盖恢复配对、发起工作、审批、完成及撤销权限。
- [设备页](../../../../desktop/src/shared/settings/DeviceExecution.tsx) · [交互回归](../../../../scripts/workspace_journeys.cjs)。Electron 实测浅深色、中文及法文、键盘和焦点返回、慢保存、失败恢复与重试、减少动态效果。保留[原定稿](drafts/awake.png)和[原提示](drafts/awake-info.png)作对照。

**待真机验证**　MacBook 插拔电源、合盖、系统睡眠恢复及长时间耗电。另需用实体手机在锁屏后通过真实外网发起下一次工作。
