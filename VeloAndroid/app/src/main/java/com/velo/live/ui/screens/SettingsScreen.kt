package com.velo.live.ui.screens

import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.HelpOutline
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.BugReport
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DarkMode
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.Language
import androidx.compose.material.icons.rounded.LightMode
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.velo.live.BuildConfig
import com.velo.live.data.model.Platform
import com.velo.live.data.platform.BiliLoginUser
import com.velo.live.data.platform.BilibiliRepository
import com.velo.live.data.storage.AppSettings
import com.velo.live.ui.components.BilibiliQrLoginDialog
import com.velo.live.ui.components.PlatformBadgeIcon
import com.velo.live.ui.components.VeloLogoIcon
import com.velo.live.ui.components.WarmSwitch
import com.velo.live.ui.components.WebCookieLoginDialog
import com.velo.live.ui.theme.LocalAtelierColors
import kotlin.math.roundToInt

@Composable
fun SettingsScreen(
    settings: AppSettings,
    onUpdateSettings: (AppSettings) -> Unit,
    onExportFavorites: () -> Unit,
    checkingUpdate: Boolean = false,
    availableUpdateVersion: String? = null,
    onCheckUpdate: () -> Unit = {},
) {
    val c = LocalAtelierColors.current
    val ctx = LocalContext.current

    var douyuExpanded by remember { mutableStateOf(false) }
    var biliExpanded by remember { mutableStateOf(false) }
    var douyuDraft by remember(settings.douyuCookie) { mutableStateOf(settings.douyuCookie) }
    var biliDraft by remember(settings.bilibiliCookie) { mutableStateOf(settings.bilibiliCookie) }
    var douyuGuideOpen by remember { mutableStateOf(false) }
    var biliGuideOpen by remember { mutableStateOf(false) }
    var blockKwExpanded by remember { mutableStateOf(false) }
    var blockKwDraft by remember { mutableStateOf("") }

    var showBiliQrDialog by remember { mutableStateOf(false) }
    var webLoginPlatform by remember { mutableStateOf<Platform?>(null) }
    var biliUser by remember { mutableStateOf<BiliLoginUser?>(null) }

    LaunchedEffect(settings.bilibiliCookie) {
        if (settings.bilibiliCookie.isNotBlank()) {
            biliUser = runCatching { BilibiliRepository.fetchLoginUser(settings.bilibiliCookie) }.getOrNull()
        } else {
            biliUser = null
        }
    }

    val qualityOptions = listOf(
        "auto_best" to "自动最高蓝光",
        "1080p60" to "1080P 60帧",
        "smooth" to "超清省流",
    )
    val currentQualityLabel = qualityOptions.firstOrNull { it.first == settings.preferredQuality }?.second ?: "自动最高蓝光"

    val areaOptions = listOf(
        0.25f to "顶部 25%",
        0.40f to "顶部 40%",
        0.50f to "顶部 50%",
        1.00f to "全屏",
    )
    val currentAreaLabel = areaOptions.minByOrNull { kotlin.math.abs(it.first - settings.danmakuAreaRatio) }?.second ?: "顶部 40%"

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding(),
        contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 104.dp),
    ) {
        // 顶部标题（PREFERENCES + 设置，已移除冗余深浅色切换圆钮）
        item(key = "st_header") {
            Column(
                verticalArrangement = Arrangement.spacedBy(4.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 6.dp, bottom = 18.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    VeloLogoIcon(size = 15.dp, tint = c.accent)
                    Text(
                        text = "PREFERENCES",
                        color = c.accent,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = 1.0.sp,
                    )
                }
                Text(
                    text = "设置",
                    color = c.textPrimary,
                    fontSize = 27.sp,
                    fontWeight = FontWeight.ExtraBold,
                    letterSpacing = (-0.5).sp,
                )
            }
        }

        // 图二 + 图三：界面主题（方案 B 分组标题 + 方案 B 外框 + 方案 A 三选一视觉预览卡）
        item(key = "st_theme") {
            SettingsGroupLabel("界面主题")
            SettingsCard(pad = true) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(9.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    ThemePreviewCard(
                        mode = "light",
                        label = "亚麻浅色",
                        selected = settings.themeMode == "light",
                        onClick = { onUpdateSettings(settings.copy(themeMode = "light")) },
                        modifier = Modifier.weight(1f),
                    )
                    ThemePreviewCard(
                        mode = "dark",
                        label = "丝绒深色",
                        selected = settings.themeMode == "dark",
                        onClick = { onUpdateSettings(settings.copy(themeMode = "dark")) },
                        modifier = Modifier.weight(1f),
                    )
                    ThemePreviewCard(
                        mode = "system",
                        label = "跟随系统",
                        selected = settings.themeMode == "system",
                        onClick = { onUpdateSettings(settings.copy(themeMode = "system")) },
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }

        // 图四：启动默认平台（方案 B 风格 + 丝滑弹簧滑动胶囊）
        item(key = "st_default_plat") {
            SettingsGroupLabel("启动默认平台")
            SettingsCard(pad = true) {
                val plats = Platform.entries
                val selectedIdx = plats.indexOfFirst { it.id == settings.defaultPlatform }.coerceAtLeast(0)
                BoxWithConstraints(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(44.dp)
                        .clip(RoundedCornerShape(13.dp))
                        .background(c.well)
                        .padding(4.dp),
                ) {
                    val segW = maxWidth / 3f
                    val thumbX by animateDpAsState(
                        targetValue = segW * selectedIdx,
                        animationSpec = spring(dampingRatio = 0.78f, stiffness = Spring.StiffnessMediumLow),
                        label = "defPlatSlide",
                    )
                    Box(
                        modifier = Modifier
                            .offset(x = thumbX)
                            .width(segW)
                            .fillMaxHeight()
                            .shadow(3.dp, RoundedCornerShape(10.dp))
                            .clip(RoundedCornerShape(10.dp))
                            .background(c.segActiveBg),
                    )
                    Row(modifier = Modifier.fillMaxSize()) {
                        plats.forEach { p ->
                            val active = p.id == settings.defaultPlatform
                            val txtCol by animateColorAsState(
                                targetValue = if (active) c.accent else c.textSecondary,
                                animationSpec = tween(180),
                                label = "defPlatCol",
                            )
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .weight(1f)
                                    .fillMaxHeight()
                                    .clip(RoundedCornerShape(10.dp))
                                    .clickable(
                                        interactionSource = remember { MutableInteractionSource() },
                                        indication = null,
                                    ) { onUpdateSettings(settings.copy(defaultPlatform = p.id)) },
                            ) {
                                Text(
                                    text = p.shortName,
                                    color = txtCol,
                                    fontSize = 13.sp,
                                    fontWeight = if (active) FontWeight.Bold else FontWeight.SemiBold,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                            }
                        }
                    }
                }
            }
        }

        // 图五：平台高画质凭证（斗鱼一键网页登录 + B站扫码/网页登录 + 清晰手机配置教程）
        item(key = "st_cookies") {
            SettingsCard(pad = true) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(bottom = 11.dp),
                ) {
                    Text("平台高画质凭证", color = c.textPrimary, fontSize = 13.5.sp, fontWeight = FontWeight.Bold)
                    Text("仅存本地 · 选填", color = c.textMuted, fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold)
                }

                Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
                    CookieAccordionRow(
                        platform = Platform.DOUYU,
                        title = "斗鱼高画质凭证",
                        statusLabel = if (settings.douyuCookie.isNotBlank()) "已配置" else "未配置",
                        saved = settings.douyuCookie.isNotBlank(),
                        expanded = douyuExpanded,
                        value = douyuDraft,
                        placeholder = "点上方「一键网页登录」自动获取，或手动粘贴含 acf_auth / dy_did 的 Cookie…",
                        guideOpen = douyuGuideOpen,
                        onToggleGuide = { douyuGuideOpen = !douyuGuideOpen },
                        guideSteps = listOf(
                            "推荐（手机 10 秒完成）：点上方「手机网页一键登录」，用手机号短信验证码登录斗鱼，成功后自动捕获 Cookie 并保存，无需手动复制。",
                            "手动同步（可选）：若已在电脑浏览器登录 www.douyu.com，按 F12 → 网络(Network) → 刷新 → 点任意请求复制 Cookie 请求头，粘贴到下方输入框保存即可。",
                            "作用：解锁斗鱼「原画 1080P60」高帧率线路，凭证仅保存在本机。",
                        ),
                        onToggle = { douyuExpanded = !douyuExpanded },
                        onValueChange = { douyuDraft = it },
                        onClear = {
                            douyuDraft = ""
                            onUpdateSettings(settings.copy(douyuCookie = ""))
                            Toast.makeText(ctx, "已清除斗鱼凭证", Toast.LENGTH_SHORT).show()
                        },
                        onSave = {
                            onUpdateSettings(settings.copy(douyuCookie = douyuDraft.trim()))
                            douyuExpanded = false
                            Toast.makeText(ctx, "斗鱼高画质凭证已保存", Toast.LENGTH_SHORT).show()
                        },
                        quickActions = {
                            Button(
                                onClick = { webLoginPlatform = Platform.DOUYU },
                                shape = CircleShape,
                                colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.accentFg),
                                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                                modifier = Modifier
                                    .weight(1f)
                                    .height(34.dp),
                            ) {
                                Icon(Icons.Rounded.Language, null, modifier = Modifier.size(14.dp))
                                Spacer(Modifier.width(5.dp))
                                Text("手机网页一键登录", fontSize = 11.5.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                            }
                        },
                    )

                    val biliStatusText = when {
                        biliUser?.loggedIn == true && !biliUser?.uname.isNullOrBlank() -> "已登录 · ${biliUser!!.uname.take(8)}"
                        settings.bilibiliCookie.isNotBlank() -> "已配置"
                        else -> "未配置"
                    }
                    CookieAccordionRow(
                        platform = Platform.BILIBILI,
                        title = "B站高画质凭证",
                        statusLabel = biliStatusText,
                        saved = settings.bilibiliCookie.isNotBlank(),
                        expanded = biliExpanded,
                        value = biliDraft,
                        placeholder = "推荐使用上方「扫码登录」或「网页登录」自动获取，也可粘贴 SESSDATA…",
                        guideOpen = biliGuideOpen,
                        onToggleGuide = { biliGuideOpen = !biliGuideOpen },
                        guideSteps = listOf(
                            "方式一（扫码登录 · 与电脑端同步）：点「B站扫码登录」→ 单台手机点「保存二维码」→ 点「打开 B站 App」→ 右上角扫一扫 → 相册选中二维码确认登录，切回本软件即自动生效！",
                            "方式二（网页短信登录）：点「网页登录」→ 直接输入手机号收验证码登录，成功后自动提取 SESSDATA，无需切 App。",
                            "方式三（手动粘贴）：也可直接粘贴电脑端 SESSDATA=... 或完整 Cookie 到下方输入框保存，用于解锁 1080P60 原画与完整弹幕昵称。",
                        ),
                        onToggle = { biliExpanded = !biliExpanded },
                        onValueChange = { biliDraft = it },
                        onClear = {
                            biliDraft = ""
                            biliUser = null
                            onUpdateSettings(settings.copy(bilibiliCookie = ""))
                            Toast.makeText(ctx, "已退出 B站登录凭证", Toast.LENGTH_SHORT).show()
                        },
                        onSave = {
                            onUpdateSettings(settings.copy(bilibiliCookie = biliDraft.trim()))
                            biliExpanded = false
                            Toast.makeText(ctx, "B站高画质凭证已保存", Toast.LENGTH_SHORT).show()
                        },
                        quickActions = {
                            Button(
                                onClick = { showBiliQrDialog = true },
                                shape = CircleShape,
                                colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.accentFg),
                                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 0.dp),
                                modifier = Modifier
                                    .weight(1f)
                                    .height(34.dp),
                            ) {
                                Icon(Icons.Rounded.QrCodeScanner, null, modifier = Modifier.size(14.dp))
                                Spacer(Modifier.width(4.dp))
                                Text("B站扫码登录", fontSize = 11.5.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                            }
                            OutlinedButton(
                                onClick = { webLoginPlatform = Platform.BILIBILI },
                                shape = CircleShape,
                                border = androidx.compose.foundation.BorderStroke(1.dp, c.accentBorder),
                                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 0.dp),
                                modifier = Modifier
                                    .weight(0.92f)
                                    .height(34.dp),
                            ) {
                                Icon(Icons.Rounded.Language, null, tint = c.accent, modifier = Modifier.size(14.dp))
                                Spacer(Modifier.width(4.dp))
                                Text("网页登录", color = c.accent, fontSize = 11.5.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                            }
                        },
                    )
                }
            }
        }

        // 图六（上）：播放与画质偏好
        item(key = "st_playback") {
            SettingsGroupLabel("播放与画质偏好")
            SettingsCard(pad = false) {
                SettingsRow(
                    title = "默认优先画质",
                    subtitle = "进入直播间时自动匹配最高可用码率",
                    onClick = {
                        val idx = qualityOptions.indexOfFirst { it.first == settings.preferredQuality }.coerceAtLeast(0)
                        val next = qualityOptions[(idx + 1) % qualityOptions.size].first
                        onUpdateSettings(settings.copy(preferredQuality = next))
                    },
                ) {
                    SettingsValuePill(text = currentQualityLabel, accent = true)
                }
                SettingsDivider()
                SettingsRow(
                    title = "后台自动小窗画中画",
                    subtitle = "返回桌面时保持悬浮窗流畅观看",
                ) {
                    WarmSwitch(
                        checked = settings.autoPip,
                        onCheckedChange = { onUpdateSettings(settings.copy(autoPip = it)) },
                    )
                }
                SettingsDivider()
                SettingsRow(
                    title = "系统硬解优先",
                    subtitle = "使用设备原生 MediaCodec 降低发热与功耗",
                ) {
                    WarmSwitch(
                        checked = settings.hwDecodePriority,
                        onCheckedChange = { onUpdateSettings(settings.copy(hwDecodePriority = it)) },
                    )
                }
                SettingsDivider()
                SettingsRow(
                    title = "移动网络播放提醒",
                    subtitle = "非 Wi-Fi 环境下优先提示蓝光流量消耗",
                ) {
                    WarmSwitch(
                        checked = settings.cellularAlert,
                        onCheckedChange = { onUpdateSettings(settings.copy(cellularAlert = it)) },
                    )
                }
            }
        }

        // 图六（下）：弹幕体验
        item(key = "st_danmaku") {
            SettingsGroupLabel("弹幕体验")
            SettingsCard(pad = false) {
                SettingsRow(
                    title = "默认开启弹幕",
                    subtitle = "进房自动加载实时弹幕飘屏",
                ) {
                    WarmSwitch(
                        checked = settings.danmakuEnabled,
                        onCheckedChange = { onUpdateSettings(settings.copy(danmakuEnabled = it)) },
                    )
                }
                SettingsDivider()
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 15.dp, vertical = 10.dp),
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("弹幕不透明度", color = c.textPrimary, fontSize = 13.5.sp, fontWeight = FontWeight.Bold)
                        Spacer(Modifier.height(2.dp))
                        Text("平衡弹幕可读性与游戏画面视野", color = c.textMuted, fontSize = 11.5.sp)
                    }
                    Slider(
                        value = settings.danmakuOpacity,
                        onValueChange = { onUpdateSettings(settings.copy(danmakuOpacity = it)) },
                        valueRange = 0.10f..1.0f,
                        colors = SliderDefaults.colors(
                            thumbColor = c.accent,
                            activeTrackColor = c.accent,
                            inactiveTrackColor = c.well,
                        ),
                        modifier = Modifier.width(94.dp),
                    )
                    SettingsValuePill(text = "${(settings.danmakuOpacity * 100).roundToInt()}%", accent = false)
                }
                SettingsDivider()
                SettingsRow(
                    title = "弹幕显示区域",
                    subtitle = "点击切换飘屏覆盖范围",
                    onClick = {
                        val idx = areaOptions.indexOfFirst { kotlin.math.abs(it.first - settings.danmakuAreaRatio) < 0.05f }.coerceAtLeast(0)
                        val next = areaOptions[(idx + 1) % areaOptions.size].first
                        onUpdateSettings(settings.copy(danmakuAreaRatio = next))
                    },
                ) {
                    SettingsValuePill(text = currentAreaLabel, accent = false)
                }
                SettingsDivider()
                val kwCount = settings.danmakuBlockKeywords.size
                SettingsRow(
                    title = "弹幕屏蔽关键词",
                    subtitle = "包含屏蔽词的弹幕与聊天消息将自动隐藏",
                    onClick = { blockKwExpanded = !blockKwExpanded },
                ) {
                    SettingsValuePill(
                        text = if (kwCount > 0) "已屏蔽 $kwCount 个" else "未设置",
                        accent = kwCount > 0,
                    )
                }
                AnimatedVisibility(
                    visible = blockKwExpanded,
                    enter = expandVertically(tween(200)) + fadeIn(tween(160)),
                    exit = shrinkVertically(tween(180)) + fadeOut(tween(120)),
                ) {
                    Column(
                        verticalArrangement = Arrangement.spacedBy(9.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(start = 15.dp, end = 15.dp, bottom = 14.dp),
                    ) {
                        fun submitKw() {
                            val kw = blockKwDraft.trim()
                            if (kw.isEmpty()) return
                            if (settings.danmakuBlockKeywords.none { it.equals(kw, ignoreCase = true) }) {
                                onUpdateSettings(settings.copy(danmakuBlockKeywords = settings.danmakuBlockKeywords + kw))
                                Toast.makeText(ctx, "已添加屏蔽词：$kw", Toast.LENGTH_SHORT).show()
                            }
                            blockKwDraft = ""
                        }

                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Box(
                                contentAlignment = Alignment.CenterStart,
                                modifier = Modifier
                                    .weight(1f)
                                    .height(36.dp)
                                    .clip(CircleShape)
                                    .background(c.well)
                                    .padding(horizontal = 13.dp),
                            ) {
                                BasicTextField(
                                    value = blockKwDraft,
                                    onValueChange = { blockKwDraft = it },
                                    singleLine = true,
                                    textStyle = TextStyle(color = c.textPrimary, fontSize = 12.5.sp),
                                    cursorBrush = SolidColor(c.accent),
                                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                                    keyboardActions = KeyboardActions(onDone = { submitKw() }),
                                    decorationBox = { inner ->
                                        Box(contentAlignment = Alignment.CenterStart) {
                                            if (blockKwDraft.isEmpty()) {
                                                Text("输入要屏蔽的关键词…", color = c.textMuted, fontSize = 12.sp)
                                            }
                                            inner()
                                        }
                                    },
                                    modifier = Modifier.fillMaxWidth(),
                                )
                            }
                            Button(
                                onClick = { submitKw() },
                                enabled = blockKwDraft.isNotBlank(),
                                shape = CircleShape,
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                                colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.accentFg),
                                modifier = Modifier
                                    .height(36.dp)
                                    .defaultMinSize(minWidth = 1.dp, minHeight = 1.dp),
                            ) {
                                Text("添加", fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1, softWrap = false)
                            }
                        }

                        if (settings.danmakuBlockKeywords.isNotEmpty()) {
                            Row(
                                horizontalArrangement = Arrangement.spacedBy(7.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .horizontalScroll(rememberScrollState()),
                            ) {
                                settings.danmakuBlockKeywords.forEach { kw ->
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                                        modifier = Modifier
                                            .height(28.dp)
                                            .clip(CircleShape)
                                            .background(c.accentSoft)
                                            .border(1.dp, c.accentBorder, CircleShape)
                                            .clickable {
                                                onUpdateSettings(
                                                    settings.copy(
                                                        danmakuBlockKeywords = settings.danmakuBlockKeywords.filterNot { it == kw }
                                                    )
                                                )
                                            }
                                            .padding(start = 11.dp, end = 8.dp),
                                    ) {
                                        Text(kw, color = c.accent, fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false)
                                        Icon(Icons.Rounded.Close, "删除", tint = c.accent, modifier = Modifier.size(13.dp))
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 图七：三平台聚合与数据
        item(key = "st_platforms_data") {
            SettingsGroupLabel("三平台聚合与数据")
            SettingsCard(pad = false) {
                SettingsRow(
                    title = "已接入直播平台",
                    subtitle = "直连公开直播源，无广告干扰",
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Platform.entries.forEach { p -> PlatformBadgeIcon(p, size = 20.dp) }
                    }
                }
                SettingsDivider()
                SettingsRow(
                    title = "备份我的关注列表",
                    subtitle = "导出三平台关注主播为本地 JSON 文件",
                    onClick = onExportFavorites,
                ) {
                    SettingsValuePill(text = "导出", accent = false)
                }
            }
        }

        // 图八：关于流帧 Velo Android 卡片
        item(key = "st_about") {
            SettingsCard(pad = true) {
                Column(verticalArrangement = Arrangement.spacedBy(11.dp)) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .size(46.dp)
                                .clip(RoundedCornerShape(14.dp))
                                .background(Color(0xFFFAF9F5))
                                .border(1.dp, c.borderSubtle, RoundedCornerShape(14.dp)),
                        ) {
                            VeloLogoIcon(size = 34.dp)
                        }
                        Column {
                            Text("流帧直播 · Velo Live", color = c.textPrimary, fontSize = 15.5.sp, fontWeight = FontWeight.ExtraBold)
                            Spacer(Modifier.height(4.dp))
                            Box(
                                modifier = Modifier
                                    .clip(CircleShape)
                                    .background(c.accentSoft)
                                    .padding(horizontal = 9.dp, vertical = 2.5.dp),
                            ) {
                                Text(
                                    text = "纯净聚合版 · v${BuildConfig.VERSION_NAME}",
                                    color = c.accent,
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.Bold,
                                )
                            }
                        }
                    }

                    Text(
                        text = "免费开源多平台直播聚合播放器，仅本地直连官方公开流与弹幕，不存储、不转播任何内容，延续桌面端 Atelier 温润影院美学。",
                        color = c.textSecondary,
                        fontSize = 12.2.sp,
                        lineHeight = 18.5.sp,
                    )

                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Platform.entries.forEach { p ->
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(5.dp),
                                modifier = Modifier
                                    .clip(CircleShape)
                                    .background(c.well)
                                    .padding(horizontal = 10.dp, vertical = 5.dp),
                            ) {
                                PlatformBadgeIcon(p, size = 14.dp)
                                Text(p.shortName, color = c.textSecondary, fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold)
                            }
                        }
                    }

                    HorizontalDivider(color = c.borderSubtle)

                    fun openBrowser(url: String) {
                        runCatching {
                            ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                        }.onFailure {
                            Toast.makeText(ctx, "无法打开浏览器，请手动访问 $url", Toast.LENGTH_SHORT).show()
                        }
                    }

                    Button(
                        onClick = onCheckUpdate,
                        enabled = !checkingUpdate,
                        shape = CircleShape,
                        colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.accentFg),
                        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(38.dp),
                    ) {
                        if (checkingUpdate) {
                            CircularProgressIndicator(
                                color = c.accentFg,
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(14.dp),
                            )
                            Spacer(Modifier.width(7.dp))
                            Text("正在检查更新…", fontSize = 12.5.sp, fontWeight = FontWeight.Bold, maxLines = 1, softWrap = false)
                        } else {
                            Icon(Icons.Rounded.Download, null, modifier = Modifier.size(15.dp))
                            Spacer(Modifier.width(6.dp))
                            Text(
                                text = if (!availableUpdateVersion.isNullOrBlank()) {
                                    "发现新版本 v$availableUpdateVersion · 点击更新"
                                } else {
                                    "检查更新"
                                },
                                fontSize = 12.5.sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }

                    Row(
                        horizontalArrangement = Arrangement.spacedBy(9.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        OutlinedButton(
                            onClick = { openBrowser("https://github.com/Nuanyouyou/Velo-Live") },
                            shape = CircleShape,
                            border = androidx.compose.foundation.BorderStroke(1.dp, c.borderSubtle),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                            modifier = Modifier
                                .weight(1f)
                                .height(36.dp),
                        ) {
                            Icon(Icons.AutoMirrored.Rounded.OpenInNew, null, tint = c.textPrimary, modifier = Modifier.size(14.dp))
                            Spacer(Modifier.width(5.dp))
                            Text("GitHub 主页", color = c.textPrimary, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1, softWrap = false)
                        }
                        OutlinedButton(
                            onClick = { openBrowser("https://github.com/Nuanyouyou/Velo-Live/issues") },
                            shape = CircleShape,
                            border = androidx.compose.foundation.BorderStroke(1.dp, c.accentBorder),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                            modifier = Modifier
                                .weight(1f)
                                .height(36.dp),
                        ) {
                            Icon(Icons.Rounded.BugReport, null, tint = c.accent, modifier = Modifier.size(14.dp))
                            Spacer(Modifier.width(5.dp))
                            Text("反馈 Issues", color = c.accent, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1, softWrap = false)
                        }
                    }
                }
            }
        }
    }

    // B站官方扫码登录弹窗
    if (showBiliQrDialog) {
        BilibiliQrLoginDialog(
            onDismiss = { showBiliQrDialog = false },
            onSuccess = { cookie, user ->
                showBiliQrDialog = false
                biliDraft = cookie
                biliUser = user
                onUpdateSettings(settings.copy(bilibiliCookie = cookie))
                val name = user?.uname?.takeIf { it.isNotBlank() }?.let { "（$it）" } ?: ""
                Toast.makeText(ctx, "B站扫码登录成功$name，已解锁 1080P60 原画！", Toast.LENGTH_LONG).show()
            },
        )
    }

    // 斗鱼 / B站 手机内置网页一键登录弹窗
    webLoginPlatform?.let { plat ->
        WebCookieLoginDialog(
            platform = plat,
            onDismiss = { webLoginPlatform = null },
            onSuccess = { cookie ->
                webLoginPlatform = null
                if (plat == Platform.DOUYU) {
                    douyuDraft = cookie
                    onUpdateSettings(settings.copy(douyuCookie = cookie))
                    Toast.makeText(ctx, "斗鱼登录成功，已自动保存高画质凭证！", Toast.LENGTH_LONG).show()
                } else {
                    biliDraft = cookie
                    onUpdateSettings(settings.copy(bilibiliCookie = cookie))
                    Toast.makeText(ctx, "B站登录成功，已自动解锁 1080P60 原画！", Toast.LENGTH_LONG).show()
                }
            },
        )
    }
}

