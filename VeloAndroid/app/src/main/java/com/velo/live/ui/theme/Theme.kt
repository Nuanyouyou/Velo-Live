package com.velo.live.ui.theme

import android.app.Activity
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowInsetsControllerCompat

@Immutable
data class AtelierColors(
    val isDark: Boolean,
    val canvas: Color,
    val surface: Color,
    val well: Color,
    val wellHover: Color,
    val dockBg: Color,
    val dockBorder: Color,
    val accent: Color,
    val accentStrong: Color,
    val accentSoft: Color,
    val accentBorder: Color,
    val accentFg: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val textMuted: Color,
    val borderSubtle: Color,
    val liveGreen: Color,
    val liveGreenHalo: Color,
    val offlineRed: Color,
    val offlineRedHalo: Color,
    val roseHeart: Color,
    val roseHeartSoft: Color,
    val segActiveBg: Color,
)

val LightAtelierColors = AtelierColors(
    isDark = false,
    canvas = Color(0xFFFBF9F5),
    surface = Color(0xFFFFFFFF),
    well = Color(0xFFF2EDE5),
    wellHover = Color(0xFFEAE3D7),
    dockBg = Color(0xF2FFFDF9),
    dockBorder = Color(0x181C1917),
    accent = Color(0xFFC4622D),
    accentStrong = Color(0xFFAD5221),
    accentSoft = Color(0xFFF7EAE1),
    accentBorder = Color(0x57C4622D),
    accentFg = Color(0xFFFFFDFB),
    textPrimary = Color(0xFF1C1917),
    textSecondary = Color(0xFF625B53),
    textMuted = Color(0xFF938B81),
    borderSubtle = Color(0x141C1917),
    liveGreen = Color(0xFF3A7A58),
    liveGreenHalo = Color(0x383A7A58),
    offlineRed = Color(0xFFEF4444),
    offlineRedHalo = Color(0x33EF4444),
    roseHeart = Color(0xFFD9465F),
    roseHeartSoft = Color(0x1FD9465F),
    segActiveBg = Color(0xFFFFFFFF),
)

val DarkAtelierColors = AtelierColors(
    isDark = true,
    canvas = Color(0xFF11100E),
    surface = Color(0xFF1A1815),
    well = Color(0xFF23201C),
    wellHover = Color(0xFF2C2823),
    dockBg = Color(0xF01C1916),
    dockBorder = Color(0x20F4F0E8),
    accent = Color(0xFFE59A4B),
    accentStrong = Color(0xFFF0AC63),
    accentSoft = Color(0x2BE59A4B),
    accentBorder = Color(0x6BE59A4B),
    accentFg = Color(0xFF19130C),
    textPrimary = Color(0xFFF4F0E8),
    textSecondary = Color(0xFFA9A094),
    textMuted = Color(0xFF766E64),
    borderSubtle = Color(0x16F4F0E8),
    liveGreen = Color(0xFF52B780),
    liveGreenHalo = Color(0x4052B780),
    offlineRed = Color(0xFFF87171),
    offlineRedHalo = Color(0x38F87171),
    roseHeart = Color(0xFFF26B82),
    roseHeartSoft = Color(0x2ED9465F),
    segActiveBg = Color(0xFF2C2721),
)

val LocalAtelierColors = staticCompositionLocalOf { LightAtelierColors }

private val VeloLightScheme = lightColorScheme(
    primary = Color(0xFFC4622D),
    onPrimary = Color(0xFFFFFDFB),
    primaryContainer = Color(0xFFF7EAE1),
    onPrimaryContainer = Color(0xFF7E3A14),
    secondary = Color(0xFF625B53),
    onSecondary = Color(0xFFFFFDFB),
    secondaryContainer = Color(0xFFF7EAE1),
    onSecondaryContainer = Color(0xFFC4622D),
    tertiary = Color(0xFF3A7A58),
    onTertiary = Color(0xFFFFFFFF),
    background = Color(0xFFFBF9F5),
    onBackground = Color(0xFF1C1917),
    surface = Color(0xFFFFFFFF),
    onSurface = Color(0xFF1C1917),
    surfaceVariant = Color(0xFFF2EDE5),
    onSurfaceVariant = Color(0xFF625B53),
    surfaceContainerLowest = Color(0xFFFFFFFF),
    surfaceContainerLow = Color(0xFFFBF9F5),
    surfaceContainer = Color(0xFFF2EDE5),
    surfaceContainerHigh = Color(0xFFEAE3D7),
    surfaceContainerHighest = Color(0xFFE2D9CA),
    outline = Color(0x241C1917),
    outlineVariant = Color(0x141C1917),
)

