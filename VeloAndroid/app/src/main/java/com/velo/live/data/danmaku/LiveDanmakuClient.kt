package com.velo.live.data.danmaku

import com.velo.live.data.model.DanmakuMessage
import com.velo.live.data.model.Platform
import com.velo.live.data.platform.BilibiliRepository
import com.velo.live.data.platform.HttpHelper
import com.velo.live.data.platform.HuyaRepository
import kotlinx.coroutines.*
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.BufferedOutputStream
import java.io.ByteArrayOutputStream
import java.io.EOFException
import java.io.InputStream
import java.io.OutputStream
import java.net.InetSocketAddress
import java.net.Socket
import java.net.URI
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.zip.Inflater
import javax.net.ssl.SNIHostName
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory

/**
 * 全三平台原生实时弹幕客户端（基于纯标准 RFC 6455 TLS WebSocket，零 permessage-deflate 兼容性隐患）：
 * - 虎牙：cmd=1 (yyid + topSid) + cmd=16 (live + chat 分组) + 45s 官方 Tars 心跳 + 2.5s 去重窗口
 * - 斗鱼：STT 文本协议 + 5 端口自动轮询重连 + 40s mrkl 心跳 + 彩色弹幕解析
 * - B站：每次重连自动刷新 WBI getDanmuInfo (token/buvid3/host_list) + 25s 心跳 + Zlib 帧解包
 *
 * 根治说明：OkHttp 4.12 会在 WebSocket 握手时强制注入 `Sec-WebSocket-Extensions: permessage-deflate` 且忽略用户拦截器，
 * 虎牙 `cdnws.api.huya.com` 协商该扩展后会在 5~25 秒内出现压缩流卡死/断推（实测 0 帧停摆）。
 * 改用纯标准 SSLSocket RFC 6455 通道后彻底无扩展协商，三平台可连续数小时不间断高速接收弹幕。
 */
