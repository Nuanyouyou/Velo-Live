package com.velo.live.ui.components

import android.annotation.SuppressLint
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas as AndroidCanvas
import android.graphics.Paint as AndroidPaint
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Toast
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import com.velo.live.data.model.Platform
import com.velo.live.data.platform.BiliLoginUser
import com.velo.live.data.platform.BiliQrSession
import com.velo.live.data.platform.BilibiliRepository
import com.velo.live.ui.theme.LocalAtelierColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * B站官方二维码扫码登录弹窗（与电脑端对齐，并针对手机单机体验新增「保存二维码到相册」+「打开 B站 App」一键快捷操作）
 */
@Composable
fun BilibiliQrLoginDialog(
    onDismiss: () -> Unit,
    onSuccess: (cookie: String, user: BiliLoginUser?) -> Unit,
) {
    val c = LocalAtelierColors.current
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()

    var session by remember { mutableStateOf<BiliQrSession?>(null) }
    var qrBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var loading by remember { mutableStateOf(true) }
    var errorMsg by remember { mutableStateOf<String?>(null) }
    var status by remember { mutableStateOf("waiting") }
    var statusText by remember { mutableStateOf("正在申请 B站官方登录二维码…") }
    var reloadTrigger by remember { mutableIntStateOf(0) }

    LaunchedEffect(reloadTrigger) {
        loading = true
        errorMsg = null
        status = "waiting"
        statusText = "正在申请 B站官方登录二维码…"
        session = null
        qrBitmap = null
        runCatching {
            val s = BilibiliRepository.generateQrLogin()
            val bmp = withContext(Dispatchers.Default) { generateQrBitmap(s.url, 520) }
            s to bmp
        }.onSuccess { (s, bmp) ->
            session = s
            qrBitmap = bmp
            loading = false
            statusText = "等待使用哔哩哔哩 App 扫码"
        }.onFailure { e ->
            loading = false
            errorMsg = e.message ?: "获取二维码失败，请检查网络后重试"
        }
    }

    // 每 2 秒轮询一次扫码结果
    LaunchedEffect(session) {
        val current = session ?: return@LaunchedEffect
        while (true) {
            delay(2000)
            val res = runCatching { BilibiliRepository.pollQrLogin(current.qrcodeKey) }.getOrNull() ?: continue
            status = res.status
            statusText = res.message
            when (res.status) {
                "expired" -> break
                "confirmed" -> {
                    val ck = res.cookie
                    if (!ck.isNullOrBlank()) {
                        onSuccess(ck, res.user)
                    } else {
                        errorMsg = "已确认登录但未返回有效凭证，请尝试「手机网页登录」"
                    }
                    break
                }
            }
        }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(
            shape = RoundedCornerShape(22.dp),
            color = c.surface,
            shadowElevation = 20.dp,
            modifier = Modifier
                .fillMaxWidth(0.92f)
                .border(1.dp, c.borderSubtle, RoundedCornerShape(22.dp)),
        ) {
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(12.dp),
                modifier = Modifier.padding(horizontal = 18.dp, vertical = 16.dp),
            ) {
                // 顶栏
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        PlatformBadgeIcon(Platform.BILIBILI, size = 20.dp)
                        Text(
                            text = "B站扫码登录",
                            color = c.textPrimary,
                            fontSize = 16.sp,
                            fontWeight = FontWeight.ExtraBold,
                        )
                    }
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier
                            .size(30.dp)
                            .clip(CircleShape)
                            .background(c.well)
                            .clickable(onClick = onDismiss),
                    ) {
                        Icon(Icons.Rounded.Close, "关闭", tint = c.textPrimary, modifier = Modifier.size(16.dp))
                    }
                }

                // 二维码展示框
                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier
                        .size(204.dp)
                        .clip(RoundedCornerShape(16.dp))
                        .background(Color.White)
                        .border(1.dp, c.borderSubtle, RoundedCornerShape(16.dp))
                        .padding(10.dp),
                ) {
                    when {
                        loading -> CircularProgressIndicator(
                            color = c.accent,
                            strokeWidth = 2.6.dp,
                            modifier = Modifier.size(30.dp),
                        )
                        errorMsg != null -> Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                text = errorMsg.orEmpty(),
                                color = Color(0xFF44403C),
                                fontSize = 12.sp,
                                textAlign = TextAlign.Center,
                            )
                            Button(
                                onClick = { reloadTrigger++ },
                                shape = CircleShape,
                                colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.accentFg),
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                                modifier = Modifier.height(30.dp),
                            ) {
                                Text("重新获取", fontSize = 12.sp, fontWeight = FontWeight.Bold)
                            }
                        }
                        qrBitmap != null -> {
                            Image(
                                bitmap = qrBitmap!!.asImageBitmap(),
                                contentDescription = "B站登录二维码",
                                modifier = Modifier.fillMaxSize(),
                            )
                            if (status == "expired") {
                                Box(
                                    contentAlignment = Alignment.Center,
                                    modifier = Modifier
                                        .fillMaxSize()
                                        .background(Color(0xDDFFFFFF))
                                        .clickable { reloadTrigger++ },
                                ) {
                                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                                        Icon(Icons.Rounded.Refresh, null, tint = c.accent, modifier = Modifier.size(28.dp))
                                        Spacer(Modifier.height(4.dp))
                                        Text("二维码已过期", color = Color(0xFF1C1917), fontSize = 12.5.sp, fontWeight = FontWeight.Bold)
                                        Text("点击刷新", color = c.accent, fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold)
                                    }
                                }
                            }
                        }
                    }
                }

                // 状态提示胶囊
                val statusCol = when (status) {
                    "scanned" -> c.liveGreen
                    "expired" -> Color(0xFFD9465F)
                    else -> c.accent
                }
                Box(
                    modifier = Modifier
                        .clip(CircleShape)
                        .background(statusCol.copy(alpha = 0.14f))
                        .padding(horizontal = 12.dp, vertical = 5.dp),
                ) {
                    Text(
                        text = statusText,
                        color = statusCol,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Bold,
                        textAlign = TextAlign.Center,
                    )
                }

                // 单台手机快捷操作按钮行：保存二维码 + 打开 B站 App
                Row(
                    horizontalArrangement = Arrangement.spacedBy(9.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Button(
                        onClick = {
                            val bmp = qrBitmap ?: return@Button
                            scope.launch {
                                val ok = withContext(Dispatchers.IO) { saveQrToGallery(ctx, bmp) }
                                Toast.makeText(
                                    ctx,
                                    if (ok) "已保存到相册，打开 B站 扫一扫→相册即可" else "保存失败，也可直接截图后在 B站 扫一扫导入",
                                    Toast.LENGTH_LONG,
                                ).show()
                            }
                        },
                        enabled = qrBitmap != null && status != "expired",
                        shape = CircleShape,
                        colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.accentFg),
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                        modifier = Modifier
                            .weight(1f)
                            .height(36.dp),
                    ) {
                        Icon(Icons.Rounded.Download, null, modifier = Modifier.size(15.dp))
                        Spacer(Modifier.width(5.dp))
                        Text("保存二维码", fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                    }

                    OutlinedButton(
                        onClick = { openBilibiliApp(ctx) },
                        shape = CircleShape,
                        border = androidx.compose.foundation.BorderStroke(1.dp, c.accentBorder),
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                        modifier = Modifier
                            .weight(1f)
                            .height(36.dp),
                    ) {
                        Icon(Icons.Rounded.OpenInNew, null, tint = c.accent, modifier = Modifier.size(15.dp))
                        Spacer(Modifier.width(5.dp))
                        Text("打开 B站 App", color = c.accent, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                    }
                }

                // 单台手机扫码三步提示
                Column(
                    verticalArrangement = Arrangement.spacedBy(3.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(c.well)
                        .padding(horizontal = 12.dp, vertical = 9.dp),
                ) {
                    Text("单台手机怎么扫？三步搞定：", color = c.textPrimary, fontSize = 11.5.sp, fontWeight = FontWeight.Bold)
                    Text("1. 点击「保存二维码」（或直接手机截图）", color = c.textSecondary, fontSize = 11.sp, lineHeight = 16.sp)
                    Text("2. 点击「打开 B站 App」→ 右上角「扫一扫」→ 右下角「相册」选中刚保存的二维码并确认登录", color = c.textSecondary, fontSize = 11.sp, lineHeight = 16.sp)
                    Text("3. 切回流帧直播 (Velo Live) 即自动获取凭证并解锁 1080P60 原画（也可用另一台设备直接扫）", color = c.textSecondary, fontSize = 11.sp, lineHeight = 16.sp)
                }
            }
        }
    }
}

