# 01 中文翻译维护清单

状态：已有实现，合并上游后持续维护。流程背景见 [Localization.md](../Localization.md)，整体入口见 [README](README.md)。

## 直接执行翻译

```bash
bun run localize --repo <源码目录>
```

脚本由 Bun 执行，在维护时直接应用词典到源码，不引入运行时 i18n，并生成待译清单（默认 `zh-dict/pending.tsv`）。允许工作区有未提交修改；不操作 Git，也不修改版本号或 fork 发布地址。翻译会修改命中的本地文件，完成后自行审阅 diff。

CLI 为 `bun run localize --repo <目录> [--dict-dir <目录>] [--include-claude-md] [--help]`。`--dict-dir` 指定词典目录，`--include-claude-md` 将 `CLAUDE.md` 纳入翻译，`--help` 显示帮助。旧 PowerShell 脚本及其测试已移除；版本、渠道适配、合并和交付均按手动维护流程处理。

## 必须保留的行为

- 界面操作、提示、空状态、错误、无障碍名称使用完整简体中文，不留下“中文 + 半句英文”。
- 保留 Git 状态码、命令名、ref、远端名、文件路径、模板变量、配置键和第三方品牌；不通过替换标识符实现翻译。
- 同步翻译可访问名称对应的 e2e 选择器；中文子串容易重合，必要时使用精确匹配。
- 变基冲突提示引导“继续变基”，不能统一描述为“提交完成”；摘取、合并等状态分别表达。
- 新增或调整界面文案必须同步登记唯一词典 `zh-dict/zh-CN.json`，包括远端引用状态的菜单、提示、错误与可访问名称；不得只在 TSX/Rust 写中文而遗漏词典。
- 服务端输出可保留原文，不把原始诊断当漏译；自有错误说明及恢复操作仍需中文。
- AI 助手的长文本输出用简体中文：提示词在 `packages/core/src/ai/capabilities.ts` 的 `SYSTEM` 与 `EXPLAIN_SHAPE`、`REVIEW_SHAPE` 中固定要求中文，代码、路径、标识符、commit type 和引用行保持原样。文件级「用 AI 解释」「用 AI 审查」的小标题（`**功能简介**`/`**改动**`/`**值得检查**`、`**概述**`/`**发现**`/`**结论**`）、严重度词（`缺陷 | 风险 | 细节`）和结论枚举（`可以合并`/`需要修改`/`需要再确认：…`）是提示词的一部分，与 `packages/core/src/ai/report.ts` 的解析正则成对维护。
- AI 生成的运行时文本不经过 `zh-dict/zh-CN.json`：词典里同名英文（如 `website` 作用域的 `What it does`）不会改变 AI 输出，合并后靠改提示词恢复，不要把 AI 文案登记成词典条目。

## 维护入口

- `zh-dict/zh-CN.json`：唯一权威词典，以稳定语义 ID 为键，在同一条目维护 `source`、`target` 及可选 `locations`。已迁入 1478 条传统规则并补充上下文词条；迁移条目保留稳定生成键、`scopes`、`anchor`、`mode`，不恢复并行 TSV 词典。
- `zh-dict/pending.tsv`：生成且被 Git 忽略的报告，包含待译候选、漂移、未解析和歧义位置；不提交，不作为翻译来源。
- `zh-dict/protect.txt`、`zh-dict/skip-files.txt`：保护技术内容及排除手工维护文件。
- `scripts/localize.mjs`：Bun 纯翻译与待译扫描，不操作 Git、版本或发布地址。
- `scripts/check-copy.mjs`、`scripts/copy-allowlist.json`：中英混排检查及真正的技术术语允许表。
- `scripts/check-dict.mjs`：JSON schema、锚点、位置、重复和重叠检查。
- `tests/unit/localization.test.ts`：文案、模板变量、技术内容保护。
- `tests/e2e/smoke.spec.ts`：中文可访问名与实际交互。
- `README.md`、`docs/`、`apps/website/`：手工维护内容，需要人工吸收上游变化。

## 合并后的恢复步骤

