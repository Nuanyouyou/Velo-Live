package com.velo.live.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.keyframes
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.GridView
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.velo.live.R
import com.velo.live.data.model.Platform
import com.velo.live.ui.theme.LocalAtelierColors
import kotlinx.coroutines.launch

/**
 * 格式化直播人气（如 374.5万 / 8542）
 */
fun formatViewers(count: Long): String {
    return when {
        count >= 10000L -> String.format("%.1f万", count / 10000.0)
        count > 0L -> count.toString()
        else -> "热播中"
    }
}

/**
 * 流帧 Velo 全新六边形快门光圈徽标（与桌面 APK 图标 1:1 统一）
 */
@Composable
fun VeloLogoIcon(
    modifier: Modifier = Modifier,
    size: Dp = 22.dp,
    @Suppress("UNUSED_PARAMETER") tint: Color = LocalAtelierColors.current.accent,
) {
    Image(
        painter = painterResource(id = R.drawable.ic_velo_brand_mark),
        contentDescription = "流帧直播 Velo Live",
        modifier = modifier.size(size),
    )
}

/**
 * 三平台真实矢量图标（与电脑端 PlatformIcon.vue 100% 像素一致）
 */
@Composable
fun PlatformBadgeIcon(
    platform: Platform,
    modifier: Modifier = Modifier,
    size: Dp = 18.dp,
) {
    val resId = when (platform) {
        Platform.HUYA -> R.drawable.ic_platform_huya
        Platform.DOUYU -> R.drawable.ic_platform_douyu
        Platform.BILIBILI -> R.drawable.ic_platform_bilibili
    }
    Image(
        painter = painterResource(id = resId),
        contentDescription = platform.shortName,
        modifier = modifier.size(size),
    )
}

/**
 * 电脑端同款卡片右上角心形关注按钮：
 * 关注时 5 段弹性跳动 (0.72 -> 1.34 -> 0.92 -> 1.08 -> 1.0) + #FB7185 光环扩散
 * 取关时轻盈回弹 (0.78 -> 1.06 -> 1.0)
 */
@Composable
fun AnimatedHeartButton(
    isFavorite: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    buttonSize: Dp = 27.dp,
    iconSize: Dp = 14.dp,
) {
    val c = LocalAtelierColors.current
    val scope = rememberCoroutineScope()
    val heartScale = remember { Animatable(1f) }
    val ringScale = remember { Animatable(0.65f) }
    val ringAlpha = remember { Animatable(0f) }

    val bgColor by animateColorAsState(
        targetValue = if (isFavorite) Color(0xE8D9465F) else Color(0x8811100E),
        animationSpec = tween(180),
        label = "heartBg",
    )

    Box(
        contentAlignment = Alignment.Center,
        modifier = modifier.size(buttonSize),
    ) {
        // 关注瞬间的柔光圆环扩散（与 PC 端 velo-fav-ring-burst 一致）
        if (ringAlpha.value > 0.01f) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        scaleX = ringScale.value
                        scaleY = ringScale.value
                        alpha = ringAlpha.value
                    }
                    .border(1.5.dp, Color(0xFFFB7185), CircleShape),
            )
        }

        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier
                .fillMaxSize()
                .clip(CircleShape)
                .background(bgColor)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) {
                    val becomingFav = !isFavorite
                    onClick()
                    scope.launch {
                        heartScale.stop()
                        if (becomingFav) {
                            launch {
                                heartScale.animateTo(
                                    targetValue = 1f,
                                    animationSpec = keyframes {
                                        durationMillis = 520
                                        1.0f at 0
                                        0.72f at 104
                                        1.34f at 250
                                        0.92f at 374
                                        1.08f at 458
                                        1.0f at 520
                                    },
                                )
                            }
                            launch {
                                ringScale.snapTo(0.65f)
                                ringAlpha.snapTo(0.88f)
                                launch { ringScale.animateTo(1.85f, tween(500)) }
                                launch { ringAlpha.animateTo(0f, tween(500)) }
                            }
                        } else {
                            heartScale.animateTo(
                                targetValue = 1f,
                                animationSpec = keyframes {
                                    durationMillis = 340
                                    1.0f at 0
                                    0.78f at 119
                                    1.06f at 255
                                    1.0f at 340
                                },
                            )
                        }
                    }
                },
        ) {
            Icon(
                imageVector = if (isFavorite) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                contentDescription = if (isFavorite) "取消关注" else "关注",
                tint = Color.White,
                modifier = Modifier
                    .size(iconSize)
                    .graphicsLayer {
                        scaleX = heartScale.value
                        scaleY = heartScale.value
                    },
            )
        }
    }
}

