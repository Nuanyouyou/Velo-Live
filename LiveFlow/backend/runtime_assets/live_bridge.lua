-- 流帧 Velo 嵌入式 MPV 交互与快捷键桥接脚本
-- 当鼠标点击视频区域后键盘焦点位于 MPV 子窗口时，保障所有常用快捷键照常生效：
--   f / F            : 切换全屏
--   ESC              : 退出全屏
--   m / M            : 静音 / 取消静音
--   SPACE            : 暂停 / 继续
--   i / I            : 开关视频画质监控
--   p / P            : 切换小窗播放
--   t / T            : 切换窗口全屏
--   滚轮             : 调节音量（0-100%）
--   右键             : 交给宿主弹出画质监控等右键菜单

local mp = require("mp")

local dblclick_seq = 0
local esc_seq = 0
local stats_seq = 0
local mini_seq = 0
local winfs_seq = 0

mp.set_property_number("user-data/liveflow_dblclick", 0)
mp.set_property_number("user-data/liveflow_esc", 0)
mp.set_property_number("user-data/liveflow_stats", 0)
mp.set_property_number("user-data/liveflow_mini", 0)
mp.set_property_number("user-data/liveflow_winfs", 0)

local function bump_fullscreen()
    dblclick_seq = dblclick_seq + 1
    mp.set_property_number("user-data/liveflow_dblclick", dblclick_seq)
end

local function bump_esc()
    esc_seq = esc_seq + 1
    mp.set_property_number("user-data/liveflow_esc", esc_seq)
end

local function bump_stats()
    stats_seq = stats_seq + 1
    mp.set_property_number("user-data/liveflow_stats", stats_seq)
end

local function bump_mini()
    mini_seq = mini_seq + 1
    mp.set_property_number("user-data/liveflow_mini", mini_seq)
end

local function bump_winfs()
    winfs_seq = winfs_seq + 1
    mp.set_property_number("user-data/liveflow_winfs", winfs_seq)
end

-- 屏蔽 MPV 默认右键暂停行为，交由宿主 Win32 监听弹出原生感右键菜单
mp.add_forced_key_binding("MBTN_RIGHT", "liveflow-rbtn-noop", function() end)

-- 双击画面由 Rust Win32 WindowFromPoint 直接精确捕获，避免与 MPV 内部绑定冲突或重复触发
mp.add_forced_key_binding("f", "liveflow-fs-lower", bump_fullscreen)
mp.add_forced_key_binding("F", "liveflow-fs-upper", bump_fullscreen)
mp.add_forced_key_binding("ESC", "liveflow-esc", bump_esc)
mp.add_forced_key_binding("i", "liveflow-stats-lower", bump_stats)
mp.add_forced_key_binding("I", "liveflow-stats-upper", bump_stats)
mp.add_forced_key_binding("p", "liveflow-mini-lower", bump_mini)
mp.add_forced_key_binding("P", "liveflow-mini-upper", bump_mini)
mp.add_forced_key_binding("t", "liveflow-winfs-lower", bump_winfs)
mp.add_forced_key_binding("T", "liveflow-winfs-upper", bump_winfs)

mp.add_forced_key_binding("m", "liveflow-mute-lower", function()
    mp.command("cycle mute")
end)
mp.add_forced_key_binding("M", "liveflow-mute-upper", function()
    mp.command("cycle mute")
end)
mp.add_forced_key_binding("SPACE", "liveflow-pause", function()
    mp.command("cycle pause")
end)

mp.add_forced_key_binding("WHEEL_UP", "liveflow-vol-up", function()
    mp.commandv("add", "volume", "5")
end)
mp.add_forced_key_binding("WHEEL_DOWN", "liveflow-vol-down", function()
    mp.commandv("add", "volume", "-5")
end)
