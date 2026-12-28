-- 流帧 Velo 120Hz 亚像素实时弹幕渲染脚本
-- 支持 GUI 无刷新热更新 + 基于实际视频画面矩形（osd-dimensions）的 1:1 等比映射
-- 保证窗口 / 窗口全屏 / 屏幕全屏下弹幕与视频画面的比例、行高、位置完全一致，并仅在真正小窗时自适应放大
-- 接收来自 Rust 后端 Named Pipe IPC 的指令：
--   script-message huya-dm <text> <bgr_hex>
--   script-message huya-dm-config <json_str>
--   script-message huya-dm-clear

local mp = require("mp")
local utils = require("mp.utils")

local REF_H = 1080.0
local TOP_MARGIN = 22.0
local LANE_GAP = 14.0
local TICK_SEC = 1.0 / 120.0

local cfg = {
    enabled = true,
    font_size = 34,
    opacity = 0.47,          -- 0.10 ~ 1.00 (1.0 = 完全不透明)
    area_ratio = 0.27,       -- 0.12 ~ 0.90
    duration = 11.2,         -- 滚动过屏时间（秒），越小越快
    max_active = 24,         -- 同屏最大弹幕条数
    bold = true,
    outline = 1.0,
    font_name = "Microsoft YaHei",
}

local overlay = mp.create_osd_overlay("ass-events")
overlay.res_x = 1920
overlay.res_y = 1080

local active = {}
local lane_last = {}
local last_nonempty = false

-- 实际 OSD 像素尺寸、扣除黑边后的可见视频画面矩形与当前显示器物理高度（用于跨 DPI 窗口/小窗清晰度补偿）
local osd_w = 1920
local osd_h = 1080
local disp_h = 1080.0
local vx, vy, vw, vh = 0, 0, 1920, 1080
local last_boost = 1.0

local function clamp(v, lo, hi)
    if v < lo then return lo end
    if v > hi then return hi end
    return v
end

local function update_display_height(val)
    local n = tonumber(val)
    if n and n >= 480 then
        disp_h = n
    end
end

-- 全屏 / 窗口全屏（视频高度占显示器 >= 88%）严格保持 1.0x 原字号；
-- 普通窗口（~54% 屏高，约 1.33x）与小窗模式（~28%-32% 屏高，约 1.8x-2.3x）按占屏比平滑补偿放大，
-- 自动兼容 1080p / 2K / 4K 任意 DPI，确保同一字号设置在全屏、窗口与小窗下都清晰易读。
local function get_size_boost()
    if type(vh) ~= "number" or vh <= 0 then
        return 1.0
    end
    local dh = math.max(disp_h, 720.0)
    local fill_ratio = vh / dh
    if fill_ratio >= 0.88 then
        return 1.0
    end
    local ratio = 0.88 / math.max(fill_ratio, 0.16)
    return clamp(ratio ^ 0.58, 1.0, 2.35)
end

-- 返回 1080p 虚拟参考坐标系下的有效指标（随后按 scale = vh / 1080 映射到实际视频像素）
local function get_virtual_metrics()
    local boost = get_size_boost()
    local eff_fs_v = cfg.font_size * boost
    local eff_gap_v = LANE_GAP * math.min(boost, 1.5)
    local eff_top_v = TOP_MARGIN * math.min(boost, 1.35)
    local eff_bord_v = cfg.outline * math.min(boost, 1.35)
    local ref_w = math.max(320.0, REF_H * (vw / math.max(vh, 1.0)))
    return eff_fs_v, eff_gap_v, eff_top_v, eff_bord_v, boost, ref_w
end

local function update_video_rect(dim)
    if type(dim) ~= "table" then
        return
    end
    local w = tonumber(dim.w) or 0
    local h = tonumber(dim.h) or 0
    if w <= 60 or h <= 60 then
        return
    end

    local ml = tonumber(dim.ml) or 0
    local mr = tonumber(dim.mr) or 0
    local mt = tonumber(dim.mt) or 0
    local mb = tonumber(dim.mb) or 0

    -- 裁剪负边距（如「填充裁剪」panscan>0 时视频超出视口，仍将弹幕约束在可见画面内）
    local nx = math.max(0, ml)
    local ny = math.max(0, mt)
    local nr = math.min(w, w - mr)
    local nb = math.min(h, h - mb)
    local nw = nr - nx
    local nh = nb - ny
    if nw < 60 or nh < 60 then
        nx, ny, nw, nh = 0, 0, w, h
    end

    local changed = (w ~= osd_w or h ~= osd_h or nx ~= vx or ny ~= vy or nw ~= vw or nh ~= vh)
    osd_w, osd_h = w, h
    vx, vy, vw, vh = nx, ny, nw, nh

    if changed then
        overlay.res_x = osd_w
        overlay.res_y = osd_h
        local b = get_size_boost()
        if math.abs(b - last_boost) > 0.08 then
            last_boost = b
            lane_last = {}
        end
    end
