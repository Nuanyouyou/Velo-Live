package com.velo.live.data.platform

import com.velo.live.data.model.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.FormBody
import okhttp3.Request
import org.json.JSONObject

object DouyuRepository {
    private const val DEFAULT_DID = "10000000000000000000000000001501"
    private val reRidQuery = Regex("""[?&]rid=(\d+)""", RegexOption.IGNORE_CASE)
    private val reRoomUrl = Regex("""(?:www\.|m\.)?douyu\.com/(?:topic/)?([^/?#\s]+)""", RegexOption.IGNORE_CASE)
    private val reHtmlRid = Regex("""(?:\${'$'}ROOM\.room_id\s*=|"room_id"\s*:|"rid"\s*:)\s*"?(\d{2,12})"?""")

    fun normalizeRoom(rawInput: String): String {
        val text = rawInput.trim()
        if (text.isEmpty()) return "6979222"
        reRidQuery.find(text)?.let { return it.groupValues[1] }
        reRoomUrl.find(text)?.let { return it.groupValues[1] }
        return text.trim('/', ' ')
    }

    private fun extractDid(cookie: String): String {
        for (part in cookie.split(';')) {
            val idx = part.indexOf('=')
            if (idx > 0) {
                val k = part.substring(0, idx).trim()
                val v = part.substring(idx + 1).trim()
                if ((k.equals("dy_did", true) || k.equals("acf_did", true)) && v.isNotEmpty()) {
                    return v
                }
            }
        }
        return DEFAULT_DID
    }

    suspend fun fetchCategories(): List<CategoryGroup> = withContext(Dispatchers.IO) {
        val hotItems = mutableListOf(CategoryItem("0", "全部热门", "热门精选"))
        runCatching {
            val req = Request.Builder()
                .url("https://m.douyu.com/api/cate/list")
                .header("User-Agent", HttpHelper.DESKTOP_UA)
                .header("Referer", "https://www.douyu.com/")
                .build()
            val body = HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
            val cate2 = JSONObject(body).optJSONObject("data")?.optJSONArray("cate2Info")
            val preferred = listOf(
                "英雄联盟", "CS2", "CS:GO", "王者荣耀", "无畏契约",
                "DOTA2", "绝地求生", "和平精英", "炉石传说", "穿越火线",
                "永劫无间", "一起看", "主机游戏", "户外", "颜值", "二次元"
            )
            if (cate2 != null) {
                val map = HashMap<String, String>()
                for (i in 0 until cate2.length()) {
                    val o = cate2.optJSONObject(i) ?: continue
                    val name = o.optString("cate2Name")
                    val id = o.optLong("cate2Id", 0L)
                    if (id > 0 && name.isNotBlank()) map[name] = id.toString()
                }
                for (target in preferred) {
                    val cid = map[target] ?: continue
                    hotItems.add(CategoryItem(cid, target, "热门精选"))
                }
            }
        }
        listOf(CategoryGroup("hot", "热门精选", hotItems))
    }

