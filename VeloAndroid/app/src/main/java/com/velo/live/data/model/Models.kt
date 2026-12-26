package com.velo.live.data.model

enum class Platform(
    val id: String,
    val displayName: String,
    val shortName: String,
    val colorHex: Long,
) {
    HUYA("huya", "虎牙直播", "虎牙", 0xFFF59E0BL),
    DOUYU("douyu", "斗鱼直播", "斗鱼", 0xFFF97316L),
    BILIBILI("bilibili", "B站直播", "B站", 0xFFFB7299L);

    companion object {
        fun fromId(id: String?): Platform =
            entries.firstOrNull { it.id.equals(id, ignoreCase = true) } ?: HUYA

        fun detectFromInput(input: String, fallback: Platform): Platform {
            val low = input.lowercase()
            return when {
                low.contains("huya.com") -> HUYA
                low.contains("douyu.com") -> DOUYU
                low.contains("bilibili.com") || low.contains("b23.tv") -> BILIBILI
                else -> fallback
            }
        }
    }
}

data class CategoryItem(
    val id: String,
    val name: String,
    val group: String,
)

data class CategoryGroup(
    val id: String,
    val name: String,
    val items: List<CategoryItem>,
)

data class DiscoverRoom(
    val platform: Platform,
    val roomId: String,
    val title: String,
    val streamer: String,
    val avatar: String,
    val cover: String,
    val category: String,
    val viewerCount: Long,
    val blurayRate: String = "",
)

data class DiscoverPage(
    val rooms: List<DiscoverRoom>,
    val page: Int,
    val totalPages: Int,
)

data class SearchRoomResult(
    val platform: Platform,
    val roomId: String,
    val streamer: String,
    val title: String,
    val avatar: String,
    val cover: String,
    val category: String,
    val isLive: Boolean,
    val viewerCount: Long,
)

data class QualityOption(
    val code: String,
    val label: String,
    val requiresAuth: Boolean = false,
    val tier: String = "",
)

data class StreamLineGroup(
    val id: String,
    val name: String,
    val qualities: List<QualityOption>,
)

data class RoomInfo(
    val platform: Platform,
    val roomId: String,
    val title: String,
    val streamer: String,
    val avatar: String,
    val cover: String,
    val category: String,
    val isLive: Boolean,
    val viewerCount: Long,
    val presenterUid: Long = 0L,
    val channelId: Long = 0L,
    val subChannelId: Long = 0L,
    val yyid: Long = 0L,
)

data class ResolvedStream(
    val info: RoomInfo,
    val streamUrl: String,
    val headers: Map<String, String>,
    val chosenQuality: String,
    val streamLines: List<StreamLineGroup>,
    val warning: String? = null,
)

data class FavoriteRoom(
    val platform: Platform,
    val roomId: String,
    val streamer: String,
    val title: String,
    val avatar: String,
    val cover: String = "",
    val isLive: Boolean = false,
    val viewerCount: Long = 0,
)

data class DanmakuMessage(
    val id: Long,
    val sender: String,
    val text: String,
    val colorInt: Int = 0xFFFFFFFF.toInt(),
)

enum class AspectMode(val id: String, val label: String) {
    AUTO("auto", "自动比例"),
    FILL("fill", "铺满裁剪"),
    STRETCH("stretch", "拉伸全屏");

    companion object {
        fun fromId(id: String?): AspectMode =
            entries.firstOrNull { it.id == id } ?: AUTO
    }
}