class LiveDanmakuClient(
    private val platform: Platform,
    private val roomId: String,
    private val presenterUid: Long = 0L,
    private val channelId: Long = 0L,
    private val subChannelId: Long = 0L,
    private val yyid: Long = 0L,
    private val userCookie: String = "",
    private val onMessage: (DanmakuMessage) -> Unit,
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val stopped = AtomicBoolean(false)
    private val lastRxMs = AtomicLong(0L)
    @Volatile
    private var activeConn: RawWssConnection? = null
    private var heartbeatJob: Job? = null
    private var connectJob: Job? = null
    private val idGen = AtomicLong(1L)

    fun start() {
        stop()
        stopped.set(false)
        lastRxMs.set(System.currentTimeMillis())
        connectJob = scope.launch {
            when (platform) {
                Platform.HUYA -> runHuyaLoop()
                Platform.DOUYU -> runDouyuLoop()
                Platform.BILIBILI -> runBilibiliLoop()
            }
        }
    }

    fun stop() {
        stopped.set(true)
        connectJob?.cancel()
        connectJob = null
        heartbeatJob?.cancel()
        heartbeatJob = null
        activeConn?.close()
        activeConn = null
    }

    /**
     * 当 App 从息屏/后台切回前台时调用：若长连接在后台期间已被系统断网或静默超过阈值，立即触发无缝重连。
     */
    fun reconnectIfStale(maxSilenceMs: Long = 45_000L) {
        if (stopped.get()) return
        val last = lastRxMs.get()
        if (last > 0L && System.currentTimeMillis() - last > maxSilenceMs) {
            activeConn?.close()
        }
    }

    // ==================== 1. 虎牙 Tars WebSocket 实时弹幕 ====================

    private suspend fun runHuyaLoop() {
        var uid = presenterUid
        var topSid = channelId
        var subSid = subChannelId
        var ayyuid = yyid

        if (uid <= 0L || topSid <= 0L || ayyuid <= 0L) {
            // 优先从虎牙移动端 profileRoom 精准补全 yyid / lPresenterUid / lChannelId
            HuyaRepository.fetchDanmakuIds(roomId)?.let { ids ->
                if (uid <= 0L && ids.presenterUid > 0L) uid = ids.presenterUid
                if (topSid <= 0L && ids.channelId > 0L) topSid = ids.channelId
                if (subSid <= 0L && ids.subChannelId > 0L) subSid = ids.subChannelId
                if (ayyuid <= 0L && ids.yyid > 0L) ayyuid = ids.yyid
            }
        }
        if (uid <= 0L || topSid <= 0L) {
            repeat(2) {
                if (stopped.get()) return
                runCatching { HuyaRepository.fetchRoomInfo(roomId) }.getOrNull()?.let { info ->
                    if (uid <= 0L && info.presenterUid > 0L) uid = info.presenterUid
                    if (topSid <= 0L && info.channelId > 0L) topSid = info.channelId
                    if (subSid <= 0L && info.subChannelId > 0L) subSid = info.subChannelId
                    if (ayyuid <= 0L && info.yyid > 0L) ayyuid = info.yyid
                }
                if (uid > 0L && topSid > 0L) return@repeat
                delay(1200)
            }
        }
        if (uid <= 0L && topSid <= 0L) return
        if (uid <= 0L) uid = topSid
        if (topSid <= 0L) topSid = uid
        if (subSid <= 0L) subSid = topSid
        if (ayyuid <= 0L) ayyuid = uid
        if (stopped.get()) return

        // 与 Simple Live 2026 实测稳定协议完全对齐：
        // 1) cmd=1 (ayyuid + topSid + topSid) 注册主频道
        // 2) cmd=16 (["live:<uid>", "chat:<uid>"]) 注册分组推送
        // 3) 每 45s 发送完整官方 Tars 心跳帧 (ABQdAAwsNgBM)，配合 75s socket read timeout 防僵死
        val joinPkt = HuyaTarsCodec.buildJoinPacket(ayyuid, topSid, topSid)
        val groupPkt = HuyaTarsCodec.buildRegisterGroupsPacket(uid, listOf("live", "chat"))
        val hbPkt = HuyaTarsCodec.buildStandardHeartbeatPacket()

        // 双通道订阅去重窗口（2.5 秒内相同发送者+内容只展示一次）
        val dedupWindow = object : LinkedHashMap<String, Long>(256, 0.75f, true) {
            override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Long>?): Boolean = size > 300
        }

        while (!stopped.get()) {
            var conn: RawWssConnection? = null
            try {
                conn = RawWssConnection.connect(
                    url = "wss://cdnws.api.huya.com/",
                    headers = emptyMap(),
                    soTimeoutMs = 75_000,
                )
                activeConn = conn
                lastRxMs.set(System.currentTimeMillis())

                conn.sendBinary(joinPkt)
                conn.sendBinary(groupPkt)

                heartbeatJob?.cancel()
                heartbeatJob = scope.launch {
                    while (isActive && !stopped.get()) {
                        delay(45_000)
                        if (!conn.sendBinary(hbPkt)) {
                            conn.close()
                            break
                        }
                    }
                }

                conn.readLoop(stopped) { payload ->
                    lastRxMs.set(System.currentTimeMillis())
                    runCatching {
                        val items = HuyaTarsCodec.extractDanmakuFromFrame(payload)
                        if (items.isNotEmpty()) {
                            val now = System.currentTimeMillis()
                            for ((nick, text, colorInt) in items) {
                                val key = "$nick\u0000$text"
                                val prev = dedupWindow[key]
                                if (prev != null && now - prev < 2_500L) continue
                                dedupWindow[key] = now
                                onMessage(DanmakuMessage(idGen.getAndIncrement(), nick, text, colorInt))
                            }
                        }
                    }
                }
            } catch (_: Throwable) {
                // 网络抖动或超时，自动退避重连
            } finally {
                heartbeatJob?.cancel()
                heartbeatJob = null
                conn?.close()
                if (activeConn === conn) activeConn = null
            }
            if (stopped.get()) return
            delay(2_000)
        }
    }

    // ==================== 2. 斗鱼多端口 STT WebSocket 实时弹幕 ====================

    private suspend fun runDouyuLoop() {
        val endpoints = listOf(
            "wss://danmuproxy.douyu.com:8506/",
            "wss://danmuproxy.douyu.com:8505/",
            "wss://danmuproxy.douyu.com:8504/",
            "wss://danmuproxy.douyu.com:8503/",
            "wss://danmuproxy.douyu.com:8502/",
        )
        val loginPkt = encodeDouyuPacket("type@=loginreq/roomid@=$roomId/")
        val joinPkt = encodeDouyuPacket("type@=joingroup/rid@=$roomId/gid@=-9999/")
        val hbPkt = encodeDouyuPacket("type@=mrkl/")

        var attempt = 0
        while (!stopped.get()) {
            val ep = endpoints[attempt % endpoints.size]
            attempt++
            var conn: RawWssConnection? = null
            try {
                conn = RawWssConnection.connect(
                    url = ep,
                    headers = mapOf(
                        "Origin" to "https://www.douyu.com",
                        "User-Agent" to HttpHelper.DESKTOP_UA,
                    ),
                    soTimeoutMs = 70_000,
                )
                activeConn = conn
                lastRxMs.set(System.currentTimeMillis())

                conn.sendBinary(loginPkt)
                conn.sendBinary(joinPkt)

                heartbeatJob?.cancel()
                heartbeatJob = scope.launch {
                    while (isActive && !stopped.get()) {
                        delay(40_000)
                        if (!conn.sendBinary(hbPkt)) {
                            conn.close()
                            break
                        }
                    }
                }

                conn.readLoop(stopped) { payload ->
                    lastRxMs.set(System.currentTimeMillis())
                    runCatching { parseDouyuPackets(payload) }
                }
            } catch (_: Throwable) {
                // 切换下一端口重连
            } finally {
                heartbeatJob?.cancel()
                heartbeatJob = null
                conn?.close()
                if (activeConn === conn) activeConn = null
            }
            if (stopped.get()) return
            delay(2_000)
        }
    }

    private fun encodeDouyuPacket(body: String): ByteArray {
        val payload = (body + "\u0000").toByteArray(Charsets.UTF_8)
        val pktLen = payload.size + 8
        val buf = ByteBuffer.allocate(pktLen + 4).order(ByteOrder.LITTLE_ENDIAN)
        buf.putInt(pktLen)
        buf.putInt(pktLen)
        buf.putShort(689)
        buf.putShort(0)
        buf.put(payload)
        return buf.array()
    }

    private fun parseDouyuPackets(raw: ByteArray) {
        var offset = 0
        while (offset + 12 <= raw.size) {
            val len = ByteBuffer.wrap(raw, offset, 4).order(ByteOrder.LITTLE_ENDIAN).int
            if (len <= 8 || offset + 4 + len > raw.size) break
            val msgStr = String(raw, offset + 12, len - 8, Charsets.UTF_8).trimEnd('\u0000')
            offset += 4 + len
            if (msgStr.contains("type@=chatmsg")) {
                val map = parseDouyuStt(msgStr)
                if (map["type"] != "chatmsg") continue
                val txt = map["txt"].orEmpty().trim()
                val nn = map["nn"].orEmpty().trim()
                if (txt.isNotEmpty()) {
                    val col = douyuColorInt(map["col"].orEmpty())
                    onMessage(DanmakuMessage(idGen.getAndIncrement(), nn, txt, col))
                }
            }
        }
    }

    private fun douyuColorInt(col: String): Int = when (col) {
        "1" -> 0xFFFF2D2D.toInt()
        "2" -> 0xFF1E87F0.toInt()
        "3" -> 0xFF7AC84B.toInt()
        "4" -> 0xFFFF7F00.toInt()
        "5" -> 0xFF9B39F4.toInt()
        "6" -> 0xFFFF69B4.toInt()
        else -> 0xFFFFFFFF.toInt()
    }

    private fun parseDouyuStt(raw: String): Map<String, String> {
        val out = HashMap<String, String>()
        for (part in raw.split('/')) {
            val idx = part.indexOf("@=")
            if (idx > 0) {
                val k = part.substring(0, idx)
                val v = part.substring(idx + 2).replace("@S", "/").replace("@A", "@")
                out[k] = v
            }
        }
        return out
    }

    // ==================== 3. B站 WBI getDanmuInfo WebSocket 实时弹幕 ====================

    private suspend fun runBilibiliLoop() {
        val rid = roomId.toLongOrNull() ?: return
        val hbPkt = encodeBiliPacket(2, "[object Object]".toByteArray(Charsets.UTF_8))

        var attempt = 0
        while (!stopped.get()) {
            // 每次重连自动刷新 WBI token 与 host_list，防止 token 过期导致重连失败
            val auth = runCatching { BilibiliRepository.fetchDanmuInfo(roomId, userCookie) }.getOrNull()
            if (stopped.get()) return
            val endpoints = auth?.wsUrls?.ifEmpty { listOf("wss://broadcastlv.chat.bilibili.com:443/sub") }
                ?: listOf("wss://broadcastlv.chat.bilibili.com:443/sub")
            val ep = endpoints[attempt % endpoints.size]
            attempt++

            val authJson = JSONObject().apply {
                put("uid", auth?.uid ?: 0L)
                put("roomid", rid)
                put("protover", 2) // Zlib 压缩帧（Android 原生 Inflater 零依赖解码）
                put("buvid", auth?.buvid3.orEmpty())
                put("platform", "web")
                put("type", 2)
                put("key", auth?.token.orEmpty())
            }.toString()
            val authPkt = encodeBiliPacket(7, authJson.toByteArray(Charsets.UTF_8))

            var conn: RawWssConnection? = null
            try {
                conn = RawWssConnection.connect(
                    url = ep,
                    headers = mapOf(
                        "Origin" to "https://live.bilibili.com",
                        "User-Agent" to HttpHelper.DESKTOP_UA,
                    ),
                    soTimeoutMs = 65_000,
                )
                activeConn = conn
                lastRxMs.set(System.currentTimeMillis())

                conn.sendBinary(authPkt)

                heartbeatJob?.cancel()
                heartbeatJob = scope.launch {
                    while (isActive && !stopped.get()) {
                        delay(25_000)
                        if (!conn.sendBinary(hbPkt)) {
                            conn.close()
                            break
                        }
                    }
                }

                conn.readLoop(stopped) { payload ->
                    lastRxMs.set(System.currentTimeMillis())
                    runCatching { parseBiliFrames(payload) }
                }
            } catch (_: Throwable) {
                // 切换下一节点重连
            } finally {
                heartbeatJob?.cancel()
                heartbeatJob = null
                conn?.close()
                if (activeConn === conn) activeConn = null
            }
            if (stopped.get()) return
            delay(2_000)
        }
    }

    private fun encodeBiliPacket(op: Int, body: ByteArray): ByteArray {
        val total = 16 + body.size
        val buf = ByteBuffer.allocate(total).order(ByteOrder.BIG_ENDIAN)
        buf.putInt(total)
        buf.putShort(16)
        buf.putShort(1)
        buf.putInt(op)
        buf.putInt(1)
        buf.put(body)
        return buf.array()
    }

    private fun parseBiliFrames(raw: ByteArray) {
        var offset = 0
        while (offset + 16 <= raw.size) {
            val buf = ByteBuffer.wrap(raw, offset, 16).order(ByteOrder.BIG_ENDIAN)
            val pktLen = buf.int
            val hdrLen = buf.short.toInt()
            val ver = buf.short.toInt()
            val op = buf.int
            if (pktLen < 16 || hdrLen < 16 || hdrLen > pktLen || offset + pktLen > raw.size) break
            val payload = raw.copyOfRange(offset + hdrLen, offset + pktLen)
            offset += pktLen
            if (op != 5) continue
            when (ver) {
                0 -> handleBiliJson(String(payload, Charsets.UTF_8))
                2 -> {
                    val inflated = inflateZlib(payload)
                    if (inflated != null) parseBiliFrames(inflated)
                }
            }
        }
    }

    private fun handleBiliJson(raw: String) {
        runCatching {
            val json = JSONObject(raw)
            val cmd = json.optString("cmd")
            if (cmd == "DANMU_MSG" || cmd.startsWith("DANMU_MSG:")) {
                val info = json.optJSONArray("info") ?: return
                val text = info.optString(1).trim()
                val sender = info.optJSONArray(2)?.optString(1).orEmpty()
                val rawRgb = info.optJSONArray(0)?.optInt(3, 0xFFFFFF) ?: 0xFFFFFF
                val colorInt = if (rawRgb == 0) 0xFFFFFFFF.toInt() else (0xFF000000.toInt() or (rawRgb and 0xFFFFFF))
                if (text.isNotEmpty()) {
                    onMessage(DanmakuMessage(idGen.getAndIncrement(), sender, text, colorInt))
                }
            }
        }
    }
}

