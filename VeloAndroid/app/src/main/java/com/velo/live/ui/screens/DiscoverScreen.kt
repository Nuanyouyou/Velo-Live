package com.velo.live.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import coil.request.ImageRequest
import com.velo.live.data.model.CategoryItem
import com.velo.live.data.model.DiscoverRoom
import com.velo.live.data.model.FavoriteRoom
import com.velo.live.data.model.Platform
import com.velo.live.data.model.SearchRoomResult
import com.velo.live.data.platform.HttpHelper
import com.velo.live.data.platform.LiveRepository
import com.velo.live.data.storage.AppSettings
import com.velo.live.ui.components.AnimatedHeartButton
import com.velo.live.ui.components.PlatformBadgeIcon
import com.velo.live.ui.components.StatusDot
import com.velo.live.ui.components.VeloLogoIcon
import com.velo.live.ui.components.formatViewers
import com.velo.live.ui.theme.LocalAtelierColors
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlin.math.abs

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DiscoverScreen(
    defaultPlatform: Platform,
    settings: AppSettings,
    favorites: List<FavoriteRoom>,
    onToggleTheme: () -> Unit,
    onOpenRoom: (Platform, String) -> Unit,
    onToggleFavorite: (DiscoverRoom) -> Unit,
) {
    val c = LocalAtelierColors.current
    val scope = rememberCoroutineScope()

    var selectedPlatform by remember(defaultPlatform) { mutableStateOf(defaultPlatform) }
    var categories by remember { mutableStateOf<List<CategoryItem>>(listOf(CategoryItem("0", "全部热门", "热门"))) }
    var selectedCategoryId by remember { mutableStateOf("0") }

    // 焦点主推大卡锚定当前平台（切换下方分区时不销毁不闪烁）
    var spotlightRoom by remember { mutableStateOf<DiscoverRoom?>(null) }
    var rooms by remember { mutableStateOf<List<DiscoverRoom>>(emptyList()) }
    var currentPage by remember { mutableIntStateOf(1) }
    var totalPages by remember { mutableIntStateOf(1) }
    var initialLoading by remember { mutableStateOf(false) }
    var categoryLoading by remember { mutableStateOf(false) }
    var loadingMore by remember { mutableStateOf(false) }
    var isPullRefreshing by remember { mutableStateOf(false) }
    var errorMsg by remember { mutableStateOf<String?>(null) }

    // 平台级缓存（切分区/切平台零闪烁秒响应）
    val roomsCache = remember { mutableStateMapOf<String, List<DiscoverRoom>>() }
    val categoriesCache = remember { mutableStateMapOf<Platform, List<CategoryItem>>() }
    var activeLoadJob by remember { mutableStateOf<Job?>(null) }

    // 极轻量 GPU 合成层微淡入（零双重挂载，120Hz 顺滑）
    val gridAlpha = remember { Animatable(1f) }

    var searchOpen by remember { mutableStateOf(false) }
    var searchQuery by remember { mutableStateOf("") }
    var searchPlatform by remember { mutableStateOf<Platform?>(null) } // null = 全平台三端同搜
    var searchResults by remember { mutableStateOf<List<SearchRoomResult>>(emptyList()) }
    var searchLoading by remember { mutableStateOf(false) }
    var searchPerformed by remember { mutableStateOf(false) }
    var searchJob by remember { mutableStateOf<Job?>(null) }

    val favKeys = remember(favorites) { favorites.map { "${it.platform.id}:${it.roomId}" }.toSet() }

    fun triggerSoftFade() {
        scope.launch {
            gridAlpha.snapTo(0.76f)
            gridAlpha.animateTo(1f, tween(140))
        }
    }

    fun launchLoadRooms(
        platform: Platform,
        catId: String,
        page: Int,
        append: Boolean,
        isCatSwitch: Boolean,
        isPullRefresh: Boolean = false,
    ) {
        if (!append) {
            activeLoadJob?.cancel()
        }
        val cacheKey = "${platform.id}:$catId"
        if (!append && page == 1 && !isPullRefresh) {
            val cached = roomsCache[cacheKey]
            if (!cached.isNullOrEmpty()) {
                rooms = cached
                if (spotlightRoom == null || !isCatSwitch) {
                    spotlightRoom = cached.firstOrNull()
                }
                triggerSoftFade()
            }
        }
        activeLoadJob = scope.launch {
            when {
                append -> loadingMore = true
                isPullRefresh -> {
                    isPullRefreshing = true
                    roomsCache.remove(cacheKey)
                }
                isCatSwitch -> categoryLoading = true
                else -> initialLoading = rooms.isEmpty()
            }
            errorMsg = null
            runCatching {
                LiveRepository.fetchDiscoverRooms(platform, catId, page)
            }.onSuccess { result ->
                // 若用户已快速切走平台/分区，丢弃过时响应
                if (platform != selectedPlatform || (!append && catId != selectedCategoryId)) return@onSuccess
                val merged = if (append) {
                    (rooms + result.rooms).distinctBy { "${it.platform.id}:${it.roomId}" }
                } else {
                    result.rooms
                }
                val hadCached = !append && roomsCache[cacheKey] != null
                rooms = merged
                if (page == 1 && !append) {
                    roomsCache[cacheKey] = merged
                    val isAllHotCat = catId == "0" || catId == "0:0"
                    if (spotlightRoom == null || !isCatSwitch || (isPullRefresh && isAllHotCat)) {
                        spotlightRoom = merged.firstOrNull()
                    }
                    if (!hadCached || isPullRefresh) triggerSoftFade()
                }
                currentPage = result.page
                totalPages = result.totalPages
            }.onFailure { e ->
                if (platform == selectedPlatform && !append && rooms.isEmpty()) {
                    errorMsg = HttpHelper.friendlyNetworkError(e, "加载直播列表失败")
                }
            }
            initialLoading = false
            categoryLoading = false
            loadingMore = false
            isPullRefreshing = false
        }
    }

    LaunchedEffect(selectedPlatform) {
        val defaultCat = if (selectedPlatform == Platform.BILIBILI) "0:0" else "0"
        val cachedCats = categoriesCache[selectedPlatform]
        categories = cachedCats ?: listOf(CategoryItem(defaultCat, "全部热门", "热门"))
        val initialCatId = categories.firstOrNull()?.id ?: defaultCat
        selectedCategoryId = initialCatId

        val cachedRooms = roomsCache["${selectedPlatform.id}:$initialCatId"]
        spotlightRoom = cachedRooms?.firstOrNull()
        rooms = cachedRooms.orEmpty()

        if (cachedCats == null) {
            launch {
                val targetPlat = selectedPlatform
                runCatching { LiveRepository.fetchCategories(targetPlat) }
                    .onSuccess { groups ->
                        val flat = groups.flatMap { it.items }.distinctBy { it.id }
                        val merged = buildList {
                            if (flat.none { it.id == "0" || it.id == "0:0" || it.id == "all" }) {
                                add(CategoryItem(defaultCat, "全部热门", "热门"))
                            }
                            addAll(flat.take(18))
                        }
                        categoriesCache[targetPlat] = merged
                        if (selectedPlatform == targetPlat) {
                            categories = merged
                            if (merged.isNotEmpty() && selectedCategoryId == defaultCat) {
                                selectedCategoryId = merged.first().id
                            }
                        }
                    }
            }
        }
        launchLoadRooms(selectedPlatform, initialCatId, 1, append = false, isCatSwitch = false)
    }

    fun isDirectRoomInput(q: String): Boolean {
        val low = q.lowercase()
        if (low.contains("huya.com") || low.contains("douyu.com") || low.contains("bilibili.com") || low.contains("b23.tv") || low.startsWith("http://") || low.startsWith("https://")) {
            return true
        }
        return q.matches(Regex("^\\d{1,12}$"))
    }

    fun executeStreamerSearch(queryText: String, targetPlat: Platform?) {
        val q = queryText.trim()
        if (q.isEmpty()) return
        searchJob?.cancel()
        searchLoading = true
        searchPerformed = true
        searchJob = scope.launch {
            val res = runCatching {
                LiveRepository.searchRooms(targetPlat, q, settings)
            }.getOrDefault(emptyList())
            searchResults = res
            searchLoading = false
        }
    }

    fun submitSearch() {
        val q = searchQuery.trim()
        if (q.isBlank()) return
        if (isDirectRoomInput(q)) {
            val detected = Platform.detectFromInput(q, searchPlatform ?: selectedPlatform)
            searchOpen = false
            onOpenRoom(detected, q)
        } else {
            executeStreamerSearch(q, searchPlatform)
        }
    }

    val hero = spotlightRoom ?: rooms.firstOrNull()
    val isHotAll = selectedCategoryId == "0" || selectedCategoryId == "0:0"
    val gridRows = remember(rooms, hero, isHotAll) {
        val filtered = if (isHotAll && hero != null && rooms.size > 1) {
            rooms.filterNot { it.roomId == hero.roomId && it.platform == hero.platform }
        } else {
            rooms
        }
        filtered.chunked(2)
    }

    val pullRefreshState = rememberPullToRefreshState()

    Box(modifier = Modifier.fillMaxSize()) {
        PullToRefreshBox(
            isRefreshing = isPullRefreshing,
            onRefresh = {
                HttpHelper.evictAllConnections()
                launchLoadRooms(
                    platform = selectedPlatform,
                    catId = selectedCategoryId,
                    page = 1,
                    append = false,
                    isCatSwitch = false,
                    isPullRefresh = true,
                )
            },
            state = pullRefreshState,
            indicator = {
                PullToRefreshDefaults.Indicator(
                    state = pullRefreshState,
                    isRefreshing = isPullRefreshing,
                    containerColor = c.surface,
                    color = c.accent,
                    modifier = Modifier
                        .align(Alignment.TopCenter)
                        .statusBarsPadding(),
                )
            },
            modifier = Modifier.fillMaxSize(),
        ) {
        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding(),
            contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = 8.dp, bottom = 104.dp),
        ) {
            // 1. 顶部品牌栏：左「流帧 VELO」+ 右「搜索圆钮 + 深浅色圆钮」
            item(key = "topbar") {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 4.dp, bottom = 11.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        VeloLogoIcon(size = 24.dp, tint = c.accent)
                        Text(
                            text = "流帧直播",
                            color = c.textPrimary,
                            fontSize = 18.5.sp,
                            fontWeight = FontWeight.ExtraBold,
                            letterSpacing = (-0.3).sp,
                        )
                        Text(
                            text = "VELO LIVE",
                            color = c.accent,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Bold,
                            letterSpacing = 0.7.sp,
                        )
                    }

                    Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                        CircleTopButton(onClick = { searchOpen = true }) {
                            Icon(Icons.Rounded.Search, "搜索", tint = c.textPrimary, modifier = Modifier.size(19.dp))
                        }
                        CircleTopButton(onClick = onToggleTheme) {
                            AnimatedContent(
                                targetState = c.isDark,
                                transitionSpec = { fadeIn(tween(180)).togetherWith(fadeOut(tween(150))) },
                                label = "themeIcon",
                            ) { dark ->
                                Icon(
                                    imageVector = if (dark) Icons.Rounded.LightMode else Icons.Rounded.DarkMode,
                                    contentDescription = "切换主题",
                                    tint = c.textPrimary,
                                    modifier = Modifier.size(18.dp),
                                )
                            }
                        }
                    }
                }
            }

            // 2. 三平台 GPU 合成层平滑滑动胶囊切换栏（无橙色小点 + 120Hz 零 Layout 开销）
            item(key = "platforms") {
                val plats = Platform.entries
                val activeIdx = plats.indexOf(selectedPlatform).coerceAtLeast(0)
                val density = LocalDensity.current
                BoxWithConstraints(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(bottom = 12.dp)
                        .height(44.dp)
                        .clip(CircleShape)
                        .background(c.well)
                        .padding(4.dp),
                ) {
                    val segW = maxWidth / plats.size.toFloat()
                    val segWPx = with(density) { segW.toPx() }
                    val sliderXPx by animateFloatAsState(
                        targetValue = segWPx * activeIdx,
                        animationSpec = spring(
                            dampingRatio = 0.80f,
                            stiffness = Spring.StiffnessMedium,
                        ),
                        label = "platformPillSlidePx",
                    )

                    // GPU 合成层滑动的选中胶囊底板（translationX 不触发布局重算）
                    Box(
                        modifier = Modifier
                            .graphicsLayer { translationX = sliderXPx }
                            .width(segW)
                            .fillMaxHeight()
                            .shadow(
                                elevation = if (c.isDark) 5.dp else 3.dp,
                                shape = CircleShape,
                                ambientColor = c.accent.copy(alpha = 0.22f),
                            )
                            .clip(CircleShape)
                            .background(c.surface)
                            .border(1.dp, c.accentBorder, CircleShape),
                    )

                    Row(modifier = Modifier.fillMaxSize()) {
                        plats.forEach { plat ->
                            val active = plat == selectedPlatform
                            val txtCol by animateColorAsState(
                                targetValue = if (active) c.textPrimary else c.textSecondary,
                                animationSpec = tween(180),
                                label = "platTxt_${plat.id}",
                            )
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.Center,
                                modifier = Modifier
                                    .weight(1f)
                                    .fillMaxHeight()
                                    .clip(CircleShape)
                                    .clickable(
                                        interactionSource = remember { MutableInteractionSource() },
                                        indication = null,
                                    ) {
                                        if (selectedPlatform != plat) selectedPlatform = plat
                                    },
                            ) {
                                PlatformBadgeIcon(platform = plat, size = 18.dp)
                                Spacer(Modifier.width(6.dp))
                                Text(
                                    text = plat.shortName,
                                    color = txtCol,
                                    fontSize = 13.sp,
                                    fontWeight = if (active) FontWeight.Bold else FontWeight.SemiBold,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                            }
                        }
                    }
                }
            }

            // 3. 焦点推荐大卡片（与上方平台栏间距 = 12dp）
            if (initialLoading && hero == null && rooms.isEmpty()) {
                item(key = "loading") {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(320.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            CircularProgressIndicator(color = c.accent, strokeWidth = 2.8.dp, modifier = Modifier.size(30.dp))
                            Spacer(Modifier.height(12.dp))
                            Text("正在加载 ${selectedPlatform.displayName}…", color = c.textMuted, fontSize = 13.sp)
                        }
                    }
                }
            } else if (errorMsg != null && rooms.isEmpty()) {
                item(key = "error") {
                    Surface(
                        shape = RoundedCornerShape(18.dp),
                        color = c.surface,
                        modifier = Modifier
                            .fillMaxWidth()
                            .border(1.dp, c.borderSubtle, RoundedCornerShape(18.dp)),
                    ) {
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            modifier = Modifier.padding(24.dp),
                        ) {
                            Text(errorMsg.orEmpty(), color = c.textSecondary, fontSize = 13.sp)
                            Spacer(Modifier.height(12.dp))
                            Button(
                                onClick = {
                                    HttpHelper.evictAllConnections()
                                    launchLoadRooms(selectedPlatform, selectedCategoryId, 1, append = false, isCatSwitch = false)
                                },
                                colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.accentFg),
                                shape = CircleShape,
                            ) {
                                Text("重新加载", fontWeight = FontWeight.Bold)
                            }
                        }
                    }
                }
            } else {
                if (hero != null) {
                    item(key = "hero_stage") {
                        HeroRoomCard(
                            room = hero,
                            onOpen = { onOpenRoom(hero.platform, hero.roomId) },
                        )
                        // 与上方「平台栏 → 大卡片」保持一致的 12dp 呼吸间距（含下方分区栏内边距）
                        Spacer(Modifier.height(10.dp))
                    }
                }

                // 4. 分区切换栏：与大卡片、下方小卡片上下间距完全一致（均为 12dp），GPU 滑块丝滑无卡顿
                item(key = "categories_below_hero") {
                    SlidingCategoryBar(
                        categories = categories,
                        selectedId = selectedCategoryId,
                        loading = categoryLoading,
                        onSelect = { cat ->
                            if (selectedCategoryId != cat.id) {
                                selectedCategoryId = cat.id
                                launchLoadRooms(selectedPlatform, cat.id, 1, append = false, isCatSwitch = true)
                            }
                        },
                    )
                    Spacer(Modifier.height(10.dp))
                }

                // 5. 原生 LazyColumn 懒加载 2 列直播间小卡片（每帧仅渲染可见 4~6 张，彻底根治卡顿！）
                items(
                    items = gridRows,
                    key = { pair ->
                        val first = pair.first()
                        val second = pair.getOrNull(1)
                        "${first.platform.id}:${first.roomId}_${second?.roomId.orEmpty()}"
                    },
                ) { pair ->
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(9.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(bottom = 9.dp)
                            .graphicsLayer { alpha = gridAlpha.value },
                    ) {
                        pair.forEach { room ->
                            val isFav = favKeys.contains("${room.platform.id}:${room.roomId}")
                            PosterRoomCard(
                                room = room,
                                isFavorite = isFav,
                                onOpen = { onOpenRoom(room.platform, room.roomId) },
                                onToggleFavorite = { onToggleFavorite(room) },
                                modifier = Modifier.weight(1f),
                            )
                        }
                        if (pair.size == 1) {
                            Spacer(Modifier.weight(1f))
                        }
                    }
                }

                // 加载更多
                if (currentPage < totalPages && rooms.isNotEmpty()) {
                    item(key = "load_more") {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(top = 6.dp, bottom = 10.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Surface(
                                shape = CircleShape,
                                color = c.well,
                                modifier = Modifier
                                    .clip(CircleShape)
                                    .clickable(enabled = !loadingMore) {
                                        launchLoadRooms(selectedPlatform, selectedCategoryId, currentPage + 1, append = true, isCatSwitch = false)
                                    },
                            ) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 9.dp),
                                ) {
                                    if (loadingMore) {
                                        CircularProgressIndicator(
                                            color = c.accent,
                                            strokeWidth = 2.dp,
                                            modifier = Modifier.size(14.dp),
                                        )
                                        Spacer(Modifier.width(8.dp))
                                    }
                                    Text(
                                        text = if (loadingMore) "正在加载更多…" else "加载更多直播间",
                                        color = c.textSecondary,
                                        fontSize = 12.5.sp,
                                        fontWeight = FontWeight.SemiBold,
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
        }

        // 顶部悬浮搜索抽屉
        AnimatedVisibility(
            visible = searchOpen,
            enter = fadeIn(tween(180)),
            exit = fadeOut(tween(160)),
            modifier = Modifier.fillMaxSize(),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(Color(0x6B0E0D0B))
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                    ) { searchOpen = false },
            ) {
                Surface(
                    shape = RoundedCornerShape(22.dp),
                    color = c.surface,
                    shadowElevation = 18.dp,
                    modifier = Modifier
                        .fillMaxWidth()
                        .statusBarsPadding()
                        .padding(horizontal = 16.dp, vertical = 14.dp)
                        .border(1.dp, c.borderSubtle, RoundedCornerShape(22.dp))
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                        ) {},
                ) {
                    Column(
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                        modifier = Modifier.padding(14.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(44.dp)
                                .clip(CircleShape)
                                .background(c.well)
                                .padding(horizontal = 14.dp),
                        ) {
                            Icon(Icons.Rounded.Search, null, tint = c.accent, modifier = Modifier.size(19.dp))
                            BasicTextField(
                                value = searchQuery,
                                onValueChange = {
                                    searchQuery = it
                                    if (it.isBlank()) {
                                        searchResults = emptyList()
                                        searchPerformed = false
                                    }
                                },
                                singleLine = true,
                                textStyle = TextStyle(color = c.textPrimary, fontSize = 14.sp),
                                cursorBrush = SolidColor(c.accent),
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                                keyboardActions = KeyboardActions(onSearch = { submitSearch() }),
                                decorationBox = { inner ->
                                    Box(contentAlignment = Alignment.CenterStart) {
                                        if (searchQuery.isEmpty()) {
                                            Text("搜主播名、房间号或粘贴直播间链接…", color = c.textMuted, fontSize = 13.sp)
                                        }
                                        inner()
                                    }
                                },
                                modifier = Modifier.weight(1f),
                            )
                            if (searchQuery.isNotEmpty()) {
                                Icon(
                                    Icons.Rounded.Close,
                                    "清除",
                                    tint = c.textMuted,
                                    modifier = Modifier
                                        .size(18.dp)
                                        .clickable {
                                            searchQuery = ""
                                            searchResults = emptyList()
                                            searchPerformed = false
                                        },
                                )
                            }
                        }

                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Row(
                                horizontalArrangement = Arrangement.spacedBy(5.dp),
                                modifier = Modifier
                                    .weight(1f)
                                    .horizontalScroll(rememberScrollState()),
                            ) {
                                val allSel = searchPlatform == null
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    modifier = Modifier
                                        .height(30.dp)
                                        .clip(CircleShape)
                                        .background(if (allSel) c.accentSoft else c.well)
                                        .border(1.dp, if (allSel) c.accentBorder else Color.Transparent, CircleShape)
                                        .clickable {
                                            searchPlatform = null
                                            if (searchQuery.isNotBlank() && !isDirectRoomInput(searchQuery.trim())) {
                                                executeStreamerSearch(searchQuery, null)
                                            }
                                        }
                                        .padding(horizontal = 10.dp),
                                ) {
                                    Text(
                                        text = "全平台",
                                        color = if (allSel) c.accent else c.textSecondary,
                                        fontSize = 11.5.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        maxLines = 1,
                                    )
                                }
                                Platform.entries.forEach { p ->
                                    val sel = p == searchPlatform
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                                        modifier = Modifier
                                            .height(30.dp)
                                            .clip(CircleShape)
                                            .background(if (sel) c.accentSoft else c.well)
                                            .border(1.dp, if (sel) c.accentBorder else Color.Transparent, CircleShape)
                                            .clickable {
                                                searchPlatform = p
                                                if (searchQuery.isNotBlank() && !isDirectRoomInput(searchQuery.trim())) {
                                                    executeStreamerSearch(searchQuery, p)
                                                }
                                            }
                                            .padding(horizontal = 9.dp),
                                    ) {
                                        PlatformBadgeIcon(p, size = 13.dp)
                                        Text(
                                            text = p.shortName,
                                            color = if (sel) c.accent else c.textSecondary,
                                            fontSize = 11.5.sp,
                                            fontWeight = FontWeight.SemiBold,
                                            maxLines = 1,
                                        )
                                    }
                                }
                            }

                            Spacer(Modifier.width(8.dp))
                            Button(
                                onClick = { submitSearch() },
                                enabled = searchQuery.isNotBlank(),
                                shape = CircleShape,
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                                colors = ButtonDefaults.buttonColors(containerColor = c.accent, contentColor = c.accentFg),
                                modifier = Modifier
                                    .height(32.dp)
                                    .defaultMinSize(minWidth = 1.dp, minHeight = 1.dp),
                            ) {
                                Text(
                                    text = if (isDirectRoomInput(searchQuery.trim())) "直达" else "搜索",
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.Bold,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                            }
                        }

                        // 搜索结果区域
                        if (searchLoading) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.Center,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(vertical = 18.dp),
                            ) {
                                CircularProgressIndicator(color = c.accent, strokeWidth = 2.dp, modifier = Modifier.size(18.dp))
                                Spacer(Modifier.width(8.dp))
                                Text("正在搜索主播直播间…", color = c.textMuted, fontSize = 12.5.sp)
                            }
                        } else if (searchPerformed) {
                            val qTrim = searchQuery.trim()
                            HorizontalDivider(color = c.borderSubtle)
                            if (searchResults.isEmpty()) {
                                Column(
                                    horizontalAlignment = Alignment.CenterHorizontally,
                                    verticalArrangement = Arrangement.spacedBy(8.dp),
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(vertical = 14.dp),
                                ) {
                                    Text("未找到「$qTrim」相关主播", color = c.textSecondary, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                                    if (qTrim.isNotEmpty()) {
                                        TextButton(onClick = {
                                            val p = searchPlatform ?: selectedPlatform
                                            searchOpen = false
                                            onOpenRoom(p, qTrim)
                                        }) {
                                            Text("直接当作房间号进入 ($qTrim)", color = c.accent, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                                        }
                                    }
                                }
                            } else {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    modifier = Modifier.fillMaxWidth(),
                                ) {
                                    Text(
                                        text = "找到 ${searchResults.size} 个相关直播间",
                                        color = c.textMuted,
                                        fontSize = 11.5.sp,
                                        fontWeight = FontWeight.SemiBold,
                                    )
                                    if (qTrim.isNotEmpty()) {
                                        Text(
                                            text = "当作房间号直达 →",
                                            color = c.accent,
                                            fontSize = 11.5.sp,
                                            fontWeight = FontWeight.Bold,
                                            modifier = Modifier.clickable {
                                                val p = searchPlatform ?: selectedPlatform
                                                searchOpen = false
                                                onOpenRoom(p, qTrim)
                                            },
                                        )
                                    }
                                }
                                LazyColumn(
                                    verticalArrangement = Arrangement.spacedBy(8.dp),
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .heightIn(max = 360.dp),
                                ) {
                                    items(
                                        items = searchResults,
                                        key = { "${it.platform.id}:${it.roomId}" },
                                    ) { item ->
                                        val ctx = LocalContext.current
                                        val avatarReq = remember(item.avatar, item.cover) {
                                            ImageRequest.Builder(ctx)
                                                .data(item.avatar.ifBlank { item.cover })
                                                .size(96, 96)
                                                .build()
                                        }
                                        Row(
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .clip(RoundedCornerShape(14.dp))
                                                .background(c.well)
                                                .clickable {
                                                    searchOpen = false
                                                    onOpenRoom(item.platform, item.roomId)
                                                }
                                                .padding(horizontal = 10.dp, vertical = 8.dp),
                                        ) {
                                            Box(modifier = Modifier.size(40.dp)) {
                                                AsyncImage(
                                                    model = avatarReq,
                                                    contentDescription = item.streamer,
                                                    contentScale = ContentScale.Crop,
                                                    modifier = Modifier
                                                        .fillMaxSize()
                                                        .clip(CircleShape)
                                                        .background(c.surface),
                                                )
                                                Box(
                                                    modifier = Modifier
                                                        .align(Alignment.BottomEnd)
                                                        .size(10.dp)
                                                        .clip(CircleShape)
                                                        .background(if (item.isLive) c.liveGreen else c.offlineRed)
                                                        .border(1.5.dp, c.well, CircleShape),
                                                )
                                            }
                                            Column(modifier = Modifier.weight(1f)) {
                                                Row(
                                                    verticalAlignment = Alignment.CenterVertically,
                                                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                                                ) {
                                                    Text(
                                                        text = item.streamer,
                                                        color = c.textPrimary,
                                                        fontSize = 13.sp,
                                                        fontWeight = FontWeight.Bold,
                                                        maxLines = 1,
                                                        overflow = TextOverflow.Ellipsis,
                                                        modifier = Modifier.weight(1f, fill = false),
                                                    )
                                                    PlatformBadgeIcon(item.platform, size = 13.dp)
                                                }
                                                Text(
                                                    text = item.title.ifBlank { if (item.isLive) "正在直播中" else "暂未开播" },
                                                    color = c.textSecondary,
                                                    fontSize = 11.5.sp,
                                                    maxLines = 1,
                                                    overflow = TextOverflow.Ellipsis,
                                                )
                                                Row(
                                                    verticalAlignment = Alignment.CenterVertically,
                                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                                ) {
                                                    Text(
                                                        text = if (item.isLive) "直播中" else "未开播",
                                                        color = if (item.isLive) c.liveGreen else c.offlineRed,
                                                        fontSize = 10.5.sp,
                                                        fontWeight = FontWeight.Bold,
                                                    )
                                                    Text(
                                                        text = "#${item.roomId}",
                                                        color = c.textMuted,
                                                        fontSize = 10.5.sp,
                                                    )
                                                    if (item.viewerCount > 0) {
                                                        Text(
                                                            text = "· ${formatViewers(item.viewerCount)}",
                                                            color = c.textMuted,
                                                            fontSize = 10.5.sp,
                                                        )
                                                    }
                                                }
                                            }
                                            Icon(
                                                Icons.Rounded.PlayArrow,
                                                contentDescription = "进入",
                                                tint = c.accent,
                                                modifier = Modifier.size(20.dp),
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * 零卡顿 GPU 合成层滑动胶囊分区条（仅当坐标实际变动时更新测量，translationX 不触发 Layout）
 */
@Composable
private fun SlidingCategoryBar(
    categories: List<CategoryItem>,
    selectedId: String,
    loading: Boolean,
    onSelect: (CategoryItem) -> Unit,
) {
    val c = LocalAtelierColors.current
    val density = LocalDensity.current
    val scrollState = rememberScrollState()
    val chipBounds = remember { mutableStateMapOf<String, Pair<Float, Float>>() }

    val activeBounds = chipBounds[selectedId]
    val targetXPx = activeBounds?.first ?: 0f
    val targetWDp = with(density) { (activeBounds?.second ?: 0f).toDp() }

    val animXPx by animateFloatAsState(
        targetValue = targetXPx,
        animationSpec = spring(dampingRatio = 0.82f, stiffness = Spring.StiffnessMedium),
        label = "catPillXPx",
    )
    val animWDp by animateDpAsState(
        targetValue = targetWDp,
        animationSpec = spring(dampingRatio = 0.82f, stiffness = Spring.StiffnessMedium),
        label = "catPillWDp",
    )

    LaunchedEffect(selectedId) {
        val bounds = chipBounds[selectedId]
        if (bounds != null) {
            val targetScroll = (bounds.first - 120f).toInt().coerceAtLeast(0)
            scrollState.animateScrollTo(targetScroll)
        }
    }

    Column(modifier = Modifier.fillMaxWidth()) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(scrollState)
                .padding(vertical = 2.dp),
        ) {
            if (activeBounds != null && animWDp > 0.dp) {
                Box(
                    modifier = Modifier
                        .graphicsLayer { translationX = animXPx }
                        .width(animWDp)
                        .height(30.dp)
                        .clip(CircleShape)
                        .background(c.accent),
                )
            }

            Row(
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                categories.forEach { cat ->
                    val active = cat.id == selectedId
                    val fg by animateColorAsState(
                        targetValue = if (active) c.accentFg else c.textSecondary,
                        animationSpec = tween(160),
                        label = "catFg_${cat.id}",
                    )
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier = Modifier
                            .height(30.dp)
                            .onGloballyPositioned { coords ->
                                val x = coords.positionInParent().x
                                val w = coords.size.width.toFloat()
                                if (w > 0f) {
                                    val prev = chipBounds[cat.id]
                                    if (prev == null || abs(prev.first - x) > 0.5f || abs(prev.second - w) > 0.5f) {
                                        chipBounds[cat.id] = x to w
                                    }
                                }
                            }
                            .clip(CircleShape)
                            .clickable(
                                interactionSource = remember { MutableInteractionSource() },
                                indication = null,
                            ) { onSelect(cat) }
                            .padding(horizontal = 12.dp),
                    ) {
                        Text(
                            text = cat.name,
                            color = fg,
                            fontSize = 12.5.sp,
                            fontWeight = if (active) FontWeight.Bold else FontWeight.SemiBold,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }
        }

        if (loading) {
            LinearProgressIndicator(
                color = c.accent,
                trackColor = Color.Transparent,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 3.dp)
                    .height(1.8.dp)
                    .clip(CircleShape),
            )
        }
    }
}

@Composable
fun CircleTopButton(
    onClick: () -> Unit,
    content: @Composable () -> Unit,
) {
    val c = LocalAtelierColors.current
    Surface(
        shape = CircleShape,
        color = c.surface,
        shadowElevation = if (c.isDark) 4.dp else 2.5.dp,
        modifier = Modifier
            .size(37.dp)
            .border(1.dp, c.borderSubtle, CircleShape)
            .clip(CircleShape)
            .clickable(onClick = onClick),
    ) {
        Box(contentAlignment = Alignment.Center) {
            content()
        }
    }
}

@Composable
private fun HeroRoomCard(
    room: DiscoverRoom,
    onOpen: () -> Unit,
) {
    val c = LocalAtelierColors.current
    val ctx = LocalContext.current
    val coverReq = remember(room.cover) {
        ImageRequest.Builder(ctx)
            .data(room.cover)
            .size(960, 540)
            .crossfade(160)
            .build()
    }
    val avatarReq = remember(room.avatar, room.cover) {
        ImageRequest.Builder(ctx)
            .data(room.avatar.ifBlank { room.cover })
            .size(96, 96)
            .crossfade(120)
            .build()
    }

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .aspectRatio(16f / 9.2f)
            .shadow(8.dp, RoundedCornerShape(17.dp), ambientColor = Color(0x441C140E))
            .clip(RoundedCornerShape(17.dp))
            .background(Color(0xFF1B1612))
            .clickable(onClick = onOpen),
    ) {
        AsyncImage(
            model = coverReq,
            contentDescription = room.title,
            contentScale = ContentScale.Crop,
            modifier = Modifier.fillMaxSize(),
        )
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to Color(0x4711100E),
                        0.38f to Color(0x0A11100E),
                        1.0f to Color(0xDF11100E),
                    )
                ),
        )

        Row(
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
                .fillMaxWidth()
                .padding(10.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                modifier = Modifier
                    .height(24.dp)
                    .clip(CircleShape)
                    .background(Color(0xA311100E))
                    .padding(horizontal = 8.5.dp),
            ) {
                StatusDot(color = c.liveGreen, size = 5.5.dp)
                PlatformBadgeIcon(room.platform, size = 13.5.dp)
                Text(
                    text = room.category.ifBlank { room.platform.shortName },
                    color = Color(0xFFF4F0E8),
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                )
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .height(24.dp)
                    .clip(CircleShape)
                    .background(Color(0xA311100E))
                    .padding(horizontal = 8.5.dp),
            ) {
                val badgeTxt = buildString {
                    append("${formatViewers(room.viewerCount)} 热度")
                    if (room.blurayRate.isNotBlank()) append(" · ${room.blurayRate}")
                }
                Text(
                    text = badgeTxt,
                    color = Color(0xFFF4F0E8),
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                )
            }
        }

        Column(
            verticalArrangement = Arrangement.spacedBy(6.dp),
            modifier = Modifier
                .align(Alignment.BottomStart)
                .fillMaxWidth()
                .padding(11.dp),
        ) {
            Text(
                text = room.title,
                color = Color(0xFFFFFDFB),
                fontSize = 15.sp,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(7.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    AsyncImage(
                        model = avatarReq,
                        contentDescription = room.streamer,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier
                            .size(26.dp)
                            .clip(CircleShape)
                            .border(1.2.dp, Color(0x59FFFDFB), CircleShape),
                    )
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = room.streamer,
                            color = Color(0xFFFFFDFB),
                            fontSize = 12.5.sp,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = "精选推荐 · 房间 ${room.roomId}",
                            color = Color(0xB8F4F0E8),
                            fontSize = 10.sp,
                            maxLines = 1,
                        )
                    }
                }

                Spacer(Modifier.width(8.dp))
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(3.5.dp),
                    modifier = Modifier
                        .height(29.dp)
                        .clip(CircleShape)
                        .background(c.accent)
                        .clickable(onClick = onOpen)
                        .padding(horizontal = 11.dp),
                ) {
                    Icon(Icons.Rounded.PlayArrow, null, tint = c.accentFg, modifier = Modifier.size(14.5.dp))
                    Text(
                        text = "立即观看",
                        color = c.accentFg,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
    }
}

/**
 * 电脑端横向黄金比例直播间小卡片：
 * 16:8.5 修长封面 + 精致微缩角标（左上画质 / 左下热度 / 右上 PC 同款跳动爱心）+ 紧凑单行信息底栏
 */
@Composable
private fun PosterRoomCard(
    room: DiscoverRoom,
    isFavorite: Boolean,
    onOpen: () -> Unit,
    onToggleFavorite: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = LocalAtelierColors.current
    val ctx = LocalContext.current
    val coverReq = remember(room.cover) {
        ImageRequest.Builder(ctx)
            .data(room.cover)
            .size(480, 270)
            .crossfade(120)
            .build()
    }
    val avatarReq = remember(room.avatar, room.cover) {
        ImageRequest.Builder(ctx)
            .data(room.avatar.ifBlank { room.cover })
            .size(64, 64)
            .build()
    }

    Surface(
        shape = RoundedCornerShape(12.dp),
        color = c.surface,
        shadowElevation = if (c.isDark) 3.dp else 1.5.dp,
        modifier = modifier
            .border(1.dp, c.borderSubtle, RoundedCornerShape(12.dp))
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClick = onOpen),
    ) {
        Column {
            // 修长宽屏封面（整体卡片比例接近电脑端横向黄金长方形）
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .aspectRatio(16f / 8.5f)
                    .background(Color(0xFF1A1714)),
            ) {
                AsyncImage(
                    model = coverReq,
                    contentDescription = room.title,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(
                            Brush.verticalGradient(
                                0.0f to Color.Transparent,
                                0.58f to Color.Transparent,
                                1.0f to Color(0x9A11100E),
                            )
                        ),
                )

                // 左上角精致微缩画质标
                if (room.blurayRate.isNotBlank()) {
                    Box(
                        modifier = Modifier
                            .align(Alignment.TopStart)
                            .padding(4.dp)
                            .clip(RoundedCornerShape(4.5.dp))
                            .background(Color(0xA611100E))
                            .padding(horizontal = 4.5.dp, vertical = 1.dp),
                    ) {
                        Text(
                            text = room.blurayRate,
                            color = Color(0xFFF4F0E8),
                            fontSize = 8.5.sp,
                            lineHeight = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                        )
                    }
                }

                // 右上角精致小巧 PC 同款跳动 + 光环扩散关注爱心
                AnimatedHeartButton(
                    isFavorite = isFavorite,
                    onClick = onToggleFavorite,
                    buttonSize = 22.dp,
                    iconSize = 11.5.dp,
                    modifier = Modifier
                        .align(Alignment.TopEnd)
                        .padding(4.dp),
                )

                // 左下角精致微缩热度标签
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(2.5.dp),
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .padding(4.dp)
                        .clip(CircleShape)
                        .background(Color(0xA611100E))
                        .padding(horizontal = 5.dp, vertical = 1.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Visibility,
                        contentDescription = null,
                        tint = Color(0xDCF4F0E8),
                        modifier = Modifier.size(9.dp),
                    )
                    Text(
                        text = formatViewers(room.viewerCount),
                        color = Color(0xFFF4F0E8),
                        fontSize = 9.sp,
                        lineHeight = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                    )
                }
            }

            // 紧凑型底部信息栏：标题与上方封面间距(6dp)和标题与下方主播名间距(6dp)完全一致
            Column(
                verticalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier.padding(horizontal = 7.5.dp, vertical = 6.dp),
            ) {
                Text(
                    text = room.title,
                    color = c.textPrimary,
                    fontSize = 11.5.sp,
                    lineHeight = 15.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    AsyncImage(
                        model = avatarReq,
                        contentDescription = room.streamer,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier
                            .size(14.dp)
                            .clip(CircleShape)
                            .background(c.well),
                    )
                    Text(
                        text = room.streamer,
                        color = c.textSecondary,
                        fontSize = 10.sp,
                        lineHeight = 13.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    PlatformBadgeIcon(room.platform, size = 12.5.dp)
                }
            }
        }
    }
}
