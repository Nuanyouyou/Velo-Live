package com.velo.live.ui.player

import android.app.PendingIntent
import android.app.PictureInPictureParams
import android.app.RemoteAction
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Typeface
import android.graphics.drawable.Icon as AndroidIcon
import android.media.AudioManager
import android.net.Uri
import android.os.BatteryManager
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.util.Rational
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.annotation.OptIn
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.automirrored.rounded.FormatListBulleted
import androidx.compose.material.icons.automirrored.rounded.VolumeDown
import androidx.compose.material.icons.automirrored.rounded.VolumeOff
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.zIndex
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.lifecycleScope
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.TransferListener
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.trackselection.DefaultTrackSelector
import coil.compose.AsyncImage
import com.velo.live.data.danmaku.LiveDanmakuClient
import com.velo.live.data.model.*
import com.velo.live.data.platform.HttpHelper
import com.velo.live.data.platform.LiveRepository
import com.velo.live.data.storage.AppPrefs
import com.velo.live.data.storage.AppSettings
import com.velo.live.ui.components.PlatformBadgeIcon
import com.velo.live.ui.components.StatusDot
import com.velo.live.ui.components.WarmSwitch
import com.velo.live.ui.components.formatViewers
import com.velo.live.ui.theme.LocalAtelierColors
import com.velo.live.ui.theme.VeloTheme
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToInt

private data class ActiveDanmaku(
    val id: Long,
    val text: String,
    val track: Int,
    val startMs: Long,
    val durationMs: Long,
    val colorInt: Int = 0xFFFFFFFF.toInt(),
)

private data class ChatEntry(
    val id: Long,
    val sender: String,
    val text: String,
    val isAccent: Boolean = false,
)

class PlayerActivity : ComponentActivity() {

    companion object {
        private const val EXTRA_PLATFORM = "platform"
        private const val EXTRA_ROOM_ID = "room_id"
        private const val ACTION_TOGGLE_PIP_DM = "com.velo.live.ACTION_TOGGLE_PIP_DM"

        fun createIntent(context: Context, platform: Platform, roomId: String): Intent =
            Intent(context, PlayerActivity::class.java).apply {
                putExtra(EXTRA_PLATFORM, platform.id)
                putExtra(EXTRA_ROOM_ID, roomId)
            }
    }

    private lateinit var prefs: AppPrefs
    private val audioManager by lazy { getSystemService(Context.AUDIO_SERVICE) as AudioManager }
    private var exoPlayer: ExoPlayer? = null
    private var loadStreamJob: Job? = null
    private var refreshFollowsJob: Job? = null
    private var audioWatchdogJob: Job? = null
    private var lastBackgroundedAtMs: Long = 0L
    private var danmakuClient: LiveDanmakuClient? = null
    private var videoSurfaceView: SurfaceView? = null

    private var platformState by mutableStateOf(Platform.HUYA)
    private var roomIdState by mutableStateOf("")
    private var settingsState by mutableStateOf(AppSettings())
    private var favoritesState by mutableStateOf<List<FavoriteRoom>>(emptyList())
    private var refreshingFollowsState by mutableStateOf(false)
    private var resolvedState by mutableStateOf<ResolvedStream?>(null)
    private var loadingState by mutableStateOf(true)
    private var bufferingState by mutableStateOf(false)
    private var errorState by mutableStateOf<String?>(null)
    private var isPausedState by mutableStateOf(false)
    private var aspectModeState by mutableStateOf(AspectMode.AUTO)
    private var videoWidthState by mutableIntStateOf(16)
    private var videoHeightState by mutableIntStateOf(9)
    private var isPiPState by mutableStateOf(false)
    private var isFavoriteState by mutableStateOf(false)
    private var localMsgId = 9_000_000L
    private var videoStageRect = Rect()
    private var danmakuConnectedKey: String = ""
    private val trackLastEmitMs = LongArray(24)
    @Volatile
    private var visibleDanmakuTracks: Int = 8
    private val triedFailoverCodes = LinkedHashSet<String>()