/**
 * 斗鱼 / B站 手机内置网页一键登录弹窗：
 * 用户直接在页面内用手机号验证码或账号密码登录，登录完成后自动捕获 Cookie 凭证，零手动复制。
 */
@SuppressLint("SetJavaScriptEnabled")
@Composable
fun WebCookieLoginDialog(
    platform: Platform,
    onDismiss: () -> Unit,
    onSuccess: (cookie: String) -> Unit,
) {
    val c = LocalAtelierColors.current
    val ctx = LocalContext.current

    val startUrl = when (platform) {
        Platform.DOUYU -> "https://passport.douyu.com/member/login"
        Platform.BILIBILI -> "https://passport.bilibili.com/h5-app/passport/login"
        Platform.HUYA -> "https://m.huya.com/"
    }
    val titleText = when (platform) {
        Platform.DOUYU -> "斗鱼一键登录获取凭证"
        Platform.BILIBILI -> "B站网页一键登录"
        Platform.HUYA -> "虎牙登录"
    }
    val tipText = when (platform) {
        Platform.DOUYU -> "在下方用手机号/验证码登录斗鱼，登录后将自动提取 Cookie；若已跳转完成未关闭，点右上角「提取」。"
        Platform.BILIBILI -> "在下方用手机号短信验证码或账号密码登录 B站，成功后会自动捕获 SESSDATA 解锁 1080P60 原画。"
        Platform.HUYA -> "登录后将自动提取凭证。"
    }

    var pageLoading by remember { mutableStateOf(true) }
    var captured by remember { mutableStateOf(false) }
    var webViewRef by remember { mutableStateOf<WebView?>(null) }

    fun tryCapture(manual: Boolean) {
        if (captured) return
        val extracted = extractPlatformCookies(platform)
        if (extracted != null) {
            captured = true
            onSuccess(extracted)
        } else if (manual) {
            val needHint = if (platform == Platform.DOUYU) {
                "尚未检测到斗鱼登录态（acf_auth），请先在下方完成登录"
            } else {
                "尚未检测到 B站登录态（SESSDATA），请先在下方完成登录"
            }
            Toast.makeText(ctx, needHint, Toast.LENGTH_SHORT).show()
        }
    }

    // 定时检测 SPA 异步登录完成写入的 Cookie
    LaunchedEffect(platform) {
        delay(2000)
        while (!captured) {
            tryCapture(manual = false)
            delay(1400)
        }
    }

    DisposableEffect(Unit) {
        onDispose {
            runCatching {
                webViewRef?.stopLoading()
                webViewRef?.destroy()
                webViewRef = null
            }
        }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(
            usePlatformDefaultWidth = false,
            dismissOnClickOutside = false,
        ),
    ) {
        Surface(
            shape = RoundedCornerShape(22.dp),
            color = c.surface,
            shadowElevation = 22.dp,
            modifier = Modifier
                .fillMaxWidth(0.95f)
                .fillMaxHeight(0.86f)
                .border(1.dp, c.borderSubtle, RoundedCornerShape(22.dp)),
        ) {
            Column(modifier = Modifier.fillMaxSize()) {
                // 顶部栏
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 14.dp, vertical = 11.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier.weight(1f),
                    ) {
                        PlatformBadgeIcon(platform, size = 19.dp)
                        Text(
                            text = titleText,
                            color = c.textPrimary,
                            fontSize = 14.5.sp,
                            fontWeight = FontWeight.ExtraBold,
                            maxLines = 1,
                        )
                    }
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .height(30.dp)
                                .clip(CircleShape)
                                .background(c.accent)
                                .clickable { tryCapture(manual = true) }
                                .padding(horizontal = 12.dp),
                        ) {
                            Text("提取凭证", color = c.accentFg, fontSize = 11.5.sp, fontWeight = FontWeight.Bold)
                        }
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .size(30.dp)
                                .clip(CircleShape)
                                .background(c.well)
                                .clickable(onClick = onDismiss),
                        ) {
                            Icon(Icons.Rounded.Close, "关闭", tint = c.textPrimary, modifier = Modifier.size(16.dp))
                        }
                    }
                }

                // 引导提示条
                Text(
                    text = tipText,
                    color = c.textSecondary,
                    fontSize = 11.2.sp,
                    lineHeight = 16.sp,
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(c.well)
                        .padding(horizontal = 14.dp, vertical = 8.dp),
                )

                if (pageLoading) {
                    LinearProgressIndicator(
                        color = c.accent,
                        trackColor = Color.Transparent,
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(2.dp),
                    )
                }

                // 内置 WebView
                AndroidView(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth(),
                    factory = { context ->
                        WebView(context).apply {
                            webViewRef = this
                            settings.javaScriptEnabled = true
                            settings.domStorageEnabled = true
                            settings.databaseEnabled = true
                            settings.useWideViewPort = true
                            settings.loadWithOverviewMode = true
                            settings.mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
                            settings.javaScriptCanOpenWindowsAutomatically = true

                            val cm = CookieManager.getInstance()
                            cm.setAcceptCookie(true)
                            cm.setAcceptThirdPartyCookies(this, true)

                            webChromeClient = object : WebChromeClient() {
                                override fun onProgressChanged(view: WebView?, newProgress: Int) {
                                    pageLoading = newProgress < 95
                                }
                            }
                            webViewClient = object : WebViewClient() {
                                override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                                    val scheme = request?.url?.scheme?.lowercase().orEmpty()
                                    // 拦截 bilibili:// / douyutv:// 等拉起客户端协议，防止 WebView 报 ERR_UNKNOWN_URL_SCHEME
                                    return scheme != "http" && scheme != "https"
                                }

                                override fun onPageFinished(view: WebView?, url: String?) {
                                    pageLoading = false
                                    tryCapture(manual = false)
                                }
                            }

                            // 清理旧会话缓存，确保本次获取到最新有效 Cookie
                            cm.removeAllCookies {
                                cm.flush()
                                post { loadUrl(startUrl) }
                            }
                        }
                    },
                )
            }
        }
    }
}

