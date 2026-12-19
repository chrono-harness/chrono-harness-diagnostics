# chrono-diagnostics

[English](README.md) · [贡献说明](CLAUDE.zh-CN.md) · [安装与验证](.chrono-harness/USAGE.zh-CN.md) · [中文规范](spec/catalog.zh-CN.json)

Rust 结构化错误、运行日志和按创建期限滚动的文件日志。

## 从这里开始

从[发行页](https://github.com/chrono-harness/chrono-harness-diagnostics/releases)下载适合当前平台的程序，按同版 `SHA256SUMS` 校验后安装到工作树外。运行 `chrono-diagnostics --version` 核对版本。`ROOT` 指宿主检出根目录，`PRODUCER` 是实际生产者，`OPERATION` 是操作名。

用法和参数提示依次读取 `LC_ALL`、`LC_MESSAGES` 和 `LANG` 中首个非空值。使用 `zh`、`zh-CN` 或 `zh_CN.UTF-8` 可查看中文提示，其他设置默认英文。保留原生错误和协议原值。

运行 `mise exec -- ./check.sh` 检查此库。原生检查使用 `target/native-checks/` 内的专属目录。成功且读者退出后释放。失败和中断的原件在 24 小时窗口内可转存。主检出的 `harness-maintain-checks` 在窗口到期并取得目录租约后回收。显式设置 `CARGO_TARGET_DIR` 可复用调用方负责保留和回收的 Cargo 缓存。Cargo 使用方可按仓库 URL 和固定提交引用 `chrono-diagnostics`。[检查工具与证明要求](.chrono-harness/USAGE.zh-CN.md#本仓验证)

本仓在 FILEMAP 启用了新增文件分类。新增文件与改动到的未分类逻辑需要登记实际证明根，纯资料登记为 data。未改动的旧逻辑可保留未知。

## 回收到期日志

宿主可运行 `chrono-diagnostics expire-logs-v1 ROOT` 回收该检出的到期日志，程序读取现有 `.chrono-harness/logging.json`。没有时间保留策略时，stdout 为 JSON `null`；否则返回 `removed`、`legacy`、`busy` 和 `errors`。成功或写入者正持锁时退出 0，单项删除失败时退出 1 并保留完整 JSON。配置、读取或结果发布失败时退出 2，诊断写入 stderr。

## 记录独立命令的运行日志

启用日志的命令可以调用 `chrono-diagnostics cli-events-v1 ROOT PRODUCER OPERATION PID`。传入实际业务进程的 PID。读取标准输出的一行 `{"ready":true}` 后开始工作。业务可向其标准输入写入 `{"diagnostic":"原始错误"}`，最后写入 `{"exit_code":N}` 并等待子进程结束。每条消息都是单个 JSON 对象。业务的标准输出由业务命令直接交给使用方。日志使用宿主的级别、目录、滚动和过期策略。成功发布日志时返回业务退出码，输入损坏、缺少终态或日志发布失败时返回 2。 同一个会话也接受 `{"event":EVENT}`，用于记录业务进程实际发出的 tracing-tunnel 0.1 事件与 span。原生参数解码失败时可发送 `{"invalid_argument":{"argv_index":N,"bytes":[...]}}`，将原字节及位置发到宿主日志和 stderr，随后报告退出码 2。

## 接收宿主的结构化日志

`chrono-diagnostics trace-events-v1 ROOT PRODUCER` 将调用方的 tracing 事件写入其显式日志流，并采用 ROOT 的日志级别、滚动和过期策略。通信使用 UTF-8 JSON，每行一条。就绪后 stdout 返回 `"ready"`。调用方向 stdin 发送 `{"event":EVENT}`，EVENT 使用 tracing-tunnel 0.1 的格式。每条事件处理完毕返回 `"accepted"`。发送 `"finish"` 后接收 `{"finished":[...]}`，等待进程退出。成功返回空数组和退出码 0，配置、协议或日志失败返回结构化错误记录和退出码 2。

处理事件及结束时，stdout 上的 `{"write":"..."}` 或 `"flush"` 要求调用方写入或刷新它选择的日志流。完成操作后立即回传 `"ok"`，发生错误时回传 `{"error":{"native_code":28,"kind":"StorageFull","custom_source":false,"message":"..."}}`。没有系统错误码时填 null。日志在业务执行期间即可读取。业务程序自行发布原始输出和退出状态。

发布 stderr 上的单次原生错误时，使用 `chrono-diagnostics trace-events-v1 --sink-only PRODUCER`。该模式只向调用方提供的流写入与刷新，按 INFO 级别生成标准事件。传入宿主 ROOT 时仍按宿主政策选择日志目标。

## 排查故障

先记录实际命令、版本、退出码和原始输出。若 `busy` 表示已有写者，保留日志，待其释放锁后再维护。部分删除失败时，检查 `errors` 中的路径和原因，核对已经清除的项目再修正故障。若结果无法发布，先核实实际文件状态。参数错误时，检查命令拼写、生产者与操作名的 UTF-8 编码和正整数 PID。流中断时保留协议原文与错误链，检查最后收到的确认消息。业务和日志同时失败时保留两个原因。

## 开发机检查原件

日志策略与滚动的生产决定分别由 FILEMAP 中的 `verify.diagnostics-runtime` 和
`verify.diagnostics-rolling` 验证。相应测试根验证独立边界，原生测试通过实际文件和调用方读取结果。
外部输入包括 `Path::components` 与规范化拼写、文件元数据及原生 IO 错误、有限读取的实际字节、
Serde 策略及代头解码、系统时钟和文件锁。创建、重查、打开、写入、改名与删除由操作系统执行，
同源判断消费上述观察并保留原错误。目录创建竞争的确定性测试提供系统调用结果，真实文件的用例另行核对别名和保全。

本仓通过模板选装 `local_check_retention`。保留期限、窗口内转存和维护命令见[本仓工具入口](.chrono-harness/USAGE.zh-CN.md#开发机检查原件)。

GitHub Actions 的单元原件保留 1 天。汇总归档随 GitHub 仓库设置滚动；采用时仓库配置为 90 天。

在实现 PR 中更新本产品能力的行为、验收条件和前置依赖。可在组织入口运行 `mise exec -- chrono-spec list diagnostics` 浏览本仓条款。[本产品规范](spec/catalog.zh-CN.json) · [SPEC 协议](https://github.com/chrono-harness/chrono-harness-main/blob/dev/spec/graph.zh-CN.md)