/**
 * 纯标准 RFC 6455 TLS WebSocket 传输通道：
 * - 显式不发送 `Sec-WebSocket-Extensions: permessage-deflate`，彻底避开虎牙 CDN 压缩扩展卡死 bug；
 * - 支持多帧分片重组、自动 Ping/Pong、SNI、以及 SO_TIMEOUT 僵死连接自动检测。
 */
internal class RawWssConnection private constructor(
    private val socket: Socket,
    private val input: InputStream,
    private val output: OutputStream,
) {
    private val writeLock = Any()
    private val random = SecureRandom()
    private val closed = AtomicBoolean(false)

    fun sendBinary(data: ByteArray): Boolean = sendFrame(0x2, data)

    private fun sendFrame(opcode: Int, data: ByteArray): Boolean {
        if (closed.get()) return false
        return try {
            synchronized(writeLock) {
                if (closed.get()) return false
                val len = data.size
                val header = ByteArrayOutputStream(len + 14)
                header.write(0x80 or (opcode and 0x0F))
                when {
                    len < 126 -> header.write(0x80 or len)
                    len < 65536 -> {
                        header.write(0x80 or 126)
                        header.write((len ushr 8) and 0xFF)
                        header.write(len and 0xFF)
                    }
                    else -> {
                        header.write(0x80 or 127)
                        val l = len.toLong()
                        for (shift in 56 downTo 0 step 8) {
                            header.write(((l ushr shift) and 0xFFL).toInt())
                        }
                    }
                }
                val mask = ByteArray(4)
                random.nextBytes(mask)
                header.write(mask)
                val masked = ByteArray(len)
                for (i in 0 until len) {
                    masked[i] = (data[i].toInt() xor mask[i and 3].toInt()).toByte()
                }
                header.write(masked)
                output.write(header.toByteArray())
                output.flush()
            }
            true
        } catch (_: Throwable) {
            close()
            false
        }
    }

    fun readLoop(stopped: AtomicBoolean, onBinaryMessage: (ByteArray) -> Unit) {
        val fragBuf = ByteArrayOutputStream()
        var fragOpcode = -1
        while (!stopped.get() && !closed.get()) {
            val h2 = readExact(2) ?: break
            val fin = (h2[0].toInt() and 0x80) != 0
            val opcode = h2[0].toInt() and 0x0F
            val masked = (h2[1].toInt() and 0x80) != 0
            var len = (h2[1].toInt() and 0x7F).toLong()
            if (len == 126L) {
                val ext = readExact(2) ?: break
                len = (((ext[0].toInt() and 0xFF) shl 8) or (ext[1].toInt() and 0xFF)).toLong()
            } else if (len == 127L) {
                val ext = readExact(8) ?: break
                len = 0L
                for (i in 0 until 8) {
                    len = (len shl 8) or (ext[i].toInt() and 0xFF).toLong()
                }
            }
            if (len < 0L || len > 8L * 1024L * 1024L) break
            val mask = if (masked) (readExact(4) ?: break) else null
            val payload = if (len > 0L) (readExact(len.toInt()) ?: break) else ByteArray(0)
            if (mask != null) {
                for (i in payload.indices) {
                    payload[i] = (payload[i].toInt() xor mask[i and 3].toInt()).toByte()
                }
            }
            when (opcode) {
                0x9 -> sendFrame(0xA, payload) // Ping -> Pong
                0xA -> { /* Pong */ }
                0x8 -> break // Close
                0x1, 0x2 -> {
                    if (fin) {
                        onBinaryMessage(payload)
                    } else {
                        fragBuf.reset()
                        fragBuf.write(payload)
                        fragOpcode = opcode
                    }
                }
                0x0 -> {
                    if (fragOpcode != -1) {
                        fragBuf.write(payload)
                        if (fin) {
                            val full = fragBuf.toByteArray()
                            fragBuf.reset()
                            fragOpcode = -1
                            onBinaryMessage(full)
                        }
                    }
                }
            }
        }
    }

    private fun readExact(n: Int): ByteArray? {
        val buf = ByteArray(n)
        var off = 0
        while (off < n) {
            val r = input.read(buf, off, n - off)
            if (r < 0) return null
            off += r
        }
        return buf
    }

    fun close() {
        if (closed.compareAndSet(false, true)) {
            runCatching { socket.close() }
        }
    }

    companion object {
        fun connect(
            url: String,
            headers: Map<String, String> = emptyMap(),
            connectTimeoutMs: Int = 10_000,
            soTimeoutMs: Int = 75_000,
        ): RawWssConnection {
            val uri = URI(url)
            val isTls = uri.scheme.equals("wss", ignoreCase = true) || uri.scheme.equals("https", ignoreCase = true)
            val host = uri.host ?: throw IllegalArgumentException("Invalid WS URL: $url")
            val port = if (uri.port > 0) uri.port else if (isTls) 443 else 80
            val path = buildString {
                append(uri.rawPath?.takeIf { it.isNotEmpty() } ?: "/")
                if (!uri.rawQuery.isNullOrEmpty()) {
                    append('?')
                    append(uri.rawQuery)
                }
            }

            val sock: Socket = if (isTls) {
                val factory = SSLSocketFactory.getDefault() as SSLSocketFactory
                (factory.createSocket() as SSLSocket).apply {
                    connect(InetSocketAddress(host, port), connectTimeoutMs)
                    soTimeout = soTimeoutMs
                    runCatching {
                        val params = sslParameters
                        params.serverNames = listOf(SNIHostName(host))
                        sslParameters = params
                    }
                    startHandshake()
                }
            } else {
                Socket().apply {
                    connect(InetSocketAddress(host, port), connectTimeoutMs)
                    soTimeout = soTimeoutMs
                }
            }

            try {
                val out = BufferedOutputStream(sock.getOutputStream())
                val inp = BufferedInputStream(sock.getInputStream())

                val keyBytes = ByteArray(16)
                SecureRandom().nextBytes(keyBytes)
                val wsKey = Base64.getEncoder().encodeToString(keyBytes)
                val hostHeader = if ((isTls && port == 443) || (!isTls && port == 80)) host else "$host:$port"

                val reqStr = buildString {
                    append("GET ").append(path).append(" HTTP/1.1\r\n")
                    append("Host: ").append(hostHeader).append("\r\n")
                    append("Upgrade: websocket\r\n")
                    append("Connection: Upgrade\r\n")
                    append("Sec-WebSocket-Key: ").append(wsKey).append("\r\n")
                    append("Sec-WebSocket-Version: 13\r\n")
                    for ((k, v) in headers) {
                        append(k).append(": ").append(v).append("\r\n")
                    }
                    append("\r\n")
                }
                out.write(reqStr.toByteArray(Charsets.US_ASCII))
                out.flush()

                // 读取 HTTP 101 握手响应头
                val hdrBuf = ByteArrayOutputStream(256)
                var marker = 0
                while (true) {
                    val b = inp.read()
                    if (b < 0) throw EOFException("WebSocket handshake EOF")
                    hdrBuf.write(b)
                    marker = (marker shl 8) or (b and 0xFF)
                    if (marker == 0x0D0A0D0A) break
                    if (hdrBuf.size() > 8192) throw IllegalStateException("WS response header too large")
                }
                val statusLine = hdrBuf.toString("US-ASCII").substringBefore("\r\n")
                if (!statusLine.contains(" 101")) {
                    throw IllegalStateException("WS upgrade failed: $statusLine")
                }
                return RawWssConnection(sock, inp, out)
            } catch (t: Throwable) {
                runCatching { sock.close() }
                throw t
            }
        }
    }
}

