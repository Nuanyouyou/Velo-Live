package com.velo.live

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.core.view.WindowCompat
import androidx.lifecycle.lifecycleScope
import com.velo.live.data.model.DiscoverRoom
import com.velo.live.data.model.FavoriteRoom
import com.velo.live.data.model.Platform
import com.velo.live.data.platform.HttpHelper
import com.velo.live.data.platform.LiveRepository
import com.velo.live.data.storage.AppPrefs
import com.velo.live.data.update.AndroidUpdateInfo
import com.velo.live.data.update.AppUpdater
import com.velo.live.ui.components.FloatingGlassDock
import com.velo.live.ui.components.UpdateDialog
import com.velo.live.ui.player.PlayerActivity
import com.velo.live.ui.screens.DiscoverScreen
import com.velo.live.ui.screens.FavoritesScreen
import com.velo.live.ui.screens.SettingsScreen
import com.velo.live.ui.theme.LocalAtelierColors
import com.velo.live.ui.theme.VeloTheme
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private lateinit var prefs: AppPrefs

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        HttpHelper.registerNetworkWatcher(this)
        prefs = AppPrefs(this)

        setContent {
            var settings by remember { mutableStateOf(prefs.loadSettings()) }
            var favorites by remember { mutableStateOf(prefs.loadFavorites()) }
            var refreshingFavs by remember { mutableStateOf(false) }
            var activeTab by remember { mutableIntStateOf(0) }
            var checkingUpdate by remember { mutableStateOf(false) }
            var detectedUpdate by remember { mutableStateOf<AndroidUpdateInfo?>(null) }
            var showUpdateDialog by remember { mutableStateOf(false) }
            val systemDark = isSystemInDarkTheme()

            fun checkUpdates(manual: Boolean) {
                if (checkingUpdate) return
                checkingUpdate = true
                lifecycleScope.launch {
                    val res = AppUpdater.checkForUpdate()
                    checkingUpdate = false
                    res.onSuccess { info ->
                        detectedUpdate = info
                        if (info.hasUpdate) {
                            val ignored = settings.ignoredUpdateVersion.trim()
                            if (manual || ignored != info.latestVersion) {
                                showUpdateDialog = true
                            }
                        } else if (manual) {
                            Toast.makeText(
                                this@MainActivity,
                                "当前已是最新版本 v${info.currentVersion}",
                                Toast.LENGTH_SHORT,
                            ).show()
                        }
                    }.onFailure { err ->
                        if (manual) {
                            Toast.makeText(
                                this@MainActivity,
                                "检查更新失败：${err.message ?: "请检查网络"}",
                                Toast.LENGTH_SHORT,
                            ).show()
                        }
                    }
                }
            }

            // 冷启动 2.5s 后静默检查更新，不阻塞首屏渲染
            LaunchedEffect(Unit) {
                delay(2500)
                checkUpdates(manual = false)
            }

            fun toggleLightDark() {
                val currentlyDark = when (settings.themeMode) {
                    "dark" -> true
                    "light" -> false
                    else -> systemDark
                }
                val nextMode = if (currentlyDark) "light" else "dark"
                settings = settings.copy(themeMode = nextMode)
                prefs.saveSettings(settings)
            }

            fun refreshFavoriteStatuses() {
                if (favorites.isEmpty() || refreshingFavs) return
                refreshingFavs = true
                lifecycleScope.launch {
                    val updated = favorites.map { fav ->
                        async {
                            runCatching {
                                val info = LiveRepository.fetchRoomInfo(fav.platform, fav.roomId, settings)
                                fav.copy(
                                    roomId = info.roomId,
                                    streamer = info.streamer,
                                    title = info.title,
                                    avatar = info.avatar.ifBlank { fav.avatar },
                                    cover = info.cover.ifBlank { fav.cover },
                                    isLive = info.isLive,
                                    viewerCount = info.viewerCount,
                                )
                            }.getOrDefault(fav)
                        }
                    }.awaitAll()
                    favorites = updated
                    prefs.saveFavorites(updated)
                    refreshingFavs = false
                }
            }

            fun exportFavorites() {
                if (favorites.isEmpty()) {
                    Toast.makeText(this@MainActivity, "当前还没有关注的直播间", Toast.LENGTH_SHORT).show()
                    return
                }
                val json = prefs.serializeFavorites(favorites)
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                cm.setPrimaryClip(ClipData.newPlainText("VeloFavorites", json))
                Toast.makeText(this@MainActivity, "已复制 ${favorites.size} 个关注备份 JSON 到剪贴板", Toast.LENGTH_SHORT).show()
                runCatching {
                    val shareIntent = Intent(Intent.ACTION_SEND).apply {
                        type = "text/plain"
                        putExtra(Intent.EXTRA_SUBJECT, "流帧直播 Velo Live 关注列表备份")
                        putExtra(Intent.EXTRA_TEXT, json)
                    }
                    startActivity(Intent.createChooser(shareIntent, "导出关注列表 JSON"))
                }
            }

            LaunchedEffect(activeTab) {
                favorites = prefs.loadFavorites()
                settings = prefs.loadSettings()
                if (activeTab == 1) refreshFavoriteStatuses()
            }

            VeloTheme(themeMode = settings.themeMode) {
                val c = LocalAtelierColors.current
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(c.canvas),
                ) {
                    // 主内容区：三页丝滑横向滑动 + 渐隐过渡动画
                    AnimatedContent(
                        targetState = activeTab,
                        transitionSpec = {
                            val dir = if (targetState > initialState) 1 else -1
                            (slideInHorizontally(
                                animationSpec = tween(260, easing = FastOutSlowInEasing),
                                initialOffsetX = { fullW -> (fullW * 0.12f * dir).toInt() },
                            ) + fadeIn(tween(220))).togetherWith(
                                slideOutHorizontally(
                                    animationSpec = tween(220, easing = FastOutSlowInEasing),
                                    targetOffsetX = { fullW -> (-fullW * 0.08f * dir).toInt() },
                                ) + fadeOut(tween(180))
                            )
                        },
                        label = "mainTabContent",
                        modifier = Modifier.fillMaxSize(),
                    ) { tab ->
                        when (tab) {
                            0 -> DiscoverScreen(
                                defaultPlatform = Platform.fromId(settings.defaultPlatform),
                                settings = settings,
                                favorites = favorites,
                                onToggleTheme = { toggleLightDark() },
                                onOpenRoom = { plat, roomId ->
                                    startActivity(PlayerActivity.createIntent(this@MainActivity, plat, roomId))
                                },
                                onToggleFavorite = { room: DiscoverRoom ->
                                    val list = favorites.toMutableList()
                                    val idx = list.indexOfFirst { it.platform == room.platform && it.roomId == room.roomId }
                                    if (idx >= 0) {
                                        list.removeAt(idx)
                                    } else {
                                        list.add(
                                            0,
                                            FavoriteRoom(
                                                platform = room.platform,
                                                roomId = room.roomId,
                                                streamer = room.streamer,
                                                title = room.title,
                                                avatar = room.avatar,
                                                cover = room.cover,
                                                isLive = true,
                                                viewerCount = room.viewerCount,
                                            )
                                        )
                                    }
                                    favorites = list
                                    prefs.saveFavorites(list)
                                },
                            )

                            1 -> FavoritesScreen(
                                favorites = favorites,
                                refreshing = refreshingFavs,
                                onRefresh = { refreshFavoriteStatuses() },
                                onOpenRoom = { plat, roomId ->
                                    startActivity(PlayerActivity.createIntent(this@MainActivity, plat, roomId))
                                },
                                onRemoveFavorite = { fav ->
                                    val list = favorites.filterNot { it.platform == fav.platform && it.roomId == fav.roomId }
                                    favorites = list
                                    prefs.saveFavorites(list)
                                },
                                onGoDiscover = { activeTab = 0 },
                            )

                            else -> SettingsScreen(
                                settings = settings,
                                onUpdateSettings = { next ->
                                    settings = next
                                    prefs.saveSettings(next)
                                },
                                onExportFavorites = { exportFavorites() },
                                checkingUpdate = checkingUpdate,
                                availableUpdateVersion = detectedUpdate?.takeIf { it.hasUpdate }?.latestVersion,
                                onCheckUpdate = { checkUpdates(manual = true) },
                            )
                        }
                    }

                    // 三页常驻悬浮磨砂底坞（直播广场 / 我的关注 / 偏好设置）
                    FloatingGlassDock(
                        activeTab = activeTab,
                        hasLiveFavorites = favorites.any { it.isLive },
                        onSelectTab = { activeTab = it },
                        modifier = Modifier.align(Alignment.BottomCenter),
                    )

                    val activeUpdate = detectedUpdate
                    if (showUpdateDialog && activeUpdate != null && activeUpdate.hasUpdate) {
                        UpdateDialog(
                            info = activeUpdate,
                            onDismiss = { showUpdateDialog = false },
                            onIgnoreVersion = { ver ->
                                showUpdateDialog = false
                                val next = settings.copy(ignoredUpdateVersion = ver)
                                settings = next
                                prefs.saveSettings(next)
                                Toast.makeText(
                                    this@MainActivity,
                                    "已忽略 v$ver 更新提醒",
                                    Toast.LENGTH_SHORT,
                                ).show()
                            },
                        )
                    }
                }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        // 从直播间返回时保证系统栏图标颜色与当前主题同步
    }
}
