package dev.ujhhgtg.wekit.dexkit.compat

import dev.ujhhgtg.wekit.constants.WeChatVersions
import dev.ujhhgtg.wekit.dexkit.dsl.BaseDexDelegate
import dev.ujhhgtg.wekit.dexkit.dsl.DexClassDelegate
import dev.ujhhgtg.wekit.utils.HostInfo
import dev.ujhhgtg.wekit.utils.WeLogger

/**
 * 旧版微信（< 8.0.65）的 DexKit 兼容描述符。
 *
 * 模块的 matcher 是针对 8.0.65+ 的 dex 结构写的：微信每次大版本更新都会重新混淆类名、
 * 改日志文案，老版本上同一段逻辑的符号往往已经对不上，matcher 自然找不到目标。
 *
 * 与其给每个 Feature 都写一份 matcher 分支，这里按 `Feature:delegateKey` 直接下发已经
 * 在目标版本 dex 中核对过的描述符；命中时跳过 DexKit 查找，未命中时仍然走原有 matcher。
 *
 * 描述符格式：
 *  - 类：点号形式，如 `com.tencent.mm.ui.chatting.adapter.i0`
 *  - 方法 / 构造：`Lcom/foo/Bar;->name(Ljava/lang/String;)V`
 *
 * 维护规则：只在目标版本上核对过才加，并且必须带注释说明依据（日志字符串 / 调用点）。
 */
object DexCompat {

    /** 微信 8.0.49，versionCode 2600 */
    private const val MM_8_0_49 = WeChatVersions.MM_8_0_49

    /** key 由 `BaseFeature` 的委托自动生成：`${Feature::class.simpleName}:${property.name}` */
    private val DESCRIPTORS: Map<String, String> = mapOf(
        // 8.0.49 里 ChattingDataAdapterV3 被混淆为 i0；只有一个方法同时引用
        // "MicroMsg.ChattingDataAdapterV3" 与 "[handleMsgChange] isLockNotify:"
        "WeMessageApi:classChattingDataAdapter" to "com.tencent.mm.ui.chatting.adapter.i0",
        // 8.0.49 里 NetSceneSendPat 混淆为 dy2/b；4 参构造 (Pair,String,String,int)，
        // 且只有它引用 "MicroMsg.NetSceneSendPat"
        "WeMessageApi:ctorNetSceneSendPat" to
                "Ldy2/b;-><init>(Landroid/util/Pair;Ljava/lang/String;Ljava/lang/String;I)V",
    )

    fun enabled(): Boolean = HostInfo.versionCode <= MM_8_0_49

    /**
     * 尝试用预置描述符直接填充委托。
     *
     * @return true 表示已经填充，调用方应跳过 DexKit 查找
     */
    fun apply(delegate: BaseDexDelegate): Boolean {
        if (!enabled()) return false
        val descriptor = DESCRIPTORS[delegate.key] ?: return false
        return try {
            delegate.loadDescriptor(descriptor)
            // 类还要确认在宿主里真的能加载：DexKit 读的是 APK，宿主可能还没把对应 dex 装进 ClassLoader
            if (delegate is DexClassDelegate && runCatching { delegate.clazz }.isFailure) {
                WeLogger.w("DexCompat", "${delegate.key} -> $descriptor 无法加载, 回退 DexKit")
                return false
            }
            WeLogger.d("DexCompat", "loaded ${delegate.key} from compat table")
            true
        } catch (e: Exception) {
            WeLogger.w("DexCompat", "failed to load ${delegate.key}: ${e.message}")
            false
        }
    }
}
