package com.velo.live.data.platform

import com.velo.live.data.model.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.Request
import org.json.JSONObject

import java.net.URLDecoder
import java.net.URLEncoder

data class BiliDanmuAuth(
    val uid: Long,
    val buvid3: String,
    val token: String,
    val wsUrls: List<String>,
)

data class BiliQrSession(
    val qrcodeKey: String,
    val url: String,
)

data class BiliLoginUser(
    val loggedIn: Boolean,
    val uname: String = "",
    val face: String = "",
    val mid: Long = 0L,
)

data class BiliQrPollResult(
    val status: String, // "waiting" | "scanned" | "expired" | "confirmed"
    val message: String,
    val cookie: String? = null,
    val user: BiliLoginUser? = null,
)

object BilibiliRepository {
    private val reRoomUrl = Regex("""live\.bilibili\.com/(?:blanc/|h5/)?(\d+)""", RegexOption.IGNORE_CASE)
    private val MIXIN_KEY_ENC_TAB = intArrayOf(
        46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
        28, 14, 39, 12, 38, 41, 13, 37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25,
        54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
    )

    @Volatile
    private var cachedBuvid3: String = ""
    @Volatile
    private var cachedBuvid4: String = ""
    @Volatile
    private var cachedMixinKey: String = ""
    @Volatile
    private var cachedAuthAtMs: Long = 0L

    fun normalizeRoom(rawInput: String): String {
        val text = rawInput.trim()
        if (text.isEmpty()) return "6"
        return reRoomUrl.find(text)?.groupValues?.get(1) ?: text.trim('/', ' ')
    }

    private fun ensureBuvid() {
        val now = System.currentTimeMillis()
        if (cachedBuvid3.isNotEmpty() && cachedMixinKey.isNotEmpty() && now - cachedAuthAtMs < 3_000_000L) return
        if (cachedBuvid3.isEmpty()) {
            runCatching {
                val req = Request.Builder()
                    .url("https://api.bilibili.com/x/frontend/finger/spi")
                    .header("User-Agent", HttpHelper.DESKTOP_UA)
                    .header("Referer", "https://live.bilibili.com/")
                    .build()
                val body = HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
                val d = JSONObject(body).optJSONObject("data")
                cachedBuvid3 = d?.optString("b_3").orEmpty()
                cachedBuvid4 = d?.optString("b_4").orEmpty()
            }
        }
        runCatching {
            val cookie = buildString {
                if (cachedBuvid3.isNotEmpty()) append("buvid3=$cachedBuvid3")
                if (cachedBuvid4.isNotEmpty()) {
                    if (isNotEmpty()) append("; ")
                    append("buvid4=$cachedBuvid4")
                }
            }
            val req = Request.Builder()
                .url("https://api.bilibili.com/x/web-interface/nav")
                .header("User-Agent", HttpHelper.DESKTOP_UA)
                .header("Referer", "https://live.bilibili.com/")
                .apply { if (cookie.isNotEmpty()) header("Cookie", cookie) }
                .build()
            val body = HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
            val wbi = JSONObject(body).optJSONObject("data")?.optJSONObject("wbi_img")
            if (wbi != null) {
                val imgKey = wbi.optString("img_url").substringAfterLast('/').substringBefore('.')
                val subKey = wbi.optString("sub_url").substringAfterLast('/').substringBefore('.')
                val raw = imgKey + subKey
                if (raw.length >= 64) {
                    val sb = StringBuilder(32)
                    for (i in 0 until 32) {
                        sb.append(raw[MIXIN_KEY_ENC_TAB[i]])
                    }
                    cachedMixinKey = sb.toString()
                    cachedAuthAtMs = now
                }
            }
        }
    }

    private fun extractDedeUid(userCookie: String): Long {
        for (seg in userCookie.split(';')) {
            val idx = seg.indexOf('=')
            if (idx > 0) {
                val k = seg.substring(0, idx).trim()
                val v = seg.substring(idx + 1).trim()
                if (k.equals("DedeUserID", ignoreCase = true)) {
                    v.toLongOrNull()?.let { if (it > 0L) return it }
                }
            }
        }
        return 0L
    }