private fun inflateZlib(data: ByteArray): ByteArray? = runCatching {
    val inflater = Inflater()
    inflater.setInput(data)
    val out = ByteArrayOutputStream()
    val tmp = ByteArray(4096)
    while (!inflater.finished()) {
        val n = inflater.inflate(tmp)
        if (n <= 0) break
        out.write(tmp, 0, n)
    }
    inflater.end()
    val bytes = out.toByteArray()
    if (bytes.isEmpty()) null else bytes
}.getOrNull()

/**
 * 虎牙 Tars (JCE) 二进制编解码器 + 实时弹幕解包器
 */
internal object HuyaTarsCodec {
    private const val TARS_INT1 = 0
    private const val TARS_INT2 = 1
    private const val TARS_INT4 = 2
    private const val TARS_INT8 = 3
    private const val TARS_FLOAT = 4
    private const val TARS_DOUBLE = 5
    private const val TARS_STRING1 = 6
    private const val TARS_STRING4 = 7
    private const val TARS_MAP = 8
    private const val TARS_LIST = 9
    private const val TARS_STRUCT_BEGIN = 10
    private const val TARS_STRUCT_END = 11
    private const val TARS_ZERO_TAG = 12
    private const val TARS_SIMPLE_LIST = 13

    private sealed class TarsVal {
        data class IntVal(val v: Long) : TarsVal()
        data class FloatVal(val v: Double) : TarsVal()
        data class StrVal(val v: String) : TarsVal()
        data class BytesVal(val v: ByteArray) : TarsVal()
        data class ListVal(val v: List<TarsVal>) : TarsVal()
        data class MapVal(val v: List<Pair<TarsVal, TarsVal>>) : TarsVal()
        data class StructVal(val v: Map<Int, TarsVal>) : TarsVal()
        data object NoneVal : TarsVal()
    }