    suspend fun fetchDiscoverRooms(categoryId: String, page: Int): DiscoverPage = withContext(Dispatchers.IO) {
        val p = page.coerceAtLeast(1)
        val key = categoryId.trim().ifEmpty { "0" }
        val url = if (key == "0") {
            "https://www.douyu.com/japi/weblist/apinc/allpage/6/$p"
        } else {
            "https://www.douyu.com/gapi/rkc/directory/mixList/2_$key/$p"
        }
        val req = Request.Builder()
            .url(url)
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .header("Referer", "https://www.douyu.com/directory/all")
            .build()
        val body = HttpHelper.client.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) throw IllegalStateException("斗鱼接口响应异常 (${resp.code})")
            resp.body?.string().orEmpty()
        }
        val data = JSONObject(body).optJSONObject("data") ?: JSONObject()
        val totalPages = data.optInt("pgcnt", 1).coerceAtLeast(1)
        val rl = data.optJSONArray("rl")
        val seen = HashSet<String>()
        val rooms = mutableListOf<DiscoverRoom>()
        if (rl != null) {
            for (i in 0 until rl.length()) {
                val item = rl.optJSONObject(i) ?: continue
                if (item.has("type") && item.optInt("type", 1) != 1) continue
                val rid = item.optLong("rid", 0L)
                if (rid <= 0L) continue
                val roomId = rid.toString()
                if (!seen.add(roomId)) continue
                val avRaw = item.optString("av")
                val avatar = when {
                    avRaw.startsWith("http") || avRaw.startsWith("//") -> HttpHelper.fixUrl(avRaw)
                    avRaw.isNotBlank() -> "https://apic.douyucdn.cn/upload/${avRaw}_middle.jpg"
                    else -> ""
                }
                val cover = HttpHelper.fixUrl(item.optString("rs16").ifBlank { item.optString("rs1") })
                rooms.add(
                    DiscoverRoom(
                        platform = Platform.DOUYU,
                        roomId = roomId,
                        title = item.optString("rn").ifBlank { "斗鱼直播间 $roomId" },
                        streamer = item.optString("nn").ifBlank { "斗鱼主播 $roomId" },
                        avatar = avatar,
                        cover = cover,
                        category = item.optString("c2name"),
                        viewerCount = item.optLong("ol", 0L),
                    )
                )
            }
        }
        DiscoverPage(rooms, p, totalPages)
    }

    suspend fun fetchRoomInfo(rawInput: String): RoomInfo = withContext(Dispatchers.IO) {
        val raw = normalizeRoom(rawInput)
        var info: RoomInfo? = if (raw.all { it.isDigit() }) tryFetchBetard(raw) else null
        if (info == null) {
            val realRid = resolveRealRidFromPage(raw)
            if (realRid != null) {
                info = tryFetchBetard(realRid) ?: tryFetchOpenApi(realRid)
            }
        }
        if (info == null) {
            info = tryFetchOpenApi(raw)
        }
        info ?: throw IllegalStateException("未找到斗鱼房间 $raw，请检查房间号是否正确")
    }

    private fun tryFetchBetard(rid: String): RoomInfo? = runCatching {
        val req = Request.Builder()
            .url("https://www.douyu.com/betard/$rid")
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .header("Referer", "https://www.douyu.com/$rid")
            .build()
        val body = HttpHelper.client.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) return null
            resp.body?.string().orEmpty().trimStart()
        }
        if (!body.startsWith("{")) return null
        val room = JSONObject(body).optJSONObject("room") ?: return null
        val realRid = room.optLong("room_id", 0L).let { if (it > 0) it.toString() else rid }
        val avObj = room.optJSONObject("avatar")
        val avatar = HttpHelper.fixUrl(avObj?.optString("middle").orEmpty().ifBlank { avObj?.optString("big").orEmpty() })
        RoomInfo(
            platform = Platform.DOUYU,
            roomId = realRid,
            title = room.optString("room_name").ifBlank { "斗鱼直播间 $realRid" },
            streamer = room.optString("nickname").ifBlank { "斗鱼主播 $realRid" },
            avatar = avatar,
            cover = HttpHelper.fixUrl(room.optString("room_pic")),
            category = room.optString("cate_name"),
            isLive = room.optInt("show_status", 0) == 1,
            viewerCount = room.optJSONObject("room_biz_all")?.optLong("hot", 0L)
                ?: room.optLong("online", 0L),
        )
    }.getOrNull()

    private fun tryFetchOpenApi(rid: String): RoomInfo? = runCatching {
        val req = Request.Builder()
            .url("https://open.douyucdn.cn/api/RoomApi/room/$rid")
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .build()
        val body = HttpHelper.client.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) return null
            resp.body?.string().orEmpty()
        }
        val json = JSONObject(body)
        if (json.optInt("error", -1) != 0) return null
        val d = json.optJSONObject("data") ?: return null
        val realRid = d.optString("room_id").ifBlank { rid }
        RoomInfo(
            platform = Platform.DOUYU,
            roomId = realRid,
            title = d.optString("room_name").ifBlank { "斗鱼直播间 $realRid" },
            streamer = d.optString("owner_name").ifBlank { "斗鱼主播 $realRid" },
            avatar = HttpHelper.fixUrl(d.optString("avatar")),
            cover = HttpHelper.fixUrl(d.optString("room_thumb")),
            category = d.optString("cate_name"),
            isLive = d.optString("room_status") == "1",
            viewerCount = d.optLong("hn", d.optLong("online", 0L)),
        )
    }.getOrNull()

    private fun resolveRealRidFromPage(room: String): String? {
        for (url in listOf("https://m.douyu.com/$room", "https://www.douyu.com/$room")) {
            val html = runCatching {
                val req = Request.Builder()
                    .url(url)
                    .header("User-Agent", HttpHelper.DESKTOP_UA)
                    .header("Referer", "https://www.douyu.com/")
                    .build()
                HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
            }.getOrNull().orEmpty()
            val m = reHtmlRid.find(html)
            if (m != null) return m.groupValues[1]
        }
        return null
    }

    private fun requestH5Play(rid: String, cdn: String, rate: Long, userCookie: String): JSONObject {
        val did = extractDid(userCookie)
        val encReqBuilder = Request.Builder()
            .url("https://www.douyu.com/wgapi/livenc/liveweb/websec/getEncryption?did=$did")
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .header("Referer", "https://www.douyu.com/")
        if (userCookie.isNotBlank()) encReqBuilder.header("Cookie", userCookie.trim())

        val ts = System.currentTimeMillis() / 1000L
        val encBody = HttpHelper.client.newCall(encReqBuilder.build()).execute().use { it.body?.string().orEmpty() }
        val encJson = JSONObject(encBody)
        val encErr = encJson.optInt("error", -1)
        if (encErr != 0) {
            val msg = encJson.optString("msg")
            throw IllegalStateException("斗鱼签名接口返回错误 ($encErr): $msg")
        }
        val encData = encJson.optJSONObject("data") ?: throw IllegalStateException("斗鱼签名数据为空")
        val key = encData.optString("key")
        var f = encData.optString("rand_str")
        val encTime = encData.optInt("enc_time", 0).coerceIn(0, 4096)
        repeat(encTime) {
            f = HttpHelper.md5Hex("$f$key")
        }
        val isSpecial = encData.optInt("is_special", 0)
        val suffix = if (isSpecial == 1) "" else "$rid$ts"
        val auth = HttpHelper.md5Hex("$f$key$suffix")

        val form = FormBody.Builder()
            .add("enc_data", encData.optString("enc_data"))
            .add("tt", ts.toString())
            .add("did", did)
            .add("auth", auth)
            .add("cdn", cdn)
            .add("rate", rate.toString())
            .add("hevc", "0")
            .add("fa", "0")
            .add("iar", "0")
            .add("ive", "0")
            .build()

        val playReqBuilder = Request.Builder()
            .url("https://www.douyu.com/lapi/live/getH5PlayV1/$rid")
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .header("Referer", "https://www.douyu.com/$rid")
            .header("Origin", "https://www.douyu.com")
            .header("Cookie", if (userCookie.isNotBlank()) userCookie.trim() else "dy_did=$did; acf_did=$did")
            .post(form)

        val playBody = HttpHelper.client.newCall(playReqBuilder.build()).execute().use { it.body?.string().orEmpty() }
        val playJson = JSONObject(playBody)
        val errCode = playJson.optInt("error", -1)
        if (errCode != 0) {
            throw IllegalStateException(playJson.optString("msg").ifBlank { "斗鱼拉流失败 ($errCode)" })
        }
        return playJson.optJSONObject("data") ?: throw IllegalStateException("斗鱼直播间当前无可用流")
    }

    suspend fun resolveStream(
        rawInput: String,
        quality: String = "best",
        userCookie: String = "",
    ): ResolvedStream = withContext(Dispatchers.IO) {
        val info = fetchRoomInfo(rawInput)
        if (!info.isLive) {
            throw IllegalStateException("斗鱼房间 ${info.roomId} (${info.streamer}) 当前未开播")
        }
        val (reqCdn, reqRate) = parseQualitySelector(quality)
        var cookieExpired = false
        val playData = try {
            requestH5Play(info.roomId, reqCdn, reqRate, userCookie)
        } catch (e: Exception) {
            if (userCookie.isNotBlank()) {
                cookieExpired = true
                requestH5Play(info.roomId, reqCdn, reqRate, "")
            } else {
                throw e
            }
        }

        val rtmpUrl = playData.optString("rtmp_url").trimEnd('/')
        val rtmpLive = playData.optString("rtmp_live").trimStart('/')
        if (rtmpUrl.isBlank() || rtmpLive.isBlank()) {
            throw IllegalStateException("未获取到斗鱼 FLV 直播流地址")
        }
        val streamUrl = "$rtmpUrl/$rtmpLive"

        val actualCdn = playData.optString("rtmp_cdn")
        val actualRate = playData.optLong("rate", 0L)
        val hasValidCookie = userCookie.isNotBlank() && !cookieExpired

        val cdns = mutableListOf<Triple<String, String, Int>>()
        val seenCdn = HashSet<String>()
        val cdnArr = playData.optJSONArray("cdnsWithName")
        if (cdnArr != null) {
            for (i in 0 until cdnArr.length()) {
                val o = cdnArr.optJSONObject(i) ?: continue
                val c = o.optString("cdn")
                val n = o.optString("name").ifBlank { "线路 ${cdns.size + 1}" }
                val w = o.optInt("re-weight", 0)
                if (c.isNotBlank() && seenCdn.add(c)) cdns.add(Triple(c, n, w))
            }
        }
        cdns.sortByDescending { it.third }
        if (cdns.isEmpty()) cdns.add(Triple(actualCdn.ifBlank { "default" }, "主线路", 0))

        val rates = mutableListOf<Pair<Long, String>>()
        val seenRate = HashSet<Long>()
        val rateArr = playData.optJSONArray("multirates")
        if (rateArr != null) {
            for (i in 0 until rateArr.length()) {
                val o = rateArr.optJSONObject(i) ?: continue
                val r = o.optLong("rate", 0L)
                val n = o.optString("name")
                if (n.isNotBlank() && seenRate.add(r)) rates.add(r to n)
            }
        }
        if (rates.isEmpty()) rates.add(actualRate to "原画")

        val rate0Downgraded = actualRate != 0L && rates.any { it.first == 0L } && (!hasValidCookie || reqRate == 0L)
        val lineGroups = cdns.map { (cdnCode, lineName, _) ->
            StreamLineGroup(
                id = cdnCode,
                name = lineName,
                qualities = rates.map { (rVal, rName) ->
                    val needAuth = rVal == 0L && rate0Downgraded
                    QualityOption(
                        code = "cdn:$cdnCode:rate:$rVal",
                        label = if (needAuth) "$rName · 需Cookie" else rName,
                        requiresAuth = needAuth,
                        tier = "rate:$rVal",
                    )
                }
            )
        }
        val resolvedCdn = cdns.firstOrNull { it.first == actualCdn }?.first ?: cdns.first().first
        val resolvedRate = rates.firstOrNull { it.first == actualRate }?.first ?: rates.first().first

        ResolvedStream(
            info = info,
            streamUrl = streamUrl,
            headers = mapOf(
                "User-Agent" to HttpHelper.DESKTOP_UA,
                "Referer" to "https://www.douyu.com/${info.roomId}",
            ),
            chosenQuality = "cdn:$resolvedCdn:rate:$resolvedRate",
            streamLines = lineGroups,
            warning = if (cookieExpired) "斗鱼 Cookie 已过期，已自动切换免登录播放；可在设置中更新 Cookie 解锁原画 1080P60" else null,
        )
    }

    private fun parseQualitySelector(quality: String): Pair<String, Long> {
        val q = quality.trim()
        if (q.startsWith("cdn:")) {
            val rest = q.removePrefix("cdn:")
            val idx = rest.indexOf(":rate:")
            if (idx > 0) {
                val cdn = rest.substring(0, idx).let { if (it == "default") "" else it }
                val rate = rest.substring(idx + 6).toLongOrNull() ?: 0L
                return cdn to rate
            }
        }
        return "" to 0L
    }

    private fun parseHot(raw: Any?): Long {
        if (raw is Number) return raw.toLong()
        val s = raw?.toString()?.trim().orEmpty()
        if (s.isEmpty()) return 0L
        return when {
            s.endsWith("万") -> ((s.dropLast(1).trim().toDoubleOrNull() ?: 0.0) * 10_000.0).toLong()
            s.endsWith("亿") -> ((s.dropLast(1).trim().toDoubleOrNull() ?: 0.0) * 100_000_000.0).toLong()
            else -> s.toLongOrNull() ?: 0L
        }
    }

    suspend fun searchRooms(keyword: String): List<SearchRoomResult> = withContext(Dispatchers.IO) {
        val kw = keyword.trim()
        if (kw.isEmpty()) return@withContext emptyList()
        val enc = java.net.URLEncoder.encode(kw, "UTF-8")
        val byId = LinkedHashMap<String, SearchRoomResult>()

        runCatching {
            val req = Request.Builder()
                .url("https://www.douyu.com/japi/search/api/searchShow?kw=$enc&page=1&pageSize=20")
                .header("User-Agent", HttpHelper.DESKTOP_UA)
                .header("Referer", "https://www.douyu.com/")
                .build()
            val body = HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
            val arr = JSONObject(body).optJSONObject("data")?.optJSONArray("relateShow")
            if (arr != null) {
                for (i in 0 until arr.length()) {
                    val item = arr.optJSONObject(i) ?: continue
                    val rid = item.optString("rid").trim().ifEmpty { item.optLong("rid", 0L).takeIf { it > 0 }?.toString().orEmpty() }
                    if (rid.isEmpty() || rid == "0") continue
                    byId[rid] = SearchRoomResult(
                        platform = Platform.DOUYU,
                        roomId = rid,
                        streamer = item.optString("nickName").trim().ifEmpty { "斗鱼主播" },
                        title = item.optString("roomName").trim(),
                        avatar = HttpHelper.fixUrl(item.optString("avatar")),
                        cover = HttpHelper.fixUrl(item.optString("roomSrc")),
                        category = item.optString("cateName").trim(),
                        isLive = item.optInt("isLive", 0) == 1,
                        viewerCount = parseHot(item.opt("hot")),
                    )
                }
            }
        }

        runCatching {
            val req = Request.Builder()
                .url("https://www.douyu.com/japi/search/api/searchUser?kw=$enc&page=1&pageSize=12&filterType=0")
                .header("User-Agent", HttpHelper.DESKTOP_UA)
                .header("Referer", "https://www.douyu.com/")
                .build()
            val body = HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
            val arr = JSONObject(body).optJSONObject("data")?.optJSONArray("relateUser")
            if (arr != null) {
                for (i in 0 until arr.length()) {
                    val anchor = arr.optJSONObject(i)?.optJSONObject("anchorInfo") ?: continue
                    val rid = anchor.optString("rid").trim().ifEmpty { anchor.optLong("rid", 0L).takeIf { it > 0 }?.toString().orEmpty() }
                    if (rid.isEmpty() || rid == "0") continue
                    val isLive = anchor.optInt("isLive", 0) == 1
                    val avatar = HttpHelper.fixUrl(anchor.optString("avatar"))
                    val title = anchor.optString("roomName").trim().ifEmpty { anchor.optString("description").trim() }
                    val viewers = parseHot(anchor.opt("hot"))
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
                            platform = Platform.DOUYU,
                            roomId = rid,
                            streamer = anchor.optString("nickName").trim().ifEmpty { "斗鱼主播" },
                            title = title,
                            avatar = avatar,
                            cover = "",
                            category = anchor.optString("cateName").trim(),
                            isLive = isLive,
                            viewerCount = viewers,
                        )
                    }
                }
            }
        }

        byId.values
            .sortedWith(compareByDescending<SearchRoomResult> { it.isLive }.thenByDescending { it.viewerCount })
            .take(20)
    }
}
