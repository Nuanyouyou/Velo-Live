package com.velo.live.ui.components

import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.velo.live.data.update.AndroidUpdateInfo
import com.velo.live.data.update.AppUpdater
import com.velo.live.data.update.UpdateDownloadStage
import com.velo.live.data.update.UpdateDownloadState
import com.velo.live.ui.theme.LocalAtelierColors
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

private data class NoteLine(val isHeading: Boolean, val isBullet: Boolean, val text: String)

private fun parseReleaseNotes(raw: String): List<NoteLine> {
    val trimmed = raw.trim()
    if (trimmed.isEmpty()) {
        return listOf(NoteLine(false, false, "包含性能优化、体验打磨与问题修复，建议更新至最新版本。"))
    }
    val out = mutableListOf<NoteLine>()
    for (line in trimmed.lines()) {
        val t = line.trim()
        if (t.isEmpty() || t.startsWith("|")) continue
        val clean = t.replace(Regex("\\*\\*(.*?)\\*\\*"), "$1").replace("`", "")
        when {
            clean.startsWith("##") -> {
                val h = clean.trimStart('#').trim()
                if (h.contains("安装包说明")) break
                out.add(NoteLine(isHeading = true, isBullet = false, text = h))
            }
            clean.startsWith("- ") || clean.startsWith("* ") -> {
                out.add(NoteLine(isHeading = false, isBullet = true, text = clean.drop(2).trim()))
            }
            else -> {
                out.add(NoteLine(isHeading = false, isBullet = false, text = clean))
            }
        }
    }
    return out.ifEmpty {
        listOf(NoteLine(false, false, "包含性能优化、体验打磨与问题修复，建议更新至最新版本。"))
    }
}

private fun formatFileSize(bytes: Long): String = when {
    bytes >= 1024L * 1024L -> String.format("%.2f MB", bytes / (1024.0 * 1024.0))
    bytes >= 1024L -> "${bytes / 1024L} KB"
    else -> ""
}