    private val pipActionReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent?.action == ACTION_TOGGLE_PIP_DM) {
                val next = !settingsState.pipDanmakuEnabled
                updateSettings(settingsState.copy(pipDanmakuEnabled = next, danmakuEnabled = if (next) true else settingsState.danmakuEnabled))
                updatePipParams()
            }
        }
    }

    private val activeDanmakus = mutableStateListOf<ActiveDanmaku>()
    private val chatEntries = mutableStateListOf<ChatEntry>()

    @OptIn(UnstableApi::class)
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        volumeControlStream = AudioManager.STREAM_MUSIC
        HttpHelper.registerNetworkWatcher(this)
        prefs = AppPrefs(this)
        settingsState = prefs.loadSettings()
        favoritesState = prefs.loadFavorites()
        platformState = Platform.fromId(intent.getStringExtra(EXTRA_PLATFORM))
        roomIdState = intent.getStringExtra(EXTRA_ROOM_ID).orEmpty()

        WindowCompat.setDecorFitsSystemWindows(window, false)
        syncBarsForOrientation(resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE)
        ContextCompat.registerReceiver(
            this,
            pipActionReceiver,
            IntentFilter(ACTION_TOGGLE_PIP_DM),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )

        updateFavoriteFlag()
        loadStream("best")

        setContent {
            val config = LocalConfiguration.current
            val isLandscape = config.orientation == Configuration.ORIENTATION_LANDSCAPE

            LaunchedEffect(isLandscape) {
                syncBarsForOrientation(isLandscape)
            }

            VeloTheme(themeMode = settingsState.themeMode, syncSystemBars = false) {
                PlayerRootContent(isLandscape = isLandscape)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val p = Platform.fromId(intent.getStringExtra(EXTRA_PLATFORM))
        val r = intent.getStringExtra(EXTRA_ROOM_ID).orEmpty()
        if (r.isNotBlank() && (p != platformState || r != roomIdState)) {
            platformState = p
            roomIdState = r
            updateFavoriteFlag()
            loadStream("best")
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        syncBarsForOrientation(newConfig.orientation == Configuration.ORIENTATION_LANDSCAPE)
    }

    private fun syncBarsForOrientation(isLandscape: Boolean) {
        val ctrl = WindowInsetsControllerCompat(window, window.decorView)
        if (isLandscape) {
            ctrl.hide(WindowInsetsCompat.Type.systemBars())
            ctrl.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        } else {
            ctrl.show(WindowInsetsCompat.Type.systemBars())
            ctrl.isAppearanceLightStatusBars = false // 竖屏顶部为 16:9 暗影视频舞台
            ctrl.isAppearanceLightNavigationBars = settingsState.themeMode == "light"
        }
    }

    private fun updateFavoriteFlag() {
        val favs = prefs.loadFavorites()
        favoritesState = favs
        isFavoriteState = favs.any { it.platform == platformState && it.roomId == roomIdState }
    }

    private fun refreshFollowedRoomsStatus() {
        val current = prefs.loadFavorites()
        favoritesState = current
        if (current.isEmpty() || refreshingFollowsState) return
        refreshFollowsJob?.cancel()
        refreshFollowsJob = lifecycleScope.launch {
            refreshingFollowsState = true
            val updated = current.map { fav ->
                async {
                    runCatching {
                        val info = LiveRepository.fetchRoomInfo(fav.platform, fav.roomId, settingsState)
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
            favoritesState = updated
            prefs.saveFavorites(updated)
            refreshingFollowsState = false
        }
    }

    /**
     * 横屏关注抽屉内丝滑原地切换直播间（不销毁横屏页面、不收起关注列表）
     */
    private fun switchRoomInPlace(targetPlatform: Platform, targetRoomId: String) {
        if (targetPlatform == platformState && targetRoomId == roomIdState) return
        loadStreamJob?.cancel()
        audioWatchdogJob?.cancel()
        audioWatchdogJob = null
        danmakuClient?.stop()
        danmakuClient = null
        danmakuConnectedKey = ""
        activeDanmakus.clear()
        chatEntries.clear()
        trackLastEmitMs.fill(0L)
        triedFailoverCodes.clear()

        platformState = targetPlatform
        roomIdState = targetRoomId
        resolvedState = null
        errorState = null
        isPausedState = false
        updateFavoriteFlag()
        loadStream("best")
    }

    private fun toggleFavorite() {
        val favs = prefs.loadFavorites().toMutableList()
        val idx = favs.indexOfFirst { it.platform == platformState && it.roomId == roomIdState }
        if (idx >= 0) {
            favs.removeAt(idx)
            isFavoriteState = false
            Toast.makeText(this, "已取消关注", Toast.LENGTH_SHORT).show()
        } else {
            val info = resolvedState?.info
            favs.add(
                0,
                FavoriteRoom(
                    platform = platformState,
                    roomId = info?.roomId ?: roomIdState,
                    streamer = info?.streamer ?: "房间 $roomIdState",
                    title = info?.title ?: "",
                    avatar = info?.avatar ?: "",
                    cover = info?.cover ?: "",
                    isLive = info?.isLive ?: true,
                    viewerCount = info?.viewerCount ?: 0L,
                )
            )
            isFavoriteState = true
            Toast.makeText(this, "已加入关注", Toast.LENGTH_SHORT).show()
        }
        favoritesState = favs
        prefs.saveFavorites(favs)
    }

    private fun updateSettings(next: AppSettings) {
        val prevDm = settingsState.danmakuEnabled
        val prevAutoPip = settingsState.autoPip
        settingsState = next
        prefs.saveSettings(next)
        if (prevAutoPip != next.autoPip) {
            updatePipParams()
        }
        if (prevDm != next.danmakuEnabled) {
            if (next.danmakuEnabled) {
                resolvedState?.info?.let { startDanmaku(it, forceRestart = true) }
            } else {
                activeDanmakus.clear()
            }
        }
    }

    @OptIn(UnstableApi::class)
    private fun loadStream(qualityCode: String, isAutoFailover: Boolean = false) {
        if (!isAutoFailover) {
            triedFailoverCodes.clear()
        }
        loadStreamJob?.cancel()
        val reqPlatform = platformState
        val reqRoomId = roomIdState
        loadingState = true
        bufferingState = false
        errorState = null
        loadStreamJob = lifecycleScope.launch {
            try {
                val res = LiveRepository.resolveStream(reqPlatform, reqRoomId, qualityCode, settingsState)
                // 若解析途中用户已切换至其他直播间，直接丢弃旧请求结果
                if (reqPlatform != platformState || reqRoomId != roomIdState) return@launch
                resolvedState = res
                roomIdState = res.info.roomId
                triedFailoverCodes.add(res.chosenQuality)
                updateFavoriteFlag()
                res.warning?.let {
                    Toast.makeText(this@PlayerActivity, it, Toast.LENGTH_LONG).show()
                }
                if (chatEntries.isEmpty()) {
                    chatEntries.add(
                        ChatEntry(
                            id = ++localMsgId,
                            sender = "流帧直播",
                            text = "已连接 ${res.info.streamer} 的${res.info.platform.shortName}原生直播流",
                            isAccent = true,
                        )
                    )
                }
                startExoPlayer(res)
                startDanmaku(res.info, forceRestart = false)
                loadingState = false
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                if (reqPlatform != platformState || reqRoomId != roomIdState) return@launch
                loadingState = false
                bufferingState = false
                errorState = HttpHelper.friendlyNetworkError(e, "加载直播流失败")
            }
        }
    }

    @OptIn(UnstableApi::class)
    private fun startExoPlayer(resolved: ResolvedStream) {
        audioWatchdogJob?.cancel()
        audioWatchdogJob = null
        exoPlayer?.release()
        // 使用流媒体专用宽松 TLS 客户端，并包裹 FLV 音频标志位实时修正器：
        // 实测虎牙 TX (线路5) 等边缘节点下发 FLV 头部 flags=0x01 (缺失 0x04 音频位)，
        // 但后续正常包含 AAC 音频帧；若不修正会导致 Media3 FlvExtractor 永久丢弃音频导致有画无声。
        // 在字节流进入解封装器前 0ms 原地补齐 0x04 位，进房瞬间即刻出声、无需切线等待！
        val okHttpFactory = OkHttpDataSource.Factory(HttpHelper.streamClient)
            .setDefaultRequestProperties(resolved.headers)
        val dataSourceFactory = FlvAudioHeaderFixDataSource.Factory(okHttpFactory)
        val mediaSourceFactory = DefaultMediaSourceFactory(dataSourceFactory)

        // 开启音频/视频解码器自动软解回退，避免部分直播间 AAC 参数变化时硬件解码器静默丢弃音频导致无声
        val renderersFactory = DefaultRenderersFactory(this)
            .setEnableDecoderFallback(true)
            .setExtensionRendererMode(DefaultRenderersFactory.EXTENSION_RENDERER_MODE_OFF)

        val trackSelector = DefaultTrackSelector(this).apply {
            parameters = buildUponParameters()
                .setAllowAudioMixedMimeTypeAdaptiveness(true)
                .setAllowAudioMixedSampleRateAdaptiveness(true)
                .setAllowAudioMixedChannelCountAdaptiveness(true)
                .setExceedRendererCapabilitiesIfNecessary(true)
                .setTrackTypeDisabled(C.TRACK_TYPE_AUDIO, false)
                .build()
        }

        val loadControl = DefaultLoadControl.Builder()
            .setBufferDurationsMs(1500, 12_000, 800, 1500)
            .build()

        // 显式声明媒体音频属性并托管系统 AudioFocus，彻底解决 ColorOS / Android 14+ 切换应用或重连后音频轨被系统静默压制的问题
        val audioAttributes = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MOVIE)
            .build()

        val player = ExoPlayer.Builder(this, renderersFactory)
            .setMediaSourceFactory(mediaSourceFactory)
            .setTrackSelector(trackSelector)
            .setLoadControl(loadControl)
            .setAudioAttributes(audioAttributes, true)
            .setHandleAudioBecomingNoisy(true)
            .build()

        player.volume = 1f
        player.videoScalingMode = if (isPiPState) {
            C.VIDEO_SCALING_MODE_SCALE_TO_FIT_WITH_CROPPING
        } else {
            C.VIDEO_SCALING_MODE_SCALE_TO_FIT
        }

        bufferingState = true
        player.addListener(object : Player.Listener {
            override fun onVideoSizeChanged(videoSize: VideoSize) {
                if (videoSize.width > 0 && videoSize.height > 0) {
                    videoWidthState = videoSize.width
                    videoHeightState = videoSize.height
                    updatePipParams()
                }
            }

            override fun onPlaybackStateChanged(playbackState: Int) {
                bufferingState = playbackState == Player.STATE_BUFFERING
            }

            override fun onRenderedFirstFrame() {
                bufferingState = false
                errorState = null
                player.volume = 1f
                // 音频轨守卫：若部分 CDN 边缘节点下发缺失音频标记的 FLV 头导致有画无声，自动切到下一条可用线路
                audioWatchdogJob?.cancel()
                audioWatchdogJob = lifecycleScope.launch {
                    delay(2800)
                    if (exoPlayer !== player || !player.isPlaying || isPausedState) return@launch
                    val hasSelectedAudio = player.currentTracks.groups.any { g ->
                        g.type == C.TRACK_TYPE_AUDIO && g.isSelected
                    }
                    if (!hasSelectedAudio) {
                        val currentTier = resolved.streamLines
                            .flatMap { it.qualities }
                            .firstOrNull { it.code == resolved.chosenQuality }
                            ?.tier.orEmpty()
                        val nextCandidate = resolved.streamLines
                            .mapNotNull { line ->
                                line.qualities.firstOrNull { !it.requiresAuth && currentTier.isNotEmpty() && it.tier == currentTier }
                                    ?: line.qualities.firstOrNull { !it.requiresAuth }
                            }
                            .firstOrNull { !triedFailoverCodes.contains(it.code) }
                        if (nextCandidate != null) {
                            triedFailoverCodes.add(nextCandidate.code)
                            loadStream(nextCandidate.code, isAutoFailover = true)
                        }
                    }
                }
            }

            override fun onIsPlayingChanged(isPlaying: Boolean) {
                isPausedState = !isPlaying
            }

            override fun onPlayerError(error: PlaybackException) {
                bufferingState = false
                // 播放遇到 404/节点异常时自动无缝切换到同画质下一条可用线路，全部失败后再提示重试
                val currentTier = resolved.streamLines
                    .flatMap { it.qualities }
                    .firstOrNull { it.code == resolved.chosenQuality }
                    ?.tier.orEmpty()
                val nextCandidate = resolved.streamLines
                    .mapNotNull { line ->
                        line.qualities.firstOrNull { !it.requiresAuth && currentTier.isNotEmpty() && it.tier == currentTier }
                            ?: line.qualities.firstOrNull { !it.requiresAuth }
                    }
                    .firstOrNull { !triedFailoverCodes.contains(it.code) }

                if (nextCandidate != null) {
                    triedFailoverCodes.add(nextCandidate.code)
                    loadStream(nextCandidate.code, isAutoFailover = true)
                } else {
                    errorState = "播放中断：${error.errorCodeName}（点击重试或切换线路）"
                }
            }
        })

        videoSurfaceView?.let { sv -> player.setVideoSurfaceView(sv) }
        player.setMediaItem(MediaItem.fromUri(Uri.parse(resolved.streamUrl)))
        player.prepare()
        player.playWhenReady = true
        exoPlayer = player
        updatePipParams()
    }

    private fun startDanmaku(info: RoomInfo, forceRestart: Boolean = false) {
        val key = "${info.platform.id}:${info.roomId}:${info.presenterUid}:${info.channelId}"
        if (!forceRestart && danmakuClient != null && danmakuConnectedKey == key) {
            return
        }
        danmakuClient?.stop()
        danmakuConnectedKey = key
        activeDanmakus.clear()
        trackLastEmitMs.fill(0L)

        val cookie = when (info.platform) {
            Platform.BILIBILI -> settingsState.bilibiliCookie
            Platform.DOUYU -> settingsState.douyuCookie
            Platform.HUYA -> ""
        }
        danmakuClient = LiveDanmakuClient(
            platform = info.platform,
            roomId = info.roomId,
            presenterUid = info.presenterUid,
            channelId = info.channelId,
            subChannelId = info.subChannelId,
            yyid = info.yyid,
            userCookie = cookie,
        ) { msg ->
            runOnUiThread {
                // 关键词屏蔽过滤（忽略大小写；命中则同时从竖屏聊天流与飘屏弹幕过滤）
                val blocks = settingsState.danmakuBlockKeywords
                if (blocks.isNotEmpty() && blocks.any { kw -> kw.isNotBlank() && msg.text.contains(kw, ignoreCase = true) }) {
                    return@runOnUiThread
                }
                // 同步加入竖屏实时聊天列表
                if (chatEntries.size >= 180) chatEntries.removeAt(0)
                chatEntries.add(
                    ChatEntry(
                        id = msg.id,
                        sender = msg.sender.ifBlank { "观众" },
                        text = msg.text,
                        isAccent = false,
                    )
                )
                if (!settingsState.danmakuEnabled) return@runOnUiThread
                val now = System.currentTimeMillis()
                activeDanmakus.removeAll { now - it.startMs > it.durationMs }
                if (activeDanmakus.size >= 48) activeDanmakus.removeAt(0)
                val speed = settingsState.danmakuSpeed.coerceIn(0.6f, 1.6f)
                val durationMs = (8200f / speed).toLong().coerceIn(4500L, 14000L)

                // 智能选最空闲轨道（动态适配当前区域/全屏可见轨道数 2..24，确保全屏弹幕铺满整个画面）
                val maxTracks = visibleDanmakuTracks.coerceIn(2, trackLastEmitMs.size)
                var bestTrack = 0
                var oldestTs = Long.MAX_VALUE
                for (t in 0 until maxTracks) {
                    if (trackLastEmitMs[t] < oldestTs) {
                        oldestTs = trackLastEmitMs[t]
                        bestTrack = t
                    }
                }
                val maxActiveCap = (maxTracks * 5).coerceIn(36, 72)
                if (activeDanmakus.size >= maxActiveCap) activeDanmakus.removeAt(0)
                if (now - oldestTs < 220L && activeDanmakus.size >= maxTracks * 2) {
                    return@runOnUiThread
                }
                trackLastEmitMs[bestTrack] = now

                activeDanmakus.add(
                    ActiveDanmaku(
                        id = msg.id,
                        text = msg.text,
                        track = bestTrack,
                        startMs = now,
                        durationMs = durationMs,
                        colorInt = msg.colorInt,
                    )
                )
            }
        }.also { it.start() }
    }

    private fun addBlockKeyword(raw: String) {
        val kw = raw.trim()
        if (kw.isEmpty()) return
        val existing = settingsState.danmakuBlockKeywords
        if (existing.any { it.equals(kw, ignoreCase = true) }) return
        val nextList = existing + kw
        updateSettings(settingsState.copy(danmakuBlockKeywords = nextList))
        // 立即净化当前屏幕飘屏弹幕与竖屏聊天记录中的命中内容
        activeDanmakus.removeAll { it.text.contains(kw, ignoreCase = true) }
        chatEntries.removeAll { !it.isAccent && it.text.contains(kw, ignoreCase = true) }
        Toast.makeText(this, "已屏蔽关键词：$kw", Toast.LENGTH_SHORT).show()
    }

    private fun removeBlockKeyword(kw: String) {
        val nextList = settingsState.danmakuBlockKeywords.filterNot { it == kw }
        updateSettings(settingsState.copy(danmakuBlockKeywords = nextList))
    }

    private fun sendLocalChat(text: String) {
        val clean = text.trim()
        if (clean.isEmpty()) return
        val id = ++localMsgId
        chatEntries.add(ChatEntry(id = id, sender = "我", text = clean, isAccent = true))
        if (settingsState.danmakuEnabled) {
            val now = System.currentTimeMillis()
            val speed = settingsState.danmakuSpeed.coerceIn(0.6f, 1.6f)
            activeDanmakus.add(
                ActiveDanmaku(
                    id = id,
                    text = clean,
                    track = (activeDanmakus.size) % 5,
                    startMs = now,
                    durationMs = (8200f / speed).toLong(),
                )
            )
        }
    }

    private fun enterLandscape() {
        requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
    }

    private fun exitLandscape() {
        requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
    }

    private fun buildPipParams(): PictureInPictureParams? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return null
        val rawRatio = if (videoWidthState > 0 && videoHeightState > 0) {
            videoWidthState.toFloat() / videoHeightState.toFloat()
        } else {
            16f / 9f
        }
        // 严格按视频真实宽高比归一至 Android PiP 允许区间，彻底杜绝截断高度导致的超扁左右黑边
        val clamped = rawRatio.coerceIn(0.45f, 2.35f)
        val ratio = Rational((clamped * 1000f).roundToInt(), 1000)
        val builder = PictureInPictureParams.Builder().setAspectRatio(ratio)
        if (videoStageRect.width() > 0 && videoStageRect.height() > 0) {
            builder.setSourceRectHint(videoStageRect)
        }
        // 在系统小窗控制栏中提供一键切换「小窗弹幕」按钮
        val dmOn = settingsState.danmakuEnabled && settingsState.pipDanmakuEnabled
        val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val pi = PendingIntent.getBroadcast(
            this,
            101,
            Intent(ACTION_TOGGLE_PIP_DM).setPackage(packageName),
            piFlags,
        )
        val iconRes = if (dmOn) android.R.drawable.ic_menu_view else android.R.drawable.ic_menu_close_clear_cancel
        val actionTitle = if (dmOn) "关闭小窗弹幕" else "开启小窗弹幕"
        builder.setActions(
            listOf(
                RemoteAction(
                    AndroidIcon.createWithResource(this, iconRes),
                    actionTitle,
                    actionTitle,
                    pi,
                )
            )
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            builder.setSeamlessResizeEnabled(true)
            builder.setAutoEnterEnabled(settingsState.autoPip)
        }
        return builder.build()
    }

    private fun updatePipParams() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            runCatching { buildPipParams()?.let { setPictureInPictureParams(it) } }
        }
    }

    private fun enterPiP() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val params = buildPipParams() ?: return
            runCatching { enterPictureInPictureMode(params) }
        }
    }

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S && settingsState.autoPip && exoPlayer?.isPlaying == true && !isPiPState) {
            enterPiP()
        }
    }

    @OptIn(UnstableApi::class)
    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        isPiPState = isInPictureInPictureMode
        exoPlayer?.videoScalingMode = if (isInPictureInPictureMode) {
            C.VIDEO_SCALING_MODE_SCALE_TO_FIT_WITH_CROPPING
        } else {
            C.VIDEO_SCALING_MODE_SCALE_TO_FIT
        }
        if (!isInPictureInPictureMode) {
            syncBarsForOrientation(newConfig.orientation == Configuration.ORIENTATION_LANDSCAPE)
        }
    }

    override fun onStop() {
        super.onStop()
        if (!isChangingConfigurations) {
            lastBackgroundedAtMs = System.currentTimeMillis()
            exoPlayer?.pause()
        }
    }

    override fun onRestart() {
        super.onRestart()
        val p = exoPlayer
        val pausedTooLong = lastBackgroundedAtMs > 0L && (System.currentTimeMillis() - lastBackgroundedAtMs) > 10_000L
        if (p == null || pausedTooLong || p.playbackState == Player.STATE_IDLE || p.playbackState == Player.STATE_ENDED) {
            loadStream(resolvedState?.chosenQuality ?: "best")
        } else {
            p.volume = 1f
            p.play()
        }
        danmakuClient?.reconnectIfStale()
        syncBarsForOrientation(resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE)
    }

    override fun onDestroy() {
        super.onDestroy()
        loadStreamJob?.cancel()
        refreshFollowsJob?.cancel()
        audioWatchdogJob?.cancel()
        runCatching { unregisterReceiver(pipActionReceiver) }
        danmakuClient?.stop()
        exoPlayer?.release()
        exoPlayer = null
    }

    private fun readCurrentBrightness(): Float {
        val lpVal = window.attributes.screenBrightness
        if (lpVal in 0f..1f) return lpVal.coerceIn(0.02f, 1f)
        return runCatching {
            val raw = Settings.System.getInt(contentResolver, Settings.System.SCREEN_BRIGHTNESS, 128)
            val resId = resources.getIdentifier("config_screenBrightnessSettingMaximum", "integer", "android")
            val sysMax = if (resId != 0) resources.getInteger(resId) else 255
            val maxVal = when {
                raw > sysMax && raw <= 4095 -> 4095f
                raw > sysMax -> 8191f
                sysMax > 0 -> sysMax.toFloat()
                else -> 255f
            }
            (raw / maxVal).coerceIn(0.05f, 1f)
        }.getOrDefault(0.5f)
    }

    private fun applyWindowBrightness(fraction: Float) {
        val clamped = fraction.coerceIn(0.02f, 1f)
        val lp = window.attributes
        lp.screenBrightness = clamped
        window.attributes = lp
    }

    private fun readMediaVolumeFraction(): Float {
        val max = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
        val cur = audioManager.getStreamVolume(AudioManager.STREAM_MUSIC).coerceIn(0, max)
        return cur.toFloat() / max.toFloat()
    }

    private fun applyMediaVolumeFraction(fraction: Float) {
        val clamped = fraction.coerceIn(0f, 1f)
        val max = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
        val target = (clamped * max).roundToInt().coerceIn(0, max)
        if (audioManager.getStreamVolume(AudioManager.STREAM_MUSIC) != target) {
            audioManager.setStreamVolume(AudioManager.STREAM_MUSIC, target, 0)
        }
        if (clamped > 0f && (exoPlayer?.volume ?: 1f) < 1f) {
            exoPlayer?.volume = 1f
        }
    }

    private fun currentLineShortLabel(): String {
        val res = resolvedState ?: return "自动线路"
        val chosen = res.chosenQuality
        val line = res.streamLines.firstOrNull { g -> g.qualities.any { it.code == chosen } }
            ?: res.streamLines.firstOrNull()
        return line?.name?.take(8) ?: "主线路"
    }

    private fun currentQualityLabel(): String {
        val res = resolvedState ?: return "自动最优"
        val chosen = res.chosenQuality
        for (line in res.streamLines) {
            val match = line.qualities.firstOrNull { it.code == chosen }
            if (match != null) return match.label
        }
        return res.streamLines.firstOrNull()?.qualities?.firstOrNull()?.label ?: "自动最优"
    }

    @Composable
    private fun VideoStageView(
        modifier: Modifier,
        allowAspectFit: Boolean,
    ) {
        BoxWithConstraints(
            modifier = modifier
                .background(Color(0xFF0B0A08))
                .onGloballyPositioned { coords ->
                    if (!isPiPState) {
                        val b = coords.boundsInWindow()
                        val next = Rect(b.left.roundToInt(), b.top.roundToInt(), b.right.roundToInt(), b.bottom.roundToInt())
                        if (next != videoStageRect && next.width() > 0 && next.height() > 0) {
                            videoStageRect = next
                            updatePipParams()
                        }
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            val containerW = constraints.maxWidth.toFloat().coerceAtLeast(1f)
            val containerH = constraints.maxHeight.toFloat().coerceAtLeast(1f)
            val vidRatio = (videoWidthState.toFloat() / videoHeightState.toFloat().coerceAtLeast(1f)).coerceIn(0.4f, 3f)
            val boxRatio = containerW / containerH

            val surfaceMod = when {
                // 小窗模式下直接 100% 铺满已严格对齐视频真实比例的 PiP 窗口，彻底零黑边且双击缩放丝滑铺满
                isPiPState -> Modifier.fillMaxSize()
                !allowAspectFit -> {
                    if (vidRatio > boxRatio) {
                        Modifier.fillMaxWidth().aspectRatio(vidRatio)
                    } else {
                        Modifier.fillMaxHeight().aspectRatio(vidRatio, matchHeightConstraintsFirst = true)
                    }
                }
                else -> when (aspectModeState) {
                    AspectMode.STRETCH -> Modifier.fillMaxSize()
                    AspectMode.FILL -> {
                        if (vidRatio > boxRatio) {
                            Modifier.fillMaxHeight().aspectRatio(vidRatio, matchHeightConstraintsFirst = true)
                        } else {
                            Modifier.fillMaxWidth().aspectRatio(vidRatio, matchHeightConstraintsFirst = false)
                        }
                    }
                    AspectMode.AUTO -> {
                        if (vidRatio > boxRatio) {
                            Modifier.fillMaxWidth().aspectRatio(vidRatio)
                        } else {
                            Modifier.fillMaxHeight().aspectRatio(vidRatio, matchHeightConstraintsFirst = true)
                        }
                    }
                }
            }

            AndroidView(
                modifier = surfaceMod,
                factory = { ctx ->
                    SurfaceView(ctx).apply {
                        holder.addCallback(object : SurfaceHolder.Callback {
                            override fun surfaceCreated(holder: SurfaceHolder) {
                                exoPlayer?.setVideoSurfaceView(this@apply)
                            }
                            override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {}
                            override fun surfaceDestroyed(holder: SurfaceHolder) {}
                        })
                        videoSurfaceView = this
                        exoPlayer?.setVideoSurfaceView(this)
                    }
                }
            )

            // 实时滚动弹幕画布层（竖屏/横屏正常显示；小窗开启「小窗弹幕」后自动等比缩放显示）
            if (settingsState.danmakuEnabled && (!isPiPState || settingsState.pipDanmakuEnabled)) {
                DanmakuCanvasOverlay(
                    items = activeDanmakus,
                    fontSizeSp = if (isPiPState) {
                        (settingsState.danmakuFontSizeSp * 0.58f).coerceIn(8.5f, 12.5f)
                    } else {
                        settingsState.danmakuFontSizeSp
                    },
                    opacity = settingsState.danmakuOpacity,
                    areaRatio = if (isPiPState) {
                        settingsState.danmakuAreaRatio.coerceAtLeast(0.50f)
                    } else {
                        settingsState.danmakuAreaRatio
                    },
                    strokeWidthPx = if (isPiPState) 1.9f else 3.2f,
                    onVisibleTracksChanged = { visibleDanmakuTracks = it },
                )
            }

            // 加载中 / 缓冲中 / 播放错误覆盖层
            if (loadingState || (bufferingState && errorState == null)) {
                Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        CircularProgressIndicator(color = Color(0xFFE59A4B), strokeWidth = 2.6.dp, modifier = Modifier.size(28.dp))
                        Spacer(Modifier.height(8.dp))
                        Text(
                            text = if (loadingState) "正在解析原生直播流…" else "正在缓冲画面…",
                            color = Color(0xFFF4F0E8),
                            fontSize = 12.sp,
                        )
                    }
                }
            } else if (errorState != null) {
                Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        modifier = Modifier
                            .padding(16.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .background(Color(0xDD1A1815))
                            .padding(horizontal = 16.dp, vertical = 12.dp),
                    ) {
                        Text(errorState.orEmpty(), color = Color(0xFFF4F0E8), fontSize = 12.5.sp)
                        Spacer(Modifier.height(10.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            OutlinedButton(
                                onClick = { finish() },
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                                modifier = Modifier.height(32.dp),
                            ) { Text("返回", color = Color(0xFFF4F0E8), fontSize = 12.sp) }
                            Button(
                                onClick = {
                                    HttpHelper.evictAllConnections()
                                    loadStream(resolvedState?.chosenQuality ?: "best")
                                },
                                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFE59A4B), contentColor = Color(0xFF19130C)),
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                                modifier = Modifier.height(32.dp),
                            ) { Text("重试", fontSize = 12.sp, fontWeight = FontWeight.Bold) }
                        }
                    }
                }
            }
        }
    }

    @Composable
    private fun PlayerRootContent(isLandscape: Boolean) {
        var showQualitySheet by remember { mutableStateOf(false) }
        var showDanmakuPanel by remember { mutableStateOf(false) }
        var showFollowPanel by remember { mutableStateOf(false) }

        LaunchedEffect(isLandscape) {
            if (!isLandscape) showFollowPanel = false
        }

        // 横屏状态下按系统返回键：先关闭抽屉，再退出横屏回到竖屏
        BackHandler(enabled = isLandscape || showDanmakuPanel || showQualitySheet || showFollowPanel) {
            when {
                showFollowPanel -> showFollowPanel = false
                showDanmakuPanel -> showDanmakuPanel = false
                showQualitySheet -> showQualitySheet = false
                isLandscape -> exitLandscape()
            }
        }

        if (isPiPState) {
            VideoStageView(modifier = Modifier.fillMaxSize(), allowAspectFit = false)
            return
        }

        Box(modifier = Modifier.fillMaxSize()) {
            if (isLandscape) {
                LandscapeLiveRoom(
                    danmakuPanelOpen = showDanmakuPanel,
                    qualitySheetOpen = showQualitySheet,
                    followPanelOpen = showFollowPanel,
                    onToggleDanmakuPanel = {
                        val next = !showDanmakuPanel
                        showDanmakuPanel = next
                        if (next) {
                            showQualitySheet = false
                            showFollowPanel = false
                        }
                    },
                    onOpenQuality = {
                        showDanmakuPanel = false
                        showFollowPanel = false
                        showQualitySheet = true
                    },
                    onToggleFollowPanel = {
                        val next = !showFollowPanel
                        showFollowPanel = next
                        if (next) {
                            showDanmakuPanel = false
                            showQualitySheet = false
                            refreshFollowedRoomsStatus()
                        }
                    },
                )
            } else {
                PortraitLiveRoom(
                    onOpenDanmakuPanel = { showDanmakuPanel = true },
                    onOpenQuality = { showQualitySheet = true },
                )
            }

            // 竖屏底部滑出「弹幕设置」抽屉
            if (!isLandscape) {
                AnimatedVisibility(
                    visible = showDanmakuPanel,
                    enter = fadeIn(tween(180)),
                    exit = fadeOut(tween(160)),
                    modifier = Modifier.fillMaxSize(),
                ) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .background(Color(0x700E0D0B))
                            .clickable(
                                interactionSource = remember { MutableInteractionSource() },
                                indication = null,
                            ) { showDanmakuPanel = false },
                        contentAlignment = Alignment.BottomCenter,
                    ) {
                        val c = LocalAtelierColors.current
                        Surface(
                            shape = RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp),
                            color = c.surface,
                            shadowElevation = 20.dp,
                            modifier = Modifier
                                .fillMaxWidth()
                                .navigationBarsPadding()
                                .clickable(
                                    interactionSource = remember { MutableInteractionSource() },
                                    indication = null,
                                ) {},
                        ) {
                            Column(
                                verticalArrangement = Arrangement.spacedBy(10.dp),
                                modifier = Modifier
                                    .verticalScroll(rememberScrollState())
                                    .padding(horizontal = 18.dp, vertical = 14.dp),
                            ) {
                                Box(
                                    modifier = Modifier
                                        .align(Alignment.CenterHorizontally)
                                        .width(38.dp)
                                        .height(4.dp)
                                        .clip(CircleShape)
                                        .background(c.borderSubtle),
                                )
                                DanmakuSettingsPanelContent(
                                    darkOverlay = false,
                                    onClose = { showDanmakuPanel = false },
                                )
                            }
                        }
                    }
                }
            }

            // 线路与画质选择抽屉（竖屏底部 / 横屏右侧）
            AnimatedVisibility(
                visible = showQualitySheet,
                enter = fadeIn(tween(180)),
                exit = fadeOut(tween(150)),
                modifier = Modifier.fillMaxSize(),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color(0x700E0D0B))
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                        ) { showQualitySheet = false },
                    contentAlignment = if (isLandscape) Alignment.CenterEnd else Alignment.BottomCenter,
                ) {
                    QualityPickerPanel(
                        isLandscape = isLandscape,
                        onDismiss = { showQualitySheet = false },
                    )
                }
            }
        }
    }

    /**
     * 竖屏直播间（严格 1:1 复刻定制融合定稿）
     */
    @Composable
    private fun PortraitLiveRoom(
        onOpenDanmakuPanel: () -> Unit,
        onOpenQuality: () -> Unit,
    ) {
        val c = LocalAtelierColors.current
        val info = resolvedState?.info
        var stageHudVisible by remember { mutableStateOf(true) }
        var chatDraft by remember { mutableStateOf("") }
        val chatListState = rememberLazyListState()
        val gestureState = remember { StageGestureState() }

        LaunchedEffect(chatEntries.lastOrNull()?.id) {
            if (chatEntries.isNotEmpty()) {
                chatListState.animateScrollToItem(chatEntries.lastIndex)
            }
        }

        val heartScale by animateFloatAsState(
            targetValue = if (isFavoriteState) 1.12f else 1.0f,
            animationSpec = spring(dampingRatio = 0.48f, stiffness = Spring.StiffnessMedium),
            label = "vpFollowPop",
        )

        Column(
            modifier = Modifier
                .fillMaxSize()
                .background(c.canvas),
        ) {
            // 顶部暗底状态栏安全区 + 16:9 视频舞台（图一方案 C + 图二左下 LIVE 人数）
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(Color(0xFF0E0D0B))
                    .statusBarsPadding(),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .aspectRatio(16f / 9f),
                ) {
                    VideoStageView(modifier = Modifier.fillMaxSize(), allowAspectFit = false)

                    // 竖屏画面手势层：单击开关 HUD；左侧上下滑动调亮度；右侧上下滑动调音量
                    StageGestureTouchSurface(
                        state = gestureState,
                        gesturesEnabled = true,
                        onSingleTap = { stageHudVisible = !stageHudVisible },
                        modifier = Modifier.fillMaxSize(),
                    )

                    androidx.compose.animation.AnimatedVisibility(
                        visible = stageHudVisible,
                        enter = fadeIn(tween(180)),
                        exit = fadeOut(tween(180)),
                        modifier = Modifier.fillMaxSize(),
                    ) {
                        Box(modifier = Modifier.fillMaxSize()) {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(54.dp)
                                    .background(Brush.verticalGradient(listOf(Color(0xA60B0A08), Color.Transparent))),
                            )
                            Box(
                                modifier = Modifier
                                    .align(Alignment.BottomCenter)
                                    .fillMaxWidth()
                                    .height(58.dp)
                                    .background(Brush.verticalGradient(listOf(Color.Transparent, Color(0xBD0B0A08)))),
                            )

                            // 左上返回圆钮 + 右上画质小胶囊
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 12.dp, vertical = 10.dp),
                            ) {
                                Box(
                                    contentAlignment = Alignment.Center,
                                    modifier = Modifier
                                        .size(34.dp)
                                        .clip(CircleShape)
                                        .background(Color(0x9914120F))
                                        .border(1.dp, Color(0x24FFFDFB), CircleShape)
                                        .clickable { finish() },
                                ) {
                                    Icon(Icons.AutoMirrored.Rounded.ArrowBack, "返回", tint = Color.White, modifier = Modifier.size(18.dp))
                                }

                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                                    modifier = Modifier
                                        .height(27.dp)
                                        .clip(CircleShape)
                                        .background(Color(0xA814120F))
                                        .border(1.dp, Color(0x24FFFDFB), CircleShape)
                                        .clickable { onOpenQuality() }
                                        .padding(horizontal = 10.dp),
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .size(6.dp)
                                            .clip(CircleShape)
                                            .background(Color(0xFFE59A4B)),
                                    )
                                    Text(
                                        text = currentQualityLabel(),
                                        color = Color(0xFFF4F0E8),
                                        fontSize = 11.5.sp,
                                        fontWeight = FontWeight.Bold,
                                        maxLines = 1,
                                        softWrap = false,
                                    )
                                }
                            }

                            // 左下 LIVE · 人数（方案 A 绿点）+ 右下全屏旋转圆钮
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween,
                                modifier = Modifier
                                    .align(Alignment.BottomCenter)
                                    .fillMaxWidth()
                                    .padding(horizontal = 12.dp, vertical = 10.dp),
                            ) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    modifier = Modifier
                                        .height(26.dp)
                                        .clip(CircleShape)
                                        .background(Color(0xA314120F))
                                        .padding(horizontal = 10.dp),
                                ) {
                                    StatusDot(color = Color(0xFF52B780), haloColor = Color(0x4052B780), size = 6.dp)
                                    Text(
                                        text = "LIVE · ${formatViewers(info?.viewerCount ?: 0L)}",
                                        color = Color(0xFFFFFDFB),
                                        fontSize = 11.5.sp,
                                        fontWeight = FontWeight.Bold,
                                        maxLines = 1,
                                        softWrap = false,
                                    )
                                }

                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                ) {
                                    // 小窗按钮（位于全屏图标左侧）
                                    Box(
                                        contentAlignment = Alignment.Center,
                                        modifier = Modifier
                                            .size(34.dp)
                                            .clip(CircleShape)
                                            .background(Color(0x9914120F))
                                            .border(1.dp, Color(0x24FFFDFB), CircleShape)
                                            .clickable { enterPiP() },
                                    ) {
                                        Icon(Icons.Rounded.PictureInPictureAlt, "小窗播放", tint = Color.White, modifier = Modifier.size(16.dp))
                                    }

                                    // 横屏全屏按钮
                                    Box(
                                        contentAlignment = Alignment.Center,
                                        modifier = Modifier
                                            .size(34.dp)
                                            .clip(CircleShape)
                                            .background(Color(0x9914120F))
                                            .border(1.dp, Color(0x24FFFDFB), CircleShape)
                                            .clickable { enterLandscape() },
                                    ) {
                                        Icon(Icons.Rounded.Fullscreen, "横屏全屏", tint = Color.White, modifier = Modifier.size(19.dp))
                                    }
                                }
                            }
                        }
                    }

                    // 竖屏左右居中圆润亮度条 / 音量条（仅滑动时显示，松手后自动淡出隐藏）
                    StageGesturePillsOverlay(
                        state = gestureState,
                        isLandscape = false,
                        modifier = Modifier
                            .fillMaxSize()
                            .zIndex(6f),
                    )
                }
            }

            // 图三：主播名字栏（方案 A：42dp 头像 + 绿点 + 名字 + 平台小标 + 玫红已关注）
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(11.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .background(c.surface)
                    .padding(horizontal = 16.dp, vertical = 12.dp),
            ) {
                Box(modifier = Modifier.size(44.dp)) {
                    AsyncImage(
                        model = info?.avatar?.ifBlank { info.cover },
                        contentDescription = info?.streamer,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier
                            .size(42.dp)
                            .clip(CircleShape)
                            .background(c.well),
                    )
                    Box(
                        modifier = Modifier
                            .align(Alignment.BottomEnd)
                            .size(12.dp)
                            .clip(CircleShape)
                            .background(c.surface)
                            .padding(2.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .clip(CircleShape)
                                .background(c.liveGreen),
                        )
                    }
                }

                Column(modifier = Modifier.weight(1f)) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                    ) {
                        Text(
                            text = info?.streamer ?: "房间 $roomIdState",
                            color = c.textPrimary,
                            fontSize = 15.5.sp,
                            fontWeight = FontWeight.ExtraBold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false),
                        )
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                            modifier = Modifier
                                .clip(CircleShape)
                                .background(c.well)
                                .padding(horizontal = 6.5.dp, vertical = 2.dp),
                        ) {
                            PlatformBadgeIcon(platformState, size = 12.5.dp)
                            Text(
                                text = platformState.shortName,
                                color = c.textSecondary,
                                fontSize = 10.5.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                        // 房间号紧跟在平台标志右边
                        Text(
                            text = info?.roomId ?: roomIdState,
                            color = c.textMuted,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Medium,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                    Spacer(Modifier.height(2.5.dp))
                    // 直播间标题放回主播名正下方，释放更多下方弹幕空间
                    Text(
                        text = info?.title?.ifBlank { "${platformState.displayName} #$roomIdState" } ?: "正在连接直播间…",
                        color = c.textSecondary,
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }

                // 玫红关注胶囊
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                    modifier = Modifier
                        .height(33.dp)
                        .clip(CircleShape)
                        .background(if (isFavoriteState) c.roseHeartSoft else c.accent)
                        .clickable { toggleFavorite() }
                        .padding(horizontal = 13.dp),
                ) {
                    Icon(
                        imageVector = if (isFavoriteState) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                        contentDescription = "关注",
                        tint = if (isFavoriteState) c.roseHeart else c.accentFg,
                        modifier = Modifier
                            .size(14.dp)
                            .scale(heartScale),
                    )
                    Text(
                        text = if (isFavoriteState) "已关注" else "关注",
                        color = if (isFavoriteState) c.roseHeart else c.accentFg,
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
            HorizontalDivider(color = c.borderSubtle)

            // 实时弹幕聊天列表（方案 A 温润卡片流）
            LazyColumn(
                state = chatListState,
                verticalArrangement = Arrangement.spacedBy(8.dp),
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 12.dp),
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                items(chatEntries, key = { it.id }) { msg ->
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = c.surface,
                        modifier = Modifier
                            .fillMaxWidth()
                            .border(1.dp, c.borderSubtle, RoundedCornerShape(12.dp)),
                    ) {
                        Text(
                            text = buildAnnotatedString {
                                withStyle(
                                    SpanStyle(
                                        color = if (msg.isAccent) c.accent else c.textSecondary,
                                        fontWeight = FontWeight.Bold,
                                    )
                                ) {
                                    append("${msg.sender}:  ")
                                }
                                withStyle(SpanStyle(color = c.textPrimary)) {
                                    append(msg.text)
                                }
                            },
                            fontSize = 13.sp,
                            lineHeight = 19.sp,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 9.dp),
                        )
                    }
                }
            }

            // 图六：底部悬浮磨砂胶囊（左「弹幕设置」+ 右「发条弹幕聊聊… + 发送」）
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .navigationBarsPadding()
                    .padding(horizontal = 14.dp, vertical = 10.dp),
            ) {
                Surface(
                    shape = CircleShape,
                    color = c.dockBg,
                    shadowElevation = if (c.isDark) 12.dp else 8.dp,
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(50.dp)
                        .border(1.dp, c.dockBorder, CircleShape),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(horizontal = 6.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                            modifier = Modifier
                                .height(36.dp)
                                .shadow(2.dp, CircleShape)
                                .clip(CircleShape)
                                .background(c.surface)
                                .border(1.dp, c.borderSubtle, CircleShape)
                                .clickable { onOpenDanmakuPanel() }
                                .padding(horizontal = 13.dp),
                        ) {
                            Icon(Icons.Rounded.Tune, null, tint = c.accent, modifier = Modifier.size(15.dp))
                            Text(
                                text = "弹幕设置",
                                color = c.accent,
                                fontSize = 12.5.sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }

                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            modifier = Modifier
                                .weight(1f)
                                .height(36.dp)
                                .clip(CircleShape)
                                .background(c.well)
                                .padding(start = 13.dp, end = 4.dp),
                        ) {
                            BasicTextField(
                                value = chatDraft,
                                onValueChange = { chatDraft = it },
                                singleLine = true,
                                textStyle = TextStyle(color = c.textPrimary, fontSize = 13.sp),
                                cursorBrush = SolidColor(c.accent),
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                                keyboardActions = KeyboardActions(onSend = {
                                    sendLocalChat(chatDraft)
                                    chatDraft = ""
                                }),
                                decorationBox = { inner ->
                                    Box(contentAlignment = Alignment.CenterStart) {
                                        if (chatDraft.isEmpty()) {
                                            Text("发条弹幕聊聊…", color = c.textMuted, fontSize = 12.5.sp)
                                        }
                                        inner()
                                    }
                                },
                                modifier = Modifier.weight(1f),
                            )

                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .size(28.dp)
                                    .clip(CircleShape)
                                    .background(c.accent)
                                    .clickable {
                                        sendLocalChat(chatDraft)
                                        chatDraft = ""
                                    },
                            ) {
                                Icon(Icons.AutoMirrored.Rounded.ArrowForward, "发送", tint = c.accentFg, modifier = Modifier.size(15.dp))
                            }
                        }
                    }
                }
            }
        }
    }

    /**
     * 横屏全屏直播间（严格 1:1 复刻：图七左上 + 图八右上 + 图九双悬浮胶囊 + 右侧弹幕设置/我的关注抽屉）
     */
    @Composable
    private fun LandscapeLiveRoom(
        danmakuPanelOpen: Boolean,
        qualitySheetOpen: Boolean,
        followPanelOpen: Boolean,
        onToggleDanmakuPanel: () -> Unit,
        onOpenQuality: () -> Unit,
        onToggleFollowPanel: () -> Unit,
    ) {
        val info = resolvedState?.info
        var hudVisible by remember { mutableStateOf(true) }
        var clockText by remember { mutableStateOf("") }
        var batteryPct by remember { mutableIntStateOf(88) }
        val gestureState = remember { StageGestureState() }

        LaunchedEffect(Unit) {
            val fmt = SimpleDateFormat("HH:mm", Locale.getDefault())
            val bm = getSystemService(Context.BATTERY_SERVICE) as? BatteryManager
            while (true) {
                clockText = fmt.format(Date())
                batteryPct = bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)?.coerceIn(1, 100) ?: 88
                delay(15_000)
            }
        }

        LaunchedEffect(hudVisible, danmakuPanelOpen, qualitySheetOpen, followPanelOpen) {
            if (hudVisible && !danmakuPanelOpen && !qualitySheetOpen && !followPanelOpen) {
                delay(4800)
                hudVisible = false
            }
        }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color(0xFF0B0A08)),
        ) {
            VideoStageView(modifier = Modifier.fillMaxSize(), allowAspectFit = true)

            // 横屏画面手势层：单击开关 HUD（或关闭已打开的右侧面板）；左侧上下滑动调亮度；右侧上下滑动调音量
            StageGestureTouchSurface(
                state = gestureState,
                gesturesEnabled = !danmakuPanelOpen && !qualitySheetOpen && !followPanelOpen,
                onSingleTap = {
                    when {
                        followPanelOpen -> onToggleFollowPanel()
                        danmakuPanelOpen -> onToggleDanmakuPanel()
                        else -> hudVisible = !hudVisible
                    }
                },
                modifier = Modifier.fillMaxSize(),
            )

            AnimatedVisibility(
                visible = hudVisible,
                enter = fadeIn(tween(200)),
                exit = fadeOut(tween(200)),
                modifier = Modifier.fillMaxSize(),
            ) {
                Box(modifier = Modifier.fillMaxSize()) {
                    // 顶部暗影渐变
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(78.dp)
                            .background(Brush.verticalGradient(listOf(Color(0xC70B0A08), Color.Transparent))),
                    )
                    // 底部暗影渐变
                    Box(
                        modifier = Modifier
                            .align(Alignment.BottomCenter)
                            .fillMaxWidth()
                            .height(86.dp)
                            .background(Brush.verticalGradient(listOf(Color.Transparent, Color(0xD10B0A08)))),
                    )

                    // 图七（左上方案 C）+ 图八（右上方案 B 时间与电量）
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 20.dp, vertical = 14.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                            modifier = Modifier.weight(1f),
                        ) {
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .size(34.dp)
                                    .clip(CircleShape)
                                    .background(Color(0x9914120F))
                                    .border(1.dp, Color(0x24FFFDFB), CircleShape)
                                    .clickable { exitLandscape() },
                            ) {
                                Icon(Icons.AutoMirrored.Rounded.ArrowBack, "退出横屏", tint = Color.White, modifier = Modifier.size(18.dp))
                            }

                            Text(
                                text = info?.title?.ifBlank { "${info.streamer} 的直播间" } ?: "房间 $roomIdState",
                                color = Color(0xFFFFFDFB),
                                fontSize = 15.sp,
                                fontWeight = FontWeight.ExtraBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f, fill = false),
                            )

                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                                modifier = Modifier
                                    .height(28.dp)
                                    .clip(CircleShape)
                                    .background(Color(0x9E14120F))
                                    .border(1.dp, Color(0x1FFFFDFB), CircleShape)
                                    .padding(start = 8.dp, end = 11.dp),
                            ) {
                                PlatformBadgeIcon(platformState, size = 15.dp)
                                Text(
                                    text = "${info?.streamer ?: platformState.shortName} · ${formatViewers(info?.viewerCount ?: 0L)}",
                                    color = Color(0xFFEAE4DA),
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                            }
                        }

                        Spacer(Modifier.width(12.dp))

                        // 右上纯净时间 + 电量（去除黑灰半透明底座，仅保留清晰投影确保强光画面可读）
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(7.dp),
                            modifier = Modifier.padding(horizontal = 4.dp),
                        ) {
                            StatusDot(color = Color(0xFF52B780), haloColor = Color(0x4052B780), size = 6.5.dp)
                            Text(
                                text = clockText,
                                color = Color(0xFFF4F0E8),
                                fontSize = 13.sp,
                                fontWeight = FontWeight.Bold,
                                style = TextStyle(
                                    shadow = Shadow(
                                        color = Color(0xD9000000),
                                        offset = Offset(0f, 1.5f),
                                        blurRadius = 4f,
                                    )
                                ),
                            )
                            // 精绘小电池
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Box(
                                    modifier = Modifier
                                        .width(20.dp)
                                        .height(10.dp)
                                        .clip(RoundedCornerShape(2.5.dp))
                                        .border(1.2.dp, Color(0xD9F4F0E8), RoundedCornerShape(2.5.dp))
                                        .padding(1.8.dp),
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .fillMaxHeight()
                                            .fillMaxWidth(batteryPct / 100f)
                                            .clip(RoundedCornerShape(1.dp))
                                            .background(Color(0xFFF4F0E8)),
                                    )
                                }
                                Box(
                                    modifier = Modifier
                                        .padding(start = 1.dp)
                                        .width(2.dp)
                                        .height(4.5.dp)
                                        .clip(RoundedCornerShape(topEnd = 1.dp, bottomEnd = 1.dp))
                                        .background(Color(0xB8F4F0E8)),
                                )
                            }
                        }
                    }

                    // 底部控制栏：左下纯图标（暂停 / 刷新，无底座无文字）+ 右下简洁微胶囊（画质 / 比例 / 弹幕 | 小窗 / 退出横屏）
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                        modifier = Modifier
                            .align(Alignment.BottomCenter)
                            .fillMaxWidth()
                            .padding(horizontal = 20.dp, vertical = 16.dp),
                    ) {
                        // 左下纯图标：暂停 / 刷新（去除底座和文字）
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .size(38.dp)
                                    .clip(CircleShape)
                                    .clickable {
                                        val p = exoPlayer ?: return@clickable
                                        if (p.isPlaying) p.pause() else p.play()
                                    },
                            ) {
                                Icon(
                                    imageVector = if (isPausedState) Icons.Rounded.PlayArrow else Icons.Rounded.Pause,
                                    contentDescription = if (isPausedState) "继续" else "暂停",
                                    tint = Color(0xFFFFFDFB),
                                    modifier = Modifier.size(26.dp),
                                )
                            }
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .size(38.dp)
                                    .clip(CircleShape)
                                    .clickable { loadStream(resolvedState?.chosenQuality ?: "best") },
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.Refresh,
                                    contentDescription = "刷新",
                                    tint = Color(0xFFFFFDFB),
                                    modifier = Modifier.size(22.dp),
                                )
                            }
                        }

                        // 右下胶囊：画质（含线路选择） / 自动比例 / 弹幕 | [关注列表] [小窗] [退出横屏]
                        LandscapeGlassPill {
                            LandscapePillItem(
                                label = currentQualityLabel(),
                                accent = qualitySheetOpen,
                                onClick = onOpenQuality,
                            )
                            LandscapePillItem(
                                label = aspectModeState.label,
                                onClick = {
                                    val all = AspectMode.entries
                                    aspectModeState = all[(all.indexOf(aspectModeState) + 1) % all.size]
                                },
                            )
                            LandscapePillItem(
                                icon = Icons.Rounded.Subtitles,
                                label = "弹幕",
                                highlighted = danmakuPanelOpen,
                                onClick = onToggleDanmakuPanel,
                            )
                            LandscapeDivider()
                            // 我的关注列表纯图标（位于小窗图标左侧，点击右侧展开关注列表并支持常驻快切）
                            val listBg by animateColorAsState(
                                targetValue = if (followPanelOpen) Color(0x38E59A4B) else Color.Transparent,
                                animationSpec = tween(180),
                                label = "lsFollowBtnBg",
                            )
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .size(34.dp, 32.dp)
                                    .clip(CircleShape)
                                    .background(listBg)
                                    .clickable { onToggleFollowPanel() },
                            ) {
                                Icon(
                                    imageVector = Icons.AutoMirrored.Rounded.FormatListBulleted,
                                    contentDescription = "我的关注列表",
                                    tint = if (followPanelOpen) Color(0xFFF0B472) else Color(0xFFF4F0E8),
                                    modifier = Modifier.size(18.dp),
                                )
                            }
                            // 小窗纯图标
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .size(34.dp, 32.dp)
                                    .clip(CircleShape)
                                    .clickable { enterPiP() },
                            ) {
                                Icon(Icons.Rounded.PictureInPictureAlt, "小窗播放", tint = Color(0xFFF4F0E8), modifier = Modifier.size(16.dp))
                            }
                            // 退出横屏纯图标（无文字）
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .size(34.dp, 32.dp)
                                    .clip(CircleShape)
                                    .clickable { exitLandscape() },
                            ) {
                                Icon(Icons.Rounded.FullscreenExit, "退出横屏", tint = Color(0xFFF4F0E8), modifier = Modifier.size(18.dp))
                            }
                        }
                    }
                }
            }

            // 横屏右侧滑出式磨砂「弹幕设置」抽屉（支持平滑竖向滚动，确保横屏高度受限时「显示区域」4 按钮完整可见）
            AnimatedVisibility(
                visible = danmakuPanelOpen,
                enter = slideInHorizontally(tween(240)) { it } + fadeIn(tween(200)),
                exit = slideOutHorizontally(tween(200)) { it } + fadeOut(tween(160)),
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .padding(14.dp),
            ) {
                Surface(
                    shape = RoundedCornerShape(20.dp),
                    color = Color(0xE8181512),
                    shadowElevation = 20.dp,
                    modifier = Modifier
                        .width(296.dp)
                        .fillMaxHeight()
                        .border(1.dp, Color(0x22F4F0E8), RoundedCornerShape(20.dp))
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                        ) {},
                ) {
                    Column(
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier
                            .fillMaxSize()
                            .verticalScroll(rememberScrollState())
                            .padding(horizontal = 15.dp, vertical = 12.dp),
                    ) {
                        DanmakuSettingsPanelContent(
                            darkOverlay = true,
                            onClose = onToggleDanmakuPanel,
                        )
                    }
                }
            }

            // 横屏右侧滑出式磨砂「我的关注」常驻切换抽屉（点击其他直播间丝滑原地切流，列表保持展开不收起）
            AnimatedVisibility(
                visible = followPanelOpen,
                enter = slideInHorizontally(tween(240)) { it } + fadeIn(tween(200)),
                exit = slideOutHorizontally(tween(200)) { it } + fadeOut(tween(160)),
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .padding(14.dp),
            ) {
                LandscapeFollowDrawer(
                    favorites = favoritesState,
                    refreshing = refreshingFollowsState,
                    currentPlatform = platformState,
                    currentRoomId = roomIdState,
                    onRefresh = { refreshFollowedRoomsStatus() },
                    onSelectRoom = { fav ->
                        // 丝滑原地切换直播间，不收起关注列表
                        switchRoomInPlace(fav.platform, fav.roomId)
                    },
                    onClose = onToggleFollowPanel,
                )
            }

            // 横屏左右居中圆润亮度条 / 音量条（仅滑动时显示，松手后自动淡出隐藏）
            StageGesturePillsOverlay(
                state = gestureState,
                isLandscape = true,
                modifier = Modifier
                    .fillMaxSize()
                    .zIndex(6f),
            )
        }
    }

    private class StageGestureState {
        // 0 = 隐藏, 1 = 左侧亮度, 2 = 右侧音量
        var activeSide by mutableIntStateOf(0)
        var isDragging by mutableStateOf(false)
        var brightness by mutableFloatStateOf(0.5f)
        var volume by mutableFloatStateOf(0.5f)
        var hideToken by mutableIntStateOf(0)
    }

    @Composable
    private fun StageGestureTouchSurface(
        state: StageGestureState,
        gesturesEnabled: Boolean,
        onSingleTap: () -> Unit,
        modifier: Modifier = Modifier,
    ) {
        val currentOnSingleTap by rememberUpdatedState(onSingleTap)

        LaunchedEffect(state.hideToken, state.isDragging) {
            if (!state.isDragging && state.activeSide != 0) {
                delay(850)
                if (!state.isDragging) {
                    state.activeSide = 0
                }
            }
        }

        Box(
            modifier = modifier
                .pointerInput(Unit) {
                    detectTapGestures(onTap = { currentOnSingleTap() })
                }
                .pointerInput(gesturesEnabled) {
                    if (!gesturesEnabled) return@pointerInput
                    detectVerticalDragGestures(
                        onDragStart = { startOffset ->
                            val isLeft = startOffset.x < size.width / 2f
                            state.isDragging = true
                            if (isLeft) {
                                state.brightness = readCurrentBrightness()
                                state.activeSide = 1
                            } else {
                                state.volume = readMediaVolumeFraction()
                                state.activeSide = 2
                            }
                        },
                        onVerticalDrag = { change, dragAmount ->
                            change.consume()
                            val span = (size.height * 0.72f).coerceAtLeast(150f)
                            val delta = -dragAmount / span
                            if (state.activeSide == 1) {
                                val next = (state.brightness + delta).coerceIn(0.02f, 1f)
                                state.brightness = next
                                applyWindowBrightness(next)
                            } else if (state.activeSide == 2) {
                                val next = (state.volume + delta).coerceIn(0f, 1f)
                                state.volume = next
                                applyMediaVolumeFraction(next)
                            }
                        },
                        onDragEnd = {
                            state.isDragging = false
                            state.hideToken++
                        },
                        onDragCancel = {
                            state.isDragging = false
                            state.hideToken++
                        },
                    )
                },
        )
    }

    @Composable
    private fun LandscapeFollowDrawer(
        favorites: List<FavoriteRoom>,
        refreshing: Boolean,
        currentPlatform: Platform,
        currentRoomId: String,
        onRefresh: () -> Unit,
        onSelectRoom: (FavoriteRoom) -> Unit,
        onClose: () -> Unit,
    ) {
        val sortedFavs = remember(favorites) {
            favorites.sortedWith(
                compareByDescending<FavoriteRoom> { it.isLive }
                    .thenByDescending { it.viewerCount }
            )
        }
        val liveCount = remember(favorites) { favorites.count { it.isLive } }
        val titleCol = Color(0xFFF4F0E8)
        val subCol = Color(0xFFA9A094)
        val wellCol = Color(0x14F4F0E8)
        val accentCol = Color(0xFFE59A4B)
        val accentSoft = Color(0x30E59A4B)
        val accentBorder = Color(0x7AE59A4B)

        Surface(
            shape = RoundedCornerShape(20.dp),
            color = Color(0xEB181512),
            shadowElevation = 20.dp,
            modifier = Modifier
                .width(312.dp)
                .fillMaxHeight()
                .border(1.dp, Color(0x22F4F0E8), RoundedCornerShape(20.dp))
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) {},
        ) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 14.dp, vertical = 12.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(7.dp),
                    ) {
                        Text("我的关注", color = titleCol, fontSize = 15.sp, fontWeight = FontWeight.ExtraBold)
                        Box(
                            modifier = Modifier
                                .clip(CircleShape)
                                .background(Color(0x2452B780))
                                .padding(horizontal = 7.dp, vertical = 2.dp),
                        ) {
                            Text(
                                text = "$liveCount 开播",
                                color = Color(0xFF6CD69C),
                                fontSize = 10.5.sp,
                                fontWeight = FontWeight.Bold,
                            )
                        }
                    }

                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .size(28.dp)
                                .clip(CircleShape)
                                .background(wellCol)
                                .clickable(enabled = !refreshing) { onRefresh() },
                        ) {
                            if (refreshing) {
                                CircularProgressIndicator(
                                    color = accentCol,
                                    strokeWidth = 1.8.dp,
                                    modifier = Modifier.size(13.dp),
                                )
                            } else {
                                Icon(Icons.Rounded.Refresh, "刷新开播状态", tint = titleCol, modifier = Modifier.size(15.dp))
                            }
                        }
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .size(28.dp)
                                .clip(CircleShape)
                                .background(wellCol)
                                .clickable(onClick = onClose),
                        ) {
                            Icon(Icons.Rounded.Close, "关闭", tint = titleCol, modifier = Modifier.size(15.dp))
                        }
                    }
                }

                Spacer(Modifier.height(10.dp))

                if (sortedFavs.isEmpty()) {
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxWidth(),
                        contentAlignment = Alignment.Center,
                    ) {
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Icon(Icons.Rounded.FavoriteBorder, null, tint = subCol, modifier = Modifier.size(26.dp))
                            Text("还没有关注的主播", color = subCol, fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)
                            Text("在直播广场或竖屏直播间点关注即可快切", color = subCol.copy(alpha = 0.72f), fontSize = 11.sp)
                        }
                    }
                } else {
                    LazyColumn(
                        verticalArrangement = Arrangement.spacedBy(7.dp),
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxWidth(),
                    ) {
                        items(sortedFavs, key = { "${it.platform.id}:${it.roomId}" }) { fav ->
                            val isCurrent = fav.platform == currentPlatform && fav.roomId == currentRoomId
                            val rowBg by animateColorAsState(
                                targetValue = if (isCurrent) accentSoft else wellCol,
                                animationSpec = tween(180),
                                label = "lsFavRowBg",
                            )
                            val rowBorder by animateColorAsState(
                                targetValue = if (isCurrent) accentBorder else Color.Transparent,
                                animationSpec = tween(180),
                                label = "lsFavRowBd",
                            )

                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(9.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(13.dp))
                                    .background(rowBg)
                                    .border(1.dp, rowBorder, RoundedCornerShape(13.dp))
                                    .clickable { onSelectRoom(fav) }
                                    .padding(horizontal = 10.dp, vertical = 8.dp),
                            ) {
                                Box(modifier = Modifier.size(38.dp)) {
                                    AsyncImage(
                                        model = fav.avatar.ifBlank { fav.cover },
                                        contentDescription = fav.streamer,
                                        contentScale = ContentScale.Crop,
                                        modifier = Modifier
                                            .size(36.dp)
                                            .clip(CircleShape)
                                            .background(Color(0xFF28241F)),
                                    )
                                    Box(
                                        modifier = Modifier
                                            .align(Alignment.BottomEnd)
                                            .size(10.dp)
                                            .clip(CircleShape)
                                            .background(Color(0xFF181512))
                                            .padding(1.5.dp),
                                    ) {
                                        Box(
                                            modifier = Modifier
                                                .fillMaxSize()
                                                .clip(CircleShape)
                                                .background(if (fav.isLive) Color(0xFF52B780) else Color(0xFFD9534F)),
                                        )
                                    }
                                }

                                Column(
                                    verticalArrangement = Arrangement.spacedBy(2.dp),
                                    modifier = Modifier.weight(1f),
                                ) {
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                                    ) {
                                        Text(
                                            text = fav.streamer,
                                            color = if (isCurrent) accentCol else titleCol,
                                            fontSize = 13.sp,
                                            fontWeight = FontWeight.Bold,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                            modifier = Modifier.weight(1f, fill = false),
                                        )
                                        PlatformBadgeIcon(fav.platform, size = 12.5.dp)
                                    }
                                    Text(
                                        text = if (fav.isLive) {
                                            fav.title.ifBlank { "房间 ${fav.roomId}" }
                                        } else {
                                            "暂未开播 · 房间 ${fav.roomId}"
                                        },
                                        color = if (fav.isLive) subCol else subCol.copy(alpha = 0.65f),
                                        fontSize = 11.sp,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }

                                if (isCurrent) {
                                    Box(
                                        modifier = Modifier
                                            .clip(CircleShape)
                                            .background(Color(0x45E59A4B))
                                            .padding(horizontal = 7.dp, vertical = 3.dp),
                                    ) {
                                        Text(
                                            text = "观看中",
                                            color = Color(0xFFFFD39F),
                                            fontSize = 10.sp,
                                            fontWeight = FontWeight.Bold,
                                            maxLines = 1,
                                            softWrap = false,
                                        )
                                    }
                                } else if (fav.isLive && fav.viewerCount > 0L) {
                                    Text(
                                        text = formatViewers(fav.viewerCount),
                                        color = subCol,
                                        fontSize = 10.5.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        maxLines = 1,
                                        softWrap = false,
                                    )
                                } else if (!fav.isLive) {
                                    Box(
                                        modifier = Modifier
                                            .clip(CircleShape)
                                            .background(Color(0x1FF4F0E8))
                                            .padding(horizontal = 6.5.dp, vertical = 2.5.dp),
                                    ) {
                                        Text(
                                            text = "未开播",
                                            color = subCol.copy(alpha = 0.78f),
                                            fontSize = 9.5.sp,
                                            fontWeight = FontWeight.SemiBold,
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
        }
    }

    @Composable
    private fun StageGesturePillsOverlay(
        state: StageGestureState,
        isLandscape: Boolean,
        modifier: Modifier = Modifier,
    ) {
        val sideInset = if (isLandscape) 28.dp else 14.dp
        Box(modifier = modifier) {
            // 左侧居中：圆润亮度条
            AnimatedVisibility(
                visible = state.activeSide == 1,
                enter = fadeIn(tween(140)) + scaleIn(tween(160), initialScale = 0.90f),
                exit = fadeOut(tween(220)) + scaleOut(tween(200), targetScale = 0.93f),
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .padding(start = sideInset),
            ) {
                VerticalHudSliderPill(
                    isVolume = false,
                    fraction = state.brightness,
                    isLandscape = isLandscape,
                )
            }

            // 右侧居中：圆润音量条
            AnimatedVisibility(
                visible = state.activeSide == 2,
                enter = fadeIn(tween(140)) + scaleIn(tween(160), initialScale = 0.90f),
                exit = fadeOut(tween(220)) + scaleOut(tween(200), targetScale = 0.93f),
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .padding(end = sideInset),
            ) {
                VerticalHudSliderPill(
                    isVolume = true,
                    fraction = state.volume,
                    isLandscape = isLandscape,
                )
            }
        }
    }

    @Composable
    private fun VerticalHudSliderPill(
        isVolume: Boolean,
        fraction: Float,
        isLandscape: Boolean,
    ) {
        val clamped = fraction.coerceIn(0f, 1f)
        val smoothFill by animateFloatAsState(
            targetValue = clamped,
            animationSpec = tween(durationMillis = 50),
            label = "hudPillFill",
        )
        val pct = (clamped * 100f).roundToInt().coerceIn(0, 100)
        // 仿 iOS / ColorOS 控制中心通透浅白磨砂全圆角胶囊（横屏加大加宽更易观看与微调）
        val pillW = if (isLandscape) 44.dp else 27.dp
        val pillH = if (isLandscape) 188.dp else 106.dp
        val iconSize = if (isLandscape) 21.dp else 13.5.dp
        val iconBottomPad = if (isLandscape) 13.dp else 7.5.dp

        val iconVec = if (isVolume) {
            when {
                pct == 0 -> Icons.AutoMirrored.Rounded.VolumeOff
                pct < 50 -> Icons.AutoMirrored.Rounded.VolumeDown
                else -> Icons.AutoMirrored.Rounded.VolumeUp
            }
        } else {
            when {
                pct < 30 -> Icons.Rounded.BrightnessLow
                pct < 70 -> Icons.Rounded.BrightnessMedium
                else -> Icons.Rounded.BrightnessHigh
            }
        }

        val iconTint by animateColorAsState(
            targetValue = if (smoothFill >= 0.17f) Color(0xD91A1A1C) else Color(0xEBFFFFFF),
            animationSpec = tween(120),
            label = "hudPillIconTint",
        )

        Box(
            modifier = Modifier
                .width(pillW)
                .height(pillH)
                .clip(CircleShape)
                // 双层通透浅白磨砂底：柔化底层画面杂色 + 柔和白色顶光雾面质感
                .background(Color(0x5E1F2024))
                .background(
                    Brush.verticalGradient(
                        listOf(
                            Color(0x45FFFFFF),
                            Color(0x2EFFFFFF),
                            Color(0x24FFFFFF),
                        )
                    )
                )
                .border(
                    width = 0.75.dp,
                    brush = Brush.verticalGradient(
                        listOf(
                            Color(0x73FFFFFF),
                            Color(0x28FFFFFF),
                            Color(0x47FFFFFF),
                        )
                    ),
                    shape = CircleShape,
                ),
        ) {
            // 底部向上丝滑升起的乳白半透明满宽填充
            if (smoothFill > 0.004f) {
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .fillMaxHeight(smoothFill)
                        .background(
                            Brush.verticalGradient(
                                listOf(
                                    Color(0xF5FFFFFF),
                                    Color(0xE8F7F6F4),
                                )
                            )
                        ),
                )
            }

            // 底部居中极简自适应反色图标
            Icon(
                imageVector = iconVec,
                contentDescription = if (isVolume) "音量" else "亮度",
                tint = iconTint,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(bottom = iconBottomPad)
                    .size(iconSize),
            )
        }
    }

    /**
     * 通用「弹幕设置」面板内容（竖屏底抽屉 & 横屏右抽屉共用：开关 + 字号 + 速度 + 不透明度 + 区域）
     */
    @Composable
    private fun DanmakuSettingsPanelContent(
        darkOverlay: Boolean,
        onClose: () -> Unit,
    ) {
        val c = LocalAtelierColors.current
        val titleCol = if (darkOverlay) Color(0xFFF4F0E8) else c.textPrimary
        val subCol = if (darkOverlay) Color(0xFFBFB6AA) else c.textSecondary
        val wellCol = if (darkOverlay) Color(0x14F4F0E8) else c.well
        val accentCol = if (darkOverlay) Color(0xFFE59A4B) else c.accent
        val accentSoftCol = if (darkOverlay) Color(0x36E59A4B) else c.accentSoft
        val accentBorderCol = if (darkOverlay) Color(0x7AE59A4B) else c.accentBorder

        val speedDesc = when {
            settingsState.danmakuSpeed < 0.85f -> "舒缓"
            settingsState.danmakuSpeed > 1.20f -> "较快"
            else -> "适中"
        }
        val areas = listOf(0.25f to "25%", 0.40f to "40%", 0.50f to "50%", 1.0f to "全屏")

        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("弹幕设置", color = titleCol, fontSize = 15.sp, fontWeight = FontWeight.ExtraBold)
            Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier
                    .size(28.dp)
                    .clip(CircleShape)
                    .background(wellCol)
                    .clickable(onClick = onClose),
            ) {
                Icon(Icons.Rounded.Close, "关闭", tint = titleCol, modifier = Modifier.size(15.dp))
            }
        }

        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(13.dp))
                .background(wellCol)
                .padding(horizontal = 12.dp, vertical = 8.dp),
        ) {
            Text("开启飘屏弹幕", color = titleCol, fontSize = 13.sp, fontWeight = FontWeight.Bold)
            WarmSwitch(
                checked = settingsState.danmakuEnabled,
                onCheckedChange = {
                    updateSettings(settingsState.copy(danmakuEnabled = it))
                    updatePipParams()
                },
            )
        }

        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(13.dp))
                .background(wellCol)
                .padding(horizontal = 12.dp, vertical = 8.dp),
        ) {
            Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
                Text("小窗显示弹幕", color = titleCol, fontSize = 13.sp, fontWeight = FontWeight.Bold)
                Text("悬浮小窗播放时自动缩放显示弹幕", color = subCol, fontSize = 10.5.sp)
            }
            WarmSwitch(
                checked = settingsState.pipDanmakuEnabled,
                onCheckedChange = { checked ->
                    updateSettings(
                        settingsState.copy(
                            pipDanmakuEnabled = checked,
                            danmakuEnabled = if (checked) true else settingsState.danmakuEnabled,
                        )
                    )
                    updatePipParams()
                },
            )
        }

        // 弹幕字号
        Column(modifier = Modifier.fillMaxWidth()) {
            Row(
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("弹幕字号", color = subCol, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                Text("${settingsState.danmakuFontSizeSp.roundToInt()} px", color = accentCol, fontSize = 12.sp, fontWeight = FontWeight.Bold)
            }
            Slider(
                value = settingsState.danmakuFontSizeSp,
                onValueChange = { updateSettings(settingsState.copy(danmakuFontSizeSp = it)) },
                valueRange = 12f..24f,
                colors = SliderDefaults.colors(thumbColor = accentCol, activeTrackColor = accentCol, inactiveTrackColor = wellCol),
                modifier = Modifier.height(28.dp),
            )
        }

        // 滚动速度
        Column(modifier = Modifier.fillMaxWidth()) {
            Row(
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("滚动速度", color = subCol, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                Text("${String.format("%.1f", settingsState.danmakuSpeed)}x · $speedDesc", color = accentCol, fontSize = 12.sp, fontWeight = FontWeight.Bold)
            }
            Slider(
                value = settingsState.danmakuSpeed,
                onValueChange = { updateSettings(settingsState.copy(danmakuSpeed = it)) },
                valueRange = 0.6f..1.6f,
                colors = SliderDefaults.colors(thumbColor = accentCol, activeTrackColor = accentCol, inactiveTrackColor = wellCol),
                modifier = Modifier.height(28.dp),
            )
        }

        // 不透明度
        Column(modifier = Modifier.fillMaxWidth()) {
            Row(
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("不透明度", color = subCol, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                Text("${(settingsState.danmakuOpacity * 100).roundToInt()}%", color = accentCol, fontSize = 12.sp, fontWeight = FontWeight.Bold)
            }
            Slider(
                value = settingsState.danmakuOpacity,
                onValueChange = { updateSettings(settingsState.copy(danmakuOpacity = it)) },
                valueRange = 0.10f..1.0f,
                colors = SliderDefaults.colors(thumbColor = accentCol, activeTrackColor = accentCol, inactiveTrackColor = wellCol),
                modifier = Modifier.height(28.dp),
            )
        }

        // 显示区域
        Column(verticalArrangement = Arrangement.spacedBy(7.dp), modifier = Modifier.fillMaxWidth()) {
            Row(
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("显示区域", color = subCol, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                val curLbl = areas.minByOrNull { abs(it.first - settingsState.danmakuAreaRatio) }?.second ?: "40%"
                Text(if (curLbl == "全屏") "全屏" else "顶部 $curLbl", color = accentCol, fontSize = 12.sp, fontWeight = FontWeight.Bold)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(7.dp), modifier = Modifier.fillMaxWidth()) {
                areas.forEach { (ratio, label) ->
                    val active = abs(settingsState.danmakuAreaRatio - ratio) < 0.06f
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier
                            .weight(1f)
                            .height(29.dp)
                            .clip(CircleShape)
                            .background(if (active) accentSoftCol else wellCol)
                            .border(1.dp, if (active) accentBorderCol else Color.Transparent, CircleShape)
                            .clickable { updateSettings(settingsState.copy(danmakuAreaRatio = ratio)) },
                    ) {
                        Text(
                            text = label,
                            color = if (active) accentCol else subCol,
                            fontSize = 11.5.sp,
                            fontWeight = if (active) FontWeight.Bold else FontWeight.SemiBold,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }
        }

        // 屏蔽关键词（支持即时过滤竖屏聊天与横/竖屏飘屏弹幕）
        var kwDraft by remember { mutableStateOf("") }
        val keywords = settingsState.danmakuBlockKeywords
        Column(verticalArrangement = Arrangement.spacedBy(7.dp), modifier = Modifier.fillMaxWidth()) {
            Row(
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("屏蔽关键词", color = subCol, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                Text(
                    text = if (keywords.isEmpty()) "未设置" else "已屏蔽 ${keywords.size} 个",
                    color = accentCol,
                    fontSize = 11.5.sp,
                    fontWeight = FontWeight.Bold,
                )
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Box(
                    contentAlignment = Alignment.CenterStart,
                    modifier = Modifier
                        .weight(1f)
                        .height(33.dp)
                        .clip(CircleShape)
                        .background(wellCol)
                        .padding(horizontal = 12.dp),
                ) {
                    BasicTextField(
                        value = kwDraft,
                        onValueChange = { kwDraft = it },
                        singleLine = true,
                        textStyle = TextStyle(color = titleCol, fontSize = 12.sp),
                        cursorBrush = SolidColor(accentCol),
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                        keyboardActions = KeyboardActions(onDone = {
                            if (kwDraft.isNotBlank()) {
                                addBlockKeyword(kwDraft)
                                kwDraft = ""
                            }
                        }),
                        decorationBox = { inner ->
                            Box(contentAlignment = Alignment.CenterStart) {
                                if (kwDraft.isEmpty()) {
                                    Text("输入要屏蔽的词…", color = subCol.copy(alpha = 0.72f), fontSize = 11.5.sp)
                                }
                                inner()
                            }
                        },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier
                        .height(33.dp)
                        .clip(CircleShape)
                        .background(if (kwDraft.isNotBlank()) accentCol else wellCol)
                        .clickable(enabled = kwDraft.isNotBlank()) {
                            addBlockKeyword(kwDraft)
                            kwDraft = ""
                        }
                        .padding(horizontal = 12.dp),
                ) {
                    Text(
                        text = "添加",
                        color = if (kwDraft.isNotBlank()) Color(0xFFFFFDFB) else subCol,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
            if (keywords.isNotEmpty()) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                ) {
                    keywords.forEach { kw ->
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                            modifier = Modifier
                                .height(26.dp)
                                .clip(CircleShape)
                                .background(accentSoftCol)
                                .border(1.dp, accentBorderCol, CircleShape)
                                .clickable { removeBlockKeyword(kw) }
                                .padding(start = 10.dp, end = 7.dp),
                        ) {
                            Text(
                                text = kw,
                                color = accentCol,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                softWrap = false,
                            )
                            Icon(
                                imageVector = Icons.Rounded.Close,
                                contentDescription = "移除屏蔽词",
                                tint = accentCol,
                                modifier = Modifier.size(12.dp),
                            )
                        }
                    }
                }
            } else {
                Text(
                    text = "添加后自动过滤包含该词的飘屏弹幕与聊天消息",
                    color = subCol.copy(alpha = 0.72f),
                    fontSize = 10.5.sp,
                )
            }
        }
    }

    @Composable
    private fun QualityPickerPanel(
        isLandscape: Boolean,
        onDismiss: () -> Unit,
    ) {
        val c = LocalAtelierColors.current
        val lines = resolvedState?.streamLines.orEmpty()
        val chosenCode = resolvedState?.chosenQuality.orEmpty()
        val initialLineIdx = remember(lines, chosenCode) {
            lines.indexOfFirst { g -> g.qualities.any { it.code == chosenCode } }.coerceAtLeast(0)
        }
        var activeLineIdx by remember(lines, chosenCode) { mutableIntStateOf(initialLineIdx) }
        val activeLine = lines.getOrNull(activeLineIdx) ?: lines.firstOrNull()

        val bg = if (isLandscape) Color(0xEB181512) else c.surface
        val titleCol = if (isLandscape) Color(0xFFF4F0E8) else c.textPrimary
        val subCol = if (isLandscape) Color(0xFFA9A094) else c.textMuted
        val wellCol = if (isLandscape) Color(0x14F4F0E8) else c.well
        val accentCol = if (isLandscape) Color(0xFFE59A4B) else c.accent
        val accentSoft = if (isLandscape) Color(0x30E59A4B) else c.accentSoft
        val accentBorder = if (isLandscape) Color(0x75E59A4B) else c.accentBorder

        val panelMod = if (isLandscape) {
            Modifier
                .padding(14.dp)
                .width(308.dp)
                .fillMaxHeight()
                .clip(RoundedCornerShape(20.dp))
                .background(bg)
                .border(1.dp, Color(0x22F4F0E8), RoundedCornerShape(20.dp))
        } else {
            Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .clip(RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp))
                .background(bg)
        }

        Column(
            modifier = panelMod
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {}
                .padding(horizontal = 18.dp, vertical = 15.dp),
        ) {
            if (!isLandscape) {
                Box(
                    modifier = Modifier
                        .align(Alignment.CenterHorizontally)
                        .padding(bottom = 10.dp)
                        .width(38.dp)
                        .height(4.dp)
                        .clip(CircleShape)
                        .background(c.borderSubtle),
                )
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("切换线路与画质", color = titleCol, fontSize = 15.5.sp, fontWeight = FontWeight.ExtraBold)
                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier
                        .size(28.dp)
                        .clip(CircleShape)
                        .background(wellCol)
                        .clickable { onDismiss() },
                ) {
                    Icon(Icons.Rounded.Close, "关闭", tint = titleCol, modifier = Modifier.size(15.dp))
                }
            }

            // 上方：横向排布线路切换按钮
            if (lines.isNotEmpty()) {
                Spacer(Modifier.height(14.dp))
                Text("直播线路", color = subCol, fontSize = 11.5.sp, fontWeight = FontWeight.Bold)
                Spacer(Modifier.height(8.dp))
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                ) {
                    lines.forEachIndexed { idx, line ->
                        val selected = idx == activeLineIdx
                        val chipBg by animateColorAsState(if (selected) accentSoft else wellCol, tween(180), label = "lnBg$idx")
                        val chipBorder by animateColorAsState(if (selected) accentBorder else Color.Transparent, tween(180), label = "lnBd$idx")
                        val chipFg by animateColorAsState(if (selected) accentCol else titleCol, tween(180), label = "lnFg$idx")

                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .height(34.dp)
                                .clip(RoundedCornerShape(11.dp))
                                .background(chipBg)
                                .border(1.2.dp, chipBorder, RoundedCornerShape(11.dp))
                                .clickable {
                                    if (idx == activeLineIdx) return@clickable
                                    // 切换线路时自动沿用当前选中的画质档位，立即切流无需重新选一次画质
                                    val currentOpt = lines.flatMap { it.qualities }.firstOrNull { it.code == chosenCode }
                                    val targetOpt = line.qualities.firstOrNull { q ->
                                        currentOpt != null && currentOpt.tier.isNotEmpty() && q.tier == currentOpt.tier
                                    } ?: line.qualities.firstOrNull { q ->
                                        currentOpt != null && q.label == currentOpt.label
                                    } ?: line.qualities.firstOrNull { !it.requiresAuth }
                                        ?: line.qualities.firstOrNull()

                                    activeLineIdx = idx
                                    if (targetOpt != null) {
                                        if (targetOpt.requiresAuth) {
                                            Toast.makeText(
                                                this@PlayerActivity,
                                                "该高画质需要在「偏好设置」中填写对应平台 Cookie 解锁",
                                                Toast.LENGTH_LONG,
                                            ).show()
                                        } else {
                                            Toast.makeText(
                                                this@PlayerActivity,
                                                "已切换至 ${line.name} · ${targetOpt.label}",
                                                Toast.LENGTH_SHORT,
                                            ).show()
                                            loadStream(targetOpt.code)
                                        }
                                    }
                                }
                                .padding(horizontal = 14.dp),
                        ) {
                            Text(
                                text = line.name,
                                color = chipFg,
                                fontSize = 12.5.sp,
                                fontWeight = if (selected) FontWeight.Bold else FontWeight.SemiBold,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                }
            }

            // 下方：竖向排布当前所选线路对应的各个画质选项
            Spacer(Modifier.height(14.dp))
            Text("清晰度画质", color = subCol, fontSize = 11.5.sp, fontWeight = FontWeight.Bold)
            Spacer(Modifier.height(8.dp))

            AnimatedContent(
                targetState = activeLine,
                transitionSpec = { fadeIn(tween(180)).togetherWith(fadeOut(tween(120))) },
                label = "lineQualities",
            ) { currentLine ->
                val qList = currentLine?.qualities.orEmpty()
                LazyColumn(
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier.heightIn(max = if (isLandscape) 200.dp else 300.dp),
                ) {
                    items(qList, key = { it.code }) { q ->
                        val selected = q.code == chosenCode
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(if (selected) accentSoft else wellCol)
                                .border(1.dp, if (selected) accentBorder else Color.Transparent, RoundedCornerShape(12.dp))
                                .clickable {
                                    if (q.requiresAuth) {
                                        Toast.makeText(
                                            this@PlayerActivity,
                                            "该高画质可在「偏好设置 → 平台高画质凭证」一键登录或扫码解锁",
                                            Toast.LENGTH_LONG,
                                        ).show()
                                    } else {
                                        loadStream(q.code)
                                    }
                                }
                                .padding(horizontal = 14.dp, vertical = 11.dp),
                        ) {
                            Text(
                                text = q.label,
                                color = if (selected) accentCol else titleCol,
                                fontSize = 13.5.sp,
                                fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                                modifier = Modifier.weight(1f),
                            )
                            if (selected) {
                                Icon(Icons.Rounded.Check, null, tint = accentCol, modifier = Modifier.size(18.dp))
                            }
                        }
                    }
                }
            }
            Spacer(Modifier.height(6.dp))
        }
    }
}

@Composable
private fun LandscapeGlassPill(content: @Composable RowScope.() -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(3.dp),
        modifier = Modifier
            .height(42.dp)
            .clip(CircleShape)
            .background(Color(0xC7161411))
            .border(1.dp, Color(0x22F4F0E8), CircleShape)
            .padding(horizontal = 6.dp),
        content = content,
    )
}

@Composable
private fun LandscapePillItem(
    label: String,
    icon: androidx.compose.ui.graphics.vector.ImageVector? = null,
    accent: Boolean = false,
    highlighted: Boolean = false,
    onClick: () -> Unit,
) {
    val bg by animateColorAsState(
        targetValue = when {
            accent -> Color(0x38E59A4B)
            highlighted -> Color(0x24F4F0E8)
            else -> Color.Transparent
        },
        animationSpec = tween(180),
        label = "lsPillBg",
    )
    val fg = if (accent || highlighted) Color(0xFFF0B472) else Color(0xFFF4F0E8)

    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
        modifier = Modifier
            .height(32.dp)
            .clip(CircleShape)
            .background(bg)
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp),
    ) {
        if (icon != null) {
            Icon(icon, null, tint = fg, modifier = Modifier.size(14.dp))
        }
        Text(
            text = label,
            color = fg,
            fontSize = 12.sp,
            fontWeight = if (accent) FontWeight.Bold else FontWeight.SemiBold,
            maxLines = 1,
            softWrap = false,
        )
    }
}

@Composable
private fun LandscapeDivider() {
    Box(
        modifier = Modifier
            .padding(horizontal = 2.dp)
            .width(1.dp)
            .height(15.dp)
            .background(Color(0x29F4F0E8)),
    )
}

@Composable
private fun LandscapeDotSep() {
    Box(
        modifier = Modifier
            .size(3.dp)
            .clip(CircleShape)
            .background(Color(0x52F4F0E8)),
    )
}

@Composable
private fun DanmakuCanvasOverlay(
    items: List<ActiveDanmaku>,
    fontSizeSp: Float,
    opacity: Float,
    areaRatio: Float,
    strokeWidthPx: Float = 3.2f,
    onVisibleTracksChanged: (Int) -> Unit = {},
) {
    var frameTick by remember { mutableLongStateOf(0L) }
    LaunchedEffect(Unit) {
        while (true) {
            withFrameMillis { frameTick = it }
        }
    }

    val alphaInt = (opacity * 255).toInt().coerceIn(0, 255)
    val strokePaint = remember(fontSizeSp, opacity, strokeWidthPx) {
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = strokeWidthPx
            color = android.graphics.Color.argb((opacity * 200).toInt().coerceIn(0, 255), 0, 0, 0)
            typeface = Typeface.DEFAULT_BOLD
        }
    }
    val fillPaint = remember(fontSizeSp, opacity) {
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = android.graphics.Color.argb(alphaInt, 255, 255, 255)
            typeface = Typeface.DEFAULT_BOLD
        }
    }

    var lastReportedTracks by remember { mutableIntStateOf(-1) }

    Canvas(modifier = Modifier.fillMaxSize().zIndex(2f)) {
        val pxSize = fontSizeSp.sp.toPx()
        val lineHeight = pxSize * 1.35f
        val topPad = pxSize + 10f
        val maxY = size.height * areaRatio.coerceIn(0.22f, 0.96f)
        // 按实际画布高度与所选显示区域精确计算可见轨道数（全屏时可铺满 10~20+ 轨），实时同步给发弹幕轨道分配器
        val visibleTracks = (((maxY - topPad) / lineHeight).toInt() + 1).coerceIn(2, 24)
        if (visibleTracks != lastReportedTracks) {
            lastReportedTracks = visibleTracks
            onVisibleTracksChanged(visibleTracks)
        }
        if (frameTick < 0L || items.isEmpty()) return@Canvas
        val now = System.currentTimeMillis()
        strokePaint.textSize = pxSize
        fillPaint.textSize = pxSize

        for (dm in items) {
            val elapsed = now - dm.startMs
            if (elapsed < 0 || elapsed > dm.durationMs) continue
            val trackIdx = dm.track % visibleTracks
            val y = topPad + trackIdx * lineHeight
            if (y > maxY + 4f) continue
            val rgb = dm.colorInt and 0x00FFFFFF
            fillPaint.color = (alphaInt shl 24) or rgb
            val textW = fillPaint.measureText(dm.text)
            val progress = elapsed.toFloat() / dm.durationMs.toFloat()
            val x = size.width - (size.width + textW) * progress
            drawContext.canvas.nativeCanvas.drawText(dm.text, x, y, strokePaint)
            drawContext.canvas.nativeCanvas.drawText(dm.text, x, y, fillPaint)
        }
    }
}