end

mp.observe_property("osd-dimensions", "native", function(_, val)
    update_video_rect(val)
end)

mp.observe_property("display-height", "number", function(_, val)
    update_display_height(val)
end)

update_display_height(mp.get_property_number("display-height"))
update_video_rect(mp.get_property_native("osd-dimensions"))

local function opacity_to_ass_hex(op)
    local a = math.floor((1.0 - clamp(op, 0.05, 1.0)) * 255 + 0.5)
    return string.format("%02X", clamp(a, 0, 255))
end

local function compute_alphas()
    local op = clamp(cfg.opacity, 0.10, 1.0)
    return {
        text = opacity_to_ass_hex(op),
        bord = opacity_to_ass_hex(op * 0.74),
        shad = opacity_to_ass_hex(op * 0.66),
    }
end

local function clear_overlay()
    overlay.data = ""
    overlay:update()
    last_nonempty = false
end

local function apply_config(raw_json)
    if not raw_json or raw_json == "" then
        return
    end
    local parsed = utils.parse_json(raw_json)
    if type(parsed) ~= "table" then
        return
    end

    local reset_lanes = false
    if type(parsed.enabled) == "boolean" then
        cfg.enabled = parsed.enabled
        if not cfg.enabled then
            active = {}
            lane_last = {}
            clear_overlay()
        end
    end
    if type(parsed.font_size) == "number" then
        local ns = math.floor(clamp(parsed.font_size, 18, 64) + 0.5)
        if ns ~= cfg.font_size then
            cfg.font_size = ns
            reset_lanes = true
        end
    end
    if type(parsed.opacity) == "number" then
        cfg.opacity = clamp(parsed.opacity, 0.10, 1.0)
    end
    if type(parsed.area_ratio) == "number" then
        local na = clamp(parsed.area_ratio, 0.12, 0.90)
        if math.abs(na - cfg.area_ratio) > 0.005 then
            cfg.area_ratio = na
            reset_lanes = true
        end
    end
    if type(parsed.duration) == "number" then
        cfg.duration = clamp(parsed.duration, 5.0, 20.0)
    end
    if type(parsed.max_active) == "number" then
        cfg.max_active = math.floor(clamp(parsed.max_active, 6, 60) + 0.5)
    end
    if type(parsed.bold) == "boolean" then
        cfg.bold = parsed.bold
    end
    if type(parsed.outline) == "number" then
        cfg.outline = clamp(parsed.outline, 0.0, 3.0)
    end
    if type(parsed.font_name) == "string" and parsed.font_name ~= "" then
        cfg.font_name = parsed.font_name
    end

    if reset_lanes then
        lane_last = {}
    end
end

-- 启动时从环境变量加载保存的初始样式，避免首条弹幕闪烁
local init_env = os.getenv("LIVEFLOW_DM_INIT")
if init_env and init_env ~= "" then
    apply_config(init_env)
end

local function ass_escape(str)
    str = str:gsub("\\", "\\\\")
    str = str:gsub("{", "\\{")
    str = str:gsub("}", "\\}")
    str = str:gsub("[\r\n]", " ")
    return str
end

local function estimate_width(text, fsize)
    local units = 0.0
    local i = 1
    local len = #text
    local bold_scale = cfg.bold and 1.10 or 1.02
    while i <= len do
        local b = text:byte(i)
        if b < 0x80 then
            units = units + 0.64
            i = i + 1
        elseif b < 0xE0 then
            units = units + 0.88
            i = i + 2
        elseif b < 0xF0 then
            units = units + bold_scale
            i = i + 3
        else
            units = units + bold_scale + 0.06
            i = i + 4
        end
    end
    return math.max(units * fsize, fsize * 2.0)
end

local function get_lane_count(eff_fs_v, eff_gap_v, eff_top_v, boost)
    -- 窗口/小窗下适度放宽顶部可用比例下限，避免补偿放大字号后行数过少太拥挤
    local area = boost > 1.20 and math.max(cfg.area_ratio, 0.36) or cfg.area_ratio
    local usable_h = math.floor(REF_H * area) - eff_top_v
    local step = eff_fs_v + eff_gap_v
    return math.max(2, math.floor(usable_h / step))
end

local function pick_lane(now, width_v, speed_v, lanes, ref_w)
    local safe_gap = math.min(84.0, ref_w * 0.08)
    for lane = 1, lanes do
        local prev = lane_last[lane]
        if not prev then
            return lane
        end
        local elapsed = now - prev.start_t
        if elapsed >= prev.duration then
            return lane
        end
        local prev_right = ref_w - prev.speed_v * elapsed + prev.width_v
        local tail_gap = (ref_w - safe_gap) - prev_right
        if tail_gap >= 0 then
            local prev_remain = prev.duration - elapsed
            local catchup_margin = tail_gap - math.max(0, speed_v - prev.speed_v) * prev_remain
            if catchup_margin >= 0 then
                return lane
            end
        end
    end
    return nil
