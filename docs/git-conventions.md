# 分支与提交

已配置同等全局校验的用户无需重复安装。其他用户新克隆仓库或更新校验脚本后，在仓库根目录运行 `python3 scripts/check_git.py --install`。同一克隆的所有工作树共用一份 hook。安装器会保留已有的自定义 hook。

- 开发分支用 `type/short-description`，例如 `fix/image-loading`。描述以小写英文字母开头，可含数字，单词用短横线连接。Cala 自动创建的 `cala/harbor` 等工作树分支也可推送。
- 提交首行用 `type(scope): summary`，例如 `fix(editor): preserve selection`。范围必填，破坏性变更可在右括号后加 `!`。
- 类型支持 `feat`、`fix`、`perf`、`refactor`、`docs`、`test`、`chore`、`build`、`ci`、`style`、`revert`、`merge`。
- 修改已发布的连接器脚本时，递增根目录 `Cargo.toml` 的工作区版本号并[重新构建两个扩展](design/connector-execution.md#维护连接器)。推送和 PR 检查会比较目标分支的版本号。

允许直推 `main`，提交标题照常检查。本地 pre-push 按远端目标分支检查每个新增提交，任一不合规就取消整次推送。新开发分支排除远端跟踪分支 main 已有的历史，找不到基线时检查全部历史。删除分支和推送标签不检查。

GitHub Actions 在分支推送和 PR 时复查。跳过本地 hook 后，推送触发的 CI 只能报告失败，无法撤销已接受的推送。
