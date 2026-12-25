package com.velo.live.data.platform

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import okhttp3.ConnectionPool
import okhttp3.Dispatcher
import okhttp3.Dns
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import java.io.IOException
import java.net.Inet4Address
import java.net.InetAddress
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.X509Certificate
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import javax.net.ssl.SSLContext
import javax.net.ssl.TrustManager
import javax.net.ssl.X509TrustManager

object HttpHelper {
    const val DESKTOP_UA =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"

    private val watcherRegistered = AtomicBoolean(false)

    /**
     * IPv4 优先 DNS：
     * 国内双栈 Wi-Fi / 5G 环境下部分运营商 IPv6 路由偶发黑洞导致连接卡死 10s+ 报 timeout；
     * 将 IPv4 地址排在前面（IPv6 仍保留为回退），显著降低随机 timeout 概率。
     */
    val ipv4FirstDns: Dns = object : Dns {
        override fun lookup(hostname: String): List<InetAddress> {
            val all = Dns.SYSTEM.lookup(hostname)
            if (all.size <= 1) return all
            val v4 = ArrayList<InetAddress>(all.size)
            val others = ArrayList<InetAddress>(all.size)
            for (addr in all) {
                if (addr is Inet4Address) v4.add(addr) else others.add(addr)
            }
            if (v4.isEmpty() || others.isEmpty()) return all
            v4.addAll(others)
            return v4
        }
    }

    private val apiPool = ConnectionPool(8, 45, TimeUnit.SECONDS)
    private val streamPool = ConnectionPool(8, 30, TimeUnit.SECONDS)

    /**
     * 僵尸连接自愈拦截器：
     * 手机切网、息屏唤醒或 NAT 超时会导致连接池中残留半开死连接，复用时直接卡满超时；
     * 捕获首次 IOException（含 SocketTimeoutException / EOFException）后立即清空失效池并强制新建连接重试一次。
     */
    private class StaleConnectionRetryInterceptor(
        private val pool: ConnectionPool,
    ) : Interceptor {
        override fun intercept(chain: Interceptor.Chain): Response {
            val req = chain.request()
            try {
                return chain.proceed(req)
            } catch (firstErr: IOException) {
                if (chain.call().isCanceled()) throw firstErr
                runCatching { pool.evictAll() }
                val freshReq = req.newBuilder()
                    .header("Connection", "close")
                    .build()
                return chain.proceed(freshReq)
            }
        }
    }

    val client: OkHttpClient = OkHttpClient.Builder()
        .dns(ipv4FirstDns)
        .connectionPool(apiPool)
        .dispatcher(
            Dispatcher().apply {
                maxRequests = 64
                maxRequestsPerHost = 16
            }
        )
        // 使用 HTTP/1.1 避免移动网络下单条半开 HTTP/2 复用连接阻断同域名所有后续请求
        .protocols(listOf(Protocol.HTTP_1_1))
        .connectTimeout(5, TimeUnit.SECONDS)
        .readTimeout(8, TimeUnit.SECONDS)
        .writeTimeout(8, TimeUnit.SECONDS)
        .callTimeout(18, TimeUnit.SECONDS)
        .retryOnConnectionFailure(true)
        .followRedirects(true)
        .followSslRedirects(true)
        .addInterceptor(StaleConnectionRetryInterceptor(apiPool))
        .build()

    /**
     * 直播流媒体专用客户端（供 ExoPlayer 拉流与 CDN 探活使用）：
     * 虎牙/斗鱼部分 CDN 302 跳转至 IPv6 边缘节点（如 *.bytefcdnrd.com）时证书 CN 仍为原域名导致严格主机名校验失败，
     * 这里与电脑端 Rust build_relaxed_stream_client 保持一致，放宽流媒体 CDN 主机名校验，根治大面积黑屏问题。
     */
    val streamClient: OkHttpClient = buildRelaxedStreamClient()

    /**
     * 弹幕 WebSocket 专用长连接客户端：
     * 禁用 readTimeout 防止低频弹幕断流，同时不主动发 RFC Ping（避免虎牙 cdnws 误断，改由各平台协议层心跳保活）。
     */
    val wsClient: OkHttpClient = OkHttpClient.Builder()
        .dns(ipv4FirstDns)
        .connectTimeout(8, TimeUnit.SECONDS)
        .readTimeout(0, TimeUnit.MILLISECONDS)
        .writeTimeout(10, TimeUnit.SECONDS)
        .retryOnConnectionFailure(true)
        .build()

    /**
     * 监听系统网络切换（Wi-Fi ↔ 5G / 路由器漫游），第一时间清理失效 Keep-Alive 套接字池。
     */
    fun registerNetworkWatcher(context: Context) {
        if (!watcherRegistered.compareAndSet(false, true)) return
        runCatching {
            val cm = context.applicationContext.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
                ?: return
            cm.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    evictAllConnections()
                }

                override fun onLost(network: Network) {
                    evictAllConnections()
                }
            })
        }
    }

    fun evictAllConnections() {
        runCatching { apiPool.evictAll() }
        runCatching { streamPool.evictAll() }
    }

    fun friendlyNetworkError(e: Throwable, fallback: String): String {
        val msg = e.message?.trim().orEmpty()
        return when {
            msg.equals("timeout", ignoreCase = true) ||
                msg.contains("timed out", ignoreCase = true) ->
                "网络请求超时，已重置连接池，请下拉或点击重试"
            msg.contains("Unable to resolve host", ignoreCase = true) ->
                "当前网络不可用，请检查 Wi-Fi 或移动数据连接"
            msg.contains("Connection reset", ignoreCase = true) ||
                msg.contains("Software caused connection abort", ignoreCase = true) ->
                "网络连接中断，请点击重试"
            msg.isNotBlank() -> msg
            else -> fallback
        }
    }

    private fun buildRelaxedStreamClient(): OkHttpClient {
        val builder = OkHttpClient.Builder()
            .dns(ipv4FirstDns)
            .connectionPool(streamPool)
            .dispatcher(
                Dispatcher().apply {
                    maxRequests = 64
                    maxRequestsPerHost = 16
                }
            )
            .connectTimeout(6, TimeUnit.SECONDS)
            .readTimeout(12, TimeUnit.SECONDS)
            .writeTimeout(8, TimeUnit.SECONDS)
            .retryOnConnectionFailure(true)
            .followRedirects(true)
            .followSslRedirects(true)
            .hostnameVerifier { _, _ -> true }
        runCatching {
            val trustAll = object : X509TrustManager {
                override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {}
                override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {}
                override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
            }
            val sslCtx = SSLContext.getInstance("TLS")
            sslCtx.init(null, arrayOf<TrustManager>(trustAll), SecureRandom())
            builder.sslSocketFactory(sslCtx.socketFactory, trustAll)
        }
        return builder.build()
    }

    fun fixUrl(raw: String?): String {
        val u = raw?.trim().orEmpty()
        if (u.isEmpty()) return ""
        return when {
            u.startsWith("//") -> "https:$u"
            u.startsWith("http://") -> "https://${u.removePrefix("http://")}"
            else -> u
        }
    }

    fun md5Hex(input: String): String {
        val digest = MessageDigest.getInstance("MD5").digest(input.toByteArray(Charsets.UTF_8))
        return digest.joinToString("") { "%02x".format(it) }
    }

    fun htmlUnescape(raw: String): String = raw
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")

    fun formatViewers(count: Long): String {
        if (count <= 0) return ""
        return if (count >= 10_000) {
            String.format("%.1f万", count / 10_000.0)
        } else {
            count.toString()
        }
    }
}
