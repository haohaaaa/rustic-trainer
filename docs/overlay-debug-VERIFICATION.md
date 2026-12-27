# 叠加层与调试验证记录

[返回验证索引](runtime-verification-VERIFICATION.md)

## 功能卡片布局

**2026-12-08，离线通过。** Windows 上用 egui 自动验证功能卡片在 11、15、20 和 26 pt 字号及多种列宽下的控件边界。双栏和三栏验证跑步、步行滑条及其数值框处于列内。模拟横向滚轮输入后卡片位置保持稳定，纵向滚动后视口内的控件仍可显示。

```powershell
cargo test --locked --lib ui::
```

最新版的游戏内验证待完成。在 **All** 标签拖动窗口边角切换双栏和三栏，核对 **Walk speed**、**Partner speed**、**Beside me** 和 **3D Enemy ESP → Max range**，然后沿纵向滚动经过这些卡片。

## 原生 HDR 叠加层

**2026-12-08，离线通过。** Windows 上通过 `D3DCompile` 编译 `vs_main` / `ps_main` 着色器，并验证 10 位交换链（`R10G10B10A2`）随 `game_hdr_enabled` 在 SDR 与 HDR10 PQ 之间切换而不改变 RTV 格式，8 位 SDR 与 16 位 scRGB 格式不受该标志影响（3 项单元测试通过）。

```powershell
cargo test --locked --lib dx12::
```

最新版的游戏内验证待完成。在游戏内切换原生 HDR 与 SDR（含 10 位输出），核对叠加层亮度与色彩表现，并确认游戏本体画面与 REFramework 原生界面不受影响。

## Native debugging and UI inspection

**Verified in RE4R.** CDB `10.0.26100.9457` read modules, thread stacks and registers with `-pv`. A regular attach followed by `qd` preserved the same game process. After both checks, the game window responded and the Trainer returned `ready` and a fresh gameplay snapshot from the same Core generation.

ProcDump `12.02` captured live `-mt` and `-mm` dumps in chapter `23300`, stage `51201`. The game kept the same PID and the Trainer still returned `ready` with Core generation `3`. CDB and LLDB both opened the `-mm` dump offline and read stacks, registers and frames in `re4.exe` and the generation-specific Core DLL. ProcDump returned exit code `1` after reporting `Dump count reached`, so verify the completion message and open the dump to confirm capture.

当时的研究机器也提供 WinDbg Classic，可图形化查看同一转储。隔离异常测试验证了崩溃报告的持久化及跨进程读取。无界面 egui 测试和命名管道集成测试覆盖界面检查接口，待补的游戏内场景见[`ROADMAP`](rustic-trainer-ROADMAP.md#待扩展的实机验证)。