private fun extractPlatformCookies(platform: Platform): String? {
    val cm = CookieManager.getInstance()
    runCatching { cm.flush() }

    val urls = when (platform) {
        Platform.BILIBILI -> listOf(
            "https://www.bilibili.com",
            "https://live.bilibili.com",
            "https://m.bilibili.com",
            "https://passport.bilibili.com",
        )
        Platform.DOUYU -> listOf(
            "https://www.douyu.com",
            "https://m.douyu.com",
            "https://passport.douyu.com",
        )
        Platform.HUYA -> listOf("https://www.huya.com", "https://m.huya.com")
    }

    val merged = LinkedHashMap<String, String>()
    for (u in urls) {
        val raw = runCatching { cm.getCookie(u) }.getOrNull().orEmpty()
        if (raw.isBlank()) continue
        for (part in raw.split(';')) {
            val eq = part.indexOf('=')
            if (eq > 0) {
                val k = part.substring(0, eq).trim()
                val v = part.substring(eq + 1).trim()
                if (k.isNotEmpty() && v.isNotEmpty()) {
                    merged[k] = v
                }
            }
        }
    }

    return when (platform) {
        Platform.BILIBILI -> {
            if (!merged["SESSDATA"].isNullOrBlank()) {
                val priority = listOf("SESSDATA", "bili_jct", "DedeUserID", "DedeUserID__ckMd5", "buvid3", "buvid4", "sid")
                val ordered = LinkedHashMap<String, String>()
                for (k in priority) {
                    merged[k]?.let { ordered[k] = it }
                }
                ordered.entries.joinToString("; ") { "${it.key}=${it.value}" }
            } else null
        }
        Platform.DOUYU -> {
            val hasAuth = !merged["acf_auth"].isNullOrBlank() ||
                (!merged["acf_uid"].isNullOrBlank() && !merged["acf_stk"].isNullOrBlank())
            if (hasAuth) {
                merged.entries.joinToString("; ") { "${it.key}=${it.value}" }
            } else null
        }
        Platform.HUYA -> null
    }
}