    private fun writeHead(out: ByteArrayOutputStream, tag: Int, typ: Int) {
        if (tag < 15) {
            out.write((tag shl 4) or (typ and 0x0F))
        } else {
            out.write((15 shl 4) or (typ and 0x0F))
            out.write(tag and 0xFF)
        }
    }

    private fun writeInt(out: ByteArrayOutputStream, tag: Int, value: Long) {
        when {
            value == 0L -> writeHead(out, tag, TARS_ZERO_TAG)
            value in -128L..127L -> {
                writeHead(out, tag, TARS_INT1)
                out.write(value.toInt() and 0xFF)
            }
            value in -32768L..32767L -> {
                writeHead(out, tag, TARS_INT2)
                out.write(((value shr 8) and 0xFF).toInt())
                out.write((value and 0xFF).toInt())
            }
            value in Int.MIN_VALUE.toLong()..Int.MAX_VALUE.toLong() -> {
                writeHead(out, tag, TARS_INT4)
                val b = ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(value.toInt()).array()
                out.write(b)
            }
            else -> {
                writeHead(out, tag, TARS_INT8)
                val b = ByteBuffer.allocate(8).order(ByteOrder.BIG_ENDIAN).putLong(value).array()
                out.write(b)
            }
        }
    }

    private fun writeString(out: ByteArrayOutputStream, tag: Int, text: String) {
        val raw = text.toByteArray(Charsets.UTF_8)
        if (raw.size <= 255) {
            writeHead(out, tag, TARS_STRING1)
            out.write(raw.size and 0xFF)
        } else {
            writeHead(out, tag, TARS_STRING4)
            val b = ByteBuffer.allocate(4).order(ByteOrder.BIG_ENDIAN).putInt(raw.size).array()
            out.write(b)
        }
        out.write(raw)
    }

