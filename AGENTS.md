# WeKit — Agent Guide

## Branch and UI Policy

- Before doing any work for any request about this project, first ask the user to choose the
  operation target: (1) `wuyu-dev-wxui`, (2) `wuyu-dev-wekitui`, or (3) both. Do not inspect,
  edit, build, test, or run Git operations for that request until the user answers.
- `wuyu-dev-wxui` uses the current MicroX-style settings UI.
- `wuyu-dev-wekitui` uses the original WeKit bottom-navigation settings UI; its UI baseline is
  commit `48989acf` from before the MicroX-style settings work.
- The former local `wuyu-dev` branch has been retired and split into these two branches. Ignore
  local `master` and `dev` as development or integration targets unless the user explicitly
  overrides this policy.
- When the user asks to pull the latest changes from `github.com/Ujhhgtg/WeKit`, fetch that
  repository's `dev` branch and merge it into the branch or branches selected above. Do not use
  the upstream `master` branch for that update.

## Build

```bash
./x build           # debug (uses same signing as release)
./x build --release # release (with optimization on)
./x zygisk build    # standard universal APK + arm64/arm32 Zygisk module ZIP
# (./x is alias to `cargo xtask` which orchestrates the build process)
```

- JDK 21
- **Gradle does NOT build the Rust native lib.** `./gradlew assemble*` only packages whatever
  prebuilt `libwekit_native.so` already sits in `app/src/main/jniLibs/<abi>/`. Compiling
  `app/src/main/rust/wekit-native` and refreshing those `.so` files is xtask's job
  (`task_build_native`), so **always go through `./x`** — running Gradle directly will silently ship
  a stale native lib. Requires a Rust toolchain + the Android NDK and its Rust targets;
  `./x configure` regenerates `wekit-native/.cargo/config.toml` from the local NDK and is invoked
  automatically by the build tasks.
- `./x build --native-only` rebuilds just the native lib into `jniLibs/`
- AGP 9, Gradle version catalog in `gradle/libs.versions.toml`

### Windows build notes

- Install LLVM through Scoop (`scoop install llvm`) and keep Git for Windows installed. Xtask
  discovers Scoop's `clang.exe`/`libclang.dll`, uses Clang's resource headers plus the pinned NDK
  sysroot for bindgen, and runs libvpx's Unix build through Git Bash with the NDK-bundled Make.
  `LIBCLANG_PATH` and `GIT_BASH` can override automatic discovery when needed.
- Use `cargo xtask build --release` (or the equivalent `./x build --release`). On Windows, xtask
  invokes `.\gradlew.bat`; invoking a bare `gradlew.bat` is not reliably resolved from `current_dir`.
- Keep the workspace `[patch.crates-io]` override and `libs/common/mp3lame-sys/` vendor patch. The
  upstream `mp3lame-sys 0.1.11` selects its Windows host configuration while cross-compiling for
  Android, whose fixed-width integer declarations conflict with the NDK headers. The local patch
  uses `<stdint.h>` and restores required Autotools script permissions on Unix checkouts.
- libvpx tool variables intentionally use NDK tool basenames with the toolchain directory on
  `PATH`; this avoids Git Bash splitting compiler paths when the Android SDK/NDK path contains
  spaces. Armv7 assembly also requires the explicit `-c` flag.

## Project Structure