private val VeloDarkScheme = darkColorScheme(
    primary = Color(0xFFE59A4B),
    onPrimary = Color(0xFF19130C),
    primaryContainer = Color(0xFF3A2A18),
    onPrimaryContainer = Color(0xFFF5D1A2),
    secondary = Color(0xFFA9A094),
    onSecondary = Color(0xFF19130C),
    secondaryContainer = Color(0xFF2C251C),
    onSecondaryContainer = Color(0xFFE59A4B),
    tertiary = Color(0xFF52B780),
    onTertiary = Color(0xFF0B1C12),
    background = Color(0xFF11100E),
    onBackground = Color(0xFFF4F0E8),
    surface = Color(0xFF1A1815),
    onSurface = Color(0xFFF4F0E8),
    surfaceVariant = Color(0xFF23201C),
    onSurfaceVariant = Color(0xFFA9A094),
    surfaceContainerLowest = Color(0xFF0E0D0B),
    surfaceContainerLow = Color(0xFF161411),
    surfaceContainer = Color(0xFF1A1815),
    surfaceContainerHigh = Color(0xFF23201C),
    surfaceContainerHighest = Color(0xFF2C2823),
    outline = Color(0x26F4F0E8),
    outlineVariant = Color(0x15F4F0E8),
)

@Composable
fun VeloTheme(
    themeMode: String = "light",
    syncSystemBars: Boolean = true,
    content: @Composable () -> Unit,
) {
    val systemDark = isSystemInDarkTheme()
    val useDark = when (themeMode) {
        "dark" -> true
        "light" -> false
        else -> systemDark
    }
    val target = if (useDark) DarkAtelierColors else LightAtelierColors

    // 平滑主题色彩过渡动画
    val animSpec = tween<Color>(durationMillis = 240)
    val animatedColors = AtelierColors(
        isDark = useDark,
        canvas = animateColorAsState(target.canvas, animSpec, label = "canvas").value,
        surface = animateColorAsState(target.surface, animSpec, label = "surface").value,
        well = animateColorAsState(target.well, animSpec, label = "well").value,
        wellHover = animateColorAsState(target.wellHover, animSpec, label = "wellHover").value,
        dockBg = animateColorAsState(target.dockBg, animSpec, label = "dockBg").value,
        dockBorder = animateColorAsState(target.dockBorder, animSpec, label = "dockBorder").value,
        accent = animateColorAsState(target.accent, animSpec, label = "accent").value,
        accentStrong = animateColorAsState(target.accentStrong, animSpec, label = "accentStrong").value,
        accentSoft = animateColorAsState(target.accentSoft, animSpec, label = "accentSoft").value,
        accentBorder = animateColorAsState(target.accentBorder, animSpec, label = "accentBorder").value,
        accentFg = animateColorAsState(target.accentFg, animSpec, label = "accentFg").value,
        textPrimary = animateColorAsState(target.textPrimary, animSpec, label = "textPrimary").value,
        textSecondary = animateColorAsState(target.textSecondary, animSpec, label = "textSecondary").value,
        textMuted = animateColorAsState(target.textMuted, animSpec, label = "textMuted").value,
        borderSubtle = animateColorAsState(target.borderSubtle, animSpec, label = "borderSubtle").value,
        liveGreen = target.liveGreen,
        liveGreenHalo = target.liveGreenHalo,
        offlineRed = target.offlineRed,
        offlineRedHalo = target.offlineRedHalo,
        roseHeart = target.roseHeart,
        roseHeartSoft = target.roseHeartSoft,
        segActiveBg = animateColorAsState(target.segActiveBg, animSpec, label = "segActiveBg").value,
    )

    if (syncSystemBars) {
        val view = LocalView.current
        if (!view.isInEditMode) {
            SideEffect {
                val window = (view.context as? Activity)?.window ?: return@SideEffect
                WindowInsetsControllerCompat(window, view).apply {
                    isAppearanceLightStatusBars = !useDark
                    isAppearanceLightNavigationBars = !useDark
                }
            }
        }
    }

    CompositionLocalProvider(LocalAtelierColors provides animatedColors) {
        MaterialTheme(
            colorScheme = if (useDark) VeloDarkScheme else VeloLightScheme,
            content = content,
        )
    }
}