@Composable
fun UpdateDialog(
    info: AndroidUpdateInfo,
    onDismiss: () -> Unit,
    onIgnoreVersion: (String) -> Unit,
) {
    val c = LocalAtelierColors.current
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()

    var useMirror by remember { mutableStateOf(true) }
    var downloadState by remember(info.latestVersion) { mutableStateOf(UpdateDownloadState()) }
    var downloadJob by remember { mutableStateOf<Job?>(null) }

    val notes = remember(info.notes) { parseReleaseNotes(info.notes) }
    val isDownloading = downloadState.stage == UpdateDownloadStage.PROBING ||
        downloadState.stage == UpdateDownloadStage.DOWNLOADING
    val isReady = downloadState.stage == UpdateDownloadStage.READY
    val isError = downloadState.stage == UpdateDownloadStage.ERROR

    fun startDirectDownload() {
        downloadJob?.cancel()
        downloadJob = scope.launch {
            val file = AppUpdater.downloadApk(
                context = ctx,
                info = info,
                useMirror = useMirror,
                onState = { st -> downloadState = st },
            )
            if (file != null) {
                AppUpdater.installApk(ctx, file)
            }
        }
    }

    fun closeSafely() {
        downloadJob?.cancel()
        onDismiss()
    }

    Dialog(
        onDismissRequest = { closeSafely() },
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(
            shape = RoundedCornerShape(24.dp),
            color = c.surface,
            border = BorderStroke(1.dp, c.borderSubtle),
            shadowElevation = 16.dp,
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 18.dp),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                // 标题区
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier
                            .size(42.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .background(c.accentSoft)
                            .border(1.dp, c.accentBorder, RoundedCornerShape(14.dp)),
                    ) {
                        Icon(Icons.Rounded.AutoAwesome, null, tint = c.accent, modifier = Modifier.size(21.dp))
                    }
                    Column(modifier = Modifier.weight(1f)) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(7.dp),
                        ) {
                            Text(
                                text = "发现新版本",
                                color = c.textPrimary,
                                fontSize = 16.sp,
                                fontWeight = FontWeight.ExtraBold,
                            )
                            Box(
                                modifier = Modifier
                                    .clip(CircleShape)
                                    .background(c.accentSoft)
                                    .border(1.dp, c.accentBorder, CircleShape)
                                    .padding(horizontal = 8.dp, vertical = 2.dp),
                            ) {
                                Text(
                                    text = "v${info.currentVersion} → v${info.latestVersion}",
                                    color = c.accent,
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.Bold,
                                )
                            }
                        }
                        val meta = buildList {
                            if (info.publishedAt.isNotBlank()) add(info.publishedAt)
                            if (info.sizeBytes > 0L) add(formatFileSize(info.sizeBytes))
                        }.joinToString(" · ")
                        if (meta.isNotEmpty()) {
                            Text(
                                text = "流帧直播 Android · $meta",
                                color = c.textMuted,
                                fontSize = 11.5.sp,
                            )
                        }
                    }
                    IconButton(
                        onClick = { closeSafely() },
                        modifier = Modifier.size(30.dp),
                    ) {
                        Icon(Icons.Rounded.Close, "关闭", tint = c.textMuted, modifier = Modifier.size(18.dp))
                    }
                }

                // 更新日志
                Text(
                    text = "本次更新内容",
                    color = c.textSecondary,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Bold,
                )
                Column(
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 210.dp)
                        .clip(RoundedCornerShape(16.dp))
                        .background(c.canvas)
                        .border(1.dp, c.borderSubtle, RoundedCornerShape(16.dp))
                        .verticalScroll(rememberScrollState())
                        .padding(13.dp),
                ) {
                    notes.forEach { item ->
                        when {
                            item.isHeading -> Text(
                                text = item.text,
                                color = c.textPrimary,
                                fontSize = 12.5.sp,
                                fontWeight = FontWeight.Bold,
                                modifier = Modifier.padding(top = 2.dp),
                            )
                            item.isBullet -> Row(
                                horizontalArrangement = Arrangement.spacedBy(7.dp),
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                Box(
                                    modifier = Modifier
                                        .padding(top = 6.dp)
                                        .size(5.dp)
                                        .clip(CircleShape)
                                        .background(c.accent),
                                )
                                Text(
                                    text = item.text,
                                    color = c.textSecondary,
                                    fontSize = 12.sp,
                                    lineHeight = 18.sp,
                                    modifier = Modifier.weight(1f),
                                )
                            }
                            else -> Text(
                                text = item.text,
                                color = c.textSecondary,
                                fontSize = 12.sp,
                                lineHeight = 18.sp,
                            )
                        }
                    }
                }

                // 国内镜像加速开关
                if (!isDownloading && !isReady) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .clickable { useMirror = !useMirror }
                            .padding(vertical = 2.dp),
                    ) {
                        Icon(
                            imageVector = if (useMirror) Icons.Rounded.CheckCircle else Icons.Rounded.RadioButtonUnchecked,
                            contentDescription = null,
                            tint = if (useMirror) c.accent else c.textMuted,
                            modifier = Modifier.size(18.dp),
                        )
                        Text(
                            text = "优先自动测速国内加速节点下载（海外自动直连）",
                            color = c.textSecondary,
                            fontSize = 12.sp,
                        )
                    }
                }

                // 下载进度卡片
                if (isDownloading || isReady || isError) {
                    val statusTint = when {
                        isError -> Color(0xFFDC2626)
                        isReady -> Color(0xFF10B981)
                        else -> c.accent
                    }
                    Column(
                        verticalArrangement = Arrangement.spacedBy(7.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(14.dp))
                            .background(c.well)
                            .border(1.dp, statusTint.copy(alpha = 0.35f), RoundedCornerShape(14.dp))
                            .padding(12.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(
                                text = downloadState.message,
                                color = c.textPrimary,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            if (isDownloading || isReady) {
                                Spacer(Modifier.width(8.dp))
                                Text(
                                    text = "${downloadState.percent.toInt()}%",
                                    color = statusTint,
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.Bold,
                                )
                            }
                        }
                        if (isDownloading || isReady) {
                            LinearProgressIndicator(
                                progress = { (downloadState.percent / 100f).coerceIn(0.03f, 1f) },
                                color = statusTint,
                                trackColor = c.canvas,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(6.dp)
                                    .clip(CircleShape),
                            )
                            if (downloadState.downloadedBytes > 0L) {
                                Row(
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    modifier = Modifier.fillMaxWidth(),
                                ) {
                                    Text(
                                        text = downloadState.nodeName.ifBlank { "加速节点" },
                                        color = c.textMuted,
                                        fontSize = 11.sp,
                                    )
                                    val sizeTxt = if (downloadState.totalBytes > 0L) {
                                        "${formatFileSize(downloadState.downloadedBytes)} / ${formatFileSize(downloadState.totalBytes)}"
                                    } else {
                                        formatFileSize(downloadState.downloadedBytes)
                                    }
                                    Text(text = sizeTxt, color = c.textMuted, fontSize = 11.sp)
                                }
                            }
                        }
                    }
                }

                // 双通道按钮
                Row(
                    horizontalArrangement = Arrangement.spacedBy(9.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    when {
                        isReady -> Button(
                            onClick = {
                                downloadState.apkFile?.let { AppUpdater.installApk(ctx, it) }
                            },
                            shape = CircleShape,
                            colors = ButtonDefaults.buttonColors(
                                containerColor = Color(0xFF059669),
                                contentColor = Color.White,
                            ),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                            modifier = Modifier
                                .weight(1.15f)
                                .height(40.dp),
                        ) {
                            Icon(Icons.Rounded.InstallMobile, null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(5.dp))
                            Text("立即安装升级", fontSize = 12.5.sp, fontWeight = FontWeight.Bold, maxLines = 1, softWrap = false)
                        }

                        isDownloading -> OutlinedButton(
                            onClick = { downloadJob?.cancel() },
                            shape = CircleShape,
                            border = BorderStroke(1.dp, c.borderSubtle),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                            modifier = Modifier
                                .weight(1.15f)
                                .height(40.dp),
                        ) {
                            Text("取消下载", color = c.textPrimary, fontSize = 12.5.sp, fontWeight = FontWeight.Bold, maxLines = 1, softWrap = false)
                        }

                        else -> Button(
                            onClick = { startDirectDownload() },
                            shape = CircleShape,
                            colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.accentFg),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                            modifier = Modifier
                                .weight(1.15f)
                                .height(40.dp),
                        ) {
                            Icon(Icons.Rounded.Download, null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(5.dp))
                            Text(
                                text = if (isError) "重新加速下载" else "直接下载更新",
                                fontSize = 12.5.sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }

                    OutlinedButton(
                        onClick = {
                            runCatching {
                                ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(info.releaseUrl)))
                            }.onFailure {
                                Toast.makeText(ctx, "无法打开浏览器", Toast.LENGTH_SHORT).show()
                            }
                        },
                        shape = CircleShape,
                        border = BorderStroke(1.dp, c.accentBorder),
                        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 0.dp),
                        modifier = Modifier
                            .weight(0.95f)
                            .height(40.dp),
                    ) {
                        Icon(Icons.AutoMirrored.Rounded.OpenInNew, null, tint = c.accent, modifier = Modifier.size(14.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("去 GitHub", color = c.accent, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1, softWrap = false)
                    }
                }

                // 底部次要操作
                Row(
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = "忽略 v${info.latestVersion}",
                        color = c.textMuted,
                        fontSize = 12.sp,
                        modifier = Modifier
                            .clip(RoundedCornerShape(8.dp))
                            .clickable {
                                downloadJob?.cancel()
                                onIgnoreVersion(info.latestVersion)
                            }
                            .padding(horizontal = 6.dp, vertical = 4.dp),
                    )
                    Text(
                        text = "稍后提醒",
                        color = c.textMuted,
                        fontSize = 12.sp,
                        modifier = Modifier
                            .clip(RoundedCornerShape(8.dp))
                            .clickable { closeSafely() }
                            .padding(horizontal = 6.dp, vertical = 4.dp),
                    )
                }
            }
        }
    }
}