end

local function on_danmaku(text, bgr_hex)
    if not cfg.enabled or not text or text == "" then
        return
    end
    if #active >= cfg.max_active then
        return
    end
    if #text > 150 then
        text = text:sub(1, 150) .. "…"
    end

    local eff_fs_v, eff_gap_v, eff_top_v, _, boost, ref_w = get_virtual_metrics()
    local lanes = get_lane_count(eff_fs_v, eff_gap_v, eff_top_v, boost)

    local now = mp.get_time()
    local width_v = estimate_width(text, eff_fs_v)
    -- 小窗下适度略微放慢一点滚动速度，让放大后的文字读起来更从容
    local eff_dur = boost > 1.25 and (cfg.duration * 0.92) or cfg.duration
    local speed_v = (ref_w + width_v) / eff_dur
    local lane = pick_lane(now, width_v, speed_v, lanes, ref_w)
    if not lane then
        return
    end

    local color = (bgr_hex and bgr_hex:match("^[0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f]$"))
        or "FFFFFF"

    local item = {
        text = ass_escape(text),
        color = color,
        width_v = width_v,
        speed_v = speed_v,
        duration = eff_dur,
        start_t = now,
        lane = lane,
    }
    table.insert(active, item)
    lane_last[lane] = item
end

local function render_tick()
    if not cfg.enabled then
        if last_nonempty then
            clear_overlay()
        end
        return
    end

    local count = #active
    if count == 0 then
        if last_nonempty then
            clear_overlay()
        end
        return
    end

    if overlay.res_x ~= osd_w or overlay.res_y ~= osd_h then
        overlay.res_x = osd_w
        overlay.res_y = osd_h
    end

    local now = mp.get_time()
    local ap = compute_alphas()
    local eff_fs_v, eff_gap_v, eff_top_v, eff_bord_v = get_virtual_metrics()
    local scale = vh / REF_H
    local phys_fs = math.max(10.0, eff_fs_v * scale)
    local phys_gap = eff_gap_v * scale
    local phys_top = eff_top_v * scale
    local phys_bord = eff_bord_v * scale
    local shad = phys_bord > 0 and (phys_bord + 0.2 * scale) or 0.0
    local blur = math.max(0.15, 0.3 * scale)
    local b_flag = cfg.bold and 1 or 0

    -- 存在黑边时严格裁剪在视频画面区域内，彻底杜绝弹幕飘进上下/左右黑边
    local clip_tag = ""
    if vx > 0 or vy > 0 or vw < osd_w or vh < osd_h then
        clip_tag = string.format(
            "\\clip(%d,%d,%d,%d)",
            math.floor(vx + 0.5),
            math.floor(vy + 0.5),
            math.floor(vx + vw + 0.5),
            math.floor(vy + vh + 0.5)
        )
    end

    local lines = {}
    local next_active = {}

    for i = 1, count do
        local item = active[i]
        local elapsed = now - item.start_t
        if elapsed < item.duration then
            local progress = elapsed / item.duration
            local phys_width = item.width_v * scale
            local x = (vx + vw) - (vw + phys_width) * progress
            local y = vy + phys_top + (item.lane - 1) * (phys_fs + phys_gap)
            lines[#lines + 1] = string.format(
                "{%s\\an7\\pos(%.2f,%.2f)\\fn%s\\fs%.2f\\b%d\\bord%.2f\\shad%.2f\\blur%.2f\\1c&H%s&\\3c&H000000&\\4c&H000000&\\1a&H%s&\\3a&H%s&\\4a&H%s&}%s",
                clip_tag, x, y, cfg.font_name, phys_fs, b_flag, phys_bord, shad, blur,
                item.color, ap.text, ap.bord, ap.shad, item.text
            )
            next_active[#next_active + 1] = item
        else
            if lane_last[item.lane] == item then
                lane_last[item.lane] = nil
            end
        end
    end

    active = next_active
    overlay.data = table.concat(lines, "\n")
    overlay:update()
    last_nonempty = (#lines > 0)
end

mp.register_script_message("huya-dm", on_danmaku)
mp.register_script_message("huya-dm-config", apply_config)
mp.register_script_message("huya-dm-clear", function()
    active = {}
    lane_last = {}
    clear_overlay()
end)

mp.add_periodic_timer(TICK_SEC, render_tick)

-- 保留快捷热键（视频区聚焦时可用）
mp.add_forced_key_binding("d", "liveflow-dm-toggle", function()
    cfg.enabled = not cfg.enabled
    if not cfg.enabled then
        active = {}
        lane_last = {}
        clear_overlay()
    end
    mp.osd_message("弹幕: " .. (cfg.enabled and "开启" or "隐藏"), 1.2)
end)
