# Performance and Resource Budget

## Targets

- Idle CPU: approximately 0%.
- Idle private memory: target below 20 MB.
- Release executable: target below 5 MB where feasible.
- No continuous timer or render loop.

The Windows graphics stack and loaded system DLLs may make process measurements vary. Record both executable size and process private working set/private bytes, along with Windows build and DPI.

## Rules

- No animation.
- No polling for mouse position.
- No polling for desktop visibility.
- No allocation in the low-level hook callback.
- Cache DirectWrite text formats and Direct2D resources.
- Reuse command/message objects where practical.
- Save only after debounce or explicit shutdown.
- Do not log continuously in release builds.

## Redraw budget

Redraw only after:

- User mutation.
- Received drag move while actively dragging.
- Window/display/DPI change.
- Date boundary.
- Shell reattachment.
- Device recreation.

## Measurement procedure

1. Build release with the Windows GUI subsystem.
2. Launch with a representative board.
3. Wait five minutes with no input.
4. Record CPU and private memory.
5. Minimize/restore all windows and wait again.
6. Drag a note for 30 seconds and record CPU.
7. Restart Explorer and verify resource stability.

Use Task Manager for a quick measurement and Process Explorer or Windows Performance Recorder for a precise one.

## Optimization order

1. Remove accidental timers/polling.
2. Remove redraws caused by unrelated messages.
3. Cache graphics resources.
4. Reduce logging and temporary allocations.
5. Measure before making further changes.

