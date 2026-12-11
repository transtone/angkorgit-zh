# fork patch 维护入口

[项目功能清单](FEATURES.md)

登记工具链、国际化、易用性、风控和发布能力及合并要求；当前流程以此为准。
清单只维护在 FEATURES.md，历史结果保留在本文，不重复登记功能。

[指导方案](GUIDANCE.md)

历史方案背景。

[执行流程](WORKFLOW.md)

历史方案背景。

## 专项维护索引

### 分支与标签交互

[07 分支与标签交互优化](07-branch-tag-interactions.md)

整体交互规范：分支标签、tag 显示、远端状态、引用浮层和快进菜单。
以下两份文档提供专项支持。

[03 严格快进](03-fast-forward.md)

双向快进与安全校验。

[06 远端引用状态](06-remote-ref-status.md)

过期跟踪分支、单引用删除及标签远端状态。

### 中文翻译

[01 中文翻译](01-localization.md)

唯一 JSON 词典、上下文定位及文案登记。

### 页面样式与项目切换

[02 页面样式](02-page-styles.md)

紧凑布局、文件列表密度、控件比例、差异视图返回图标与头像。

[04 项目切换](04-project-switch-loading.md)

缓存、阅读状态与异步保护。

### 提交列表时间

[08 提交列表时间显示](08-commit-list-time.md)

committer time 显示与拓扑 + 提交时间排序同源。

### 风控

[05 风控](05-risk-control.md)

遥测限制与合并审查。风控归属“功能补强”，按必须限制、无需限制、合并监控三类处理。

## 当前维护规则

### 文件维护规则

- 本目录记录“为什么、必须保留的行为、定位入口、恢复步骤和验证方法”。源码仍是实现事实来源。
- 上游移动文件或改名时，按符号与行为查找新入口，更新专项清单。行号不作为恢复依据。
- 文档中的“建议”“待实施”和“计划测试”不能记为已完成。实现合入后补充实际提交、测试结果及限制。
- 上游已有等价实现时优先复用，只补缺失行为，不重复维护第二套功能。
- 不将 `git checkout` 整体恢复源码文件、整提交重放或 `-X ours/theirs` 当成定制恢复方案。
- 一个历史提交可能同时包含翻译、样式、功能和生成文件。
- 用户工作区中与本轮同步无关的修改不覆盖、不自动归入 patch。
- 历史记录中的路径不构成永久排除，当前相关修改按清单审查。

### 功能记录格式

以 Markdown 源码直接阅读为准，不把标题、状态、时间和说明挤在同一行，也不用宽表格承载完整记录。

```markdown
#### 分支与标签交互优化

状态：已实现。
记录更新：2026-11-11。

- 悬停不改变原标签和数量按钮的位置。
- 浮层首项与原标签左上对齐，背景透明。
- 右键菜单打开期间保留来源浮层。

维护入口：[07 分支与标签交互优化](07-branch-tag-interactions.md)。
```

- 标题只写功能名，状态和日期独立成行。
- 每个行为一条，避免用多个分号串联不同要求。
- 维护入口放在行为之后；有多个链接时分别列出。
- “记录更新”表示本条文档最近核对时间，不表示实现或发布的日期。
- 实施时间有可靠证据时另记“实现日期”；不明时省略，不补猜测日期。
- 当前能力写入 FEATURES.md；历史批次按基线、变更、验证和限制分段记录。

### 执行入口

