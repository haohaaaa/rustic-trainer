# D3 独立推演输入

每次从干净的虚构上下文开始。文件位于本目录的 cases 下。默认安装 packs 中每份清单的对应发布，文件名只标识样本，实际入口都视作包根 pack.json。未提供的包未安装。updates/school.json 仅在明确升级时替换旧发布。除特设反例外，所有文件、预制体和引用的原生资源均可用，所有列出的层文件都是不同包内路径。支持人物 6 和重绘确认，未知未来能力不受支持。没有额外的游戏文件占用。

目标 player，实际角色 100000，初始表现均为 original，发丝可用。原装有独立槽 10、11、20、108，键唯一，原生模型依次为 demo/body.pfb、demo/head.pfb、demo/original.pfb、demo/base.pfb。原生无额外映射或发丝要求。原生资料确认 vanilla:ashley 脚型，demo/body.pfb 索引 4 有效，99 越界。所有入口使用的显式推荐均可在玩家使用。另一目标和所有 overlay 初始关闭。默认不预授权，需确认时分别推演同意和拒绝。

1. **S1** 按 [session](cases/shares/session.json) 逐批操作。列出有序模型、稳定槽、有效文件来源、表现、活动依赖和撤销历史。给出规范导出。分别在原会话和新导入的会话撤销最后一批。
2. **S2** 只把 salon 的 long 编辑目标换成 `{"key":108,"pfb":"demo/short.pfb"}`。再分别测试重复添加眼镜、编辑原记录、先藏后建同键槽、短发批次推荐并显式选择 action_voice=ada。最后将眼镜合入短发批次并去掉独立眼镜请求。
3. **S3** 把基础改为黑长裙，依次撤下两次重绘。另测队友同时穿同款白裙且其余来源一致。再单独导入 [local](cases/shares/local.json)，人为置 unsafe 为真、拒绝授权、升级目标，各自观察结果。
4. **S4** 卸下 school 后导入 [weekend](cases/shares/weekend.json)，切到裙子。安装升级发布后选白色或红色，再与鞋的 none 或 match 组合。用 wardrobe 的 hats 从金发加帽和眼镜改成只保留眼镜。对照 [tail](cases/shares/tail.json)。
5. **S5** 导入 [legs](cases/shares/legs.json)，尝试单独隐藏袜子、撤销整批、去掉 covers、使用索引 99。另在 atlas 基础上直接加入 socks:pin。
6. **S6** 替换 school 为 2.1.0，再导入 S1。另测仅改分享中的 school 版本使其与新包一致、仅将 atlas 升到 1.1.1 且从旧配方删除 color、仅构建号变化、降级、0.x 和预发布。
7. **S7** 导入 [direct](cases/shares/direct.json)、[original](cases/shares/original.json)。尝试只开启 display，再同时启用 atlas 的 overlay，切换 display 的 mode，最后只关 atlas。
8. **S8** 对 [future](cases/future.json) 分别给出核心结构和能力判定。删除必需声明后重查。自行设计一个看似通过结构但无法按语义应用的样例。
