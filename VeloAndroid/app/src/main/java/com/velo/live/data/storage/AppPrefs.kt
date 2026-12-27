package com.velo.live.data.storage

import android.content.Context
import com.velo.live.data.model.FavoriteRoom
import com.velo.live.data.model.Platform
import org.json.JSONArray
import org.json.JSONObject

data class AppSettings(
    val themeMode: String = "light",         // "light" | "dark" | "system"
    val defaultPlatform: String = "huya",    // "huya" | "douyu" | "bilibili"
    val douyuCookie: String = "",
    val bilibiliCookie: String = "",
    val preferredQuality: String = "auto_best", // "auto_best" | "1080p60" | "smooth"
    val autoPip: Boolean = true,
    val hwDecodePriority: Boolean = true,
    val cellularAlert: Boolean = true,
    val danmakuEnabled: Boolean = true,
    val pipDanmakuEnabled: Boolean = false,
    val danmakuFontSizeSp: Float = 16f,
    val danmakuSpeed: Float = 1.0f,          // 0.6f .. 1.6f
    val danmakuOpacity: Float = 0.82f,       // 0.10f .. 1.00f
    val danmakuAreaRatio: Float = 0.40f,     // 0.25f | 0.40f | 0.50f | 1.00f
    val danmakuBlockKeywords: List<String> = emptyList(),
    val ignoredUpdateVersion: String = "",
)

class AppPrefs(context: Context) {
    private val prefs = context.getSharedPreferences("velo_android_prefs", Context.MODE_PRIVATE)

    fun loadSettings(): AppSettings = AppSettings(
        themeMode = prefs.getString("theme_mode", "light") ?: "light",
        defaultPlatform = prefs.getString("default_platform", "huya") ?: "huya",
        douyuCookie = prefs.getString("douyu_cookie", "") ?: "",
        bilibiliCookie = prefs.getString("bilibili_cookie", "") ?: "",
        preferredQuality = prefs.getString("preferred_quality", "auto_best") ?: "auto_best",
        autoPip = prefs.getBoolean("auto_pip", true),
        hwDecodePriority = prefs.getBoolean("hw_decode_priority", true),
        cellularAlert = prefs.getBoolean("cellular_alert", true),
        danmakuEnabled = prefs.getBoolean("danmaku_enabled", true),
        pipDanmakuEnabled = prefs.getBoolean("pip_danmaku_enabled", false),
        danmakuFontSizeSp = prefs.getFloat("danmaku_font_sp", 16f).coerceIn(12f, 24f),
        danmakuSpeed = prefs.getFloat("danmaku_speed", 1.0f).coerceIn(0.6f, 1.6f),
        danmakuOpacity = prefs.getFloat("danmaku_opacity", 0.82f).coerceIn(0.10f, 1.0f),
        danmakuAreaRatio = prefs.getFloat("danmaku_area", 0.40f).coerceIn(0.25f, 1.0f),
        danmakuBlockKeywords = parseBlockKeywords(prefs.getString("danmaku_block_keywords", null)),
        ignoredUpdateVersion = prefs.getString("ignored_update_version", "") ?: "",
    )

    private fun parseBlockKeywords(raw: String?): List<String> {
        if (raw.isNullOrBlank()) return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            buildList {
                for (i in 0 until arr.length()) {
                    val kw = arr.optString(i).trim()
                    if (kw.isNotEmpty() && !contains(kw)) add(kw)
                }
            }
        }.getOrDefault(emptyList())
    }

    fun saveSettings(s: AppSettings) {
        val kwJson = JSONArray().apply {
            s.danmakuBlockKeywords.map { it.trim() }.filter { it.isNotEmpty() }.distinct().forEach { put(it) }
        }.toString()
        prefs.edit()
            .putString("theme_mode", s.themeMode)
            .putString("default_platform", s.defaultPlatform)
            .putString("douyu_cookie", s.douyuCookie.trim())
            .putString("bilibili_cookie", s.bilibiliCookie.trim())
            .putString("preferred_quality", s.preferredQuality)
            .putBoolean("auto_pip", s.autoPip)
            .putBoolean("hw_decode_priority", s.hwDecodePriority)
            .putBoolean("cellular_alert", s.cellularAlert)
            .putBoolean("danmaku_enabled", s.danmakuEnabled)
            .putBoolean("pip_danmaku_enabled", s.pipDanmakuEnabled)
            .putFloat("danmaku_font_sp", s.danmakuFontSizeSp)
            .putFloat("danmaku_speed", s.danmakuSpeed)
            .putFloat("danmaku_opacity", s.danmakuOpacity)
            .putFloat("danmaku_area", s.danmakuAreaRatio)
            .putString("danmaku_block_keywords", kwJson)
            .putString("ignored_update_version", s.ignoredUpdateVersion.trim())
            .apply()
    }

    fun loadFavorites(): List<FavoriteRoom> {
        val raw = prefs.getString("favorites_json", null) ?: return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            buildList {
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    val rid = o.optString("roomId")
                    if (rid.isBlank()) continue
                    add(
                        FavoriteRoom(
                            platform = Platform.fromId(o.optString("platform")),
                            roomId = rid,
                            streamer = o.optString("streamer", "房间 $rid"),
                            title = o.optString("title", ""),
                            avatar = o.optString("avatar", ""),
                            cover = o.optString("cover", ""),
                            isLive = o.optBoolean("isLive", false),
                            viewerCount = o.optLong("viewerCount", 0L),
                        )
                    )
                }
            }
        }.getOrDefault(emptyList())
    }

    fun saveFavorites(list: List<FavoriteRoom>) {
        prefs.edit().putString("favorites_json", serializeFavorites(list)).apply()
    }

    fun serializeFavorites(list: List<FavoriteRoom>): String {
        val arr = JSONArray()
        for (item in list) {
            arr.put(
                JSONObject().apply {
                    put("platform", item.platform.id)
                    put("roomId", item.roomId)
                    put("streamer", item.streamer)
                    put("title", item.title)
                    put("avatar", item.avatar)
                    put("cover", item.cover)
                    put("isLive", item.isLive)
                    put("viewerCount", item.viewerCount)
                }
            )
        }
        return arr.toString(2)
    }
}