    private fun signWbiQuery(params: List<Pair<String, String>>, mixinKey: String): String {
        val wts = (System.currentTimeMillis() / 1000L).toString()
        val all = (params + ("wts" to wts)).sortedBy { it.first }
        val encoded = all.joinToString("&") { (k, v) ->
            val cleanV = v.filterNot { it in "!'()*" }
            "${URLEncoder.encode(k, "UTF-8").replace("+", "%20")}=${URLEncoder.encode(cleanV, "UTF-8").replace("+", "%20")}"
        }
        val wRid = HttpHelper.md5Hex(encoded + mixinKey)
        return "$encoded&w_rid=$wRid"
    }

    suspend fun fetchDanmuInfo(roomId: String, userCookie: String = ""): BiliDanmuAuth = withContext(Dispatchers.IO) {
        val cookie = mergeCookie(userCookie)
        val uid = extractDedeUid(userCookie)
        val wsUrls = mutableListOf<String>()
        var token = ""

        if (cachedMixinKey.isNotEmpty()) {
            runCatching {
                val qs = signWbiQuery(listOf("id" to roomId, "type" to "0"), cachedMixinKey)
                val req = Request.Builder()
                    .url("https://api.live.bilibili.com/xlive/web-room/v1/index/getDanmuInfo?$qs")
                    .header("User-Agent", HttpHelper.DESKTOP_UA)
                    .header("Referer", "https://live.bilibili.com/$roomId")
                    .header("Cookie", cookie)
                    .build()
                val body = HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
                val data = JSONObject(body).optJSONObject("data")
                if (data != null) {
                    token = data.optString("token")
                    val hosts = data.optJSONArray("host_list")
                    if (hosts != null) {
                        for (i in 0 until hosts.length()) {
                            val h = hosts.optJSONObject(i) ?: continue
                            val host = h.optString("host")
                            val port = h.optInt("wss_port", 443).let { if (it > 0) it else 443 }
                            if (host.isNotBlank()) {
                                wsUrls.add("wss://$host:$port/sub")
                            }
                        }
                    }
                }
            }
        }
        if (wsUrls.isEmpty()) {
            wsUrls.add("wss://broadcastlv.chat.bilibili.com:443/sub")
        }
        BiliDanmuAuth(uid = uid, buvid3 = cachedBuvid3, token = token, wsUrls = wsUrls)
    }

    private fun mergeCookie(userCookie: String): String {
        ensureBuvid()
        val u = userCookie.trim().let {
            if (it.isNotEmpty() && !it.contains('=')) "SESSDATA=$it" else it
        }
        val parts = mutableListOf<String>()
        if (cachedBuvid3.isNotEmpty() && !u.contains("buvid3=")) parts.add("buvid3=$cachedBuvid3")
        if (cachedBuvid4.isNotEmpty() && !u.contains("buvid4=")) parts.add("buvid4=$cachedBuvid4")
        if (u.isNotEmpty()) parts.add(u)
        return parts.joinToString("; ")
    }

    suspend fun fetchCategories(): List<CategoryGroup> = withContext(Dispatchers.IO) {
        val hotItems = mutableListOf(CategoryItem("0:0", "全部热门", "热门精选"))
        runCatching {
            val req = Request.Builder()
                .url("https://api.live.bilibili.com/xlive/web-interface/v1/index/getWebAreaList?source_id=2")
                .header("User-Agent", HttpHelper.DESKTOP_UA)
                .header("Referer", "https://live.bilibili.com/")
                .build()
            val body = HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
            val parents = JSONObject(body).optJSONObject("data")?.optJSONArray("data")
            val allSubs = HashMap<String, String>()
            if (parents != null) {
                for (i in 0 until parents.length()) {
                    val p = parents.optJSONObject(i) ?: continue
                    val pid = p.optLong("id", 0L)
                    val list = p.optJSONArray("list") ?: continue
                    for (j in 0 until list.length()) {
                        val sub = list.optJSONObject(j) ?: continue
                        val aid = sub.optString("id")
                        val name = sub.optString("name")
                        if (pid > 0 && aid.isNotBlank() && name.isNotBlank()) {
                            allSubs.putIfAbsent(name, "$pid:$aid")
                        }
                    }
                }
            }
            val preferred = listOf(
                "英雄联盟", "CS2", "无畏契约", "王者荣耀", "虚拟日常",
                "虚拟Gamer", "主机游戏", "原神", "绝地求生", "DOTA2", "聊天电台", "颜值"
            )
            for (target in preferred) {
                val cid = allSubs[target] ?: continue
                hotItems.add(CategoryItem(cid, target, "热门精选"))
            }
        }
        listOf(CategoryGroup("hot", "热门精选", hotItems))
    }