@Composable
private fun SettingsGroupLabel(text: String) {
    val c = LocalAtelierColors.current
    Text(
        text = text,
        color = c.textMuted,
        fontSize = 12.sp,
        fontWeight = FontWeight.Bold,
        modifier = Modifier.padding(start = 4.dp, bottom = 8.dp),
    )
}

@Composable
private fun SettingsCard(
    pad: Boolean,
    content: @Composable ColumnScope.() -> Unit,
) {
    val c = LocalAtelierColors.current
    Surface(
        shape = RoundedCornerShape(18.dp),
        color = c.surface,
        shadowElevation = if (c.isDark) 5.dp else 2.5.dp,
        modifier = Modifier
            .fillMaxWidth()
            .padding(bottom = 16.dp)
            .border(1.dp, c.borderSubtle, RoundedCornerShape(18.dp)),
    ) {
        Column(
            modifier = if (pad) Modifier.padding(14.dp) else Modifier,
            content = content,
        )
    }
}

@Composable
private fun SettingsRow(
    title: String,
    subtitle: String,
    onClick: (() -> Unit)? = null,
    trailing: @Composable () -> Unit,
) {
    val c = LocalAtelierColors.current
    val mod = if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        modifier = mod
            .fillMaxWidth()
            .padding(horizontal = 15.dp, vertical = 13.dp),
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(title, color = c.textPrimary, fontSize = 13.5.sp, fontWeight = FontWeight.Bold)
            Spacer(Modifier.height(2.dp))
            Text(subtitle, color = c.textMuted, fontSize = 11.5.sp, lineHeight = 15.5.sp)
        }
        trailing()
    }
}

