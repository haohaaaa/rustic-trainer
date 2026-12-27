# 运行时 Mod 包验证记录

[返回验证索引](runtime-verification-VERIFICATION.md)

## 运行时 Mod 包

**Schema 3 / 人物 v5（2026-12-05）**。从作者工作区重建 24 个包，在独立包库验证清单、部件解析及分支引用。主线 `23300 / 51201` 的游戏 PID 保持 `13140`，新版 Core 热重载后为第 2 代。Trainer 识别全部 24 个包，定点校验通过 Guanxiaoyu 目录、带一层外目录的 Cute Ponytail ZIP，以及引用两个发型包的 Ponytail Strands 分支包。

同场景为 Ashley 装备 The Schoolgirl，再依次装上 Cute Ponytail、Lunafreya，撤销 Lunafreya 后恢复 Cute Ponytail。重扫后保留当前发型和 41 个挂载文件。Ashley 的 GPU 发丝分支请求被游戏确认，之后可换回普通发型并恢复原装。此次通过换装确认和界面状态核对分支，发丝的画面效果待验收。纯资源包 Tights (Black) 启用后挂载 62 个文件，重扫后仍启用且数量相同，停用后清空挂载。 [Schema 3 校验](pack-protocol-v3-SPEC.md#校验提交与验收) · [人物 v5 验收](character-outfit-v5-SPEC.md#验收)

通过 Trainer 保存 The Schoolgirl 与 Cute Ponytail 的组合并导出，读回两个包版本、套装选项和发型分支。删除测试存档后重新导入导出文件，装备时恢复同一套装和一个发型补丁。结束后恢复原装并移除测试存档。

**第 3 代 Core 实机复核**。同场景给玩家和队友分别装备 Ashley Reshape 的黑色和白色变体，核对两个独立部件同时在用，单独还原队友后玩家仍保持黑色。对照组用 Guanxiaoyu 的短裙和长裙触发同路径贴图冲突，诊断列出了双方目标，玩家保持短裙，队友保持原装。

临时验收包同时声明配套部件和体型条件。取消强制试穿后保留原组合，单次确认后装备普通马尾，撤销恢复原组合，再次应用要求重新确认。玩家只换外观时三个角色表现设置保持原值，勾选后切换为 Ashley 比例、动作库与动作语音，恢复原装后三项还原。日志确认 61 个 Leon 动作语音触发改用 Ashley。

### 队友动作库还原

**队友动作库还原未通过**。套装可将队友动作库切到 Ashley。还原时界面显示 **Original**，引擎读回却多一个 `cha1_NPC.motbank` 槽位。两轮测试各多一个。只装备同一套装、不勾选动作库的对照也使用同一队友身体，套装还原后槽位列表与该轮测试前一致。此缺陷可通过引擎读回复现。测试结束后移除了两个重复槽位，读回恢复为测试前的一个原版槽位。

**队友动作库还原复验通过（2026-12-05）**。同一游戏 PID `13140`、主线 `23300 / 51201`，热重载到第 4 代 Core 后，Ashley 原装预设 `3840938514` 只有一个 `cha1_NPC.motbank` 槽位。在 `validation/live-library` 的 `v5-live-acceptance#outfit` 卡片上，通过 Trainer UI 完成以下操作并逐次读回动态动作库。

| 操作                              | 动态动作库（按槽位顺序）                 |
| --------------------------------- | ---------------------------------------- |
| 只换外观                          | `cha1_NPC`、`cha1_NPC_Costume03`         |
| 还原外观                          | `cha1_NPC`                               |
| 勾选 Motion bank 装备（两轮）     | `cha1`、`cha1_NPC_Costume03`、`cha1_NPC` |
| 每轮还原                          | `cha1_NPC`                               |
| Motion bank 启用时热重载到第 5 代 | `cha1_NPC`                               |

每次还原均同时恢复原装预设。热重载后旧 Core 已卸载，游戏 PID 保持不变。读回任务为 `f8ff7f9b2418c306cf21b0d61e7b9de0-1` 至 `-8` 及 `21e185c2dc23b1d77fa18f6293f59d05-1`。第 6 代重新打包并热重载后再次完成动作库装备与还原，自动比对角色、原装预设和全部槽位路径完全一致（`faff77df18019b19bb708563bff23f91-1` 至 `-3`）。本轮覆盖槽位与资源状态，实际跟随和动作表现仍需在移动场景中观察。

引擎读回确认 GPU 发丝预设使用发丝预制体，换回普通马尾后只保留普通预制体并关闭该预设的发丝需求，还原时回到原生预设。游戏的 **Hair Strands** 关闭时，原装和合成套装套用 GPU 补丁都出现秃头，普通预制体正常显示。

2026-12-05 用户确认开启 **Hair Strands** 后，Ashley 校服上的 GPU 马尾显示和摆动正常，切换后只显示普通马尾，撤销可恢复 GPU 马尾，最后可恢复原装。[GPU 发丝复核步骤](#gpu-发丝)

同日用户确认只换外观时连续挥刀仍是 Leon 的用力声，仅勾选 **Action voice** 后切换为 Ashley，还原原装后恢复 Leon 的声音。[动作语音复核步骤](#动作语音)

仅在原记录明确标出换装扩展版本时，将结果归到该版本。

**ZIP 加载（2026-12-04）**。在主线 `23300 / 51201` 通过 **Packs → Library settings → Apply & Scan** 识别根目录 ZIP，预览图成功显示，**Enable** 将探针文件挂载到 `natives/stm/`。用带一层外目录的 ZIP 替换原包，**Rescan** 后列表显示新清单，已挂载文件仍为第一版。停用并重新启用后读到第二版，停用时文件清理。带着 ZIP 资源启用再次热重载，游戏 PID 保持 `35180`，Core 从第 `3` 代切换为第 `4` 代，旧 DLL 卸载且探针文件清理。测试后恢复原包库。

在主线 `23300 / 51201` 实测 Guanxiaoyu 能装备并挂载 196 个文件，还原后清除挂载索引。切换双马尾后应用短裙预设保留了发型，左右眼骨骼均有效。文件层测试覆盖外部文件冲突、部分挂载失败的恢复，以及保留其他安装器后来替换的文件。游戏拒绝换装后的服装和资源回滚已于 2026-12-05 完成实机验收。

这组队友测试使用已退役的 `std.character_outfit.v2`，证据只适用于当时的扩展及测试包。在同一关卡用实际 Guanxiaoyu 包验证 Ashley 换装后仍会跟随、玩家与队友同时装备、分别还原和带着两套服装热重载。长短裙同时需要同一路径的不同贴图时，Trainer 报告冲突并保留两人的状态。两人还原后清理资源挂载和索引。Luis、控制权交接和切区仍待实机覆盖。

实机已验证玩家保存的搭配在热重载后可应用给 Ashley。

**Fluffy 人物包转换**覆盖 22 个本地人物归档。共 57 个测试包，其中包含现有 Guanxiaoyu 和三个人物换装示例。全部包及其单项选项通过离线解析。主线 `23300 / 51201` 已截图核对 Schoolgirl 默认外套、No Blazer 和 Lunafreya 跨包发型。实测资源版 No Blazer 自动复用基础层，独立启用冲突包时保留原挂载。切库后可停用来自旧库的资源包。带着跨包搭配热重载时，原服装与资源挂载均能还原。动作资源和主线改造已转换为资源包，实机核验限于人物外观场景。

服装列表区分直接装备与部件复用。主线 `23300 / 51201` 已确认 Ashley Reshape · Pantyhose 的 Black 选项显示 **Equipped**，提供部件和资源的 Ashley Reshape 显示 **Used by current outfit**。

早期 Ashley Reshape 与 Iberis 原型记录中，衣裙开关、行走和物理已实测。Ashley Reshape 独立包使用配套头部后，用户确认颈部色块消失。带配套头身的完整 v4 跨包套装未做实机验证。

主线 `23300 / 51201` 已通过 GUI 从未装备的 Guanxiaoyu 包应用 Twin Tails 到 Apocalypse。读回确认只改变发型槽，撤销后恢复 Apocalypse 发型。

主线 `23300 / 51201` 在同一进程连续 8 轮应用和撤销 Cute Ponytail，并验证了从 Iberis Dress 应用发型、撤销、回原装和再次应用。读回预设确认只有发型槽改变。资源文件就绪后，用游戏的 setter 构建预设，临时对象由原生目录注册时接管，避免手动提升 VM 局部引用。

### GPU 发丝

1. 记下游戏 **Options → Graphics → Hair Strands** 的原值并开启该选项。进入有 Ashley 跟随的主线存档，在包库加载 Ashley 校服套装、GPU 马尾补丁和普通马尾补丁。
2. 在 **Packs → Outfits** 选择 **Partner**，装备 **Ashley The Schoolgirl** 的默认套装，确认显示 **Wearing** 且 Ashley 已换上校服。
3. 对 GPU 马尾补丁选 **Apply to current outfit**。转动镜头并走几步，检查显示与摆动，确认没有秃头、闪烁或双层发型。
4. 应用普通马尾补丁，确认只显示普通马尾。选 **Undo replacement**，确认 GPU 马尾重新出现。最后选 **Restore original** 并恢复 **Hair Strands** 原值。

### 动作语音

1. 在临时包库准备会应用 Ashley 动作语音的人物套装及其依赖。进入 Leon 主线里无敌人的场景，在 **Packs → Outfits** 选择 **Player**，并确认 **Player → Action voice** 已设为 **Original**。
2. 装备套装时保持 **Skeleton proportions**、**Motion bank** 和 **Action voice** 均未勾选，收起 Trainer 并在原地挥刀数次，确认用力声仍为 Leon。选择 **Restore original**。
3. 重新装备同一套装，只勾选 **Action voice**。以相同场景和语音语言反复挥刀，确认用力声变为 Ashley。**Player → Action voice** 应显示 **Ashley**。
4. 选择 **Restore original**，再次确认挥刀声为 Leon，**Action voice** 回到 **Original**。复原原包库，记录任意只在第一刀出现的异常。
