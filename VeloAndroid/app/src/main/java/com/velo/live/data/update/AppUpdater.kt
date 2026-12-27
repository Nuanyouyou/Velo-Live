package com.velo.live.data.update

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.widget.Toast
import androidx.core.content.FileProvider
import com.velo.live.BuildConfig
import com.velo.live.data.platform.HttpHelper
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.util.concurrent.TimeUnit

data class AndroidUpdateInfo(
    val currentVersion: String,
    val latestVersion: String,
    val hasUpdate: Boolean,
    val tag: String,
    val publishedAt: String,
    val releaseUrl: String,
    val apkName: String,
    val downloadUrl: String,
    val sizeBytes: Long,
    val notes: String,
    val source: String,
)

enum class UpdateDownloadStage {
    IDLE,
    PROBING,
    DOWNLOADING,
    READY,
    ERROR,
    CANCELLED,
}

data class UpdateDownloadState(
    val stage: UpdateDownloadStage = UpdateDownloadStage.IDLE,
    val percent: Float = 0f,
    val downloadedBytes: Long = 0L,
    val totalBytes: Long = 0L,
    val speedMbps: Double = 0.0,
    val nodeName: String = "",
    val apkFile: File? = null,
    val message: String = "",
)

object AppUpdater {
    private const val GITHUB_LATEST_API =
        "https://api.github.com/repos/Nuanyouyou/Velo-Live/releases/latest"
    private const val JSDELIVR_VERSION_JSON =
        "https://cdn.jsdelivr.net/gh/Nuanyouyou/Velo-Live@main/version.json"
    private const val GHPROXY_VERSION_JSON =
        "https://gh-proxy.org/https://raw.githubusercontent.com/Nuanyouyou/Velo-Live/main/version.json"
    private const val DEFAULT_RELEASE_PAGE =
        "https://github.com/Nuanyouyou/Velo-Live/releases"

    private const val UA = "Velo-Live-Android/${BuildConfig.VERSION_NAME}"

    private val MIRROR_NODES = listOf(
        "国内主加速节点" to "https://gh-proxy.org/",
        "EdgeOne 加速节点" to "https://edgeone.gh-proxy.org/",
        "CDN 加速节点" to "https://cdn.gh-proxy.org/",
        "香港加速节点" to "https://hk.gh-proxy.org/",
        "备用加速 A" to "https://gh-proxy.com/",
        "备用加速 B" to "https://ghproxy.net/",
        "GitHub 官方直连" to "",
    )

    private val probeClient: OkHttpClient by lazy {
        HttpHelper.client.newBuilder()
            .connectTimeout(5, TimeUnit.SECONDS)
            .readTimeout(6, TimeUnit.SECONDS)
            .callTimeout(7, TimeUnit.SECONDS)
            .build()
    }

    private val downloadClient: OkHttpClient by lazy {
        HttpHelper.streamClient.newBuilder()
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .build()
    }

    private val apkVersionRegex = Regex("Velo-Live-(\\d+\\.\\d+\\.\\d+)-android\\.apk", RegexOption.IGNORE_CASE)

    fun parseSemver(raw: String): Triple<Int, Int, Int> {
        val core = raw.trim().trimStart('v', 'V').substringBefore('-').substringBefore('+')
        val parts = core.split('.')
        val maj = parts.getOrNull(0)?.toIntOrNull() ?: 0
        val min = parts.getOrNull(1)?.toIntOrNull() ?: 0
        val pat = parts.getOrNull(2)?.toIntOrNull() ?: 0
        return Triple(maj, min, pat)
    }

    fun isNewerVersion(latest: String, current: String): Boolean {
        val (a1, a2, a3) = parseSemver(latest)
        val (b1, b2, b3) = parseSemver(current)
        if (a1 != b1) return a1 > b1
        if (a2 != b2) return a2 > b2
        return a3 > b3
    }

    private fun cleanDate(raw: String): String {
        val s = raw.trim()
        return if (s.length >= 10) s.substring(0, 10) else s
    }