@Composable
private fun SettingsDivider() {
    val c = LocalAtelierColors.current
    HorizontalDivider(color = c.borderSubtle, modifier = Modifier.padding(horizontal = 15.dp))
}

@Composable
private fun SettingsValuePill(text: String, accent: Boolean) {
    val c = LocalAtelierColors.current
    Box(
        modifier = Modifier
            .clip(CircleShape)
            .background(if (accent) c.accentSoft else c.well)
            .padding(horizontal = 11.dp, vertical = 5.dp),
    ) {
        Text(
            text = text,
            color = if (accent) c.accent else c.textSecondary,
            fontSize = 11.5.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            softWrap = false,
        )
    }
}

@Composable
private fun ThemePreviewCard(
    mode: String,
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = LocalAtelierColors.current
    val borderCol by animateColorAsState(if (selected) c.accent else Color.Transparent, tween(200), label = "tpBorder")
    val bgCol by animateColorAsState(if (selected) c.accentSoft else c.well, tween(200), label = "tpBg")
    val labelCol by animateColorAsState(if (selected) c.accent else c.textPrimary, tween(200), label = "tpLbl")

    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(7.dp),
        modifier = modifier
            .clip(RoundedCornerShape(13.dp))
            .background(bgCol)
            .border(1.8.dp, borderCol, RoundedCornerShape(13.dp))
            .clickable(onClick = onClick)
            .padding(start = 7.dp, end = 7.dp, top = 7.dp, bottom = 9.dp),
    ) {
        val previewBg = when (mode) {
            "light" -> Brush.linearGradient(listOf(Color(0xFFFAF8F4), Color(0xFFFAF8F4)))
            "dark" -> Brush.linearGradient(listOf(Color(0xFF11100E), Color(0xFF11100E)))
            else -> Brush.linearGradient(
                0.0f to Color(0xFFFAF8F4),
                0.49f to Color(0xFFFAF8F4),
                0.51f to Color(0xFF11100E),
                1.0f to Color(0xFF11100E),
            )
        }
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(50.dp)
                .clip(RoundedCornerShape(9.dp))
                .background(previewBg)
                .border(1.dp, if (mode == "dark") Color(0x22F4F0E8) else Color(0x161C1917), RoundedCornerShape(9.dp))
                .padding(7.dp),
        ) {
            Box(
                modifier = Modifier
                    .width(22.dp)
                    .height(5.dp)
                    .clip(CircleShape)
                    .background(if (mode == "dark") Color(0xFFE59A4B) else Color(0xFFC4622D)),
            )
            Box(
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .fillMaxWidth()
                    .height(14.dp)
                    .clip(RoundedCornerShape(4.dp))
                    .background(
                        when (mode) {
                            "light" -> Brush.horizontalGradient(listOf(Color.White, Color.White))
                            "dark" -> Brush.horizontalGradient(listOf(Color(0xFF1A1815), Color(0xFF1A1815)))
                            else -> Brush.horizontalGradient(
                                0.0f to Color.White,
                                0.49f to Color.White,
                                0.51f to Color(0xFF1A1815),
                                1.0f to Color(0xFF1A1815),
                            )
                        }
                    ),
            )
            Box(
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .width(32.dp)
                    .height(7.dp)
                    .clip(RoundedCornerShape(3.dp))
                    .background(
                        when (mode) {
                            "light" -> Color(0xFFEFE9DF)
                            "dark" -> Color(0xFF26231E)
                            else -> Color(0xB8E59A4B)
                        }
                    ),
            )
        }

        Text(
            text = label,
            color = labelCol,
            fontSize = 11.5.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            softWrap = false,
        )
    }
}