    private fun writeBytes(out: ByteArrayOutputStream, tag: Int, data: ByteArray) {
        writeHead(out, tag, TARS_SIMPLE_LIST)
        writeHead(out, 0, TARS_INT1)
        writeInt(out, 0, data.size.toLong())
        out.write(data)
    }

    private fun writeStringList(out: ByteArrayOutputStream, tag: Int, items: List<String>) {
        writeHead(out, tag, TARS_LIST)
        writeInt(out, 0, items.size.toLong())
        for (item in items) {
            writeString(out, 0, item)
        }
    }

    fun buildJoinPacket(ayyuid: Long, topSid: Long, subSid: Long): ByteArray {
        val user = ByteArrayOutputStream(64)
        writeInt(user, 0, ayyuid)
        writeInt(user, 1, 1L) // bAnonymous = true
        writeString(user, 2, "")
        writeString(user, 3, "")
        writeInt(user, 4, topSid)
        writeInt(user, 5, subSid)
        writeInt(user, 6, 0L)
        writeInt(user, 7, 0L)
        val userBytes = user.toByteArray()

        val cmd = ByteArrayOutputStream(userBytes.size + 16)
        writeInt(cmd, 0, 1L) // EWSCmd_RegisterReq = 1
        writeBytes(cmd, 1, userBytes)
        return cmd.toByteArray()
    }

