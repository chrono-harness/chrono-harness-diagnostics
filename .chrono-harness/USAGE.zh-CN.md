# chrono-harness-diagnostics 使用说明

[English](USAGE.md) · [产品指南](../README.zh-CN.md) · [贡献说明](../CLAUDE.zh-CN.md)

## 安装与版本选择

组件的用途、开发仓库和示例见 [Chrono Harness 用户与开发者入口](https://github.com/chrono-harness/chrono-harness-main/blob/dev/README.zh-CN.md)。

Rust 结构化错误、运行日志和按创建期限滚动的文件日志。

开发分支为 `dev`。日常 PR 合入开发分支，正式版从 `main` 发布。

首次检出运行 `mise trust` 和 `mise run harness-setup`。每次普通安装都会为 21 个已选 Chrono 命令分别解析最新公开正式版。[模板答案](template-answers.yml)将 `tool_install_channels` 设为 `stable`，未设逐项覆盖。[安装请求](installer/request.json)逐命令采用该选择。各分支、标签和直接检出的提交使用相同规则。

运行 `CHRONO_TOOL_CHANNEL=preview mise run harness-setup` 可临时选择最新测试版，也可指定 `stable` 或精确的 `v` 标签。再次普通安装即可恢复本仓选择。如需长期例外，在 `tool_versions` 中指定工具，并同步更新安装请求和部署验证。

安装后，[mise 选版配方](../.config/mise/conf.d/selected-chrono-harness.toml)从 `.chrono-harness/state/tool-selection/versions.toml` 读取版本和平台校验值。用 `mise which chrono-diagnostics` 核实实际路径。[基础配方](../.config/mise/conf.d/chrono-harness.toml)提供安装前的默认值并保留 Rust 和 Verus 配对。专用 CI 使用[固定 Action](ci/fixed-components/action.yml) 和 [install.sh](ci/install.sh)。固定 Action 通过依赖更新 PR 升级。各环境实际使用的版本以执行收据为准。

开始任务时运行 `mise run harness-setup` 刷新根指南，成功后重新阅读本仓的 `AGENTS.md` 或 `CLAUDE.md`。[中文贡献说明](../CLAUDE.zh-CN.md)列出本仓开发步骤和同版本中文规则的读取方式。

## 本仓验证

产品位于 [`crates/diagnostics`](../crates/diagnostics)。原生测试位于 [`crates/diagnostics-tests`](../crates/diagnostics-tests)。在仓库根目录运行 `mise exec -- ./check.sh` 执行本仓的检查。 本地和 GitHub 使用同一份 Git DELTA、证明根与原生测试登记。单元收集选中的 Verus 验证和原生测试回执，汇总作业读取原件。

Linux x86_64 和 macOS arm64 各使用一份平台配置。检查从 `PATH` 解析 Git。开发检查拉取目标分支时需要 `git fetch --no-write-fetch-head`，该功能从 Git 2.29 提供。Git 的实际命令结果进入回执。[Git 2.29 发布说明](https://github.com/git/git/blob/v2.29.0/Documentation/RelNotes/2.29.0.txt)

从 `/bin/bash` 启动原生检查，入口支持 macOS 自带的 Bash 3。Rust 工具链用于编译锁定的依赖。产品与测试的六个证明根和[宿主适配器证明根](ci/host_adapters.rs)使用 Verus 的 JSON 证明与依赖输出。检查保留实际工具探测和子进程回执。[发行配方](../.config/mise/conf.d/chrono-harness.toml) · [Rust 工具链](../rust-toolchain.toml) · [证明输出协议](projects.json) · [组织准入决策](https://github.com/chrono-harness/chrono-harness-main/issues/277)

## 开发机检查原件

本地检查使用 runner 登记的原件供单元报告、汇总和排错读取。保留期限由本仓 `.chrono-harness/retention.json` 决定，初始窗口为 24 小时。首次启用时运行 `mise run harness-setup` 初始化缺失的策略，并将该文件提交到本仓。以后由宿主管理，切换模板选项时仍可供其他生产者使用。需要长期使用的报告和原件应在窗口内复制到持久存储。维护回收已经到期且引用已释放的原件。启用前生成的未登记文件由原生产者负责。

本仓选择下列成功的本地完整检查报告。到期后，runner 会核对读者和交接义务，再释放报告的固定路径和引用。

- `.chrono-harness/state/collection/check.json`

运行 `mise run harness-maintain-checks` 可执行一轮本仓已选的维护。宿主已将此命令接入事件维护服务时，业务事件唤醒服务，由持有协调者独占租约的进程调用它。模板只生成这条命令。保留期届满且读者已释放的产物，由下一次成功处理该目录的维护轮次回收。长期没有事件或显式维护时，已到期的产物会继续占用磁盘。

## 原生检查与故障保全

本仓的 `./check.sh` 在 Linux x86_64 和 macOS arm64 上运行。无参数时先安装登记的检查工具，再以调用方的 `PATH` 运行 `chrono-harness check`。带原生检查参数时从 `.chrono-harness/ci/seeds/` 选择 Host Bootstrap v0.1.29 并调用 `component-check-v1`。产品与测试 manifest、原生库的七项来源和诊断行号登记在 `.chrono-harness/ci/native-check.json`。

原生检查入口用 `chrono-host-bootstrap native-scratch run PROGRAM [ARG ...]` 启动编译或测试。子程序从 `CHRONO_NATIVE_SCRATCH` 取得本次专用目录。成功且读者退出后即可回收；失败或中断的目录保留 86400 秒，仍持租约时继续保全。需要留存的诊断应在窗口内转存并核对摘要。 本仓现有的 `mise run harness-maintain-checks` 同时执行报告和编译目录的维护。

## 查看 PR

用 `mise exec -- chrono-pr pr-reminders` 查看本地提醒，再运行 `mise exec -- chrono-pr pr-status --pr NUMBER --head-sha SHA` 查询 GitHub。

## 更改模板默认语言

要切换项目语言，在干净的工作区运行以下命令选择英文或简体中文。将生成文件和答案一起提交。

```sh
uvx --from copier==9.19.1 copier update --vcs-ref :current: --answers-file .chrono-harness/template-answers.yml --skip-answered --ask language
```

## 工作树自动维护

安装或升级工具后，在主检出运行 `mise run harness-bind-scratch`。它核对所选 Host Bootstrap 的平台摘要，记录绝对路径。已有服务集中管理多个仓库时，绑定前用 `CHRONO_WORKTREE_TIMER=off mise run harness-setup` 安装工具。[worktree.json](worktree.json) 变更后，刷新集中服务的登记范围。

对已交接且持有租约的工作树，[维护脚本](maintain-linked.sh) 依据主检出选版再次核对程序，在目标内运行 `native-scratch maintain 86400`。查看工作器回执的 `linked_scratch_maintenance` 字段了解结果。缺失或失效的绑定会保留暂存，此时可在主检出重新安装并绑定。失败检查在最后一次写入后至少保留 24 小时。此操作不处理报告和源码。

在主检出运行 `mise run harness-setup` 会安装[固定版本](maintenance-worker.toml)的维护程序，每两小时检查一次[本仓登记](cleanup.json)。关联工作树连续闲置六小时后，维护程序核对使用者并先保全源码。原分支保持不变。未解除保护的目录继续保留。需要恢复时按[工作树恢复说明](https://github.com/chrono-harness/chrono-harness-worktree/blob/v0.1.36/README.md#到期工作树在哪一轮进入清理)读取回执中的原提交、暂存和工作区引用。

CI 和关联检出跳过安装。`CHRONO_WORKTREE_TIMER=off mise run harness-setup` 只跳过本次安装。停用已有服务请从主检出执行 `mise exec -- chrono-worktree host-maintenance-uninstall --host-root . --label-prefix chrono.worktree`。