@Composable
private fun CookieAccordionRow(
    platform: Platform,
    title: String,
    statusLabel: String,
    saved: Boolean,
    expanded: Boolean,
    value: String,
    placeholder: String,
    guideOpen: Boolean,
    onToggleGuide: () -> Unit,
    guideSteps: List<String>,
    onToggle: () -> Unit,
    onValueChange: (String) -> Unit,
    onClear: () -> Unit,
    onSave: () -> Unit,
    quickActions: @Composable RowScope.() -> Unit,
) {
    val c = LocalAtelierColors.current
    val arrowRot by animateFloatAsState(if (expanded) 180f else 0f, tween(220), label = "ckArrow")

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(13.dp))
            .background(c.well),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
            modifier = Modifier
                .fillMaxWidth()
                .clickable(onClick = onToggle)
                .padding(horizontal = 13.dp, vertical = 11.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(9.dp),
                modifier = Modifier.weight(1f),
            ) {
                PlatformBadgeIcon(platform, size = 19.dp)
                Text(title, color = c.textPrimary, fontSize = 13.sp, fontWeight = FontWeight.Bold, maxLines = 1)
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Box(
                    modifier = Modifier
                        .clip(CircleShape)
                        .background(if (saved) Color(0x223A7A58) else c.surface)
                        .padding(horizontal = 9.dp, vertical = 3.dp),
                ) {
                    Text(
                        text = statusLabel,
                        color = if (saved) c.liveGreen else c.textMuted,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                    )
                }
                Icon(
                    Icons.Rounded.KeyboardArrowDown,
                    null,
                    tint = c.textMuted,
                    modifier = Modifier
                        .size(18.dp)
                        .rotate(arrowRot),
                )
            }
        }

        AnimatedVisibility(
            visible = expanded,
            enter = expandVertically(tween(220)) + fadeIn(tween(180)),
            exit = shrinkVertically(tween(200)) + fadeOut(tween(140)),
        ) {
            Column(
                verticalArrangement = Arrangement.spacedBy(9.dp),
                modifier = Modifier.padding(start = 12.dp, end = 12.dp, bottom = 12.dp),
            ) {
                // 快捷一键登录/扫码按钮行 + 手机配置教程切换按钮
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(7.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    quickActions()
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(3.dp),
                        modifier = Modifier
                            .height(34.dp)
                            .clip(CircleShape)
                            .background(if (guideOpen) c.accentSoft else c.surface)
                            .border(1.dp, if (guideOpen) c.accentBorder else c.borderSubtle, CircleShape)
                            .clickable(onClick = onToggleGuide)
                            .padding(horizontal = 10.dp),
                    ) {
                        Icon(
                            Icons.AutoMirrored.Rounded.HelpOutline,
                            null,
                            tint = if (guideOpen) c.accent else c.textSecondary,
                            modifier = Modifier.size(14.dp),
                        )
                        Text(
                            text = if (guideOpen) "收起教程" else "教程",
                            color = if (guideOpen) c.accent else c.textSecondary,
                            fontSize = 11.5.sp,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                        )
                    }
                }

                // 折叠式手机操作配置教程卡片
                AnimatedVisibility(
                    visible = guideOpen,
                    enter = expandVertically(tween(200)) + fadeIn(tween(160)),
                    exit = shrinkVertically(tween(180)) + fadeOut(tween(120)),
                ) {
                    Column(
                        verticalArrangement = Arrangement.spacedBy(5.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(11.dp))
                            .background(c.surface)
                            .border(1.dp, c.accentBorder.copy(alpha = 0.45f), RoundedCornerShape(11.dp))
                            .padding(horizontal = 11.dp, vertical = 9.dp),
                    ) {
                        Text(
                            text = "${platform.shortName}高画质配置指南",
                            color = c.accent,
                            fontSize = 11.8.sp,
                            fontWeight = FontWeight.ExtraBold,
                        )
                        guideSteps.forEachIndexed { idx, step ->
                            Text(
                                text = "${idx + 1}. $step",
                                color = c.textSecondary,
                                fontSize = 11.2.sp,
                                lineHeight = 16.5.sp,
                            )
                        }
                    }
                }

                OutlinedTextField(
                    value = value,
                    onValueChange = onValueChange,
                    placeholder = { Text(placeholder, fontSize = 11.2.sp, color = c.textMuted) },
                    minLines = 2,
                    maxLines = 4,
                    shape = RoundedCornerShape(10.dp),
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedContainerColor = c.surface,
                        unfocusedContainerColor = c.surface,
                        focusedBorderColor = c.accent,
                        unfocusedBorderColor = c.borderSubtle,
                        focusedTextColor = c.textPrimary,
                        unfocusedTextColor = c.textPrimary,
                    ),
                    modifier = Modifier.fillMaxWidth(),
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = "仅用于本机直连解析原画流",
                        color = c.textMuted,
                        fontSize = 11.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        if (saved || value.isNotBlank()) {
                            OutlinedButton(
                                onClick = onClear,
                                shape = CircleShape,
                                border = androidx.compose.foundation.BorderStroke(1.dp, c.borderSubtle),
                                contentPadding = PaddingValues(horizontal = 11.dp, vertical = 0.dp),
                                modifier = Modifier
                                    .height(31.dp)
                                    .defaultMinSize(minWidth = 1.dp, minHeight = 1.dp),
                            ) {
                                Text(
                                    text = "清空",
                                    color = c.textSecondary,
                                    fontSize = 11.5.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                            }
                        }
                        Button(
                            onClick = onSave,
                            shape = CircleShape,
                            contentPadding = PaddingValues(horizontal = 13.dp, vertical = 0.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.accentFg),
                            modifier = Modifier
                                .height(31.dp)
                                .defaultMinSize(minWidth = 1.dp, minHeight = 1.dp),
                        ) {
                            Text(
                                text = "保存凭证",
                                fontSize = 11.5.sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                }
            }
        }
    }
}