/**
 * 0ms 原地修正 HTTP-FLV 头部音频标志位包装器：
 * 虎牙 TX（线路5）等部分边缘节点下发的 9 字节 FLV 头部 TypeFlags 为 0x01（缺失 0x04 音频位），
 * 但紧随其后正常发送完整 AAC 立体声音频帧；Media3 FlvExtractor 见到 0x01 会直接置空 audioReader 丢弃全部音频。
 * 本包装器仅检查流前 5 字节，遇到 `FLV\x01` 且仅含视频位 0x01 时瞬间置位为 0x05，进房第 1 毫秒即有声，零切线延迟。
 */
@OptIn(UnstableApi::class)
private class FlvAudioHeaderFixDataSource(
    private val upstream: DataSource,
) : DataSource {

    class Factory(
        private val upstreamFactory: DataSource.Factory,
    ) : DataSource.Factory {
        override fun createDataSource(): DataSource =
            FlvAudioHeaderFixDataSource(upstreamFactory.createDataSource())
    }

    private var streamPos: Long = 0L
    private val headerPrefix = ByteArray(5)

    override fun addTransferListener(transferListener: TransferListener) {
        upstream.addTransferListener(transferListener)
    }

    override fun open(dataSpec: DataSpec): Long {
        streamPos = dataSpec.position
        return upstream.open(dataSpec)
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        val bytesRead = upstream.read(buffer, offset, length)
        if (bytesRead <= 0) return bytesRead
        if (streamPos < 5L) {
            for (i in 0 until bytesRead) {
                val p = streamPos + i
                if (p >= 5L) break
                val idx = p.toInt()
                val b = buffer[offset + i]
                headerPrefix[idx] = b
                if (idx == 4) {
                    val isFlv1 = headerPrefix[0] == 0x46.toByte() && // 'F'
                        headerPrefix[1] == 0x4C.toByte() && // 'L'
                        headerPrefix[2] == 0x56.toByte() && // 'V'
                        headerPrefix[3] == 0x01.toByte()
                    val flags = b.toInt() and 0xFF
                    if (isFlv1 && (flags and 0x01) != 0 && (flags and 0x04) == 0) {
                        buffer[offset + i] = (flags or 0x04).toByte()
                    }
                }
            }
        }
        streamPos += bytesRead
        return bytesRead
    }

    override fun getUri(): Uri? = upstream.uri

    override fun getResponseHeaders(): Map<String, List<String>> = upstream.responseHeaders

    override fun close() {
        upstream.close()
    }
}
