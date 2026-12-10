# 文档架构的初始化与迁移

本页适用于新项目初始化与现有项目迁移。分类和职责见[文档架构](document-architecture.md)，固定术语见[文档术语表](glossary.md)。

## 接入 `REPO_ENTRY`

根目录的 `AGENTS.md` 是 `REPO_ENTRY`。用一两句话概述仓库用途、主要组成及其关系，链接仓库的 `DEV_GUIDE`。**不允许堆砌组成部分的细节、实现或规格，必须保持精简。** 按主要维护范围列出模块并链接其 `DEV_GUIDE`。模块的 `DEV_GUIDE` 可继续索引成员模块。

仓库和模块的职责划分、索引要求与放置位置见 [`DEV_GUIDE`](document-architecture.md#2-dev_guide)。

`REPO_ENTRY` 的指导性文字**仅限于**以下两条必读要求。接入时补上指向项目实际位置的链接。

- 开始修改前，必须先阅读仓库的 `DEV_GUIDE`。处理具体模块前，必须阅读所有涉及模块的 `DEV_GUIDE` 和相关 `SPEC`，并按触发条件查阅 `DEV_MATERIALS`。
- 新增或修改文档前，必须阅读[文档架构](document-architecture.md)，并按其中的分类与放置原则确定归属。

## 配套检查与任务查询

1. **列出本轮要检查的文档**。如果第一轮只接入仓库入口和元文档，可以先检查 `AGENTS.md`、仓库的 `DEV_GUIDE`（`docs/DEVELOPMENT.md`）和 `docs/meta/` 下的 Markdown。模块迁移时，把它的 `DEV_GUIDE` 和相关 `SPEC` 加入检查范围。
2. **检查文档链接**。执行仓库自己的文档链接检查命令，确认目标文件和链接指定的章节都存在。在仓库的 `DEV_GUIDE` 中记下这条命令、在哪个目录执行，以及它会检查哪些文档。
3. **实际走一遍入口**。有模块完成迁移后，选一个模块，从 `AGENTS.md` 打开它的 `DEV_GUIDE`，再打开相关 `SPEC`。把这条路径记在仓库的 `DEV_GUIDE` 中，供下次复查。

采用 [`SPEC_TASK_BLOCK`](document-architecture.md#11-spec_task_block) 时，按其 [JSON Schema](spec-tasks.schema.json) 校验，跳过代码示例中的标记。检查任务 ID 在仓库内唯一，并核对 `done` 任务的 `verification` 结果为 `passed`（若附带 `report` 路径则一并检查目标存在）。任务查询支持按状态、ID 和验收类型筛选，结果均能定位到原文件和章节。

## 新项目初始化

将元文档置于 `docs/meta/`，按放置规则建立仓库和各有需要的模块的 `DEV_GUIDE`。接入[配套检查与任务查询](#配套检查与任务查询)，并在 `REPO_ENTRY` 中提供入口和必读链接。

## 现有项目迁移

一次性为旧模块补齐 `SPEC` 容易把现有实现误记成已确认的约定。已有仓库分两阶段迁移。

1. **搭建入口**。将元文档归置于 `docs/meta/`，盘点并按[文档架构](document-architecture.md)归置相关内容，把 `AGENTS.md` 中的开发要求移到仓库和相应模块的 `DEV_GUIDE`。接入[配套检查与任务查询](#配套检查与任务查询)后，更新 `REPO_ENTRY` 的入口与必读链接。
2. **逐步补齐**。修改旧核心模块时，建立或补齐相应的 `DEV_GUIDE` 与适用的 `SPEC`。把本次迁移范围内的已确认行为写入 `SPEC`，并用 `SPEC_TASK_BLOCK` 记录提交或交接时仍需实现或验收的行为。