1. 查看新增或修改的用户可见文案，结合生成的 `zh-dict/pending.tsv` 审阅；待译数量下降不等于汉化完整。
2. 整句词条优先，传统单词规则必须锚定或使用 `whole`，保留最长源优先。上下文专用文案用 `locations` 的精确文件、组件与 JSX 属性定位，经 TypeScript/TSX AST 识别字符串/JSX 内容，不对组件外同文或代码标识符做文本替换；须唯一匹配，不按行号定位。
3. 文案变动同时修改 `zh-CN.json` 与源码，保留稳定 ID。已确认的旧译放入 `previousTargets`，只在限定位置纠正；未知英文或中文漂移、位置未解析或歧义须人工审阅，不盲目覆盖。`ChangeFilter` 中仅“全部”按钮的 `title` 将 `Show all files` 译为“显示全部变更”，按钮标签仍为“全部”，其他全局用法仍为“显示全部文件”。
4. 多行 Rust 消息、JSX 文本、模板插值和状态相关说明人工核对；词典无法表达的改动直接在源码适配并记录原因。
5. 对照新的状态判断检查翻译是否改变分支行为，尤其工具栏、命令面板的拉取/推送及失败恢复入口。不要只改显示词而遗漏以文案判断的旧逻辑。
6. 已增加的局部加载用语为“正在加载…”“正在刷新…”“刷新失败，重试”；上游合并后不要把缓存后的后台刷新改回“正在打开项目”。这些属于本地手写交互文案，按表格加载行为核对。
7. 适配测试；不要把普通英文加入允许表来绕过混排检查。
8. 保留中文下载/更新渠道及公钥相关定制，吸收上游说明时不改回上游发布地址。发布渠道本身不在本轮实施范围内。
9. 上游合并会把 AI 提示词整体覆盖回英文，必须成对恢复三处，否则出现「中文界面 + 英文回答」或「中文小标题 + 丢配色」：
   - `packages/core/src/ai/capabilities.ts`：`SYSTEM` 里“用简体中文回答，代码/路径/标识符/commit type/引用行原样”那句；`EXPLAIN_SHAPE`、`REVIEW_SHAPE` 的中文小标题、严重度词与结论枚举。
   - `packages/core/src/ai/report.ts`：`VERDICT_LABEL` 认 `结论`，`VERDICT_DANGER`/`VERDICT_SAFE` 认「需要修改/必须修复/不可以合并」「可以合并/可以合入/看起来安全/没有问题」，`SEVERITY_PREFIX` 认「缺陷/风险/细节」并映射回内部 `bug|risk|nit`。只改提示词不改这里，结论条会失去配色、严重度徽章消失。
   - `tests/unit/aiCapabilities.test.ts`（四处提示词断言）、`tests/unit/aiReport.test.ts`（中文审查解析用例）：上游覆盖提示词后这些断言会一起失败，正好用作恢复检查。
   检测方式：`rtk bun run test -- tests/unit/aiCapabilities.test.ts tests/unit/aiReport.test.ts`，再在界面上对同一 diff 跑一次「用 AI 解释」和「用 AI 审查」目检。

## 验证

```bash
rtk bun run check:dict
rtk bun run check:copy
rtk bun run test:localize
rtk bun run test -- tests/unit/localization.test.ts
```

涉及菜单、弹窗、冲突指引或可访问名称时，再运行对应 e2e；交付前按总入口运行公共门禁。

人工验收：项目切换加载、快进的两个方向、工作副本冲突提示、拉取/推送失败恢复均完整中文；分支名和路径原样显示，点击行为正常。翻译脚本二次应用不应产生新的错误替换。

## 合并时容易丢失的内容

- 上游新增英文条件与本地中文按钮不匹配，导致失败弹窗或获取时间更新失效。
- 翻译了界面却未同步测试选择器，或中文子串匹配命中多个元素。
- 词典恢复了普通文本，但遗漏手写的状态相关说明。
- AI 提示词被上游覆盖回英文，回复重新变成英文小标题与英文正文；或只恢复了提示词没恢复 `report.ts` 正则，中文结论条失去配色和严重度徽章（半中半英、功能静默降级，测试以外的界面最难发现）。
- 手工中文文档整体恢复后漏掉上游新的事实。文档保留与上游有效变化迁移要同时进行。