private fun generateQrBitmap(content: String, sizePx: Int): Bitmap {
    val hints = mapOf(
        EncodeHintType.CHARACTER_SET to "UTF-8",
        EncodeHintType.MARGIN to 1,
    )
    val matrix = QRCodeWriter().encode(content, BarcodeFormat.QR_CODE, sizePx, sizePx, hints)
    val pixels = IntArray(sizePx * sizePx)
    val darkColor = 0xFF1C1917.toInt()
    val lightColor = 0xFFFFFFFF.toInt()
    for (y in 0 until sizePx) {
        val rowOffset = y * sizePx
        for (x in 0 until sizePx) {
            pixels[rowOffset + x] = if (matrix.get(x, y)) darkColor else lightColor
        }
    }
    return Bitmap.createBitmap(sizePx, sizePx, Bitmap.Config.ARGB_8888).apply {
        setPixels(pixels, 0, sizePx, 0, 0, sizePx, sizePx)
    }
}

private fun saveQrToGallery(context: Context, qrBmp: Bitmap): Boolean {
    // 加上宽裕白边，确保 B站 App 扫一扫相册识别率 100%
    val pad = 64
    val outBmp = Bitmap.createBitmap(qrBmp.width + pad * 2, qrBmp.height + pad * 2, Bitmap.Config.ARGB_8888)
    val canvas = AndroidCanvas(outBmp)
    canvas.drawColor(android.graphics.Color.WHITE)
    canvas.drawBitmap(qrBmp, pad.toFloat(), pad.toFloat(), AndroidPaint(AndroidPaint.FILTER_BITMAP_FLAG))

    return runCatching {
        val filename = "Velo_Bili_QR_${System.currentTimeMillis()}.png"
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, filename)
            put(MediaStore.Images.Media.MIME_TYPE, "image/png")
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/Velo")
                put(MediaStore.Images.Media.IS_PENDING, 1)
            }
        }
        val resolver = context.contentResolver
        val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values) ?: return false
        resolver.openOutputStream(uri)?.use { os ->
            outBmp.compress(Bitmap.CompressFormat.PNG, 100, os)
        } ?: return false
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            values.clear()
            values.put(MediaStore.Images.Media.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
        }
        true
    }.getOrDefault(false)
}

private fun openBilibiliApp(context: Context) {
    val pm = context.packageManager
    val candidates = listOf("tv.danmaku.bili", "com.bilibili.app.in", "com.bilibili.app.blue")
    for (pkg in candidates) {
        val launch = pm.getLaunchIntentForPackage(pkg)
        if (launch != null) {
            launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            context.startActivity(launch)
            return
        }
    }
    Toast.makeText(context, "未检测到已安装的哔哩哔哩 App，可使用「手机网页登录」", Toast.LENGTH_LONG).show()
}