    fun buildRegisterGroupsPacket(uid: Long, prefixes: List<String> = listOf("live", "chat")): ByteArray {
        val reg = ByteArrayOutputStream(64)
        writeStringList(reg, 0, prefixes.map { "$it:$uid" })
        writeString(reg, 1, "")
        val regBytes = reg.toByteArray()

        val cmd = ByteArrayOutputStream(regBytes.size + 16)
        writeInt(cmd, 0, 16L) // EWSCmdC2S_RegisterGroupReq = 16
        writeBytes(cmd, 1, regBytes)
        return cmd.toByteArray()
    }

    fun buildStandardHeartbeatPacket(): ByteArray = byteArrayOf(
        0x00, 0x14, 0x1D, 0x00, 0x0C, 0x2C, 0x36, 0x00, 0x4C,
    )

    private class Reader(private val data: ByteArray) {
        var pos = 0

        private fun readU8(): Int? {
            if (pos >= data.size) return null
            return data[pos++].toInt() and 0xFF
        }

        private fun readSlice(n: Int): ByteArray? {
            if (n < 0 || pos + n > data.size) return null
            val s = data.copyOfRange(pos, pos + n)
            pos += n
            return s
        }

        private fun readHead(): Pair<Int, Int>? {
            val b = readU8() ?: return null
            val typ = b and 0x0F
            var tag = (b ushr 4) and 0x0F
            if (tag == 15) {
                tag = readU8() ?: return null
            }
            return tag to typ
        }

        private fun readValue(typ: Int): TarsVal? {
            return when (typ) {
                TARS_ZERO_TAG -> TarsVal.IntVal(0L)
                TARS_INT1 -> {
                    val b = readU8() ?: return null
                    TarsVal.IntVal(b.toByte().toLong())
                }
                TARS_INT2 -> {
                    val s = readSlice(2) ?: return null
                    TarsVal.IntVal(ByteBuffer.wrap(s).order(ByteOrder.BIG_ENDIAN).short.toLong())
                }
                TARS_INT4 -> {
                    val s = readSlice(4) ?: return null
                    TarsVal.IntVal(ByteBuffer.wrap(s).order(ByteOrder.BIG_ENDIAN).int.toLong())
                }
                TARS_INT8 -> {
                    val s = readSlice(8) ?: return null
                    TarsVal.IntVal(ByteBuffer.wrap(s).order(ByteOrder.BIG_ENDIAN).long)
                }
                TARS_FLOAT -> {
                    val s = readSlice(4) ?: return null
                    TarsVal.FloatVal(ByteBuffer.wrap(s).order(ByteOrder.BIG_ENDIAN).float.toDouble())
                }
                TARS_DOUBLE -> {
                    val s = readSlice(8) ?: return null
                    TarsVal.FloatVal(ByteBuffer.wrap(s).order(ByteOrder.BIG_ENDIAN).double)
                }
                TARS_STRING1 -> {
                    val n = readU8() ?: return null
                    val s = readSlice(n) ?: return null
                    TarsVal.StrVal(String(s, Charsets.UTF_8))
                }
                TARS_STRING4 -> {
                    val lenB = readSlice(4) ?: return null
                    val n = ByteBuffer.wrap(lenB).order(ByteOrder.BIG_ENDIAN).int
                    val s = readSlice(n) ?: return null
                    TarsVal.StrVal(String(s, Charsets.UTF_8))
                }
                TARS_SIMPLE_LIST -> {
                    readHead() ?: return null
                    val (_, lenTyp) = readHead() ?: return null
                    val n = ((readValue(lenTyp) as? TarsVal.IntVal)?.v ?: return null).coerceAtLeast(0L).toInt()
                    val raw = readSlice(n) ?: return null
                    TarsVal.BytesVal(raw)
                }
                TARS_LIST -> {
                    val (_, lenTyp) = readHead() ?: return null
                    val n = ((readValue(lenTyp) as? TarsVal.IntVal)?.v ?: return null).coerceAtLeast(0L).toInt()
                    val list = ArrayList<TarsVal>(minOf(n, 512))
                    for (i in 0 until n) {
                        val (_, itemTyp) = readHead() ?: return null
                        list.add(readValue(itemTyp) ?: return null)
                    }
                    TarsVal.ListVal(list)
                }
                TARS_MAP -> {
                    val (_, lenTyp) = readHead() ?: return null
                    val n = ((readValue(lenTyp) as? TarsVal.IntVal)?.v ?: return null).coerceAtLeast(0L).toInt()
                    val entries = ArrayList<Pair<TarsVal, TarsVal>>(minOf(n, 256))
                    for (i in 0 until n) {
                        val (_, kt) = readHead() ?: return null
                        val k = readValue(kt) ?: return null
                        val (_, vt) = readHead() ?: return null
                        val v = readValue(vt) ?: return null
                        entries.add(k to v)
                    }
                    TarsVal.MapVal(entries)
                }
                TARS_STRUCT_BEGIN -> {
                    val st = readStruct(untilEnd = true) ?: return null
                    TarsVal.StructVal(st)
                }
                TARS_STRUCT_END -> TarsVal.NoneVal
                else -> null
            }
        }

