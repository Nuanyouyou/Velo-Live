package com.velo.live.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import com.velo.live.data.model.FavoriteRoom
import com.velo.live.data.model.Platform
import com.velo.live.ui.components.PlatformBadgeIcon
import com.velo.live.ui.components.StatusDot
import com.velo.live.ui.components.VeloLogoIcon
import com.velo.live.ui.components.formatViewers
import com.velo.live.ui.theme.LocalAtelierColors

@Composable
fun FavoritesScreen(
    favorites: List<FavoriteRoom>,
    refreshing: Boolean,
    onRefresh: () -> Unit,
    onOpenRoom: (Platform, String) -> Unit,
    onRemoveFavorite: (FavoriteRoom) -> Unit,
    onGoDiscover: () -> Unit,
) {
    val c = LocalAtelierColors.current
    var filter by remember { mutableStateOf("all") } // "all" | "live" | "offline"
    var pendingRemove by remember { mutableStateOf<FavoriteRoom?>(null) }

    val liveList = remember(favorites) { favorites.filter { it.isLive } }
    val offlineList = remember(favorites) { favorites.filter { !it.isLive } }
    val grayFilter = remember { ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(0.15f) }) }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding(),
        contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 104.dp),
    ) {
        // 图六：纯粹极简大标题（无右侧多余按钮）
        item(key = "fav_header") {
            Column(modifier = Modifier.padding(top = 6.dp, bottom = 14.dp)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    VeloLogoIcon(size = 15.dp, tint = c.accent)
                    Text(
                        text = "FOLLOWING",
                        color = c.accent,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = 0.8.sp,
                    )
                }
                Spacer(Modifier.height(4.dp))
                Text(
                    text = "我的关注",
                    color = c.textPrimary,
                    fontSize = 26.sp,
                    fontWeight = FontWeight.ExtraBold,
                    letterSpacing = (-0.5).sp,
                )
            }
        }

        if (favorites.isEmpty()) {
            item(key = "fav_empty") {
                Surface(
                    shape = RoundedCornerShape(20.dp),
                    color = c.surface,
                    modifier = Modifier
                        .fillMaxWidth()
                        .border(1.dp, c.borderSubtle, RoundedCornerShape(20.dp)),
                ) {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        modifier = Modifier.padding(horizontal = 24.dp, vertical = 44.dp),
                    ) {
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .size(56.dp)
                                .clip(CircleShape)
                                .background(c.accentSoft),
                        ) {
                            Icon(Icons.Rounded.FavoriteBorder, null, tint = c.accent, modifier = Modifier.size(28.dp))
                        }
                        Spacer(Modifier.height(14.dp))
                        Text("还没有关注的主播", color = c.textPrimary, fontSize = 16.sp, fontWeight = FontWeight.Bold)
                        Spacer(Modifier.height(6.dp))
                        Text(
                            text = "在直播广场点击封面右上角爱心，或在直播间内点关注即可实时同步开播状态。",
                            color = c.textMuted,
                            fontSize = 12.5.sp,
                            textAlign = TextAlign.Center,
                            lineHeight = 18.sp,
                        )
                        Spacer(Modifier.height(18.dp))
                        Button(
                            onClick = onGoDiscover,
                            shape = CircleShape,
                            colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.accentFg),
                        ) {
                            Text("去直播广场逛逛", fontWeight = FontWeight.Bold)
                        }
                    }
                }
            }
        } else {
            // 图七：开播概览白底胶囊条（点击可刷新开播状态）
            item(key = "fav_summary") {
                Surface(
                    shape = CircleShape,
                    color = c.surface,
                    shadowElevation = if (c.isDark) 6.dp else 3.dp,
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(46.dp)
                        .border(1.dp, c.borderSubtle, CircleShape)
                        .clip(CircleShape)
                        .clickable { onRefresh() },
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(horizontal = 16.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            StatusDot(color = c.liveGreen, haloColor = c.liveGreenHalo, size = 7.dp)
                            Text(
                                text = "${liveList.size}",
                                color = c.accent,
                                fontSize = 14.5.sp,
                                fontWeight = FontWeight.ExtraBold,
                            )
                            Text(
                                text = "位关注主播正在开播",
                                color = c.textPrimary,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }

                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Text(
                                text = "${offlineList.size} 位暂未开播",
                                color = c.textMuted,
                                fontSize = 12.sp,
                            )
                            if (refreshing) {
                                CircularProgressIndicator(color = c.accent, strokeWidth = 1.8.dp, modifier = Modifier.size(13.dp))
                            } else {
                                Icon(Icons.Rounded.Refresh, "刷新", tint = c.textMuted, modifier = Modifier.size(14.dp))
                            }
                        }
                    }
                }
                Spacer(Modifier.height(16.dp))
            }

            // 图八：正在开播 · 横向头像光环一键直达（零错位）
            if (liveList.isNotEmpty()) {
                item(key = "fav_quick_strip") {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(bottom = 10.dp),
                    ) {
                        Text("正在开播 · 一键直达", color = c.textSecondary, fontSize = 12.5.sp, fontWeight = FontWeight.Bold)
                        Text("点击头像进入", color = c.textMuted, fontSize = 11.sp)
                    }
                    LazyRow(
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(bottom = 16.dp),
                    ) {
                        items(liveList, key = { "ring_${it.platform.id}_${it.roomId}" }) { r ->
                            Column(
                                horizontalAlignment = Alignment.CenterHorizontally,
                                modifier = Modifier
                                    .width(64.dp)
                                    .clip(RoundedCornerShape(12.dp))
                                    .clickable { onOpenRoom(r.platform, r.roomId) }
                                    .padding(vertical = 2.dp),
                            ) {
                                Box(modifier = Modifier.size(56.dp)) {
                                    Box(
                                        contentAlignment = Alignment.Center,
                                        modifier = Modifier
                                            .size(54.dp)
                                            .clip(CircleShape)
                                            .border(2.2.dp, c.accent, CircleShape)
                                            .padding(3.dp),
                                    ) {
                                        AsyncImage(
                                            model = r.avatar.ifBlank { r.cover },
                                            contentDescription = r.streamer,
                                            contentScale = ContentScale.Crop,
                                            modifier = Modifier
                                                .fillMaxSize()
                                                .clip(CircleShape)
                                                .background(c.well),
                                        )
                                    }
                                    Box(
                                        contentAlignment = Alignment.Center,
                                        modifier = Modifier
                                            .align(Alignment.BottomEnd)
                                            .size(20.dp)
                                            .clip(CircleShape)
                                            .background(c.surface)
                                            .padding(2.dp),
                                    ) {
                                        PlatformBadgeIcon(r.platform, size = 14.dp)
                                    }
                                }
                                Spacer(Modifier.height(6.dp))
                                Text(
                                    text = r.streamer,
                                    color = c.textPrimary,
                                    fontSize = 11.5.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    textAlign = TextAlign.Center,
                                    modifier = Modifier.fillMaxWidth(),
                                )
                            }
                        }
                    }
                }
            }

            // 图九：状态筛选胶囊（全部 / 绿点 直播中 / 红点 未开播）
            item(key = "fav_filters") {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(bottom = 16.dp),
                ) {
                    FavFilterPill(
                        label = "全部 ${favorites.size}",
                        active = filter == "all",
                        dotColor = null,
                        onClick = { filter = "all" },
                    )
                    FavFilterPill(
                        label = "直播中 ${liveList.size}",
                        active = filter == "live",
                        dotColor = c.liveGreen,
                        onClick = { filter = "live" },
                    )
                    FavFilterPill(
                        label = "未开播 ${offlineList.size}",
                        active = filter == "offline",
                        dotColor = c.offlineRed,
                        onClick = { filter = "offline" },
                    )
                }
            }

            // 图十：正在热播（绿点 + LIVE 绿点）与暂未开播（标题红点 + 头像左侧红点）
            item(key = "fav_sections") {
                AnimatedContent(
                    targetState = filter,
                    transitionSpec = { fadeIn(tween(200)).togetherWith(fadeOut(tween(150))) },
                    label = "favFilterContent",
                ) { currentFilter ->
                    Column(modifier = Modifier.fillMaxWidth()) {
                        val showLive = (currentFilter == "all" || currentFilter == "live") && liveList.isNotEmpty()
                        val showOffline = (currentFilter == "all" || currentFilter == "offline") && offlineList.isNotEmpty()

                        if (showLive) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                modifier = Modifier.padding(start = 2.dp, bottom = 10.dp),
                            ) {
                                StatusDot(color = c.liveGreen, haloColor = c.liveGreenHalo, size = 7.dp)
                                Text("正在热播", color = c.textSecondary, fontSize = 12.5.sp, fontWeight = FontWeight.Bold)
                            }

                            Column(
                                verticalArrangement = Arrangement.spacedBy(10.dp),
                                modifier = Modifier.padding(bottom = 18.dp),
                            ) {
                                liveList.forEach { room ->
                                    Surface(
                                        shape = RoundedCornerShape(16.dp),
                                        color = c.surface,
                                        shadowElevation = if (c.isDark) 5.dp else 3.dp,
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .border(1.dp, c.borderSubtle, RoundedCornerShape(16.dp))
                                            .clip(RoundedCornerShape(16.dp))
                                            .clickable { onOpenRoom(room.platform, room.roomId) },
                                    ) {
                                        Row(
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.spacedBy(11.dp),
                                            modifier = Modifier.padding(10.dp),
                                        ) {
                                            Box(
                                                modifier = Modifier
                                                    .width(114.dp)
                                                    .aspectRatio(16f / 10f)
                                                    .clip(RoundedCornerShape(11.dp))
                                                    .background(Color(0xFF1A1714)),
                                            ) {
                                                AsyncImage(
                                                    model = room.cover.ifBlank { room.avatar },
                                                    contentDescription = room.title,
                                                    contentScale = ContentScale.Crop,
                                                    modifier = Modifier.fillMaxSize(),
                                                )
                                                Row(
                                                    verticalAlignment = Alignment.CenterVertically,
                                                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                                                    modifier = Modifier
                                                        .align(Alignment.TopStart)
                                                        .padding(6.dp)
                                                        .height(19.dp)
                                                        .clip(CircleShape)
                                                        .background(Color(0xBA11100E))
                                                        .padding(horizontal = 7.dp),
                                                ) {
                                                    StatusDot(color = c.liveGreen, size = 5.5.dp)
                                                    Text("LIVE", color = Color(0xFFFFFDFB), fontSize = 9.5.sp, fontWeight = FontWeight.Bold)
                                                }
                                            }

                                            Column(
                                                verticalArrangement = Arrangement.spacedBy(5.dp),
                                                modifier = Modifier.weight(1f),
                                            ) {
                                                Text(
                                                    text = room.title.ifBlank { "${room.streamer} 的直播间" },
                                                    color = c.textPrimary,
                                                    fontSize = 13.5.sp,
                                                    fontWeight = FontWeight.Bold,
                                                    maxLines = 1,
                                                    overflow = TextOverflow.Ellipsis,
                                                )
                                                Row(
                                                    verticalAlignment = Alignment.CenterVertically,
                                                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                                                ) {
                                                    AsyncImage(
                                                        model = room.avatar.ifBlank { room.cover },
                                                        contentDescription = null,
                                                        contentScale = ContentScale.Crop,
                                                        modifier = Modifier
                                                            .size(16.dp)
                                                            .clip(CircleShape),
                                                    )
                                                    Text(
                                                        text = room.streamer,
                                                        color = c.textSecondary,
                                                        fontSize = 12.sp,
                                                        fontWeight = FontWeight.SemiBold,
                                                        maxLines = 1,
                                                        overflow = TextOverflow.Ellipsis,
                                                        modifier = Modifier.weight(1f, fill = false),
                                                    )
                                                    PlatformBadgeIcon(room.platform, size = 14.dp)
                                                }
                                                Text(
                                                    text = "${room.platform.shortName} · ${formatViewers(room.viewerCount)}",
                                                    color = c.textMuted,
                                                    fontSize = 11.sp,
                                                    maxLines = 1,
                                                )
                                            }

                                            IconButton(
                                                onClick = { pendingRemove = room },
                                                modifier = Modifier.size(28.dp),
                                            ) {
                                                Icon(Icons.Rounded.Close, "取消关注", tint = c.textMuted, modifier = Modifier.size(15.dp))
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        if (showOffline) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                modifier = Modifier.padding(start = 2.dp, bottom = 10.dp),
                            ) {
                                StatusDot(color = c.offlineRed, haloColor = c.offlineRedHalo, size = 7.dp)
                                Text("暂未开播", color = c.textSecondary, fontSize = 12.5.sp, fontWeight = FontWeight.Bold)
                            }

                            Surface(
                                shape = RoundedCornerShape(18.dp),
                                color = c.surface,
                                shadowElevation = if (c.isDark) 5.dp else 3.dp,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .border(1.dp, c.borderSubtle, RoundedCornerShape(18.dp)),
                            ) {
                                Column {
                                    offlineList.forEachIndexed { idx, room ->
                                        Row(
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .clickable { onOpenRoom(room.platform, room.roomId) }
                                                .padding(horizontal = 13.dp, vertical = 12.dp),
                                        ) {
                                            // 未开播主播头像左侧红点
                                            StatusDot(color = c.offlineRed, size = 7.dp)
                                            AsyncImage(
                                                model = room.avatar.ifBlank { room.cover },
                                                contentDescription = room.streamer,
                                                contentScale = ContentScale.Crop,
                                                colorFilter = grayFilter,
                                                modifier = Modifier
                                                    .size(38.dp)
                                                    .clip(CircleShape)
                                                    .background(c.well)
                                                    .alpha(0.78f),
                                            )
                                            Column(modifier = Modifier.weight(1f)) {
                                                Row(
                                                    verticalAlignment = Alignment.CenterVertically,
                                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                                ) {
                                                    Text(
                                                        text = room.streamer,
                                                        color = c.textPrimary,
                                                        fontSize = 13.5.sp,
                                                        fontWeight = FontWeight.Bold,
                                                        maxLines = 1,
                                                        overflow = TextOverflow.Ellipsis,
                                                        modifier = Modifier.weight(1f, fill = false),
                                                    )
                                                    PlatformBadgeIcon(room.platform, size = 14.dp)
                                                }
                                                Spacer(Modifier.height(2.dp))
                                                Text(
                                                    text = room.title.ifBlank { "房间 ${room.roomId}" },
                                                    color = c.textMuted,
                                                    fontSize = 11.5.sp,
                                                    maxLines = 1,
                                                    overflow = TextOverflow.Ellipsis,
                                                )
                                            }
                                            Box(
                                                modifier = Modifier
                                                    .clip(CircleShape)
                                                    .background(c.well)
                                                    .padding(horizontal = 9.dp, vertical = 4.dp),
                                            ) {
                                                Text("未开播", color = c.textMuted, fontSize = 10.5.sp, fontWeight = FontWeight.SemiBold)
                                            }
                                            Icon(
                                                Icons.Rounded.Close,
                                                "取消关注",
                                                tint = c.textMuted,
                                                modifier = Modifier
                                                    .size(16.dp)
                                                    .clickable { pendingRemove = room },
                                            )
                                        }
                                        if (idx < offlineList.lastIndex) {
                                            HorizontalDivider(
                                                color = c.borderSubtle,
                                                modifier = Modifier.padding(horizontal = 14.dp),
                                            )
                                        }
                                    }
                                }
                            }
                        }

                        if (!showLive && !showOffline) {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(vertical = 36.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text("当前筛选下暂无主播", color = c.textMuted, fontSize = 13.sp)
                            }
                        }
                    }
                }
            }
        }
    }

    pendingRemove?.let { target ->
        AlertDialog(
            onDismissRequest = { pendingRemove = null },
            containerColor = c.surface,
            titleContentColor = c.textPrimary,
            textContentColor = c.textSecondary,
            title = { Text("取消关注", fontSize = 16.sp, fontWeight = FontWeight.Bold) },
            text = { Text("确定将「${target.streamer}」移出我的关注吗？") },
            confirmButton = {
                TextButton(onClick = {
                    onRemoveFavorite(target)
                    pendingRemove = null
                }) {
                    Text("取消关注", color = c.offlineRed, fontWeight = FontWeight.Bold)
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingRemove = null }) {
                    Text("保留", color = c.textSecondary)
                }
            },
        )
    }
}

@Composable
private fun FavFilterPill(
    label: String,
    active: Boolean,
    dotColor: Color?,
    onClick: () -> Unit,
) {
    val c = LocalAtelierColors.current
    val bg by animateColorAsState(if (active) c.accent else c.well, tween(200), label = "ffBg")
    val fg by animateColorAsState(if (active) c.accentFg else c.textSecondary, tween(200), label = "ffFg")
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        modifier = Modifier
            .height(32.dp)
            .clip(CircleShape)
            .background(bg)
            .clickable(onClick = onClick)
            .padding(horizontal = 13.dp),
    ) {
        if (dotColor != null) {
            Box(
                modifier = Modifier
                    .size(7.dp)
                    .clip(CircleShape)
                    .background(dotColor)
                    .border(if (active) 1.2.dp else 0.dp, Color(0xBBFFFFFF), CircleShape),
            )
        }
        Text(
            text = label,
            color = fg,
            fontSize = 12.5.sp,
            fontWeight = if (active) FontWeight.Bold else FontWeight.SemiBold,
            maxLines = 1,
            softWrap = false,
        )
    }
}
