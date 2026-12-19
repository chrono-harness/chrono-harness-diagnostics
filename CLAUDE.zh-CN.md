# chrono-harness/chrono-harness-diagnostics 工作说明

[English](CLAUDE.md)

组件的用途、开发仓库和示例见 [Chrono Harness 用户与开发者入口](https://github.com/chrono-harness/chrono-harness-main/blob/dev/README.zh-CN.md)。

Rust 结构化错误、运行日志和按创建期限滚动的文件日志。

## 本仓开发

产品位于 [`crates/diagnostics`](crates/diagnostics)。原生测试位于 [`crates/diagnostics-tests`](crates/diagnostics-tests)。在仓库根目录运行 `mise exec -- ./check.sh` 执行本仓的检查。 本地和 GitHub 使用同一份 Git DELTA、证明根与原生测试登记。单元收集六项 Verus 验证和原生测试回执，汇总作业读取原件。

日常开发和 PR 使用 `dev`，正式版本从 `main` 发布。

首次检出时，在仓库根目录安装本仓选定的工具。

```sh
mise trust
mise run harness-setup
```

本仓选装的工具为 `cache`、`ci`、`distribution`、`harness`、`host-bootstrap`、`host-release`、`inputs`、`instructions`、`judge-ci`、`judge-cost`、`judge-filemap`、`judge-mixed`、`judge-projects`、`registration`、`judge-routes`、`judge-workflow`、`pr`、`test-git`、`worktree`、`verus`。

本仓安装选择保存在 `.chrono-harness/template-answers.yml`，版本和平台校验值保存在 `.config/mise/conf.d/chrono-harness.toml`。

本地检查原件的保留窗口和维护命令见 [.chrono-harness/USAGE.zh-CN.md](.chrono-harness/USAGE.zh-CN.md)。需要保留的报告和原件应在窗口内转存。

## 基础指令

默认采用上游全部现有规则和以后新增的规则。`.chrono-harness/rules.json` 中的 `{"mode":"all"}` 表示全选。要屏蔽个别规则，在 all 模式设置 `exclude`。要只选几条，设置 `mode` 为 `only` 并填写 `include`。要关闭继承，使用 `{"mode":"off"}`。

在仓库根目录运行 `mise run harness-setup` 刷新英文主指南。上游不可达时，命令报告失败并保留已有正文。宿主追加说明写在生成块外。查阅[中文来源说明](docs/licenses/methodology-attribution.zh-CN.md)、[英文来源说明](docs/licenses/methodology-attribution.md)和 [Apache-2.0](docs/licenses/trureturing-Apache-2.0.txt)。


按[本仓选择](.chrono-harness/rules.json)读取[同次发布的完整中文规则](https://github.com/chrono-harness/chrono-harness-instructions/blob/8ca5c8c09a47aeececce1a963678d4263520e0eb/rules.json)。安装命令生成英文主指南，中文规则保留在相同发布提交的独立文件中。
