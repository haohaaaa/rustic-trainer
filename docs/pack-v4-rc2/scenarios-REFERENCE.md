# RC2 装配与分享场景 S1–S17

每次从干净的虚构上下文开始。文件位于`cases/assembly/` 下。默认安装 packs 中每份清单的对应发布，文件名只标识样本，实际入口都视作包根 pack.json。未提供的包未安装。`cases/assembly/updates` 中相应文件仅在明确升级时替换旧发布。除特设反例外，所有文件、预制体和引用的原生资源均可用，所有列出的层文件都是不同包内路径。支持人物 6 和重绘确认，未知未来能力不受支持。没有额外的游戏文件占用。

目标 player，实际角色 100000，初始表现均为 original，发丝可用。原装有独立槽 10、11、20、108，键唯一，原生模型依次为 demo/body.pfb、demo/head.pfb、demo/original.pfb、demo/base.pfb。原生无额外映射或发丝要求。原生资料确认 vanilla:ashley 脚型，demo/body.pfb 索引 4 有效，99 越界。除 S9 单独设定的资料外，其他入口使用的显式推荐均可在玩家使用。另一目标和所有 overlay 初始关闭。默认不预授权，需确认时分别推演同意和拒绝。

1. **S1** 按 [session](cases/assembly/shares/session.json) 逐批操作。列出有序模型、稳定槽、有效文件来源、表现、活动依赖和撤销历史。给出规范导出。分别在原会话和新导入的会话撤销最后一批。
2. **S2** 只把 salon 的 long 编辑目标换成 `{"key":108,"pfb":"demo/short.pfb"}`。再分别测试重复添加眼镜、编辑原记录、先藏后建同键槽、短发批次推荐并显式选择 action_voice=ada。最后将眼镜合入短发批次并去掉独立眼镜请求。
3. **S3** 把基础改为黑长裙，依次撤下两次重绘。另测队友同时穿同款白裙且其余来源一致。再单独导入 [local](cases/assembly/shares/local.json)，人为置 unsafe 为真、拒绝授权、升级目标，各自观察结果。
4. **S4** 卸下 school 后导入 [weekend](cases/assembly/shares/weekend.json)，切到裙子。安装升级发布后选白色或红色，再与鞋的 none 或 match 组合。用 wardrobe 的 hats 从金发加帽和眼镜改成只保留眼镜。对照 [tail](cases/assembly/shares/tail.json)。
5. **S5** 导入 [legs](cases/assembly/shares/legs.json)，尝试单独隐藏袜子、撤销整批、去掉 covers、使用索引 99。另在 atlas 基础上直接加入 socks:pin。
6. **S6** 替换 school 为 2.1.0，再导入 S1。另测仅改分享中的 school 版本使其与新包一致、仅将 atlas 升到 1.1.1 且从旧配方删除 color、仅构建号变化、降级、0.x 和预发布。
7. **S7** 导入 [direct](cases/assembly/shares/direct.json)、[original](cases/assembly/shares/original.json)。尝试只开启 display，再同时启用 atlas 的 overlay，切换 display 的 mode，最后只关 atlas。
8. **S8** 对 [future](cases/assembly/future.json) 分别给出核心结构和能力判定。删除必需声明后重查。自行设计一个看似通过结构但无法按语义应用的样例。

## 表现、导出与升级

9. **S9** [studio](cases/assembly/shares/studio.json) 使用的三个 leon 为虚构资料键。依次假定没有资料、当前构建仅支持动作库的 leon、三个项目均支持。对照未请求表现、只选动作库、显式选择全部项目、更换为 partner。另把名字改为拼写错误但 ID 语法合法的 leom。不要依赖游戏常识。
10. **S10** 分别导出 [pair-add](cases/assembly/shares/pair-add.json)、[pair-hide](cases/assembly/shares/pair-hide.json)、[reused-key](cases/assembly/shares/reused-key.json)、[keep-index](cases/assembly/shares/keep-index.json)。逐个标出每次创建的槽位身份、单删结果、成组候选、再导入后依赖与索引。另将 pair-add 的基础改为 null，删除 atlas 来源，原装槽位不变。
11. **S11** [hat](cases/assembly/shares/hat.json) 在原版和仅替换 [hatpack](cases/assembly/updates/hatpack.json) 后分别严格和兼容导入。把裸串换成省略 with 的对象，再试直接 add 与 replace。保持同一输入，改记录为新版、版本仅补丁号升高、移除显式默认。分别推导输出或拒绝原因。
12. **S12** [evening](cases/assembly/shares/evening.json) 仅升级 [wardrobe](cases/assembly/updates/wardrobe.json)。对照旧裤子、应用 evening 预设后同时显式指定裤子、只升级 school。再从新版中删掉 len.default，或把它改为不存在的值。区分交互式新建与导入旧文件。
13. **S13** 对 [结构探针](cases/assembly/regressions.jsonl) 每行分别按 RC2 核心和组合 Schema 独立判断。自行构造至少一组合法的其他官方扩展、同名私有元数据和非法嵌套人物载荷，避免只按文本搜索键。仅把 S3 的目标包版本替换为 2.0.0+repack，分别推导普通依赖、严格交换与修复请求的结果。

## 扩展、条件选择与迁移

14. **S14** [空容器与具名扩展](cases/assembly/envelopes.jsonl) 和 [结构边界](cases/assembly/invalid-envelopes.jsonl) 每行独立应用，不混装相同 ID。分别核对核心、人物组合和语义阶段。假定不支持 std.future.v1。哪些空对象可以在保持协议语义前提下省略？哪些改变能力或权限？另把同一个空 extensions 放到并不允许它的成员对象上。
15. **S15** 单独替换 wardrobe 为 1.1.0，保持 school 为 2.0.0。载入 [短裙和配鞋](cases/assembly/shares/reentry.json)。先只把 bottom 改为 pants。记录提交结果、已保存值及依赖。再同时设置 bottom=pants 和 shoes=none。然后只设置 bottom=skirt，导出完整 JSON。另从成功穿裤子的状态出发，分别试验仅应用 evening 预设、应用该预设并显式指定 len=short、删去清单的 len.default 后只选裙子、卸载 school 后只选裙子。每种变化重新开始，禁止串联前一变体的结果。
16. **S16** [两个临时槽的共同编辑](cases/assembly/shares/bridge.json)。列出 30、40 每批的稳定身份、实际模型与文件。严格按 X4 顺序列出首次成功删除的候选及所有前置失败。再分别去掉两次 hide 的 pfb 限制、只去掉其中一个限制。最后将批次 3 增加一条 add socks:pin，补齐来源、按需确认并保存来源标记，检查是否仍能删掉整组。
17. **S17** 按 migration 目录的六份模板检查资源、选项、身体库、跨包服装、完整套装和角色补丁。迁移理由见[模板迁移](changes-WORKFLOW.md)。组合 example-dependency 和 example-patch，分别检查角色匹配与实际目标键。明确资料缺失时无法下结论的部分。