每次同步以 [FEATURES.md 的合并与增强流程](FEATURES.md#三合并与增强流程) 为准。

- 同步、冲突处理与增强适配在本地人工完成。
- 自动上游检测及同步汉化 PR 工作流已移除。
- 翻译仅运行 `bun run localize --repo <源码目录>`，不操作 Git。
- CI、网站部署和发布负责验证与交付。

## Bun 工具链恢复清单

### 声明与工作区

- 根 `package.json` 的 `packageManager` 为 `bun@1.4.4`。
- 工作区脚本使用 `bun run --filter`。
- 不恢复上游 pnpm 命令或 `pnpm.onlyBuiltDependencies`。
- 保留 `workspaces`、`trustedDependencies`，将 `bun.lock` 纳入版本管理。

### 安装与 Actions

- 安装使用 `bun install --frozen-lockfile`。
- 不要重新忽略锁文件，让 CI 每次从另一种锁文件迁移。
- 上游 pnpm 锁文件可保留用于同步比较，但实际安装由 `bun.lock` 决定。
- 现有内部包解析回归测试必须继续通过。
- CI、网站构建与中文版发布都使用 Bun 1.4.4；保留 Node 供既有 Node 脚本使用。
- 改包管理器声明时要同时核对 Actions 初始化步骤。

### 已有恢复验证记录

以下为当轮验证结果，不代表本轮重新执行。

- 只复制清单与 `bun.lock` 到临时目录、不带 pnpm 锁文件，Bun 1.4.4 冻结安装成功。
- 桌面子包的 core、design-system 链接和 Tauri CLI 解析正常。
- 根 `bun run build` 构建四个工作区通过，单元测试通过。

## 发布与网站维护

### 工作流与版本

- `.github/workflows/release-zh.yml` 只在推送 `vX.Y.Z` tag 时发布，另支持 `workflow_dispatch` 试运行。
- 试运行（手动 Run workflow）从清单取版本号，跑同一套测试与 Windows 打包、签名校验并上传 `windows-release-<版本>` 产物，但**不建 tag、不发 Release**；`检查 tag` 与 `softprops/action-gh-release` 两步只在 tag 推送时执行。发版前先用它验证编译与打包，避免出错后重复改版本号。
- 发布前核对根及桌面 `package.json`、`tauri.conf.json`、`Cargo.toml`、`Cargo.lock`、网站回退版本（`apps/website/src/lib/site.ts`）与演示窗口版本号（`AppFrame.astro`）与 tag 版本；`release-zh.yml` 的版本闸门已覆盖这七处，任一不一致会直接失败（试运行时同样校验，以清单版本为准）。
- 核对后运行测试、构建 Windows 安装包、签名及发布更新元数据。Windows 上 `cargo test` 用 `-j 2`，避开并行链接触发的页面文件不足。
- 不要恢复普通 push/PR、Release 事件或手动**发布**触发器；试运行只建产物，不能变成第二个发布入口。
- `.github/workflows/ci.yml` 与 `website.yml` 仅 `workflow_dispatch`。
- 上游同步按本地人工流程执行，不新建独立 upstream-sync 文件或自动同步工作流。

### 部分 Fetch 的 CI 夹具

保留部分 Fetch 的 CI 夹具修正。入口文件：
`apps/desktop/src-tauri/tests/git_engine.rs`。

用例：`group_fetch_reports_moved_refs_and_continues_after_remote_failure`。

- 使用本地临时远端与故意不可用的远端，不依赖外网。
- 明确区分首轮引用移动和后续无引用移动。
- 两种情况均须验证远端失败时仍报告 `partial`。
- 核对成功远端的变更及工作区不变。
- 修复应落在夹具状态构造，不能放宽生产断言。

### Website 与 Pages

- Website 构建注入 `SITE_URL=https://<repository_owner>.github.io/<repository_name>/`。
- URL 由当前仓库上下文动态生成，避免硬编码所有者。
- GitHub 仓库 Settings → Pages 必须已启用，Source 选择 **GitHub Actions**。
- 只有工作流文件不能代替 Pages 配置。

### 相关验证命令

以下命令不代表本轮已执行；工作流触发条件、版本清单与 Pages 设置另外人工核对。

翻译回归：

```bash
rtk bun run test:localize
```

网站构建：

```bash
rtk bun run website:build
```

部分 Fetch 夹具：

```bash
rtk cargo test --locked \
  --manifest-path apps/desktop/src-tauri/Cargo.toml \
  --test git_engine \
  group_fetch_reports_moved_refs_and_continues_after_remote_failure
```

## 历史记录

下方仅保留历史事实；其中“本次”“已暂存”等描述指当轮记录，不代表当前 Git 状态。

### 本次上游 0.27.0 合并

<details>
<summary>上游 0.27.0：19 个冲突文件合并与验证，结果已暂存</summary>

**基线**

- 本地 `4f38be3`。
- 上游 `7afb6b61df84ccca07a9cfa0a94354466402af84`。
- 应用版本统一为 `0.27.0`，包名仍为 `angkorgit-zh`。

**范围**

上游合并、中文翻译、页面样式、快进、项目切换与 Bun。

**变更**

- 已逐块解决 19 个冲突文件，未整文件选择任一方覆盖功能。
- 保留上游比较提交、路径/行号复制、仅匹配搜索、主题对比度、变基安全修复与 AI 请求兼容。
- 中文翻译：新控件、比较面板、复制提示、AI 预算错误及变基暂停消息已汉化。
- 配套测试断言和可重复翻译词条同步更新；更新日志与路线图吸收上游 0.27.0。
- 页面样式：保留 12px 摘要、紧凑菜单、Cravatar、透明表格加载。
- 吸收上游合成图层和固定边缘节点，不恢复旧工作区遮罩。
- 快进：独立严格快进命令、子模块同步包装、双向菜单与测试均保留，与新比较 API 共存。
- 项目切换：新增过滤/比较状态随项目缓存，适配过滤重查和选择优先级。
- 保留请求代次及已加载深度；新增五项受控竞态回归。
- Bun：保持 `bun@1.4.4`、工作区脚本、CI/发布入口、信任名单及中文更新渠道/公钥。
- 补入本机此前未跟踪的 `bun.lock`，升级应用版本记录，冻结安装已通过。

**验证**

- 全项目类型检查、全部工作区构建、单元测试通过。
- 混排检查、词典检查、冲突标记与差异格式检查通过。
- 完整 `cargo test --locked` 通过 80 项单元及 161 项集成测试。
- 严格快进 7 项、祖先判断 1 项、继续变基过滤 4 项定向通过。
- `clippy --all-targets -- -D warnings` 与 `fmt --check` 通过。
- Windows Rust 冷编译使用既有临时原生 Perl，经 `OPENSSL_SRC_PERL` 指定，未安装或更改系统。
- OpenSSL 缺调试 PDB 的链接警告不阻止测试。
- 完整测试发现预推送失败用例持有 `bare` 句柄时清理目录被拒绝。
- 增加 `drop(bare)` 后定向及全量复验通过，未改变生产推送行为。
- 界面完整测试 148 项中 143 首次通过、4 重试通过、1 失败。
- 持续失败为新增比较用例遗留“拣选”选择器，与既有“摘取”菜单不一致。
- 修正后该用例无重试重复 2/2 通过。
- 测试结束后 1420 无监听。

**限制与当轮状态**

- 四项首次失败分别为 Ctrl+F 焦点、分支浮层位置、外部 GitHub 导航错误和本地开发服务瞬时连接。
- 四项均保留为不稳定记录，未放宽断言。
- 未将后续定向通过写成完整套件一次性全绿。
- 合并结果已暂存；未执行合并提交、推送、打标签或发布。

</details>

### 本次上游 0.28.0 合并

<details>
<summary>上游 0.28.0：38 个冲突文件逐块解决，结果已暂存</summary>

**基线**

- 本地分支 `2b25c98`（`main`，0.27.9）。
- 上游 `5fbadc9`（`chore(release): 0.28.0`，投入时分离 HEAD）。
- 共同祖先 `7afb6b61df84ccca07a9cfa0a94354466402af84`。
- 版本统一为 `0.28.0`（根与桌面 `package.json`、`tauri.conf.json`、`Cargo.toml`、`Cargo.lock`、网站回退版本），包名仍为 `angkorgit-zh`。

**范围**

工具链/版本、Rust Git 引擎、IPC 与前端交互、AI 提示词、e2e、文档与网站。

**冲突处理**

- 38 个冲突文件均逐块解决，未整文件选择任一方。代码以 0.28.0 结构为准，中文与本地定制在冲突块内当场恢复。
- 上游新增保留：`run_hooked` 钩子执行、`BackgroundProcesses` 超时保留、`IndexLock` 批量丢弃、`AtomicBool` 分组取消、`paused_rebase`、`set_orig_head`、`submodule_changed`、`toastActionError` 重试入口、`HookOutput`/`CopyOutputButton`、`skipHooks` 与 `hookWarnings`、`useLayoutEffect` 定位、`branch_fast_forward` 命令与 `lib.rs` 导出（与上游 `rebase_abort` 共存）。
- 中文恢复：`paused_rebase`、`uncommitted_changes`、`IndexLock` 占用、分组锁与取消、钩子输入版本提示、`toastActionError` 文案、批量丢弃统计、全部拉取标题与统计行、钩子警告提示、拉取菜单、提交框跳过钩子提示、演示拉取结果、AI 三张提示词模板与 `report.ts` 解析（沿用本分支中文小标题与 `缺陷/风险/细节` 映射）。
- 文档与网站：`README.md` 保留中文发布与维护说明，未恢复上游 `cheat2001` 下载地址；`CLAUDE.md` 采用上游 0.28.0 测试清单（210 macOS + 1 clone 及钩子用例）；`docs/Roadmap.md` 保留中文结构、版本更新至 0.28.0 并补入事后钩子条目；网站版本号与 `site.ts` 回退版本同步到 0.28.0。
- e2e：上游新增的 post-hook/丢弃用例保留，选择器依据现有中文界面修正（`搜索提交…`、`最近仓库`、`拉取选项`、`跳过钩子拉取`、`推送选项`、`跳过钩子推送`、`强制推送`、`拉取（变基）`、`提交摘要`、`跳过钩子`、`丢弃更改…`、`丢弃`），钩子警告与失败弹窗仍断言英文（该组件尚未汉化）。
- 词典未新增条目：AI 输出与钩子警告属运行时文本，不登记进 `zh-CN.json`。

**被上游取代的本地实现（记录，不恢复旧结构）**

- `ai_cli` 超时改为上游后台进程保留与 `run_test_tree` 断言，本地“N 秒后超时”错误消息与 `capture_tree_child` 断言被取代。
- `group_update` 取消标志改回上游 `AtomicBool` + 后台钩子轮询，本地 `Mutex<bool>` 版本废弃。
- `stage` 丢弃改用上游 `IndexLock`，本地 `discard_to_head` 单文件路径废弃（行为由 `restore_from_head`/`remove_staged_addition` 覆盖）。
- `hooks` 改用上游 `run_tree`，本地 `capture_tree_child` 包装与 `{name} 钩子无法运行` 消息不再使用。

**当时待恢复、本轮已补齐的汉化项**

以下三项在本轮补齐（明细见“本轮补齐的汉化项”）：`hookWarnings.tsx` 的 toast 与操作文案、`HookFailedDialog.tsx` 的 `HookWarningDialog`/`CopyOutputButton`/关闭按钮、`error.rs` 的 `Hook`/`HookTimeout` 消息。`ai_cli` 仍存英文提示，留在后续批次。

**本轮补齐的汉化项**

- `error.rs`：`Hook` → “{hook} 钩子失败（退出码 {status}）。”，`HookTimeout` → “{hook} 钩子未在 {seconds} 秒内结束”加“。AngKorGit 无法确认所有钩子进程已退出。”/“，已停止。”；单测与 `core/hooks.rs`、`git_engine.rs` 断言同步。
- `hookWarnings.tsx`：toast 标题“{hook} 钩子未运行/超时”、说明“{repo} 中未撤销任何更改。”、操作“查看输出/查看详情”、“正在运行 {hook}…”。
- `HookFailedDialog.tsx`：`HookWarningDialog` 标题与说明、`CopyOutputButton` 文案与 toast、空输出提示、关闭按钮。
- `Toolbar.tsx` 拉取菜单“跳过钩子拉取”、`WelcomePage.tsx` 分组菜单“全部拉取（不运行钩子）”、`GroupUpdateDialog.tsx` 钩子警告拼接不再产生“。 ”双分隔。
- `ipc.ts` 演示模式钩子消息汉化；`localize` 脚本本轮替换 11 处（4 文件），待译清单 1760 条留待后续批次。

**验证**

- `bun install --frozen-lockfile` 无变化（596 installs / 733 packages）。
- `bun run typecheck` 四个工作区 0 错误；`bun run test` 48 文件 / 410 项通过；`bun run build` 四个工作区构建通过。
- `bun run check:copy` 扫 207 文件无中英混排；`bun run check:dict` 无错误；`bun run test:localize` 55 项通过。
- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通过。
- Playwright 完整界面 182 项：180 通过、1 不稳定（`graphMenuTitles.spec.ts` 首轮失败重试通过）、1 稳定失败（`text selection in a diff survives the right-click copy menu`，`--repeat-each=2` 为 1 通过 1 失败，按不稳定记录，未放宽断言）。
- 冲突标记检查：除 `apps/desktop/src/core/demo.ts` 与 `tests/unit/conflicts.test.ts` 的演示/夹具文本外无残留。

**风控逐项结论（基线 0.28.0）**

- RC-A01 网站构建遥测：保留，四个 Astro 入口仍显式 `ASTRO_TELEMETRY_DISABLED=1`；上游未改动该依赖或脚本。
- RC-B01–B06 全部保留：Cravatar 头像、中文版更新端点与公钥（与 `zh-dict/updater-pubkey.txt` 一致）、后台获取与远端 Git、云/本地 AI 与 CLI、托管平台账号、PR 与 AI 审查；未新增限制。
- RC-C01–C07 未见新增：上游 0.28.0 依赖未变，自有源码无遥测 SDK、崩溃上报、注册/许可证/订阅、强制升级封锁、云端核心前置、完整应用内 PR Review 或插件加载器入口。

**功能清单逐项结论（抽核）**

- 完整保留：严格快进双向菜单与引擎、远端标签状态与来源删除、项目切换快照与过期保护、中文 AI 提示词与报告解析、Cravatar、紧凑样式与局部加载、Bun 工具链与中文发布渠道。
- 上游已等价实现：`tooltip`/`error` 重试入口（`toastActionError`）、钩子失败与警告弹窗、`IndexLock` 批量丢弃、分组取消。
- 已补齐（本轮后续提交）：detached HEAD 作为快进来源（见 03）——Rust `fast_forward`/`can_fast_forward` 接受 `HEAD`，图与侧栏菜单支持“将所选本地分支快进到当前 HEAD”并隐去反向入口，新增 2 个 Rust 用例与 1 个 e2e 用例。

**限制与当轮状态**

- `cargo test` 最终通过：先执行 `cargo clean`（23.4 GiB），vendored OpenSSL 需要完整 Perl，用 `OPENSSL_SRC_PERL=D:\bin\perl\perl\bin\perl.exe` 后编译成功；并行链接撞到 Windows 页面文件不足（os error 1455），改用 `cargo test --locked -j 2` 通过，共 336 项（98 lib + 211 git_engine + 9/10/7/1 其他套件），0 失败。
- 汉化后同步修正两处 Rust 断言：`error::tests::busy_operations...` 与 `git_engine` 的 `uncommitted changes`、`in the way` 改为中文文案。
- 上述不稳定项保留原断言，未改写为通过。
- 合并结果与后续汉化提交已入库；推送、打标签与发布未执行。

</details>

### 本次上游 0.29.0 合并

<details>
<summary>上游 0.29.0：20 个冲突文件逐块解决，全套检查通过</summary>

**基线**

- 本地分支 `sync/upstream-0.29.0`，fork 基线 `7360fd2`（0.28.4）。
- 上游审查范围 `5fbadc9`（0.28.0）→ `4fe8944`（0.29.0 后 6 个提交，共 10 个提交）。
- 目标应用版本 `0.29.1`：上游提交 `2d2b422` 已占用 `v0.29.0` 标签，按不移动既有标签的规则升到 0.29.1。
- 包名仍为 `angkorgit-zh`；依赖无变化，`bun.lock` 未改。

**范围**

工具链/版本、Rust 引擎与 forge 浏览、IPC 与提交图缓存、差异复制、克隆对话框、网站与文档、中文词典。

**冲突处理（20 个文件、23 个块）**

- 版本与清单：`package.json`、`apps/desktop/package.json`、`Cargo.toml`、`Cargo.lock`、`tauri.conf.json`、`site.ts` 统一 0.29.1，保留本 fork 名称与发布身份。
- `core/remote.rs`：采用上游 `result` 闭包、子模块跳过与目录缺失检查结构，保留中文本地消息；账户拒绝消息保留中文。
- `http.rs`：采纳上游 `link`/`next_page` 分页字段，保留中文错误。
- `graph/store.ts`：保留本地 `activate`/`forget`/滚动位置快照，新增上游 `open(path)`——必要时先 `activate` 再 `reload`，`reload` 仍带 `refreshFind` 参数与滚动锚定；上游“迟到的 reload 不切换仓库”保护由 `reload` 开头的 `lastPath` 判断承担。
- `ipc.ts`：采纳上游 `configGet(path, key, local)` 签名，演示用户名保留中文。
- `WorkingCopyPanel.tsx`：采纳上游“缺少摘要”第三种提示状态，译为“填写提交摘要后即可提交”。
- `DiffPanel.tsx`：同时保留本地返回箭头 `ArrowLeft` 与上游 `FileDiffIcon`；丢弃上游 `X`（本地已改为返回箭头，类型检查据此报未使用并已移除）。
- `AccountsTab.tsx`：三条令牌范围提示合入上游 `read_api` / `read:workspace:bitbucket` 新要求，保持中文。
- 网站：`site.ts` 保留 `transtone/angkorgit-zh` 地址与中文描述，吸收上游 `sponsor` 字段替代 `buyMeACoffee`；`Footer.astro`、`Questions.astro` 改为“GitHub 赞助”；`HeroGraph.astro` 仍用 `SITE.latestVersion`。
- 文档：`CHANGELOG.md` 清理误合入 0.27.2 内的上游未发布英文块，新建中文 `0.29.1` 段并保留上游 `0.29.0` 英文段与链接；`docs/Roadmap.md` 保留中文列表、版本更新至 0.29.0 并补入“从已连接账户克隆”条目；`README.md` 保留中文构建步骤，丢弃插进代码块的上游安装命令。
- e2e：`smoke.spec.ts` 采纳上游新增断言并把选择器改为中文界面（`填写提交摘要后即可提交`）。

**功能清单逐项结论**

- 完整保留：双向严格快进、远端标签状态与来源删除、项目切换快照与过期保护、提交时间列、紧凑样式与局部加载、Cravatar（现为 `www.n.cn` 头像源）、透明表格加载、AI 中文提示词与 `report.ts` 解析、Bun 工具链与中文发布渠道。
- 上游新增并接入：`open(path)` 提交图入口与迟到 reload 保护（与本地快照并存）、从已连接账户浏览/搜索仓库（`AccountRepositoryPicker`、`forge_repositories.rs`、`packages/core/src/forge/repositories.ts`）、分组更新跳过子模块、差异“复制为差异”、同名标签页父目录提示修复、提交按钮摘要提示。
- 未被覆盖的本地行为：提交图快照与滚动位置、返回箭头、单远端去前缀、标签远端状态，均在新结构中直接可用。

**风控逐项结论（基线 0.29.0）**

- RC-A01 保留：`apps/website/package.json` 四个 Astro 命令仍显式 `ASTRO_TELEMETRY_DISABLED=1`。
- RC-B01–B06 保留：Cravatar 头像、中文更新端点与公钥（与 `zh-dict/updater-pubkey.txt` 一致）、后台获取与远端 Git、云/本地 AI 与 CLI、托管平台账号、PR 与 AI 审查。新增的账户仓库浏览沿用已保存的托管平台令牌，属 B05/B06 已有能力扩展，未新增限制。
- RC-C01–C07 未新增：依赖无变化；新增网络入口只有托管平台仓库列表 API（`api.github.com`、`api.bitbucket.org`、自托管 `api/v3|v4`），无遥测、崩溃上报、注册/许可证/订阅、强制升级封锁、云端核心前置、完整应用内 PR Review 或插件加载器。

**翻译**

- `bun run localize --repo .` 替换 18 处（7 文件），二次执行为 1 处幂等修正；新增 40 条词典条目（`clone.accounts.*`、`clone.url.*`、`diff.copyAsDiff`、`diff.copiedAsDiff`、`commit.tooltip.summaryMissing`、`settings.token.*`、`forge.repositories.*`、`remote.groupUpdate.*`）。
- 新增界面与错误文案汉化：仓库浏览空态/加载/分页/重试/无效克隆地址、克隆对话框“浏览已保存账户”与 URL 说明、账户令牌范围提示、forge 浏览错误、分组更新子模块跳过与目录缺失。
- 多行 Rust 消息（`refused_account_message`）与跨行 JSX 说明（克隆对话框 `DialogDescription`）无法按行命中词典，保留人工维护并在源码中直接为中文。

**验证**

- `bun install --frozen-lockfile` 无变化（596 installs / 733 packages）。
- `bun run typecheck` 四个工作区 0 错误；`bun run build` 全部工作区通过。
- `bun run test` 51 文件 / 422 项通过（首轮 1 项失败：`forgeRepositories` 断言仍用英文错误，改中文后全绿）。
- `bun run check:copy` 209 文件无中英混排；`bun run check:dict` 无错误（1530 条词条、251 条前缀重叠提示）；`bun run test:localize` 55 项通过。
- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings` 通过（含一处本地测试 `manual_contains` 修正）。
- `cargo test --locked -j 1` 通过 352 项（106 lib + 219 git_engine + 7 + 9 + 10 + 1），0 失败。
- Playwright 完整界面 190 项全部通过（首轮 4 项失败均因新用例沿用英文选择器：`Pull`、`Retry`、`Side-by-side diff`、`Copy as diff`，改中文选择器后无重试用例 4/4、全套 190/190 通过）。

**限制与当轮状态**

- `cargo test` 首次链接因 Windows 页面文件不足（os error 1455）失败，改用 `-j 1` 通过；`OPENSSL_SRC_PERL=D:\bin\perl\perl\bin\perl.exe` 提供完整 Perl。
- `docs/local-customizations/FEATURES.md` 基线更新为 0.29.0，风控审计基线更新为 `4fe8944`。
- 合并提交在本轮完成后创建；推送、打标签与发布未执行。

</details>

### 合并与验证记录

<details>
<summary>0.29.x 上游同步摘要：见“本次上游 0.29.0 合并”</summary>

上游 `5fbadc9` → `4fe8944`，fork 基线 `7360fd2`，目标版本 `0.29.1`。20 个冲突文件逐块解决；类型检查、构建、422 项单测、352 项 Rust 测试、190 项界面测试均通过。明细见上方[历史记录中的本轮合并](#本次上游-0290-合并)。

</details>

<details>
<summary>0.27.0 发布测试修复：Ctrl+F、远端弹窗与失败产物保存</summary>

**基线**

发布日志 `115372757160` / 合并后 0.27.0。

**范围**

02、04、发布测试。

**变更与实现提交**

- 修复表格加载时整体停用快捷键导致 Ctrl+F 失效。
- 导航处理单独检查 blocked。
- 首载及手动刷新添加受控回归。
- 远端弹窗用准确 URL 的本地响应去除外网依赖。
- CI/发布失败时保存 test-results。

**实际验证**

- 修复前慢查询回归稳定失败。
- 修复后专项 3/3、原 mod+f 用例无重试重复 3/3。
- 最终完整界面 149 项退出 0：148 首次通过、1 启动用例重试通过、0 最终失败。
- 类型检查、单元测试、前端构建与工作流 YAML 检查通过。

**限制与未解决项**

- 启动画面用例仍有一次不稳定记录。
- 未触发远程发布，测试服务已关闭。

</details>

<details>
<summary>0.27.0 合并记录：仓库过滤与比较缓存、中文及 Bun 适配</summary>

**基线**

`4f38be3` / `7afb6b6`（上游 0.27.0）。

**范围**

01–04、Bun。

**变更与实现提交**

- 19 个冲突文件逐块合并。
- 新搜索过滤/比较模式按仓库缓存，修复过滤重查与点击竞态。
- 保留中文、紧凑样式、严格快进及透明局部加载。
- 同步 0.27.0 版本和 Bun 锁。

**实际验证**

- 类型检查、工作区构建、单元测试、混排/词典检查通过。
- 完整界面 148 项：143 首次通过、4 重试通过、1 中文选择器失败。
- 修正后该用例无重试重复 2/2 通过。
- Rust 80 单元 + 161 集成通过，clippy/fmt 通过。

**限制与未解决项**

- 4 项界面不稳定记录保留。
- 未重跑完整界面套件或远程发布，未生成安装包。

</details>

<details>
<summary>四项文档建档：源码核对与方案记录</summary>

**基线**

`6d93adb` / 未进行新合并。

**范围**

四项文档建档。

**变更与实现提交**

源码核对与方案记录。

**实际验证**

文档检查。

**限制与未解决项**

后续实施记录见下方。

</details>

<details>
<summary>Bun 1.4.4 发布测试修复：内部包模块解析与干净安装回归</summary>

**基线**

本次发布测试修复 / Bun 1.4.4。

**范围**

04 模块解析。

**变更与实现提交**

- Vitest 补齐桌面与两个内部包源码映射。
- 测试等待动态导入并验证标签注册。
- 增加真实工作区导入回归测试。

**实际验证**

- Windows 本机及临时干净安装均 322/322。
- 类型检查、前端生产构建通过。
- 旧配置配合新测试可稳定复现模块缺失。

**限制与未解决项**

- 未重跑远程 Ubuntu 发布。
- 不移动已有 `v0.26.2` 标签。

</details>

<details>
<summary>项目切换与透明加载：内存快照、异步隔离和阅读状态恢复</summary>

**基线**

本次工作区 / 未进行新合并。

**范围**

02、04。

**变更与实现提交**

- 仓库/图内存快照、请求隔离。
- 滚动与选择恢复、表格透明加载。
- 键盘切换及关闭生命周期。

**实际验证**

- 全量单测 321/321 通过，其中项目切换专项 15 项。
- 全项目 typecheck、check:copy、check:dict、diff --check 通过。
- 新增 e2e 重复三轮 6/6，最终无重试 2/2，已有搜索/快进相关 4/4。

**限制与未解决项**

- 首次 e2e 打开演示仓库超时，重试和后续三轮通过，原因未确认。
- 未测真实 Tauri 仓库耗时/内存。

</details>