/**
 * 统一语义圆点（开播绿点 / 未开播红点 / 陶土暖点，可选柔光外晕）
 */
@Composable
fun StatusDot(
    color: Color,
    haloColor: Color? = null,
    size: Dp = 7.dp,
) {
    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier.size(if (haloColor != null) size + 6.dp else size),
    ) {
        if (haloColor != null) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clip(CircleShape)
                    .background(haloColor),
            )
        }
        Box(
            modifier = Modifier
                .size(size)
                .clip(CircleShape)
                .background(color),
        )
    }
}

/**
 * 温润暖橙弹簧开关（平滑滑动 + 颜色过渡）
 */
@Composable
fun WarmSwitch(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = LocalAtelierColors.current
    val trackColor by animateColorAsState(
        targetValue = if (checked) c.accent else Color(0x5578716C),
        animationSpec = tween(220),
        label = "switchTrack",
    )
    val thumbOffset by animateDpAsState(
        targetValue = if (checked) 19.dp else 0.dp,
        animationSpec = spring(
            dampingRatio = 0.72f,
            stiffness = Spring.StiffnessMedium,
        ),
        label = "switchThumb",
    )

    Box(
        modifier = modifier
            .width(44.dp)
            .height(25.dp)
            .clip(CircleShape)
            .background(trackColor)
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
            ) { onCheckedChange(!checked) }
            .padding(2.5.dp),
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            modifier = Modifier
                .offset(x = thumbOffset)
                .size(20.dp)
                .shadow(2.dp, CircleShape)
                .clip(CircleShape)
                .background(Color(0xFFFFFDFB)),
        )
    }
}

/**
 * 方案 B 标志性离底悬浮磨砂药丸底坞（三页常驻：直播广场 / 我的关注 / 偏好设置）
 */
@Composable
fun FloatingGlassDock(
    activeTab: Int,
    hasLiveFavorites: Boolean,
    onSelectTab: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = LocalAtelierColors.current
    val tabs = listOf(
        Triple(0, "直播广场", Icons.Rounded.GridView),
        Triple(1, "我的关注", if (activeTab == 1) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder),
        Triple(2, "偏好设置", Icons.Rounded.Tune),
    )

    Box(
        modifier = modifier
            .fillMaxWidth()
            .navigationBarsPadding()
            .padding(horizontal = 16.dp, vertical = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Surface(
            shape = CircleShape,
            color = c.dockBg,
            shadowElevation = if (c.isDark) 18.dp else 12.dp,
            modifier = Modifier
                .fillMaxWidth()
                .height(64.dp)
                .border(1.dp, c.dockBorder, CircleShape),
        ) {
            BoxWithConstraints(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(5.dp),
            ) {
                val tabWidth = maxWidth / 3f
                val indicatorX by animateDpAsState(
                    targetValue = tabWidth * activeTab,
                    animationSpec = spring(
                        dampingRatio = 0.78f,
                        stiffness = Spring.StiffnessMediumLow,
                    ),
                    label = "dockSlide",
                )

                Box(
                    modifier = Modifier
                        .offset(x = indicatorX)
                        .width(tabWidth)
                        .fillMaxHeight()
                        .clip(CircleShape)
                        .background(c.accentSoft),
                )

                Row(modifier = Modifier.fillMaxSize()) {
                    tabs.forEach { (idx, label, iconVec) ->
                        val selected = activeTab == idx
                        val tint by animateColorAsState(
                            targetValue = if (selected) c.accent else c.textMuted,
                            animationSpec = tween(200),
                            label = "dockTint$idx",
                        )
                        val iconScale by animateFloatAsState(
                            targetValue = if (selected) 1.08f else 1.0f,
                            animationSpec = spring(dampingRatio = 0.55f, stiffness = Spring.StiffnessMedium),
                            label = "dockScale$idx",
                        )

                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.Center,
                            modifier = Modifier
                                .weight(1f)
                                .fillMaxHeight()
                                .clip(CircleShape)
                                .clickable(
                                    interactionSource = remember { MutableInteractionSource() },
                                    indication = null,
                                ) { onSelectTab(idx) },
                        ) {
                            Box {
                                Icon(
                                    imageVector = iconVec,
                                    contentDescription = label,
                                    tint = tint,
                                    modifier = Modifier
                                        .size(21.dp)
                                        .scale(iconScale),
                                )
                            }
                            Spacer(Modifier.height(2.dp))
                            Text(
                                text = label,
                                color = tint,
                                fontSize = 11.sp,
                                fontWeight = if (selected) FontWeight.Bold else FontWeight.SemiBold,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Clip,
                            )
                        }
                    }
                }
            }
        }
    }
}