- `app/` — main Android module, entrypoints, hooks, UI, native Rust lib
- `libs/common/annotation-scanner/` — KSP annotation processor (`@Feature` scanner)
- `libs/common/libxposed-api/` — compileOnly LibXposed API interface stubs (compileOnly since they are provided by user's Xposed framework)
- `libs/common/bsh/` — submodule: forked BeanShell interpreter with snapshot serialization (`BshSnapshot`, `BshSnapshotHelper`); snapshots are encrypted AST byte representations used by the WAuxiliary Xposed module; `app/src/main/java/dev/ujhhgtg/wekit/utils/BshSnapshotDecompiler.kt` — decompiles encrypted BeanShell snapshot files back into Java-like source code; the AES key was recovered from WAuxiliary's decompiled source
- `libs/common/reflekt/` — submodule: reflection utility library (`dev.ujhhgtg.reflekt`)
- `libs/common/stubs/` — compileOnly stubs for WeChat and Android hidden classes
- `buildSrc/` — custom Gradle tasks: `GenerateMethodHashesTask` (`IResolveDex` `resolveDex` method MD5 cache), `GenerateNewFeaturesTask` (features whose source file was added within 30 days of the HEAD commit → `NewFeatures.ADDED_AT_BY_NAME`, backing the 新功能 pseudo-category)
- `xtask/` — build orchestration behind `./x`: native-lib compilation + NDK linker config, APK
  assembly via Gradle, and Zygisk module packaging/flashing

## Entry Points & Architecture

- Xposed entry: `dev.ujhhgtg.wekit.loader.entry.lsp10x.Lsp10xUnifiedHookEntry` (libxposed 101 & 100) and legacy Xposed API (51+) entry: `dev.ujhhgtg.wekit.loader.entry.xp51.Xp51HookEntry`
- Unified flow: `UnifiedEntryPoint.entry()` → `StartupAgent.startup()` → `WeLauncher.init()`
- Hook items annotated with `@Feature(path, description)`, auto-discovered by KSP annotation scanner at compile time
- Base classes: `SwitchFeature` (toggle on/off), `ClickableFeature` (toggle on/off with onClick event), `ApiFeature` (always-on), `BaseFeature` (abstract base, do not use directly)
- DEX analysis via DexKit with `IResolveDex` interface; method resolve body MD5-hashed for cache (
  `GenerateMethodHashesTask`)
- DEX-resolved targets DSL: `val methodTarget by dexMethod()` `val classTarget by dexClass()` delegate → `methodTarget.hookBefore { ... }`, `val method: Method = methodTarget.method`, `val clazz = classTarget.clazz`
- UI: Jetpack Compose + Material 3, dialogs written using `showComposeDialog` and `AlertDialogContent`
- Config: MMKV via `WePrefs`
- Logging: via `WeLogger`

## Key Conventions

- Package namespace: `dev.ujhhgtg.wekit`
- Min SDK 28, target SDK 37, compile SDK 37
- Target: WeChat `com.tencent.mm`, versions 8.0.46–8.0.76. Current host info in `HostInfo`
- Process targeting via `TargetProcesses`: override `startup()` to check
  `TargetProcesses.isInMain` / `TargetProcesses.currentType`. Default: main process only.
- No unit tests — manual testing on real WeChat only
- If `JsApiExposer` (`hooks/items/scripting_js/JsApiExposer.kt`) is modified, keep `globals.d.ts` in
  the same directory in sync — it's the TypeScript type declaration for the JS scripting API
- NEVER wrap `hookBefore` and `hookAfter` in a `try-catch`/`runCatching` block. They should NOT fail. If they fail, then it's the module developer's problem.
- Use `WePrefs.Companion.prefOption` delegates to declare & use preference items easily.
- Teardown/revert on `onDisable` is **best-effort by design**, not a requirement. Many features
  irreversibly modify the host view tree; fully reverting them would need complex state management
  and syncing for little gain, so having the user restart WeChat is the accepted approach. Do NOT
  report "feature does not undo its changes in `onDisable`" as a bug.

## Naming Conventions

- 群聊: WeChat: chatroom; WeKit: group/群组
- 朋友圈: WeChat: sns; WeKit: moment

## Context you need

- On this Windows machine, the physical JADX output directories are
  `D:\WeKit-WeChat\sources\wechat_8046`, `wechat_8049`, `wechat_8054`, `wechat_8056`,
  `wechat_8058`, `wechat_8062`, `wechat_8063`, `wechat_8065`, `wechat_8067`, `wechat_8069`,
  `wechat_8074`, and `wechat_8076`. The corresponding source trees are exposed through
  directory junctions at `C:\Users\1\coding\wechat_8046` through `wechat_8076` (for the
  same listed versions), which resolve to `D:\WeKit-WeChat\sources`.
- The corresponding APKs and JADX logs are stored in `D:\WeKit-WeChat\downloads` as
  `wechat_80xx.apk` and `jadx_80xx.log`. The APKs came from the latest matching version releases
  in `DJB-Developer/wechat-android-history-versions`; verify them against each release's SHA-256
  before reuse.
- JADX 1.5.6 is installed at `D:\WeKit-WeChat\tools\jadx-1.5.6`. On this 16 GB Windows host,
  decompile these large APKs one at a time with `JAVA_OPTS=-Xmx4g` and `jadx.bat -j 4 -d <out>
  <apk>`; JADX's default 70% maximum heap previously exhausted native memory. A final
  `finished with errors, count: N` means JADX completed with per-method decompilation errors;
  confirm both `sources/` and `resources/` exist. A missing completion marker or JVM crash is a
  failed run.
- Decrypted WeChat main database: ./decrypted_wechat.db

## CI

- GitHub Actions: builds on push/PR to `master`/`dev` (skips non-code changes)
- Artifacts automatically published to a release named "CI" + Telegram channel
