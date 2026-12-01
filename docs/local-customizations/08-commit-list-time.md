# 08 提交列表时间显示

状态：已实现。记录更新：2026-12-01。功能登记见 [FEATURES](FEATURES.md)。

上游基线用 author time 显示、用 committer time 排序，两者在 rebase、cherry-pick、merge、`commit --amend` 之后会分离，列表里就会出现“13 天前”排在“12 天前”下面。本文件规定时间显示口径，避免再按 author time 显示。

## 排序与显示的对应关系

- 排序由 `apps/desktop/src-tauri/src/core/history.rs` 决定：`Sort::TOPOLOGICAL | Sort::TIME`，即拓扑优先（父提交永远排在子提交之后），并列时按提交时间（committer date）降序。等价 `git log --topo-order`，不使用 `--date-order` 或纯时间序，否则图里会出现向上的边。
- 显示必须与排序键同源：提交图日期列、提交详情头部、文件历史面板一律使用 `commit.committer.time`。
- 作者撰写时间只在提交详情的作者信息处显示；作者与提交者不同时保留“由 X 提交”提示。
- `timeAgo` 的天数是向下取整，跨天边界会出现相邻两行同为 11 天前或 12 天前，这属于正常取整，不构成排序问题。

## 合并上游时整体核对

| 层次 | 主要入口 | 核对内容 |
| --- | --- | --- |
| 提交图 | `features/graph/GraphRow.tsx` 日期列 | `timeAgo` 与 `formatDate` 取 `commit.committer.time`，不是 `author.time` |
| 提交详情 | `features/inspector/CommitDetails.tsx` | 头部时间取 `committer.time`；作者信息块保留 `author.time` |
| 文件历史 | `features/history/FileHistoryPanel.tsx` | 行内时间取 `committer.time` |
| 引擎 | `core/history.rs` | 排序仍为 `TOPOLOGICAL \| TIME`；改动排序必须同步上述三处显示 |

前端路径位于 `apps/desktop/src/features/`，引擎路径位于 `apps/desktop/src-tauri/src/`。上游若已把显示改成 committer time，直接以上游实现为准，删除本条恢复要求。

## 验证范围

- `tests/unit/graphRowDate.test.ts`：author 与 committer 时间相差 390 天的提交，行内只渲染 committer 时间。
- 真实仓库验证：取一个 rebase 过的仓库，确认列表相邻行的时间不再逆序，并核对提交详情中作者时间仍可见。

```bash
bun run --filter @angkorgit/desktop typecheck
bunx vitest run tests/unit
```
