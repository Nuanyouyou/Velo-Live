package com.velo.live.data.platform

import android.util.Base64
import com.velo.live.data.model.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.ConnectionPool
import okhttp3.Request
import org.json.JSONObject
import java.net.URLDecoder
import java.net.URLEncoder
import java.util.concurrent.TimeUnit
import kotlin.random.Random

object HuyaRepository {

    private val reRoomUrl = Regex("""huya\.com/([^/?#\s]+)""", RegexOption.IGNORE_CASE)
    private val rePlayerCfg = Regex("""var hyPlayerConfig = \{.*?\};""", RegexOption.DOT_MATCHES_ALL)
    private val reStreamB64 = Regex(""""?stream"?\s*:\s*"([A-Za-z0-9+/=_\r\n-]+)"""", RegexOption.DOT_MATCHES_ALL)
    private val reStreamJson = Regex(""""?stream"?\s*:\s*(\{.+?\})\s*\}\s*;""", RegexOption.DOT_MATCHES_ALL)
    private val reNick = Regex(""""nick"\s*:\s*"([^"]+)"""")
    private val reIntro = Regex(""""introduction"\s*:\s*"([^"]+)"""")
    private val reAvatar = Regex(""""avatar"\s*:\s*"([^"]+)"""")
    private val reCover = Regex(""""screenshot"\s*:\s*"([^"]+)"""")
    private val reUid1 = Regex(""""lPresenterUid"\s*:\s*"?(\d+)"?""")
    private val reUid2 = Regex(""""lp"\s*:\s*"?(\d+)"?""")
    private val reUid3 = Regex(""""uid"\s*:\s*"?(\d+)"?""")
    private val reChId = Regex(""""lChannelId"\s*:\s*"?(\d+)"?""")
    private val reSubChId = Regex(""""lSubChannelId"\s*:\s*"?(\d+)"?""")
    private val reTopSid = Regex(""""chTopId"\s*:\s*"?(\d+)"?""")
    private val reSubSid = Regex(""""subChId"\s*:\s*"?(\d+)"?""")
    private val reYyid = Regex(""""(?:lYyid|yyid)"\s*:\s*"?(\d+)"?""")

    private fun JSONObject.safeLong(key: String): Long {
        val raw = optString(key).trim()
        raw.toLongOrNull()?.let { if (it > 0L) return it }
        return optLong(key, 0L)
    }

    data class HuyaDanmakuIds(
        val presenterUid: Long,
        val channelId: Long,
        val subChannelId: Long,
        val yyid: Long,
    )

    /**
     * 通过虎牙稳定移动端 profileRoom 接口兜底补全弹幕所需的 yyid / lPresenterUid / lChannelId，
     * 避免网页端偶尔返回活动壳页导致拿不到精准 ID。
     */
    suspend fun fetchDanmakuIds(rawInput: String): HuyaDanmakuIds? = withContext(Dispatchers.IO) {
        val room = normalizeRoom(rawInput)
        runCatching {
            val req = Request.Builder()
                .url("https://mp.huya.com/cache.php?m=Live&do=profileRoom&roomid=$room")
                .header("User-Agent", HttpHelper.DESKTOP_UA)
                .header("Referer", "https://www.huya.com/")
                .build()
            val body = HttpHelper.client.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) return@runCatching null
                resp.body?.string().orEmpty()
            }
            val data = JSONObject(body).optJSONObject("data") ?: return@runCatching null
            val pi = data.optJSONObject("profileInfo")
            val ld = data.optJSONObject("liveData")
            val st0 = data.optJSONObject("stream")?.optJSONArray("baseSteamInfoList")?.optJSONObject(0)

            val uid = st0?.safeLong("lPresenterUid")?.takeIf { it > 0L }
                ?: ld?.safeLong("uid")?.takeIf { it > 0L }
                ?: pi?.safeLong("uid")?.takeIf { it > 0L }
                ?: 0L
            val ch = st0?.safeLong("lChannelId")?.takeIf { it > 0L }
                ?: ld?.safeLong("channel")?.takeIf { it > 0L }
                ?: uid
            val sub = st0?.safeLong("lSubChannelId")?.takeIf { it > 0L }
                ?: ld?.safeLong("liveChannel")?.takeIf { it > 0L }
                ?: ch
            val yyid = ld?.safeLong("yyid")?.takeIf { it > 0L }
                ?: pi?.safeLong("yyid")?.takeIf { it > 0L }
                ?: uid
            if (uid > 0L || ch > 0L) {
                HuyaDanmakuIds(uid, ch, sub, yyid)
            } else {
                null
            }
        }.getOrNull()
    }

    private val probeClient by lazy {
        HttpHelper.streamClient.newBuilder()
            .connectionPool(ConnectionPool(4, 15, TimeUnit.SECONDS))
            .connectTimeout(2500, TimeUnit.MILLISECONDS)
            .readTimeout(3000, TimeUnit.MILLISECONDS)
            .callTimeout(4500, TimeUnit.MILLISECONDS)
            .build()
    }

    fun normalizeRoom(rawInput: String): String {
        val text = rawInput.trim()
        if (text.isEmpty()) return "123321"
        val m = reRoomUrl.find(text)
        return m?.groupValues?.get(1) ?: text.trim('/', ' ')
    }

    fun getHotCategories(): List<CategoryGroup> {
        val presets = listOf(
            "0" to "全部热门",
            "862" to "CS2",
            "1" to "英雄联盟",
            "2336" to "王者荣耀",
            "5937" to "无畏契约",
            "2793" to "绝地求生",
            "9449" to "三角洲行动",
            "3203" to "和平精英",
            "7" to "DOTA2",
            "6219" to "永劫无间",
            "4" to "穿越火线",
            "2135" to "一起看",
            "1663" to "星秀",
            "2165" to "户外",
            "2633" to "二次元",
        )
        return listOf(
            CategoryGroup(
                id = "hot",
                name = "热门精选",
                items = presets.map { (id, name) -> CategoryItem(id, name, "热门精选") }
            )
        )
    }

    suspend fun fetchDiscoverRooms(categoryId: String, page: Int): DiscoverPage = withContext(Dispatchers.IO) {
        val gid = categoryId.toLongOrNull() ?: 0L
        val p = page.coerceAtLeast(1)
        val url = if (gid > 0) {
            "https://www.huya.com/cache.php?m=LiveList&do=getLiveListByPage&gameId=$gid&tagAll=0&page=$p"
        } else {
            "https://www.huya.com/cache.php?m=LiveList&do=getLiveListByPage&tagAll=0&page=$p"
        }
        val req = Request.Builder()
            .url(url)
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .header("Referer", "https://www.huya.com/l")
            .build()
        val body = HttpHelper.client.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) throw IllegalStateException("虎牙接口响应异常 (${resp.code})")
            resp.body?.string().orEmpty()
        }
        val root = JSONObject(body)
        val data = root.optJSONObject("data") ?: JSONObject()
        val totalPages = data.optInt("totalPage", 1).coerceAtLeast(1)
        val datas = data.optJSONArray("datas")
        val seen = HashSet<String>()
        val rooms = mutableListOf<DiscoverRoom>()
        if (datas != null) {
            for (i in 0 until datas.length()) {
                val item = datas.optJSONObject(i) ?: continue
                val roomId = item.optString("profileRoom").ifBlank { item.optString("privateHost") }
                if (roomId.isBlank() || !seen.add(roomId)) continue
                val title = item.optString("introduction")
                    .ifBlank { item.optString("roomName") }
                    .ifBlank { "虎牙直播间 $roomId" }
                rooms.add(
                    DiscoverRoom(
                        platform = Platform.HUYA,
                        roomId = roomId,
                        title = title,
                        streamer = item.optString("nick").ifBlank { "虎牙主播 $roomId" },
                        avatar = HttpHelper.fixUrl(item.optString("avatar180")),
                        cover = HttpHelper.fixUrl(item.optString("screenshot")),
                        category = item.optString("gameFullName"),
                        viewerCount = item.optLong("totalCount", 0L),
                        blurayRate = item.optString("bluRayMBitRate"),
                    )
                )
            }
        }
        DiscoverPage(rooms, p, totalPages)
    }

    suspend fun fetchRoomInfo(rawInput: String): RoomInfo = withContext(Dispatchers.IO) {
        val room = normalizeRoom(rawInput)
        val html = fetchRoomHtml(room)
        parseHtmlMetadata(room, html).first
    }

    suspend fun resolveStream(rawInput: String, quality: String = "best"): ResolvedStream =
        withContext(Dispatchers.IO) {
            val room = normalizeRoom(rawInput)
            val html = fetchRoomHtml(room)
            val (info, streamData) = parseHtmlMetadata(room, html)
            if (!info.isLive || streamData == null) {
                throw IllegalStateException("虎牙房间 ${info.roomId} (${info.streamer}) 当前未开播")
            }
            val extracted = extractStreamsAndLines(streamData)
            val recipeMap = extracted.recipeMap
            val lineGroups = extracted.lineGroups
            if (recipeMap.isEmpty()) {
                throw IllegalStateException("未能解析到虎牙直播流地址")
            }

            var chosenCode = when {
                quality == "best" && extracted.bestOrder.isNotEmpty() -> extracted.bestOrder.first()
                recipeMap.containsKey(quality) -> quality
                extracted.bestOrder.isNotEmpty() -> extracted.bestOrder.first()
                else -> recipeMap.keys.first()
            }
            var chosenRecipe = recipeMap[chosenCode] ?: recipeMap.values.first()

            // 自动探活：每次探活使用独立一次性签名；同时设置 8 秒总预算与最多 4 条候补上限，避免弱网下长时间卡死在「正在解析原生直播流…」
            val probeDeadline = System.currentTimeMillis() + 8_000L
            val initialProbeUrl = chosenRecipe.signFresh()
            if (initialProbeUrl.isNullOrBlank() || !probeStreamAlive(initialProbeUrl)) {
                val wantTier = lineGroups.flatMap { it.qualities }.firstOrNull { it.code == chosenCode }?.tier ?: "best"
                val candidates = buildList {
                    for (line in lineGroups) {
                        val sameTier = line.qualities.firstOrNull { it.tier == wantTier }
                        if (sameTier != null && sameTier.code != chosenCode) {
                            add(sameTier.code)
                        }
                    }
                    for (code in extracted.bestOrder) {
                        if (code != chosenCode && !contains(code)) add(code)
                    }
                }.take(4)
                var foundAlive = false
                for (candCode in candidates) {
                    if (System.currentTimeMillis() >= probeDeadline) break
                    val candRecipe = recipeMap[candCode] ?: continue
                    val candProbeUrl = candRecipe.signFresh() ?: continue
                    if (probeStreamAlive(candProbeUrl)) {
                        chosenCode = candCode
                        chosenRecipe = candRecipe
                        foundAlive = true
                        break
                    }
                }
                // 若 FLV 均不可达且仍在探活预算内，自动兜底使用 HLS (m3u8) 签名流
                if (!foundAlive) {
                    val hlsRecipe = if (System.currentTimeMillis() < probeDeadline) {
                        extracted.hlsFallbackRecipes.take(2).firstOrNull { r ->
                            val u = r.signFresh()
                            !u.isNullOrBlank() && probeStreamAlive(u)
                        } ?: extracted.hlsFallbackRecipes.firstOrNull()
                    } else {
                        extracted.hlsFallbackRecipes.firstOrNull()
                    }
                    if (hlsRecipe != null) {
                        chosenRecipe = hlsRecipe
                    }
                }
            }

            // 关键：为 ExoPlayer 签发与探活完全独立的全新一次签名 URL
            val finalStreamUrl = chosenRecipe.signFresh()
                ?: throw IllegalStateException("生成虎牙正式播放签名失败")

            ResolvedStream(
                info = info,
                streamUrl = finalStreamUrl,
                headers = mapOf(
                    "User-Agent" to HttpHelper.DESKTOP_UA,
                    "Referer" to "https://www.huya.com/",
                    "Origin" to "https://www.huya.com",
                ),
                chosenQuality = chosenCode,
                streamLines = lineGroups,
            )
        }

    private fun probeStreamAlive(url: String): Boolean {
        return runCatching {
            val req = Request.Builder()
                .url(url)
                .header("User-Agent", HttpHelper.DESKTOP_UA)
                .header("Referer", "https://www.huya.com/")
                .header("Origin", "https://www.huya.com")
                .build()
            probeClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) return false
                val stream = resp.body?.byteStream() ?: return false
                val buf = ByteArray(16)
                val n = stream.read(buf)
                if (n >= 3) {
                    val magic = String(buf, 0, 3, Charsets.US_ASCII)
                    magic == "FLV" || magic == "#EX"
                } else {
                    false
                }
            }
        }.getOrDefault(false)
    }

    private fun fetchRoomHtml(room: String): String {
        val req = Request.Builder()
            .url("https://www.huya.com/$room")
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .header("Referer", "https://www.huya.com/")
            .build()
        return HttpHelper.client.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) throw IllegalStateException("请求虎牙房间失败 (${resp.code})")
            resp.body?.string().orEmpty()
        }
    }

    private fun extractStreamJson(html: String): JSONObject? {
        val cfgBlock = rePlayerCfg.find(html)?.value ?: return null
        reStreamB64.find(cfgBlock)?.let { m ->
            val cleaned = m.groupValues[1].replace(Regex("\\s+"), "")
            val decoded = runCatching {
                String(Base64.decode(cleaned, Base64.DEFAULT), Charsets.UTF_8)
            }.getOrNull()
            if (!decoded.isNullOrBlank()) {
                runCatching { return JSONObject(decoded) }
            }
        }
        reStreamJson.find(cfgBlock)?.let { m ->
            runCatching { return JSONObject(m.groupValues[1]) }
        }
        return null
    }

    private fun parseHtmlMetadata(room: String, html: String): Pair<RoomInfo, JSONObject?> {
        val streamData = extractStreamJson(html)
        var title = ""
        var streamer = ""
        var avatar = ""
        var cover = ""
        var category = ""
        var isLive = false
        var viewers = 0L
        var presenterUid = 0L
        var channelId = 0L
        var subChannelId = 0L
        var yyid = 0L

        if (streamData != null) {
            val statusOk = streamData.optInt("status", 0) == 200
            val dataArr = streamData.optJSONArray("data")
            if (dataArr != null && dataArr.length() > 0) {
                isLive = statusOk
                val first = dataArr.optJSONObject(0)
                val gl = first?.optJSONObject("gameLiveInfo")
                if (gl != null) {
                    title = gl.optString("introduction").ifBlank { gl.optString("roomName") }
                    streamer = gl.optString("nick")
                    avatar = HttpHelper.fixUrl(gl.optString("avatar180"))
                    cover = HttpHelper.fixUrl(gl.optString("screenshot"))
                    category = gl.optString("gameFullName")
                    viewers = gl.optLong("totalCount", 0L)
                    val glUid = gl.safeLong("uid")
                    if (glUid > 0L) presenterUid = glUid
                    val glYyid = gl.safeLong("yyid").takeIf { it > 0L } ?: gl.safeLong("lYyid")
                    if (glYyid > 0L) yyid = glYyid
                    val glCh = gl.safeLong("channel")
                    if (glCh > 0L) channelId = glCh
                    val glSub = gl.safeLong("liveChannel")
                    if (glSub > 0L) subChannelId = glSub
                }
                val streams = first?.optJSONArray("gameStreamInfoList")
                if (streams != null && streams.length() > 0) {
                    isLive = true
                    val st0 = streams.optJSONObject(0)
                    val stUid = st0?.safeLong("lPresenterUid") ?: 0L
                    if (stUid > 0L) presenterUid = stUid
                    val stCh = st0?.safeLong("lChannelId") ?: 0L
                    if (stCh > 0L) channelId = stCh
                    val stSub = st0?.safeLong("lSubChannelId") ?: 0L
                    if (stSub > 0L) subChannelId = stSub
                }
            }
        }

        if (streamer.isBlank()) streamer = reNick.find(html)?.groupValues?.get(1).orEmpty()
        if (title.isBlank()) title = reIntro.find(html)?.groupValues?.get(1).orEmpty()
        if (avatar.isBlank()) avatar = HttpHelper.fixUrl(reAvatar.find(html)?.groupValues?.get(1)?.replace("\\/", "/"))
        if (cover.isBlank()) cover = HttpHelper.fixUrl(reCover.find(html)?.groupValues?.get(1)?.replace("\\/", "/"))
        if (presenterUid <= 0L) {
            for (re in listOf(reUid1, reUid2, reUid3)) {
                val matched = re.find(html)?.groupValues?.get(1)?.toLongOrNull() ?: 0L
                if (matched > 0L) {
                    presenterUid = matched
                    break
                }
            }
        }
        if (yyid <= 0L) {
            yyid = reYyid.find(html)?.groupValues?.get(1)?.toLongOrNull() ?: presenterUid
        }
        if (channelId <= 0L) {
            channelId = reChId.find(html)?.groupValues?.get(1)?.toLongOrNull()
                ?: reTopSid.find(html)?.groupValues?.get(1)?.toLongOrNull()
                ?: presenterUid
        }
        if (subChannelId <= 0L) {
            subChannelId = reSubChId.find(html)?.groupValues?.get(1)?.toLongOrNull()
                ?: reSubSid.find(html)?.groupValues?.get(1)?.toLongOrNull()
                ?: channelId
        }

        val info = RoomInfo(
            platform = Platform.HUYA,
            roomId = room,
            title = title.ifBlank { "虎牙直播间 $room" },
            streamer = streamer.ifBlank { "虎牙主播 $room" },
            avatar = avatar,
            cover = cover,
            category = category,
            isLive = isLive,
            viewerCount = viewers,
            presenterUid = presenterUid,
            channelId = channelId,
            subChannelId = subChannelId,
            yyid = yyid,
        )
        return info to streamData
    }

    private fun parseQueryParams(raw: String): Map<String, String> {
        val out = LinkedHashMap<String, String>()
        for (pair in raw.split('&')) {
            if (pair.isEmpty()) continue
            val idx = pair.indexOf('=')
            val k = if (idx >= 0) pair.substring(0, idx) else pair
            val v = if (idx >= 0) pair.substring(idx + 1) else ""
            val dk = runCatching { URLDecoder.decode(k, "UTF-8") }.getOrDefault(k)
            val dv = runCatching { URLDecoder.decode(v, "UTF-8") }.getOrDefault(v)
            out[dk] = dv
        }
        return out
    }

    private fun buildSignedStreamUrl(
        baseHostUrl: String,
        streamName: String,
        suffix: String,
        anticode: String,
        bitRate: Long,
    ): String? {
        val qs = parseQueryParams(HttpHelper.htmlUnescape(anticode))
        val fm = qs["fm"].orEmpty()
        val fs = qs["fs"].orEmpty()
        val ctype = qs["ctype"].orEmpty().ifBlank { "huya_live" }
        val wsTime = qs["wsTime"].orEmpty()
        if (fm.isEmpty()) return null

        val fmDecodedUrl = runCatching { URLDecoder.decode(fm, "UTF-8") }.getOrDefault(fm)
        val fmBytes = runCatching { Base64.decode(fmDecodedUrl, Base64.DEFAULT) }.getOrNull() ?: return null
        val wsSecretPrefix = String(fmBytes, Charsets.UTF_8).substringBefore('_')
        if (wsSecretPrefix.isEmpty()) return null

        val uid = Random.nextLong(12_340_000L, 12_350_000L)
        val convertUid = ((uid shl 8) or (uid ushr 24)) and 0xFFFF_FFFFL
        val timestampMs = System.currentTimeMillis()
        val seqid = uid + timestampMs

        val wsSecretHash = HttpHelper.md5Hex("$seqid|$ctype|100")
        val wsSecret = HttpHelper.md5Hex("${wsSecretPrefix}_${convertUid}_${streamName}_${wsSecretHash}_${wsTime}")

        val base = HttpHelper.fixUrl("$baseHostUrl/$streamName.$suffix")
        val enc = { s: String -> URLEncoder.encode(s, "UTF-8") }
        val query = "wsSecret=${enc(wsSecret)}&wsTime=${enc(wsTime)}&ctype=${enc(ctype)}&fs=${enc(fs)}&seqid=$seqid&u=$convertUid&sdk_sid=$timestampMs&ratio=$bitRate&t=100&ver=1&sv=2401090219&codec=264"
        return "$base?$query"
    }

    private data class HuyaStreamRecipe(
        val baseHostUrl: String,
        val streamName: String,
        val suffix: String,
        val anticode: String,
        val bitRate: Long,
    ) {
        fun signFresh(): String? = buildSignedStreamUrl(baseHostUrl, streamName, suffix, anticode, bitRate)
    }

    private data class ExtractedHuyaStreams(
        val recipeMap: Map<String, HuyaStreamRecipe>,
        val lineGroups: List<StreamLineGroup>,
        val bestOrder: List<String>,
        val hlsFallbackRecipes: List<HuyaStreamRecipe>,
    )

    private fun extractStreamsAndLines(data: JSONObject): ExtractedHuyaStreams {
        val recipeMap = LinkedHashMap<String, HuyaStreamRecipe>()
        val hlsFallbacks = mutableListOf<HuyaStreamRecipe>()
        val officialQualities = mutableListOf<Pair<Long, String>>()
        val multi = data.optJSONArray("vMultiStreamInfo")
        if (multi != null) {
            for (i in 0 until multi.length()) {
                val it = multi.optJSONObject(i) ?: continue
                val name = it.optString("sDisplayName")
                val br = it.optLong("iBitRate", 0L)
                if (name.isNotBlank()) officialQualities.add(br to name)
            }
        }
        if (officialQualities.isEmpty()) {
            officialQualities.add(0L to "蓝光原画")
        }

        val first = data.optJSONArray("data")?.optJSONObject(0)
            ?: return ExtractedHuyaStreams(recipeMap, emptyList(), emptyList(), emptyList())
        val streamList = first.optJSONArray("gameStreamInfoList")
            ?: return ExtractedHuyaStreams(recipeMap, emptyList(), emptyList(), emptyList())

        data class CdnMeta(val cdn: String, val lineIdx: Int, val prio: Int)
        val cdns = mutableListOf<CdnMeta>()
        val grouped = LinkedHashMap<String, MutableList<Pair<String, String>>>()

        for (i in 0 until streamList.length()) {
            val st = streamList.optJSONObject(i) ?: continue
            val cdn = st.optString("sCdnType").lowercase()
            if (cdn.isBlank()) continue
            val lineIdx = st.optInt("iLineIndex", 0)
            val prio = st.optInt("iWebPriorityRate", 0)
            cdns.add(CdnMeta(cdn, lineIdx, prio))

            val streamName = st.optString("sStreamName")
            val flvUrlRaw = st.optString("sFlvUrl").trim().trimEnd('/')
            // 虎牙部分主线路下发 `/huyalive` 防盗链路径易返回 403/404/超时，统一规范化为 `/src` 源站路径实现秒开
            val flvUrl = if (flvUrlRaw.endsWith("/huyalive", ignoreCase = true)) {
                flvUrlRaw.dropLast("/huyalive".length) + "/src"
            } else {
                flvUrlRaw
            }
            val suffix = st.optString("sFlvUrlSuffix")
            val anticode = st.optString("sFlvAntiCode")
            if (streamName.isNotBlank() && flvUrl.isNotBlank() && suffix.isNotBlank() && anticode.isNotBlank()) {
                for ((br, _) in officialQualities) {
                    val recipe = HuyaStreamRecipe(flvUrl, streamName, suffix, anticode, br)
                    if (recipe.signFresh() == null) continue
                    val sKey = if (br == 0L) "source" else "${br}k"
                    val code = "${cdn}_$sKey"
                    if (!recipeMap.containsKey(code)) {
                        recipeMap[code] = recipe
                        grouped.getOrPut(cdn) { mutableListOf() }.add(sKey to code)
                    }
                }
            }
            val hlsUrl = st.optString("sHlsUrl")
            val hlsSuffix = st.optString("sHlsUrlSuffix")
            val hlsAnti = st.optString("sHlsAntiCode")
            if (streamName.isNotBlank() && hlsUrl.isNotBlank() && hlsSuffix.isNotBlank() && hlsAnti.isNotBlank()) {
                val hlsRecipe = HuyaStreamRecipe(hlsUrl, streamName, hlsSuffix, hlsAnti, 0L)
                if (hlsRecipe.signFresh() != null) {
                    hlsFallbacks.add(hlsRecipe)
                }
            }
        }

        if (recipeMap.isEmpty()) {
            return ExtractedHuyaStreams(recipeMap, emptyList(), emptyList(), hlsFallbacks)
        }

        // 保留全部可签名 CDN：官方启用线路 (prio >= 0) 排前面，备用线路 (prio < 0) 也纳入容灾池避免单节点 404 时黑屏
        val allCdns = cdns.filter { grouped.containsKey(it.cdn) }
            .sortedWith(
                compareBy(
                    { if (it.prio >= 0) 0 else 1 },
                    { if (it.lineIdx > 0) it.lineIdx else 999 },
                    { -it.prio },
                )
            )
            .distinctBy { it.cdn }

        for (c in allCdns) {
            val bestR = recipeMap["${c.cdn}_source"] ?: grouped[c.cdn]?.firstOrNull()?.second?.let { recipeMap[it] }
            if (bestR != null) {
                recipeMap["${c.cdn}_best"] = bestR
            }
        }

        val prioOrder = allCdns.sortedWith(
            compareBy(
                { if (it.prio >= 0) 0 else 1 },
                { -it.prio },
                { if (it.lineIdx > 0) it.lineIdx else 999 },
            )
        ).mapNotNull { c ->
            val code = "${c.cdn}_best"
            if (recipeMap.containsKey(code)) code else null
        }

        val suffixLabel = LinkedHashMap<String, String>()
        val topName = officialQualities.firstOrNull()?.second.orEmpty()
        for ((br, disp) in officialQualities) {
            val sKey = if (br == 0L) "source" else "${br}k"
            suffixLabel.putIfAbsent(sKey, disp)
        }
        val bestLabel = if (topName.isNotBlank()) "自动最优（$topName）" else "自动最优"

        val lines = allCdns.mapIndexed { idx, c ->
            val qList = mutableListOf<QualityOption>()
            val lineBestCode = "${c.cdn}_best"
            if (recipeMap.containsKey(lineBestCode)) {
                qList.add(QualityOption(lineBestCode, bestLabel, false, tier = "best"))
            }
            for ((sKey, code) in grouped[c.cdn].orEmpty()) {
                qList.add(QualityOption(code, suffixLabel[sKey] ?: sKey, false, tier = sKey))
            }
            StreamLineGroup(
                id = c.cdn,
                name = if (c.lineIdx > 0) "线路${c.lineIdx}" else "线路${idx + 1}",
                qualities = qList,
            )
        }
        return ExtractedHuyaStreams(recipeMap, lines, prioOrder, hlsFallbacks)
    }

    suspend fun searchRooms(keyword: String): List<SearchRoomResult> = withContext(Dispatchers.IO) {
        val kw = keyword.trim()
        if (kw.isEmpty()) return@withContext emptyList()
        val enc = java.net.URLEncoder.encode(kw, "UTF-8")
        val url = "https://search.cdn.huya.com/?m=Search&do=getSearchContent&q=$enc&uid=0&v=4&typ=-5&livestate=0&rows=20&start=0"
        val req = Request.Builder()
            .url(url)
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .header("Referer", "https://www.huya.com/")
            .build()
        val body = HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
        val responseObj = JSONObject(body).optJSONObject("response") ?: return@withContext emptyList()

        val byId = LinkedHashMap<String, SearchRoomResult>()

        val liveDocs = responseObj.optJSONObject("3")?.optJSONArray("docs")
        if (liveDocs != null) {
            for (i in 0 until liveDocs.length()) {
                val d = liveDocs.optJSONObject(i) ?: continue
                val rid = d.optString("room_id").trim().ifEmpty { d.optLong("room_id", 0L).takeIf { it > 0 }?.toString().orEmpty() }
                if (rid.isEmpty() || rid == "0") continue
                val streamer = d.optString("game_nick").trim().ifEmpty { "虎牙主播" }
                val title = d.optString("game_roomName").trim().ifEmpty { d.optString("game_introduction").trim() }
                val avatar = HttpHelper.fixUrl(d.optString("game_avatarUrl180").ifBlank { d.optString("game_avatarUrl52") })
                val cover = HttpHelper.fixUrl(d.optString("game_screenshot"))
                val cat = d.optString("game_name").trim()
                val viewers = maxOf(d.optLong("game_total_count", 0L), d.optLong("game_activityCount", 0L))
                byId[rid] = SearchRoomResult(
                    platform = Platform.HUYA,
                    roomId = rid,
                    streamer = streamer,
                    title = title,
                    avatar = avatar,
                    cover = cover,
                    category = cat,
                    isLive = true,
                    viewerCount = viewers,
                )
            }
        }

        val anchorDocs = responseObj.optJSONObject("1")?.optJSONArray("docs")
        if (anchorDocs != null) {
            for (i in 0 until anchorDocs.length()) {
                val d = anchorDocs.optJSONObject(i) ?: continue
                val rid = d.optString("room_id").trim().ifEmpty { d.optLong("room_id", 0L).takeIf { it > 0 }?.toString().orEmpty() }
                if (rid.isEmpty() || rid == "0") continue
                val isLive = d.optBoolean("gameLiveOn", false)
                val streamer = d.optString("game_nick").trim().ifEmpty { "虎牙主播" }
                val title = d.optString("live_intro").trim().ifEmpty { d.optString("recommended_text").trim() }
                val avatar = HttpHelper.fixUrl(d.optString("game_avatarUrl180").ifBlank { d.optString("game_avatarUrl52") })
                val cat = d.optString("game_name").trim().ifEmpty { d.optString("rec_game_name").trim() }
                val viewers = d.optLong("game_activityCount", 0L)
                val existing = byId[rid]
                if (existing != null) {
                    byId[rid] = existing.copy(
                        avatar = existing.avatar.ifBlank { avatar },
                        title = existing.title.ifBlank { title },
                        isLive = existing.isLive || isLive,
                        viewerCount = maxOf(existing.viewerCount, viewers),
                    )
                } else {
                    byId[rid] = SearchRoomResult(
                        platform = Platform.HUYA,
                        roomId = rid,
                        streamer = streamer,
                        title = title,
                        avatar = avatar,
                        cover = "",
                        category = cat,
                        isLive = isLive,
                        viewerCount = viewers,
                    )
                }
            }
        }

        byId.values
            .sortedWith(compareByDescending<SearchRoomResult> { it.isLive }.thenByDescending { it.viewerCount })
            .take(20)
    }
}
