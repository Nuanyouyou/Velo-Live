package com.velo.live.data.platform

import com.velo.live.data.model.*
import com.velo.live.data.storage.AppSettings
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope

object LiveRepository {

    suspend fun searchRooms(
        platform: Platform?,
        keyword: String,
        settings: AppSettings,
    ): List<SearchRoomResult> = coroutineScope {
        val kw = keyword.trim()
        if (kw.isEmpty()) return@coroutineScope emptyList()
        val raw = when (platform) {
            Platform.HUYA -> runCatching { HuyaRepository.searchRooms(kw) }.getOrDefault(emptyList())
            Platform.DOUYU -> runCatching { DouyuRepository.searchRooms(kw) }.getOrDefault(emptyList())
            Platform.BILIBILI -> runCatching { BilibiliRepository.searchRooms(kw, settings.bilibiliCookie) }.getOrDefault(emptyList())
            null -> {
                val h = async { runCatching { HuyaRepository.searchRooms(kw) }.getOrDefault(emptyList()) }
                val d = async { runCatching { DouyuRepository.searchRooms(kw) }.getOrDefault(emptyList()) }
                val b = async { runCatching { BilibiliRepository.searchRooms(kw, settings.bilibiliCookie) }.getOrDefault(emptyList()) }
                h.await() + d.await() + b.await()
            }
        }
        val low = kw.lowercase()
        raw.sortedWith(
            compareByDescending<SearchRoomResult> { it.isLive }
                .thenByDescending { it.streamer.lowercase().contains(low) }
                .thenByDescending { it.viewerCount }
        ).take(30)
    }

    suspend fun fetchCategories(platform: Platform): List<CategoryGroup> = when (platform) {
        Platform.HUYA -> HuyaRepository.getHotCategories()
        Platform.DOUYU -> DouyuRepository.fetchCategories()
        Platform.BILIBILI -> BilibiliRepository.fetchCategories()
    }

    suspend fun fetchDiscoverRooms(platform: Platform, categoryId: String, page: Int): DiscoverPage = when (platform) {
        Platform.HUYA -> HuyaRepository.fetchDiscoverRooms(categoryId, page)
        Platform.DOUYU -> DouyuRepository.fetchDiscoverRooms(categoryId, page)
        Platform.BILIBILI -> BilibiliRepository.fetchDiscoverRooms(categoryId, page)
    }

    suspend fun fetchRoomInfo(platform: Platform, rawInput: String, settings: AppSettings): RoomInfo = when (platform) {
        Platform.HUYA -> HuyaRepository.fetchRoomInfo(rawInput)
        Platform.DOUYU -> DouyuRepository.fetchRoomInfo(rawInput)
        Platform.BILIBILI -> BilibiliRepository.fetchRoomInfo(rawInput, settings.bilibiliCookie)
    }

    suspend fun resolveStream(
        platform: Platform,
        rawInput: String,
        quality: String,
        settings: AppSettings,
    ): ResolvedStream = when (platform) {
        Platform.HUYA -> HuyaRepository.resolveStream(rawInput, quality)
        Platform.DOUYU -> DouyuRepository.resolveStream(rawInput, quality, settings.douyuCookie)
        Platform.BILIBILI -> BilibiliRepository.resolveStream(rawInput, quality, settings.bilibiliCookie)
    }
}