    suspend fun fetchDiscoverRooms(categoryId: String, page: Int): DiscoverPage = withContext(Dispatchers.IO) {
        val p = page.coerceAtLeast(1)
        val key = categoryId.trim().let { if (it.isEmpty() || it == "0") "0:0" else it }
        val parts = key.split(':')
        val pid = parts.getOrNull(0)?.toLongOrNull() ?: 0L
        val aid = parts.getOrNull(1)?.toLongOrNull() ?: 0L
        val cookie = mergeCookie("")
        val url = "https://api.live.bilibili.com/room/v3/area/getRoomList?platform=web&parent_area_id=$pid&cate_id=0&area_id=$aid&sort_type=online&page=$p&page_size=30&tag_version=1"
        val req = Request.Builder()
            .url(url)
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .header("Referer", "https://live.bilibili.com/")
            .header("Cookie", cookie)
            .build()
        val body = HttpHelper.client.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) throw IllegalStateException("B站接口响应异常 (${resp.code})")
            resp.body?.string().orEmpty()
        }
        val json = JSONObject(body)
        if (json.optInt("code", -1) != 0) {
            throw IllegalStateException("B站直播列表接口异常 (${json.optInt("code")})")
        }
        val data = json.optJSONObject("data") ?: JSONObject()
        val list = data.optJSONArray("list")
        val count = data.optLong("count", 0L)
        val totalPages = if (count > 0) ((count + 29) / 30).toInt().coerceIn(1, 50) else p + 1
        val seen = HashSet<String>()
        val rooms = mutableListOf<DiscoverRoom>()
        if (list != null) {
            for (i in 0 until list.length()) {
                val item = list.optJSONObject(i) ?: continue
                val rid = item.optLong("roomid", 0L)
                if (rid <= 0L) continue
                val roomId = rid.toString()
                if (!seen.add(roomId)) continue
                val cover = HttpHelper.fixUrl(
                    item.optString("user_cover").ifBlank { item.optString("cover").ifBlank { item.optString("system_cover") } }
                )
                rooms.add(
                    DiscoverRoom(
                        platform = Platform.BILIBILI,
                        roomId = roomId,
                        title = item.optString("title").ifBlank { "B站直播间 $roomId" },
                        streamer = item.optString("uname").ifBlank { "B站主播 $roomId" },
                        avatar = HttpHelper.fixUrl(item.optString("face")),
                        cover = cover,
                        category = item.optString("area_name"),
                        viewerCount = item.optLong("online", 0L),
                    )
                )
            }
        }
        DiscoverPage(rooms, p, totalPages)
    }

    suspend fun fetchRoomInfo(rawInput: String, userCookie: String = ""): RoomInfo = withContext(Dispatchers.IO) {
        val raw = normalizeRoom(rawInput)
        val cookie = mergeCookie(userCookie)
        val req = Request.Builder()
            .url("https://api.live.bilibili.com/room/v1/Room/get_info?room_id=$raw")
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .header("Referer", "https://live.bilibili.com/")
            .header("Cookie", cookie)
            .build()
        val body = HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
        val json = JSONObject(body)
        if (json.optInt("code", -1) != 0) {
            throw IllegalStateException("未找到 B站直播间 $raw")
        }
        val d = json.optJSONObject("data") ?: throw IllegalStateException("未找到 B站直播间 $raw")
        val realRid = d.optLong("room_id", 0L).let { if (it > 0) it.toString() else raw }
        val uid = d.optLong("uid", 0L)
        var streamer = "B站主播 $realRid"
        var avatar = ""
        if (uid > 0) {
            runCatching {
                val uReq = Request.Builder()
                    .url("https://api.live.bilibili.com/live_user/v1/Master/info?uid=$uid")
                    .header("User-Agent", HttpHelper.DESKTOP_UA)
                    .header("Referer", "https://live.bilibili.com/")
                    .header("Cookie", cookie)
                    .build()
                val uBody = HttpHelper.client.newCall(uReq).execute().use { it.body?.string().orEmpty() }
                val infoObj = JSONObject(uBody).optJSONObject("data")?.optJSONObject("info")
                val uname = infoObj?.optString("uname").orEmpty()
                val face = HttpHelper.fixUrl(infoObj?.optString("face"))
                if (uname.isNotBlank()) streamer = uname
                if (face.isNotBlank()) avatar = face
            }
        }
        RoomInfo(
            platform = Platform.BILIBILI,
            roomId = realRid,
            title = d.optString("title").ifBlank { "B站直播间 $realRid" },
            streamer = streamer,
            avatar = avatar,
            cover = HttpHelper.fixUrl(d.optString("keyframe").ifBlank { d.optString("user_cover") }),
            category = d.optString("area_name"),
            isLive = d.optInt("live_status", 0) == 1,
            viewerCount = d.optLong("online", 0L),
        )
    }

    suspend fun resolveStream(
        rawInput: String,
        quality: String = "best",
        userCookie: String = "",
    ): ResolvedStream = withContext(Dispatchers.IO) {
        val info = fetchRoomInfo(rawInput, userCookie)
        if (!info.isLive) {
            throw IllegalStateException("B站房间 ${info.roomId} (${info.streamer}) 当前未开播")
        }
        val cookie = mergeCookie(userCookie)
        val (reqLineIdx, reqQn) = parseQuality(quality)
        val url = "https://api.live.bilibili.com/xlive/web-room/v2/index/getRoomPlayInfo?room_id=${info.roomId}&no_playurl=0&mask=1&qn=$reqQn&platform=web&protocol=0,1&format=0,1,2&codec=0,1&dolby=5&panorama=1"
        val req = Request.Builder()
            .url(url)
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .header("Referer", "https://live.bilibili.com/${info.roomId}")
            .header("Origin", "https://live.bilibili.com")
            .header("Cookie", cookie)
            .build()
        val body = HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
        val json = JSONObject(body)
        if (json.optInt("code", -1) != 0) {
            throw IllegalStateException("获取 B站直播流失败 (${json.optInt("code")})")
        }
        val playurl = json.optJSONObject("data")?.optJSONObject("playurl_info")?.optJSONObject("playurl")
            ?: throw IllegalStateException("B站直播间当前无可用播放流")

        val qnDesc = HashMap<Long, String>()
        val descArr = playurl.optJSONArray("g_qn_desc")
        if (descArr != null) {
            for (i in 0 until descArr.length()) {
                val o = descArr.optJSONObject(i) ?: continue
                val qn = o.optLong("qn", 0L)
                if (qn <= 0L) continue
                val detail = o.optJSONObject("media_base_desc")?.optJSONObject("detail_desc")
                val dDesc = detail?.optString("desc").orEmpty()
                val label = dDesc.ifBlank { o.optString("desc").ifBlank { defaultQnLabel(qn) } }
                qnDesc[qn] = label
            }
        }

        val streams = playurl.optJSONArray("stream") ?: throw IllegalStateException("B站未返回有效播放流")
        val order = listOf(
            Triple("http_stream", "flv", "avc"),
            Triple("http_hls", "fmp4", "avc"),
            Triple("http_hls", "ts", "avc"),
            Triple("http_stream", "flv", "hevc"),
        )
        var pickedCodec: JSONObject? = null
        outer@ for ((wp, wf, wc) in order) {
            for (i in 0 until streams.length()) {
                val s = streams.optJSONObject(i) ?: continue
                if (s.optString("protocol_name") != wp) continue
                val fmts = s.optJSONArray("format") ?: continue
                for (j in 0 until fmts.length()) {
                    val f = fmts.optJSONObject(j) ?: continue
                    if (f.optString("format_name") != wf) continue
                    val codecs = f.optJSONArray("codec") ?: continue
                    for (k in 0 until codecs.length()) {
                        val c = codecs.optJSONObject(k) ?: continue
                        val uArr = c.optJSONArray("url_info")
                        if (c.optString("codec_name") == wc && uArr != null && uArr.length() > 0) {
                            pickedCodec = c
                            break@outer
                        }
                    }
                }
            }
        }
        val codec = pickedCodec ?: throw IllegalStateException("未找到兼容的 B站 FLV/HLS 直播流")
        val baseUrl = codec.optString("base_url")
        val currentQn = codec.optLong("current_qn", 250L)
        val acceptQn = mutableListOf<Long>()
        val aArr = codec.optJSONArray("accept_qn")
        if (aArr != null) {
            for (i in 0 until aArr.length()) {
                val q = aArr.optLong(i, 0L)
                if (q > 0) acceptQn.add(q)
            }
        }
        if (currentQn > 0 && !acceptQn.contains(currentQn)) acceptQn.add(currentQn)
        acceptQn.sortDescending()

        val urls = mutableListOf<String>()
        val uInfos = codec.optJSONArray("url_info")
        if (uInfos != null) {
            for (i in 0 until uInfos.length()) {
                val u = uInfos.optJSONObject(i) ?: continue
                val host = u.optString("host")
                val extra = u.optString("extra")
                if (host.isNotBlank()) urls.add("$host$baseUrl$extra")
            }
        }
        if (urls.isEmpty()) throw IllegalStateException("B站 CDN 节点为空")

        val chosenLine = reqLineIdx.coerceIn(0, urls.lastIndex)
        val hasCookie = userCookie.isNotBlank()
        val lines = (0 until minOf(urls.size, 4)).map { idx ->
            StreamLineGroup(
                id = "line_$idx",
                name = if (idx == 0) "主线" else "备线 $idx",
                qualities = acceptQn.map { qn ->
                    val needAuth = qn > currentQn && qn >= 400L && !hasCookie
                    val baseLabel = qnDesc[qn] ?: defaultQnLabel(qn)
                    QualityOption(
                        code = "line:$idx:qn:$qn",
                        label = if (needAuth) "$baseLabel · 需Cookie" else baseLabel,
                        requiresAuth = needAuth,
                        tier = "qn:$qn",
                    )
                }
            )
        }
        val actualQn = if (currentQn > 0) currentQn else acceptQn.firstOrNull() ?: 250L
        val headers = LinkedHashMap<String, String>().apply {
            put("User-Agent", HttpHelper.DESKTOP_UA)
            put("Referer", "https://live.bilibili.com/${info.roomId}")
            if (cookie.isNotEmpty()) put("Cookie", cookie)
        }
        ResolvedStream(
            info = info,
            streamUrl = urls[chosenLine],
            headers = headers,
            chosenQuality = "line:$chosenLine:qn:$actualQn",
            streamLines = lines,
        )
    }

    private fun parseQuality(quality: String): Pair<Int, Long> {
        val q = quality.trim()
        if (q.startsWith("line:")) {
            val rest = q.removePrefix("line:")
            val idx = rest.indexOf(":qn:")
            if (idx > 0) {
                return (rest.substring(0, idx).toIntOrNull() ?: 0) to
                    (rest.substring(idx + 4).toLongOrNull() ?: 10000L)
            }
        }
        return 0 to 10000L
    }

    private fun defaultQnLabel(qn: Long): String = when (qn) {
        30000L -> "杜比"
        20000L -> "4K"
        15000L -> "2K"
        10000L -> "原画"
        400L -> "蓝光"
        250L -> "超清"
        150L -> "高清"
        80L -> "流畅"
        else -> "清晰度 $qn"
    }

    // ---------- B站官方扫码登录 & 登录态验证（与 PC 端 Rust bilibili.rs 一致） ----------

    suspend fun generateQrLogin(): BiliQrSession = withContext(Dispatchers.IO) {
        val req = Request.Builder()
            .url("https://passport.bilibili.com/x/passport-login/web/qrcode/generate")
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .header("Referer", "https://www.bilibili.com/")
            .build()
        val body = HttpHelper.client.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) throw IllegalStateException("申请 B站登录二维码失败 (${resp.code})")
            resp.body?.string().orEmpty()
        }
        val json = JSONObject(body)
        if (json.optInt("code", -1) != 0) {
            throw IllegalStateException("B站二维码服务暂不可用")
        }
        val data = json.optJSONObject("data") ?: throw IllegalStateException("B站二维码数据为空")
        val url = data.optString("url").trim()
        val key = data.optString("qrcode_key").trim()
        if (url.isEmpty() || key.isEmpty()) {
            throw IllegalStateException("未获取到有效的 B站登录二维码参数")
        }
        BiliQrSession(qrcodeKey = key, url = url)
    }

    suspend fun fetchLoginUser(userCookie: String): BiliLoginUser = withContext(Dispatchers.IO) {
        val trimmed = userCookie.trim()
        if (trimmed.isEmpty()) return@withContext BiliLoginUser(loggedIn = false)
        val cookie = mergeCookie(trimmed)
        runCatching {
            val req = Request.Builder()
                .url("https://api.bilibili.com/x/web-interface/nav")
                .header("User-Agent", HttpHelper.DESKTOP_UA)
                .header("Referer", "https://live.bilibili.com/")
                .header("Cookie", cookie)
                .build()
            val body = HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
            val d = JSONObject(body).optJSONObject("data")
            if (d != null && d.optBoolean("isLogin", false)) {
                return@withContext BiliLoginUser(
                    loggedIn = true,
                    uname = d.optString("uname"),
                    face = HttpHelper.fixUrl(d.optString("face")),
                    mid = d.optLong("mid", 0L),
                )
            }
        }
        BiliLoginUser(loggedIn = false)
    }

    suspend fun pollQrLogin(qrcodeKey: String): BiliQrPollResult = withContext(Dispatchers.IO) {
        val encodedKey = URLEncoder.encode(qrcodeKey, "UTF-8")
        val req = Request.Builder()
            .url("https://passport.bilibili.com/x/passport-login/web/qrcode/poll?qrcode_key=$encodedKey")
            .header("User-Agent", HttpHelper.DESKTOP_UA)
            .header("Referer", "https://www.bilibili.com/")
            .build()

        val cookieMap = LinkedHashMap<String, String>()
        val wantedKeys = setOf("SESSDATA", "bili_jct", "DedeUserID", "DedeUserID__ckMd5", "sid")

        val body = HttpHelper.client.newCall(req).execute().use { resp ->
            for (raw in resp.headers("Set-Cookie")) {
                val firstPair = raw.substringBefore(';').trim()
                val eq = firstPair.indexOf('=')
                if (eq > 0) {
                    val k = firstPair.substring(0, eq).trim()
                    val v = firstPair.substring(eq + 1).trim()
                    if (k in wantedKeys && v.isNotEmpty()) {
                        cookieMap[k] = v
                    }
                }
            }
            resp.body?.string().orEmpty()
        }

        val data = JSONObject(body).optJSONObject("data") ?: JSONObject()
        when (data.optInt("code", -1)) {
            86101 -> BiliQrPollResult(
                status = "waiting",
                message = "等待使用哔哩哔哩 App 扫码",
            )
            86090 -> BiliQrPollResult(
                status = "scanned",
                message = "已扫码，请在哔哩哔哩 App 上点击「确认登录」",
            )
            86038 -> BiliQrPollResult(
                status = "expired",
                message = "二维码已过期，请点击刷新",
            )
            0 -> {
                val cbUrl = data.optString("url")
                val qs = cbUrl.substringAfter('?', "")
                if (qs.isNotEmpty()) {
                    for (pair in qs.split('&')) {
                        val eq = pair.indexOf('=')
                        if (eq > 0) {
                            val k = pair.substring(0, eq).trim()
                            val v = pair.substring(eq + 1).trim()
                            if (k in wantedKeys && !cookieMap.containsKey(k) && v.isNotEmpty()) {
                                val decoded = runCatching { URLDecoder.decode(v, "UTF-8") }.getOrDefault(v)
                                cookieMap[k] = decoded
                            }
                        }
                    }
                }
                val cookieStr = cookieMap.entries.joinToString("; ") { "${it.key}=${it.value}" }
                val user = if (cookieStr.isNotEmpty()) fetchLoginUser(cookieStr) else null
                BiliQrPollResult(
                    status = "confirmed",
                    message = "B站登录成功，已解锁 1080P60 原画",
                    cookie = cookieStr.ifEmpty { null },
                    user = user,
                )
            }
            else -> BiliQrPollResult(
                status = "waiting",
                message = data.optString("message").ifBlank { "等待扫码确认…" },
            )
        }
    }

    private fun stripHtmlTags(raw: String): String =
        raw.replace(Regex("<[^>]+>"), "").trim()

    suspend fun searchRooms(keyword: String, userCookie: String = ""): List<SearchRoomResult> = withContext(Dispatchers.IO) {
        val kw = keyword.trim()
        if (kw.isEmpty()) return@withContext emptyList()
        ensureBuvid()
        val cookie = mergeCookie(userCookie)
        val byId = LinkedHashMap<String, SearchRoomResult>()

        fun queryType(searchType: String, pageSize: String) {
            runCatching {
                val qs = signWbiQuery(
                    listOf(
                        "keyword" to kw,
                        "page" to "1",
                        "page_size" to pageSize,
                        "search_type" to searchType,
                    ),
                    cachedMixinKey,
                )
                val req = Request.Builder()
                    .url("https://api.bilibili.com/x/web-interface/wbi/search/type?$qs")
                    .header("User-Agent", HttpHelper.DESKTOP_UA)
                    .header("Referer", "https://search.bilibili.com/")
                    .header("Origin", "https://search.bilibili.com")
                    .header("Cookie", cookie)
                    .build()
                val body = HttpHelper.client.newCall(req).execute().use { it.body?.string().orEmpty() }
                val arr = JSONObject(body).optJSONObject("data")?.optJSONArray("result") ?: return
                for (i in 0 until arr.length()) {
                    val item = arr.optJSONObject(i) ?: continue
                    val rid = item.optLong("roomid", 0L).takeIf { it > 0L }?.toString()
                        ?: item.optString("roomid").trim()
                    if (rid.isEmpty() || rid == "0") continue
                    val streamer = stripHtmlTags(item.optString("uname")).ifEmpty { "B站主播" }
                    val title = stripHtmlTags(item.optString("title"))
                    val avatar = HttpHelper.fixUrl(item.optString("uface"))
                    val cover = HttpHelper.fixUrl(item.optString("cover").ifBlank { item.optString("user_cover") })
                    val cat = stripHtmlTags(item.optString("cate_name"))
                    val isLive = item.optInt("live_status", 0) == 1 || item.optBoolean("is_live", false)
                    val viewers = item.optLong("online", 0L)
                    val existing = byId[rid]
                    if (existing != null) {
                        byId[rid] = existing.copy(
                            avatar = existing.avatar.ifBlank { avatar },
                            cover = existing.cover.ifBlank { cover },
                            title = existing.title.ifBlank { title },
                            isLive = existing.isLive || isLive,
                            viewerCount = maxOf(existing.viewerCount, viewers),
                        )
                    } else {
                        byId[rid] = SearchRoomResult(
                            platform = Platform.BILIBILI,
                            roomId = rid,
                            streamer = streamer,
                            title = title.ifBlank { if (isLive) "$cat 直播中" else "暂未开播" },
                            avatar = avatar,
                            cover = cover,
                            category = cat,
                            isLive = isLive,
                            viewerCount = viewers,
                        )
                    }
                }
            }
        }

        queryType("live_room", "20")
        queryType("live_user", "16")

        byId.values
            .sortedWith(compareByDescending<SearchRoomResult> { it.isLive }.thenByDescending { it.viewerCount })
            .take(20)
    }
}