        fun readStruct(untilEnd: Boolean): Map<Int, TarsVal>? {
            val fields = HashMap<Int, TarsVal>()
            while (pos < data.size) {
                val (tag, typ) = readHead() ?: return null
                if (typ == TARS_STRUCT_END) {
                    if (untilEnd) break
                    continue
                }
                val v = readValue(typ) ?: return null
                fields[tag] = v
            }
            return fields
        }
    }

    private fun decodeTars(data: ByteArray): Map<Int, TarsVal>? = Reader(data).readStruct(untilEnd = false)

    private fun maybeDecompress(data: ByteArray): ByteArray {
        if (data.size >= 2 && data[0] == 0x78.toByte()) {
            val b1 = data[1].toInt() and 0xFF
            if (b1 == 0x01 || b1 == 0x5E || b1 == 0x9C || b1 == 0xDA) {
                inflateZlib(data)?.let { return it }
            }
        }
        return data
    }

    private fun rgbToColorInt(color: Long): Int {
        if (color <= 0L || color == 0xFFFFFFL) return 0xFFFFFFFF.toInt()
        val r = ((color shr 16) and 0xFF).toInt()
        val g = ((color shr 8) and 0xFF).toInt()
        val b = (color and 0xFF).toInt()
        if (r + g + b < 90) return 0xFFFFFFFF.toInt()
        return (0xFF shl 24) or (r shl 16) or (g shl 8) or b
    }

    fun extractDanmakuFromFrame(frame: ByteArray): List<Triple<String, String, Int>> {
        val out = mutableListOf<Triple<String, String, Int>>()
        val cmd = decodeTars(frame) ?: return out
        val cmdType = (cmd[0] as? TarsVal.IntVal)?.v ?: 0L
        val payload = (cmd[1] as? TarsVal.BytesVal)?.v ?: return out
        if (payload.isEmpty()) return out

        val msgEntries = mutableListOf<Pair<Long, ByteArray>>()
        if (cmdType == 7L) {
            val pm = decodeTars(payload)
            if (pm != null) {
                val uri = (pm[1] as? TarsVal.IntVal)?.v
                val rawBytes = (pm[2] as? TarsVal.BytesVal)?.v
                if (uri != null && rawBytes != null) {
                    msgEntries.add(uri to maybeDecompress(rawBytes))
                }
            }
        } else if (cmdType == 22L) {
            val decomp = maybeDecompress(payload)
            val pm2 = decodeTars(decomp)
            val items = (pm2?.get(1) as? TarsVal.ListVal)?.v
            if (items != null) {
                for (item in items) {
                    val st = (item as? TarsVal.StructVal)?.v ?: continue
                    val uri = (st[0] as? TarsVal.IntVal)?.v ?: continue
                    val rawBytes = (st[1] as? TarsVal.BytesVal)?.v ?: continue
                    msgEntries.add(uri to maybeDecompress(rawBytes))
                }
            }
        }

        for ((uri, msgBytes) in msgEntries) {
            if (uri != 1400L) continue
            val mn = decodeTars(msgBytes) ?: continue
            val userStruct = (mn[0] as? TarsVal.StructVal)?.v
            val nick = (userStruct?.get(2) as? TarsVal.StrVal)?.v.orEmpty()
            if (nick == "系统消息" || nick == "虎牙官方") continue
            val rawText = (mn[3] as? TarsVal.StrVal)?.v ?: continue
            val cleanText = rawText.replace('\r', ' ').replace('\n', ' ').replace('\t', ' ').trim()
            if (cleanText.isEmpty()) continue
            val fmtStruct = (mn[6] as? TarsVal.StructVal)?.v
            val rawColor = (fmtStruct?.get(0) as? TarsVal.IntVal)?.v ?: -1L
            out.add(Triple(nick, cleanText, rgbToColorInt(rawColor)))
        }
        return out
    }
}