    private fun fetchJson(url: String): JSONObject? {
        return runCatching {
            val req = Request.Builder()
                .url(url)
                .header("User-Agent", UA)
                .header("Accept", "application/vnd.github+json, application/json")
                .header("Cache-Control", "no-cache")
                .build()
            probeClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) return@use null
                val text = resp.body?.string().orEmpty()
                if (text.isBlank()) null else JSONObject(text)
            }
        }.getOrNull()
    }

    private fun parseGithubRelease(json: JSONObject, currentVersion: String): AndroidUpdateInfo? {
        val tag = json.optString("tag_name").trim()
        val htmlUrl = json.optString("html_url").trim().ifEmpty { DEFAULT_RELEASE_PAGE }
        val body = json.optString("body").trim()
        val publishedAt = cleanDate(json.optString("published_at"))
        val assets = json.optJSONArray("assets") ?: return null

        var chosen: JSONObject? = null
        for (i in 0 until assets.length()) {
            val a = assets.optJSONObject(i) ?: continue
            val name = a.optString("name").lowercase()
            if (name.endsWith(".apk")) {
                chosen = a
                break
            }
        }
        val asset = chosen ?: return null
        val apkName = asset.optString("name").trim()
        val downloadUrl = asset.optString("browser_download_url").trim()
        if (apkName.isEmpty() || downloadUrl.isEmpty()) return null
        val sizeBytes = asset.optLong("size", 0L)

        val latestVer = apkVersionRegex.find(apkName)?.groupValues?.getOrNull(1)
            ?: tag.trimStart('v', 'V')

        return AndroidUpdateInfo(
            currentVersion = currentVersion,
            latestVersion = latestVer,
            hasUpdate = isNewerVersion(latestVer, currentVersion),
            tag = tag,
            publishedAt = publishedAt,
            releaseUrl = htmlUrl,
            apkName = apkName,
            downloadUrl = downloadUrl,
            sizeBytes = sizeBytes,
            notes = body,
            source = "github_api",
        )
    }

    private fun parseVersionJson(json: JSONObject, currentVersion: String, source: String): AndroidUpdateInfo? {
        val android = json.optJSONObject("android") ?: return null
        val latestVer = android.optString("version").trim().trimStart('v', 'V')
        val downloadUrl = android.optString("apk_url").trim()
        if (latestVer.isEmpty() || downloadUrl.isEmpty()) return null

        val apkName = android.optString("apk_name").trim().ifEmpty { "Velo-Live-$latestVer-android.apk" }
        val tag = android.optString("tag").trim().ifEmpty { "v$latestVer" }
        val releaseUrl = android.optString("release_url").trim()
            .ifEmpty { json.optString("release_page").trim() }
            .ifEmpty { DEFAULT_RELEASE_PAGE }
        val publishedAt = cleanDate(
            android.optString("published_at").ifEmpty { json.optString("updated_at") }
        )
        val notes = android.optString("notes").trim()
        val sizeBytes = android.optLong("size_bytes", 0L)

        return AndroidUpdateInfo(
            currentVersion = currentVersion,
            latestVersion = latestVer,
            hasUpdate = isNewerVersion(latestVer, currentVersion),
            tag = tag,
            publishedAt = publishedAt,
            releaseUrl = releaseUrl,
            apkName = apkName,
            downloadUrl = downloadUrl,
            sizeBytes = sizeBytes,
            notes = notes,
            source = source,
        )
    }

    suspend fun checkForUpdate(currentVersion: String = BuildConfig.VERSION_NAME): Result<AndroidUpdateInfo> =
        withContext(Dispatchers.IO) {
            coroutineScope {
                val ghDeferred = async { fetchJson(GITHUB_LATEST_API)?.let { parseGithubRelease(it, currentVersion) } }
                val cdnDeferred = async { fetchJson(JSDELIVR_VERSION_JSON)?.let { parseVersionJson(it, currentVersion, "jsdelivr_cdn") } }

                val gh = ghDeferred.await()
                var cdn = cdnDeferred.await()
                if (gh == null && cdn == null) {
                    cdn = fetchJson(GHPROXY_VERSION_JSON)?.let { parseVersionJson(it, currentVersion, "gh_proxy") }
                }

                val picked = when {
                    gh != null && cdn != null -> if (isNewerVersion(cdn.latestVersion, gh.latestVersion)) cdn else gh
                    gh != null -> gh
                    cdn != null -> cdn
                    else -> null
                }

                if (picked != null) {
                    Result.success(picked)
                } else {
                    Result.failure(IllegalStateException("无法连接更新服务器，请检查网络后重试"))
                }
            }
        }

    private fun isValidApkMagic(bytes: ByteArray, len: Int): Boolean {
        return len >= 4 && bytes[0] == 0x50.toByte() && bytes[1] == 0x4B.toByte()
    }

    private fun isValidApkFile(file: File): Boolean {
        if (!file.isFile || file.length() < 1_000_000L) return false
        return runCatching {
            val hdr = ByteArray(4)
            file.inputStream().use { it.read(hdr) >= 4 && isValidApkMagic(hdr, 4) }
        }.getOrDefault(false)
    }

    private suspend fun probeBestNodes(rawUrl: String, useMirror: Boolean): List<Pair<String, String>> =
        coroutineScope {
            val pool = if (useMirror) MIRROR_NODES else listOf("GitHub 官方直连" to "")
            val results = pool.map { (name, prefix) ->
                async(Dispatchers.IO) {
                    val targetUrl = if (prefix.isEmpty()) rawUrl else "$prefix$rawUrl"
                    val startNs = System.nanoTime()
                    runCatching {
                        val req = Request.Builder()
                            .url(targetUrl)
                            .header("User-Agent", UA)
                            .header("Range", "bytes=0-65535")
                            .build()
                        probeClient.newCall(req).execute().use { resp ->
                            if (resp.code != 200 && resp.code != 206) return@use null
                            val body = resp.body ?: return@use null
                            val buf = ByteArray(65536)
                            var totalRead = 0
                            body.byteStream().use { ins ->
                                while (totalRead < buf.size) {
                                    val n = ins.read(buf, totalRead, buf.size - totalRead)
                                    if (n <= 0) break
                                    totalRead += n
                                }
                            }
                            if (totalRead < 4096 || !isValidApkMagic(buf, totalRead)) return@use null
                            val elapsedSec = ((System.nanoTime() - startNs) / 1e9).coerceAtLeast(0.05)
                            val speed = (totalRead / elapsedSec) / (1024.0 * 1024.0)
                            Triple(name, targetUrl, speed)
                        }
                    }.getOrNull()
                }
            }.awaitAll().filterNotNull()

            results.sortedByDescending { it.third }.map { it.first to it.second }
        }

    suspend fun downloadApk(
        context: Context,
        info: AndroidUpdateInfo,
        useMirror: Boolean,
        onState: (UpdateDownloadState) -> Unit,
    ): File? = withContext(Dispatchers.IO) {
        val dir = File(context.cacheDir, "updates").apply { mkdirs() }
        val safeName = info.apkName.substringAfterLast('/').substringAfterLast('\\').ifBlank {
            "Velo-Live-${info.latestVersion}-android.apk"
        }
        val finalFile = File(dir, safeName)
        val partFile = File(dir, "$safeName.part")

        if (isValidApkFile(finalFile) && (info.sizeBytes <= 0L || finalFile.length() == info.sizeBytes)) {
            onState(
                UpdateDownloadState(
                    stage = UpdateDownloadStage.READY,
                    percent = 100f,
                    downloadedBytes = finalFile.length(),
                    totalBytes = finalFile.length(),
                    nodeName = "本地已校验缓存",
                    apkFile = finalFile,
                    message = "安装包已就绪，正在拉起系统安装器…",
                )
            )
            return@withContext finalFile
        }

        onState(
            UpdateDownloadState(
                stage = UpdateDownloadStage.PROBING,
                totalBytes = info.sizeBytes,
                message = if (useMirror) "正在并发测速优选国内加速节点…" else "正在连接 GitHub 官方源…",
            )
        )

        val nodes = probeBestNodes(info.downloadUrl, useMirror).ifEmpty {
            listOf("GitHub 官方直连" to info.downloadUrl)
        }

        var lastError = "所有加速节点下载失败，请点击「前往 GitHub 更新」"

        for ((nodeName, targetUrl) in nodes) {
            if (!isActive) throw CancellationException("cancelled")

            onState(
                UpdateDownloadState(
                    stage = UpdateDownloadStage.DOWNLOADING,
                    totalBytes = info.sizeBytes,
                    nodeName = nodeName,
                    message = "正在通过「$nodeName」下载更新包…",
                )
            )

            try {
                val req = Request.Builder()
                    .url(targetUrl)
                    .header("User-Agent", UA)
                    .build()

                val ok = downloadClient.newCall(req).execute().use { resp ->
                    if (!resp.isSuccessful) {
                        lastError = "$nodeName 返回 HTTP ${resp.code}"
                        return@use false
                    }
                    val body = resp.body ?: return@use false
                    val total = body.contentLength().takeIf { it > 0 } ?: info.sizeBytes

                    var downloaded = 0L
                    val buf = ByteArray(32 * 1024)
                    val firstHdr = ByteArray(4)
                    var hdrFilled = 0
                    val startMs = System.currentTimeMillis()
                    var lastUiMs = 0L

                    FileOutputStream(partFile).use { fos ->
                        body.byteStream().use { ins ->
                            while (true) {
                                if (!isActive) throw CancellationException("cancelled")
                                val n = ins.read(buf)
                                if (n < 0) break
                                if (n == 0) continue

                                if (hdrFilled < 4) {
                                    val copy = minOf(4 - hdrFilled, n)
                                    System.arraycopy(buf, 0, firstHdr, hdrFilled, copy)
                                    hdrFilled += copy
                                    if (hdrFilled >= 4 && !isValidApkMagic(firstHdr, 4)) {
                                        lastError = "$nodeName 返回了非 APK 数据，自动切换备用节点"
                                        return@use false
                                    }
                                }

                                fos.write(buf, 0, n)
                                downloaded += n

                                val now = System.currentTimeMillis()
                                if (now - lastUiMs >= 150L) {
                                    val secs = ((now - startMs) / 1000.0).coerceAtLeast(0.1)
                                    val speed = (downloaded / secs) / (1024.0 * 1024.0)
                                    val pct = if (total > 0L) ((downloaded * 100f) / total).coerceIn(1f, 99.5f) else 0f
                                    onState(
                                        UpdateDownloadState(
                                            stage = UpdateDownloadStage.DOWNLOADING,
                                            percent = pct,
                                            downloadedBytes = downloaded,
                                            totalBytes = total,
                                            speedMbps = speed,
                                            nodeName = nodeName,
                                            message = "正在通过「$nodeName」下载 · ${String.format("%.2f", speed)} MB/s",
                                        )
                                    )
                                    lastUiMs = now
                                }
                            }
                        }
                    }

                    if (downloaded < 1_000_000L || (total > 0L && downloaded + 4096L < total)) {
                        lastError = "$nodeName 下载不完整"
                        false
                    } else {
                        true
                    }
                }

                if (ok && isValidApkFile(partFile)) {
                    if (finalFile.exists()) finalFile.delete()
                    if (!partFile.renameTo(finalFile)) {
                        partFile.copyTo(finalFile, overwrite = true)
                        partFile.delete()
                    }
                    onState(
                        UpdateDownloadState(
                            stage = UpdateDownloadStage.READY,
                            percent = 100f,
                            downloadedBytes = finalFile.length(),
                            totalBytes = finalFile.length(),
                            nodeName = nodeName,
                            apkFile = finalFile,
                            message = "下载校验完成，正在拉起系统安装器…",
                        )
                    )
                    return@withContext finalFile
                } else {
                    partFile.delete()
                }
            } catch (ce: CancellationException) {
                partFile.delete()
                onState(
                    UpdateDownloadState(
                        stage = UpdateDownloadStage.CANCELLED,
                        message = "已取消下载",
                    )
                )
                throw ce
            } catch (e: Exception) {
                partFile.delete()
                lastError = "$nodeName 下载失败：${e.message ?: "网络中断"}"
            }
        }

        onState(
            UpdateDownloadState(
                stage = UpdateDownloadStage.ERROR,
                message = lastError,
            )
        )
        null
    }

    fun installApk(context: Context, apkFile: File): Boolean {
        if (!apkFile.isFile) {
            Toast.makeText(context, "未找到安装包文件，请重新下载", Toast.LENGTH_SHORT).show()
            return false
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !context.packageManager.canRequestPackageInstalls()) {
            Toast.makeText(context, "请先开启「允许安装未知应用」权限，返回后再次点击立即安装", Toast.LENGTH_LONG).show()
            runCatching {
                val permIntent = Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:${context.packageName}"),
                ).apply { addFlags(Intent.FLAG_ACTIVITY_NEW_TASK) }
                context.startActivity(permIntent)
            }
            return false
        }
        return runCatching {
            val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", apkFile)
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            context.startActivity(intent)
            true
        }.onFailure {
            Toast.makeText(context, "拉起系统安装器失败，请尝试前往 GitHub 下载", Toast.LENGTH_LONG).show()
        }.getOrDefault(false)
    }
}
